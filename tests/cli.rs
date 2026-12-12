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
fn przed_has_open_paths() {
    let (code, out) = run(&["--root", "tests/fixtures/roots/przed"]);
    assert_eq!(code, 1);
    assert!(line_for(&out, 1).contains("[OTWARTA]"), "{out}");
    // GRUB bez hasła; Secure Boot w obrazie nieznany, ale GRUB to nie UKI
    // z wbudowaną cmdline, więc znany fakt rozstrzyga sam.
    assert!(line_for(&out, 2).contains("[OTWARTA]"), "{out}");
    assert!(line_for(&out, 3).contains("[OTWARTA]"), "{out}");
    assert!(line_for(&out, 4).contains("[zamknięta]"), "{out}");
    // Brak crypttab i rd.luks.*: dysk nieszyfrowany.
    assert!(line_for(&out, 5).contains("[OTWARTA]"), "{out}");
    // Włączona jednostka i parametr na stałe przejdą do klona obrazu.
    assert!(line_for(&out, 6).contains("[OTWARTA]"), "{out}");
    assert!(out.contains("Naprawa:"));
}

#[test]
fn po_closes_all_but_luks_header() {
    let (code, out) = run(&["--root", "tests/fixtures/roots/po"]);
    for n in [1, 2, 3, 4, 6] {
        assert!(line_for(&out, n).contains("[zamknięta]"), "{out}");
    }
    // Nagłówek LUKS jest na urządzeniu, nie w obrazie: nieznane to nie OK.
    assert!(line_for(&out, 5).contains("[NIEZNANA]"), "{out}");
    assert!(out.contains("UKI z wbudowaną cmdline: tak"), "{out}");
    assert_eq!(code, 1);
    assert!(
        out.contains("Pokrycie: sprawdzono 6 z 11 faktów, 5 nieznane."),
        "{out}"
    );
}

fn json(root: &str) -> (i32, serde_json::Value) {
    let (code, out) = run(&["--root", root, "--json"]);
    (code, serde_json::from_str(&out).expect("poprawny JSON"))
}

#[test]
fn json_contract() {
    let (code, v) = json("tests/fixtures/roots/przed");
    assert_eq!(v["schema"], 1);
    assert_eq!(v["exit_code"], code);
    assert_eq!(v["host"]["root"], "tests/fixtures/roots/przed");
    let facts = v["facts"].as_array().unwrap();
    assert_eq!(facts.len(), 11);
    assert_eq!(v["coverage"]["total"], 11);
    assert_eq!(
        v["coverage"]["checked"].as_u64().unwrap() + v["coverage"]["unknown"].as_u64().unwrap(),
        11
    );
    for f in facts {
        match f["state"].as_str().unwrap() {
            "known" => assert!(f["reason"].is_null() && f["source"].is_string(), "{f}"),
            "unknown" => assert!(f["value"].is_null() && f["reason"].is_string(), "{f}"),
            s => panic!("stan {s}"),
        }
    }
    let paths = v["paths"].as_array().unwrap();
    let states: Vec<&str> = paths.iter().map(|p| p["state"].as_str().unwrap()).collect();
    assert_eq!(states, ["open", "open", "open", "closed", "open", "open"]);
    assert_eq!(paths[0]["severity"], "critical");
    assert!(paths[0]["fix"].is_string());
    assert!(paths[3]["fix"].is_null());
    // Kolejność pól: schema pierwsza, żeby `head` od razu pokazał wersję kontraktu.
    let (_, raw) = run(&["--root", "tests/fixtures/roots/po", "--json"]);
    assert!(raw.trim_start().starts_with("{\n  \"schema\": 1"), "{raw}");
}

/// Zapis dosłowny, wypowiedź oczyszczona: znak sterujący z pliku obrazu
/// trafia do JSON-a bez zmian, a na terminal jako \x1b.
#[test]
fn control_chars_verbatim_in_json_clean_on_terminal() {
    let root = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("root_esc");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("etc/kernel")).unwrap();
    std::fs::write(
        root.join("etc/kernel/cmdline"),
        "quiet systemd.debug_shell=tty1\x1b[2J\n",
    )
    .unwrap();
    let r = root.to_str().unwrap();
    let (_, text) = run(&["--root", r]);
    assert!(!text.contains('\x1b'), "{text}");
    assert!(text.contains("tty1\\x1b[2J"), "{text}");
    let (_, v) = json(r);
    let hits = &v["facts"][1]["value"];
    assert_eq!(hits[0]["param"], "systemd.debug_shell=tty1\x1b[2J", "{v}");
}

#[test]
fn bad_usage_exits_2() {
    assert_eq!(run(&["--root", "/nie/ma/takiego"]).0, 2);
    assert_eq!(run(&["--nieznana-flaga"]).0, 2);
}
