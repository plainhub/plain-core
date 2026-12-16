"""List embedded Rust sources or stream their versions to cargo audit.

Use --check-index to verify archive checksums and review yanks and releases.
Run python3 scripts/embedded_sources.py --audit | cargo audit -f - --no-yanked
with pipefail. Review hits against retained code and local security backports.
This inventory supplements Cargo.lock. It never downloads or executes source.
"""
import argparse
import base64
import json
import re
import tomllib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parents[1]


def records(source):
    if isinstance(source, list):
        yield from source
    elif "packages" in source:
        yield from source["packages"]
    elif "sources" in source:
        for name, item in source["sources"].items():
            yield dict(item, name=name, version=source["version"], repository=source["repository"])
    else:
        yield source


def metadata(root):
    paths = list((root / "plain-libs/src").rglob("*SOURCE.json"))
    paths.extend((root / "plain-graphql").rglob("*SOURCE.json"))
    for path in sorted(paths):
        entries = list(records(json.loads(path.read_text())))
        if not entries:
            raise ValueError(f"Empty source list in {path}")
        for record in entries:
            yield path.relative_to(root), record
    manifests = list((root / "plain-libs/codecs").glob("*/Cargo.toml"))
    manifests.extend((root / "vendor/native").glob("*/Cargo.toml"))
    for path in sorted(manifests):
        package = tomllib.loads(path.read_text())["package"]
        yield path.relative_to(root), dict(package["metadata"]["upstream"],
                                          name=package["name"], version=package["version"])


def inventory(root):
    packages = {}
    for path, record in metadata(root):
        name = record.get("name") or record["package"]
        version = record.get("version")
        if not version:
            name, _, version = name.rpartition("-")
        digest = record.get("archive_sha256") or record.get("archive-sha256")
        if not digest:
            encoded = record.get("archive-sha256-base64") or record["archive_integrity"].removeprefix("sha256-")
            digest = base64.b64decode(encoded, validate=True).hex()
        revision = record.get("revision")
        if not (re.fullmatch(r"[A-Za-z0-9_-]+", name)
                and re.fullmatch(r"\d+\.\d+\.\d+(?:[-+][A-Za-z0-9.+-]+)?", version)
                and (revision is None or re.fullmatch(r"[a-f0-9]{40}", revision))
                and re.fullmatch(r"[a-f0-9]{64}", digest)):
            raise ValueError(f"Invalid embedded source in {path}: {name} {version}")
        row = packages.setdefault((name, version), {
            "name": name,
            "version": version,
            "repository": record["repository"],
            "checksum": digest,
            "paths": [],
        })
        if row["checksum"] != digest or row["repository"] != record["repository"]:
            raise ValueError(f"Conflicting provenance for {name} {version} in {path}")
        for key in ("revision", "security_backport"):
            if record.get(key) is not None and row.setdefault(key, record[key]) != record[key]:
                raise ValueError(f"Conflicting {key} for {name} {version} in {path}")
        row["paths"].append(str(path))
    if not packages:
        raise ValueError("No embedded packages found")
    return [packages[key] for key in sorted(packages)]


def audit_input(packages):
    yield "version = 3"
    for row in packages:
        yield "\n[[package]]"
        for key in ("name", "version", "checksum"):
            yield f'{key} = {json.dumps(row[key])}'
        yield 'source = "registry+https://github.com/rust-lang/crates.io-index"'


def check_release(row, releases):
    version = row["version"]
    current = next((r for r in releases if r["vers"] == version), None)
    if not current or current["cksum"] != row["checksum"]:
        raise ValueError(f"Missing release or checksum mismatch for {row['name']} {version}")
    stable = [r["vers"] for r in releases if not r["yanked"] and "-" not in r["vers"]]
    latest = max(stable, key=lambda v: tuple(map(int, v.split("+")[0].split("."))), default=None)
    return dict(row, yanked=current["yanked"], latest_stable=latest)


def check_index(row):
    name = row["name"].lower()
    if len(name) <= 2:
        prefix = str(len(name))
    elif len(name) == 3:
        prefix = "3/" + name[0]
    else:
        prefix = name[:2] + "/" + name[2:4]
    try:
        with urlopen(f"https://index.crates.io/{prefix}/{name}", timeout=20) as response:
            return check_release(row, [json.loads(line) for line in response])
    except OSError as error:
        raise RuntimeError(f"Cannot verify crates.io metadata for {name}") from error


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--audit", action="store_true", help="emit cargo audit input to stdout")
    mode.add_argument("--check-index", action="store_true", help="query crates.io metadata")
    args = parser.parse_args()
    packages = inventory(ROOT)
    if args.audit:
        print("\n".join(audit_input(packages)))
    else:
        if args.check_index:
            with ThreadPoolExecutor(max_workers=4) as pool:
                packages = list(pool.map(check_index, packages))
        print(json.dumps(packages, indent=2))
        if any(row.get("yanked") for row in packages):
            raise SystemExit(1)
