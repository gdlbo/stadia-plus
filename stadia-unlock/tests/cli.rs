use std::process::Command;

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_stadia-unlock")
}

#[test]
fn write_to_file_matches_rom_patch_fixture() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("romc.bin");
    let output = Command::new(binary())
        .arg("--write-to-file")
        .arg(&path)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(
        std::fs::read(path).unwrap(),
        include_bytes!("fixtures/romc.bin")
    );
}

#[test]
fn permanent_write_to_stdout_matches_fixture() {
    let output = Command::new(binary())
        .args(["--permanent", "-w", "-"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, include_bytes!("fixtures/field_return.bin"));
}

#[test]
fn help_lists_both_modes() {
    let output = Command::new(binary()).arg("--help").output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("--permanent"));
    assert!(text.contains("--write-to-file"));
}

#[test]
fn unknown_option_fails() {
    let output = Command::new(binary()).arg("--unknown").output().unwrap();
    assert!(!output.status.success());
}
