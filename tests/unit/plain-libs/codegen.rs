use std::path::{Path, PathBuf};

pub fn compile_consumer(fixture: &str, sources: &[&str]) -> String {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let input = directory.path().join("consumer.rs");
    let output = directory.path().join("consumer.ll");
    let owner = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::write(&input, fixture).unwrap();
    let executable = std::env::current_exe().unwrap();
    let dependencies = executable.parent().unwrap();
    let (target, test_hash) = executable
        .file_stem()
        .unwrap()
        .to_str()
        .unwrap()
        .rsplit_once('-')
        .unwrap();
    let unit = dependencies.parent().unwrap();
    let fingerprint = if dependencies.ends_with("out") {
        unit.join("fingerprint")
    } else {
        unit.join(".fingerprint")
            .join(format!("plain-libs-{test_hash}"))
    };
    let test: plain_libs::serde_json::Value = plain_libs::serde_json::from_slice(
        &std::fs::read(fingerprint.join(format!("test-integration-test-{target}.json"))).unwrap(),
    )
    .unwrap();
    let expected = test["deps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row[1] == "plain_libs")
        .unwrap()[3]
        .as_u64()
        .unwrap();
    let libraries = linked_libraries(dependencies, expected);
    assert_eq!(libraries.len(), 1, "the exact Cargo library is required");
    let library = &libraries[0];
    let changed = sources
        .iter()
        .copied()
        .map(|name| {
            std::fs::metadata(owner.join(name))
                .unwrap()
                .modified()
                .unwrap()
        })
        .max()
        .unwrap();
    assert!(
        std::fs::metadata(library).unwrap().modified().unwrap() >= changed,
        "library source changed after compilation"
    );
    let compiler = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let result = std::process::Command::new(&compiler)
        .args([
            "--edition=2024",
            "--crate-type=lib",
            "--crate-name=consumer",
            "--emit=llvm-ir",
            "-O",
            "-Ccodegen-units=1",
            "--extern",
        ])
        .arg(format!("plain_libs={}", library.display()))
        .args(
            dependency_dirs(dependencies)
                .iter()
                .map(|dir| format!("-Ldependency={}", dir.display())),
        )
        .arg(&input)
        .arg("-o")
        .arg(&output)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    std::fs::read_to_string(output).unwrap()
}

fn subdirs(root: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    std::fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
}

// Cargo 1.100 separates each unit's output and fingerprint from its siblings.
fn dependency_dirs(dependencies: &Path) -> Vec<PathBuf> {
    if !dependencies.ends_with("out") {
        return vec![dependencies.to_owned()];
    }
    let build = dependencies.ancestors().nth(3).unwrap();
    subdirs(build)
        .flat_map(|package| subdirs(&package))
        .map(|unit| unit.join("out"))
        .filter(|out| out.is_dir())
        .collect()
}

fn linked_libraries(dependencies: &Path, expected: u64) -> Vec<PathBuf> {
    let expected = expected
        .to_le_bytes()
        .map(|byte| format!("{byte:02x}"))
        .join("");
    let parent = dependencies.parent().unwrap();
    if dependencies.ends_with("out") {
        return subdirs(parent.parent().unwrap())
            .filter_map(|unit| {
                let hash = unit.file_name().unwrap().to_str().unwrap();
                let library = unit.join("out").join(format!("libplain_libs-{hash}.rlib"));
                if !library.is_file() {
                    return None;
                }
                let fingerprint =
                    std::fs::read_to_string(unit.join("fingerprint/lib-plain_libs")).unwrap();
                (fingerprint == expected).then_some(library)
            })
            .collect();
    }
    let fingerprints = parent.join(".fingerprint");
    std::fs::read_dir(dependencies)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            let name = path.file_name().unwrap().to_string_lossy();
            let Some(hash) = name
                .strip_prefix("libplain_libs-")
                .and_then(|name| name.strip_suffix(".rlib"))
            else {
                return false;
            };
            let fingerprint = std::fs::read_to_string(
                fingerprints.join(format!("plain-libs-{hash}/lib-plain_libs")),
            )
            .unwrap();
            fingerprint == expected
        })
        .collect()
}

#[test]
fn library_selection_ignores_incomplete_unrelated_cargo_fingerprints() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let dependencies = directory.path().join("deps");
    let fingerprints = directory.path().join(".fingerprint");
    std::fs::create_dir(&dependencies).unwrap();
    for (hash, fingerprint) in [
        ("1111111111111111", ""),
        ("2222222222222222", "0807060504030201"),
        ("3333333333333333", "0000000000000000"),
    ] {
        std::fs::write(dependencies.join(format!("libplain_libs-{hash}.rlib")), []).unwrap();
        let entry = fingerprints.join(format!("plain-libs-{hash}"));
        std::fs::create_dir_all(&entry).unwrap();
        std::fs::write(entry.join("lib-plain_libs"), fingerprint).unwrap();
    }
    assert_eq!(
        linked_libraries(&dependencies, 0x0102030405060708),
        vec![dependencies.join("libplain_libs-2222222222222222.rlib")]
    );
}

#[test]
fn separate_unit_outputs_select_only_the_linked_library_and_find_transitive_crates() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let build = directory.path().join("build");
    let test = build.join("plain-libs/test/out");
    let transitive = build.join("rav1d/codec/out");
    for dir in [&test, &transitive] {
        std::fs::create_dir_all(dir).unwrap();
    }
    for (hash, fingerprint) in [
        ("first", "0000000000000000"),
        ("second", "0807060504030201"),
    ] {
        let unit = build.join("plain-libs").join(hash);
        std::fs::create_dir_all(unit.join("out")).unwrap();
        std::fs::create_dir_all(unit.join("fingerprint")).unwrap();
        std::fs::write(
            unit.join("out").join(format!("libplain_libs-{hash}.rlib")),
            [],
        )
        .unwrap();
        std::fs::write(unit.join("fingerprint/lib-plain_libs"), fingerprint).unwrap();
    }
    assert_eq!(
        linked_libraries(&test, 0x0102030405060708),
        vec![build.join("plain-libs/second/out/libplain_libs-second.rlib")]
    );
    assert!(dependency_dirs(&test).contains(&transitive));
}
