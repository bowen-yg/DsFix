use std::fs;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn cli_produces_plain_text_without_nul() {
    let exe = env!("CARGO_BIN_EXE_fastreplace");

    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();

    let dir = std::env::temp_dir();
    let input_path = dir.join(format!("fastreplace_in_{unique}.tex"));
    let output_path = dir.join(format!("fastreplace_out_{unique}.md"));

    let input = "\\[ \n x \t \\]\n\\( y \\)\n";
    fs::write(&input_path, input).unwrap();

    let status = Command::new(exe)
        .arg(&input_path)
        .arg(&output_path)
        .status()
        .unwrap();

    assert!(status.success());

    let out = fs::read(&output_path).unwrap();
    assert_eq!(out, b"$$x$$\n$y$\n");
    assert!(!out.contains(&0));

    let _ = fs::remove_file(input_path);
    let _ = fs::remove_file(output_path);
}