import re
import subprocess
import tempfile
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
NATIVE = ROOT / "vendor/native"
WINDOWS = ROOT / "plain-libs/src/platform/windows"
APPLE_PACKAGES = {
    "objc2": "0.6.5",
    "objc2-encode": "4.1.0",
    "block2": "0.6.2",
    "dispatch2": "0.3.1",
    "objc2-foundation": "0.3.2",
    "objc2-av-foundation": "0.3.2",
    "objc2-core-foundation": "0.3.2",
    "objc2-core-media": "0.3.2",
    "objc2-core-video": "0.3.2",
}


class NativeVideoDependencies(unittest.TestCase):
    def test_native_packages_share_one_local_source_and_keep_upstream_provenance(self):
        patches = tomllib.loads((ROOT / "Cargo.toml").read_text())["patch"]["crates-io"]
        for name, version in APPLE_PACKAGES.items():
            with self.subTest(package=name):
                package_root = NATIVE / name
                data = tomllib.loads((package_root / "Cargo.toml").read_text())
                self.assertEqual(data["package"]["version"], version)
                self.assertEqual((ROOT / patches[name]["path"]).resolve(), package_root)
                upstream = data["package"]["metadata"]["upstream"]
                self.assertRegex(upstream["revision"], r"^[a-f0-9]{40}$")
                self.assertRegex(upstream["archive-sha256"], r"^[a-f0-9]{64}$")
                for dependency, settings in data.get("dependencies", {}).items():
                    if dependency in APPLE_PACKAGES:
                        self.assertEqual((package_root / settings["path"]).resolve(), NATIVE / dependency)
                    else:
                        self.assertEqual(dependency, "bitflags")
                self.assertTrue((package_root / "LICENSE.md").is_file())

    def test_platform_adapters_use_local_target_dependencies(self):
        data = tomllib.loads((ROOT / "plain-rs/Cargo.toml").read_text())
        targets = data["target"]
        apple = targets['cfg(any(target_os = "macos", target_os = "ios"))']["dependencies"]
        for name in APPLE_PACKAGES.keys() - {"objc2-encode"}:
            dependency = apple[name]
            self.assertEqual((ROOT / "plain-rs" / dependency["path"]).resolve(), NATIVE / name)
            self.assertFalse(dependency["default-features"])
            self.assertTrue(dependency["optional"])

        self.assertIn("plain-libs/windows-video", data["features"]["runtime"])
        adapter = ROOT / "plain-rs/src/infrastructure/platform/mod.rs"
        self.assertIn("plain_libs::platform::windows::media_foundation as video", adapter.read_text())

    def test_apple_binding_indexes_have_no_permanently_disabled_exports(self):
        for package in APPLE_PACKAGES:
            if not package.startswith("objc2-") or package == "objc2-encode":
                continue
            index = NATIVE / package / "src/generated/mod.rs"
            with self.subTest(package=package):
                conditions = re.findall(r"#\[cfg\(([^\]]*)\)\]", index.read_text())
                for cfg in conditions:
                    self.assertNotRegex(cfg, r"^(?:any\(\)$|all\([^()]*\bany\(\))")

    def test_unused_windows_sdk_namespaces_are_absent(self):
        self.assertFalse((NATIVE / "windows/Cargo.toml").exists())
        self.assertNotIn("windows", tomllib.loads((ROOT / "Cargo.toml").read_text())["patch"]["crates-io"])
        self.assertTrue((WINDOWS / "LICENSE-MIT").is_file())
        self.assertIn("windows 0.57.0", (WINDOWS / "media_foundation/bindings.rs").read_text())
        for source in [NATIVE / "windows/src", WINDOWS]:
            self.assertFalse((source / "Windows/Win32/Graphics").exists())
            self.assertFalse((source / "Windows/ApplicationModel").exists())
            self.assertLess(sum(p.stat().st_size for p in source.rglob("*.rs")), 250_000)

    def test_reference_counted_pointer_forwarding_has_one_source(self):
        shared = NATIVE / "objc2/src/rc/retained_forwarding_impls.rs"
        for package in ["dispatch2", "objc2-core-foundation"]:
            source = NATIVE / package / "src/retained.rs"
            match = re.search(r'#\[path = "([^"]+)"\]\s*mod forwarding_impls;', source.read_text())
            self.assertIsNotNone(match)
            self.assertEqual((source.parent / match[1]).resolve(), shared)
            self.assertFalse((source.parent / "retained/forwarding_impls.rs").exists())

    def test_android_and_linux_do_not_build_apple_or_windows_packages(self):
        for target in ["aarch64-linux-android", "x86_64-unknown-linux-gnu"]:
            with self.subTest(target=target):
                result = subprocess.run(
                    ["cargo", "tree", "--offline", "--locked", "--workspace", "--all-features",
                     "--target", target, "--edges", "normal", "--prefix", "none", "--format", "{p}"],
                    cwd=ROOT, capture_output=True, text=True, check=True,
                )
                packages = {line.split()[0] for line in result.stdout.splitlines() if line.strip()}
                self.assertFalse(packages.intersection(APPLE_PACKAGES.keys() | {"windows"}))

    def test_retained_com_vtables_match_the_pinned_upstream_slots_and_signatures(self):
        source = (WINDOWS / "media_foundation/bindings.rs").read_text()
        # Compile the ABI declarations and their Rust tests without the Windows DLL imports.
        declarations = re.findall(
            r"^type (?:Raw|Status) = [^;]+;|^#\[repr\(C\)\].*?^\}|^impl Guid \{.*?^\}|^const MEDIA_SOURCE_IID: [^;]+;",
            source, re.MULTILINE | re.DOTALL,
        )
        tests = ROOT / "tests/plain-libs/unit/platform/windows/media_foundation.rs"
        source = "\n".join(["use std::ffi::c_void;", *declarations, "mod tests {", tests.read_text(), "}"])
        with tempfile.TemporaryDirectory() as directory:
            binary = Path(directory) / "video_abi_test"
            result = subprocess.run(
                ["rustc", "--edition=2024", "--test", "-", "-o", str(binary)],
                input="mod bindings {\n" + source + "\n}", capture_output=True, text=True, cwd=ROOT,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            run = subprocess.run([binary], capture_output=True, text=True)
            self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
            self.assertIn("media_source_guid_matches_native_byte_layout ... ok", run.stdout)


if __name__ == "__main__":
    unittest.main()
