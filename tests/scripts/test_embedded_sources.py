import json
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
import embedded_sources as sources


class EmbeddedSources(unittest.TestCase):
    def test_repository_inventory_retains_duplicate_paths_and_backports(self):
        rows = sources.inventory(ROOT)
        pairs = {(row["name"], row["version"]) for row in rows}
        self.assertEqual(len(rows), len(pairs))
        packages = {row["name"]: row for row in rows}
        for name in ["async-graphql-derive", "objc2", "heic-rs", "windows", "rust_h265"]:
            self.assertIn(name, packages)
        self.assertEqual(len(packages["axum"]["paths"]), 2)
        backport = packages["serde_json"]["security_backport"]
        self.assertIn("RUSTSEC-2026-0659", backport["advisories"])
        lock = tomllib.loads("\n".join(sources.audit_input(rows)))
        self.assertEqual({(p["name"], p["version"]) for p in lock["package"]}, pairs)
        for row, package in zip(rows, lock["package"], strict=True):
            self.assertEqual(package["checksum"], row["checksum"])

    def test_empty_invalid_and_conflicting_sources_fail_closed(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "plain-libs/src/SOURCE.json"
            path.parent.mkdir(parents=True)
            record = dict(name="example", version="1.0.0", repository="https://example.org",
                          archive_sha256="a" * 64)
            for invalid in [
                [],
                [dict(record, version="")],
                [dict(record, revision="HEAD")],
                [dict(record, archive_sha256="short")],
                [record, dict(record, archive_sha256="b" * 64)],
            ]:
                path.write_text(json.dumps(invalid))
                with self.assertRaises(ValueError):
                    sources.inventory(Path(tmp))

    def test_index_does_not_hide_withdrawals_or_accept_different_archives(self):
        row = dict(name="example", version="1.0.0", checksum="a" * 64)
        releases = [dict(vers=v, cksum=row["checksum"], yanked=v == row["version"])
                    for v in ["1.0.0", "1.10.0", "1.9.0", "2.0.0-rc.1"]]
        result = sources.check_release(row, releases)
        self.assertTrue(result["yanked"])
        self.assertEqual(result["latest_stable"], "1.10.0")
        for bad in [[], [dict(releases[0], cksum="b" * 64)]]:
            with self.assertRaises(ValueError):
                sources.check_release(row, bad)
