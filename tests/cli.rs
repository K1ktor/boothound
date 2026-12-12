//! Testy całej binarki na drzewach plików w tests/fixtures/roots (tryb --root).

use std::process::Command;

fn run(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_boothound"))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

fn line_for(out: &str, n: u8) -> String {
    out.lines()
        .find(|l| l.trim_start().starts_with(&format!("{n}. [")))
        .unwrap()
        .to_string()
}

#[test]
fn przed_has_open_paths_1_and_3() {
    let (code, out) = run(&["--root", "tests/fixtures/roots/przed"]);
    assert_eq!(code, 1);
    assert!(line_for(&out, 1).contains("[OTWARTA]"), "{out}");
    // GRUB bez hasła, ale w obrazie Secure Boot jest nieznany: nieznane się przenosi.
    assert!(line_for(&out, 2).contains("[NIEZNANA]"), "{out}");
    assert!(line_for(&out, 3).contains("[OTWARTA]"), "{out}");
    assert!(out.contains("Naprawa:"));
}

#[test]
fn po_closes_paths_1_to_3() {
    let (code, out) = run(&["--root", "tests/fixtures/roots/po"]);
    for n in 1..=3 {
        assert!(line_for(&out, n).contains("[zamknięta]"), "{out}");
    }
    // Ścieżki 4–6 jeszcze nieoceniane, więc kod 1 (nieznane to nie OK).
    assert_eq!(code, 1);
    assert!(out.contains("Pokrycie: sprawdzono"));
}

#[test]
fn bad_usage_exits_2() {
    assert_eq!(run(&["--root", "/nie/ma/takiego"]).0, 2);
    assert_eq!(run(&["--nieznana-flaga"]).0, 2);
}
