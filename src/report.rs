//! Raport tekstowy i JSON. Wartości z plików trafiają na terminal bez znaków
//! sterujących (`clean`), a do JSON-a dosłownie (serde i tak je escapuje).

use crate::fact::Fact;
use crate::facts::grub::GrubState;
use crate::facts::journal::JournalHistory;
use crate::facts::luks::LuksState;
use crate::facts::sdboot::SdbootState;
use crate::facts::{Facts, TOTAL_FACTS};
use crate::paths::{AttackPath, Severity, State};
use serde::Serialize;
use serde_json::{Value, json};
use std::fmt::Write;
use std::path::Path;

/// Zastępuje znaki sterujące (w tym ESC i nową linię) zapisem `\x..`,
/// żeby zawartość plików nie mogła sterować terminalem ani udawać linii raportu.
pub fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() {
            let _ = write!(out, "\\x{:02x}", c as u32);
        } else {
            out.push(c);
        }
    }
    out
}

fn fact_line<T>(out: &mut String, label: &str, f: &Fact<T>, show: impl Fn(&T) -> String) {
    match f {
        Fact::Known { value, source } => {
            let _ = writeln!(out, "  [✓] {label}: {}", clean(&show(value)));
            let _ = writeln!(out, "      źródło: {}", clean(source));
        }
        Fact::Unknown { reason } => {
            let _ = writeln!(out, "  [?] {label}: nieznane ({})", clean(reason));
        }
    }
}

fn hits(h: &[crate::facts::cmdline::Hit]) -> String {
    if h.is_empty() {
        return "brak groźnych parametrów".into();
    }
    h.iter()
        .map(|h| format!("{} ({}; {})", h.param, h.source, h.kind.note()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn luks(l: &LuksState) -> String {
    if !l.encrypted {
        return "dysk nieszyfrowany".into();
    }
    let dev = l.device.as_deref().unwrap_or("?");
    let mut parts: Vec<String> = l
        .tpm2
        .iter()
        .map(|t| {
            let pcrs: Vec<String> = t.pcrs.iter().map(u32::to_string).collect();
            format!(
                "TPM2 PCR {} {}",
                if pcrs.is_empty() {
                    "-".into()
                } else {
                    pcrs.join("+")
                },
                if t.pin { "z PIN-em" } else { "bez PIN-u" }
            )
        })
        .collect();
    parts.extend(l.other_tokens.iter().map(|t| format!("token {t}")));
    if parts.is_empty() {
        parts.push("tylko hasło".into());
    }
    format!("LUKS na {dev}: {}", parts.join(", "))
}

fn yes_no(b: &bool) -> String {
    if *b { "tak" } else { "nie" }.into()
}

pub fn text(f: &Facts, paths: &[AttackPath], root: Option<&std::path::Path>) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "BootHound {}", env!("CARGO_PKG_VERSION"));
    if let Some(r) = root {
        let _ = writeln!(o, "Tryb --root: {}", clean(&r.display().to_string()));
    }
    let _ = writeln!(o, "\nFakty");
    fact_line(&mut o, "Groźne parametry teraz", &f.cmdline_now, |v| {
        hits(v)
    });
    fact_line(
        &mut o,
        "Groźne parametry na stałe",
        &f.cmdline_persistent,
        |v| hits(v),
    );
    fact_line(
        &mut o,
        "Debug shell na konsoli szeregowej",
        &f.serial_debug_shell,
        yes_no,
    );
    fact_line(&mut o, "debug-shell.service", &f.debug_shell_unit, |u| {
        u.raw.clone()
    });
    fact_line(&mut o, "Hasło GRUB", &f.grub, |g| match g {
        GrubState::NotUsed => "GRUB nieużywany".into(),
        GrubState::Locked { how } => format!("ustawione ({how})"),
        GrubState::Unlocked { why } => format!("brak ({why})"),
    });
    fact_line(&mut o, "Edytor systemd-boot", &f.sdboot, |s| match s {
        SdbootState::NotUsed => "systemd-boot nieużywany".into(),
        SdbootState::EditorOff { .. } => "wyłączony (editor no)".into(),
        SdbootState::EditorOn { explicit: true, .. } => "włączony".into(),
        SdbootState::EditorOn {
            explicit: false, ..
        } => "włączony (brak linii editor)".into(),
    });
    fact_line(&mut o, "Secure Boot", &f.secure_boot, yes_no);
    fact_line(&mut o, "UKI z wbudowaną cmdline", &f.uki_cmdline, yes_no);
    fact_line(&mut o, "LUKS z TPM2", &f.luks_tpm, luks);
    fact_line(
        &mut o,
        "Debug shell w dzienniku",
        &f.journal_debug_shell,
        |j| match j {
            JournalHistory::NeverStarted => "nie uruchamiany (w zachowanym dzienniku)".into(),
            JournalHistory::Started { count, last } => {
                format!("uruchomiony {count} raz(y), ostatnio: {last}")
            }
            JournalHistory::NoAccess | JournalHistory::NoJournal => "brak dostępu".into(),
        },
    );
    fact_line(&mut o, "Hasło firmware, rozruch z USB", &f.firmware, |s| {
        s.clone()
    });

    let _ = writeln!(o, "\nŚcieżki ataku");
    for p in paths {
        let state = match p.state {
            State::Open => "OTWARTA",
            State::Closed => "zamknięta",
            State::Unknown => "NIEZNANA",
        };
        let sev = match p.severity {
            Severity::Critical => "krytyczna",
            Severity::High => "wysoka",
        };
        let _ = writeln!(o, "  {}. [{state}] {} (waga: {sev})", p.id, p.name);
        for w in &p.why {
            let _ = writeln!(o, "       - {}", clean(w));
        }
        if !p.fix.is_empty() {
            let _ = writeln!(o, "       Naprawa:");
            for fx in &p.fix {
                for line in fx.lines() {
                    let _ = writeln!(o, "         {}", clean(line));
                }
            }
        }
    }

    let known = f.known_count();
    let open = paths.iter().filter(|p| p.state == State::Open).count();
    let unknown = paths.iter().filter(|p| p.state == State::Unknown).count();
    let _ = writeln!(
        o,
        "\nPokrycie: sprawdzono {known} z {TOTAL_FACTS} faktów, {} nieznane.",
        TOTAL_FACTS - known
    );
    let _ = writeln!(
        o,
        "Wynik: {open} otwarte, {unknown} nieznane, {} zamknięte z {} ścieżek.",
        paths.len() - open - unknown,
        paths.len()
    );
    o
}

/// Wersja kontraktu maszynowego. Zmiana niezgodna wstecz = nowy numer.
pub const SCHEMA: u32 = 1;

fn fact_json<T: Serialize>(id: &str, label: &str, f: &Fact<T>) -> Value {
    match f {
        Fact::Known { value, source } => json!({
            "id": id, "label": label, "state": "known",
            "value": value, "source": source, "reason": null,
        }),
        Fact::Unknown { reason } => json!({
            "id": id, "label": label, "state": "unknown",
            "value": null, "source": null, "reason": reason,
        }),
    }
}

/// Raport `--json` (schema: 1). Wartości z plików idą bez zmian.
pub fn json(f: &Facts, paths: &[AttackPath], root: Option<&Path>, hostname: Option<&str>) -> Value {
    let facts = vec![
        fact_json("cmdline_runtime", "Groźne parametry teraz", &f.cmdline_now),
        fact_json(
            "cmdline_persistent",
            "Groźne parametry na stałe",
            &f.cmdline_persistent,
        ),
        fact_json(
            "serial_debug_shell",
            "Debug shell na konsoli szeregowej",
            &f.serial_debug_shell,
        ),
        fact_json(
            "debug_shell_unit",
            "debug-shell.service",
            &f.debug_shell_unit,
        ),
        fact_json("grub_password", "Hasło GRUB", &f.grub),
        fact_json("sdboot_editor", "Edytor systemd-boot", &f.sdboot),
        fact_json("secure_boot", "Secure Boot", &f.secure_boot),
        fact_json("uki_cmdline", "UKI z wbudowaną cmdline", &f.uki_cmdline),
        fact_json("luks_tpm", "LUKS z TPM2", &f.luks_tpm),
        fact_json(
            "debug_shell_history",
            "Debug shell w dzienniku",
            &f.journal_debug_shell,
        ),
        fact_json(
            "firmware_password",
            "Hasło firmware, rozruch z USB",
            &f.firmware,
        ),
    ];
    let checked = f.known_count();
    let exit_code = crate::paths::exit_code(paths);
    let paths: Vec<Value> = paths
        .iter()
        .map(|p| {
            json!({
                "id": p.id,
                "title": p.name,
                "state": p.state,
                "severity": p.severity,
                "reason": p.why.join("; "),
                "why": p.why,
                "fix": if p.fix.is_empty() { Value::Null } else { Value::from(p.fix.join("\n")) },
            })
        })
        .collect();
    json!({
        "schema": SCHEMA,
        "version": env!("CARGO_PKG_VERSION"),
        "host": {
            "hostname": hostname,
            "root": root.map(|r| r.display().to_string()),
        },
        "coverage": { "checked": checked, "total": TOTAL_FACTS, "unknown": TOTAL_FACTS - checked },
        "exit_code": exit_code,
        "facts": facts,
        "paths": paths,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_strips_escape_and_newline() {
        assert_eq!(clean("a\x1b[31mb\nc"), "a\\x1b[31mb\\x0ac");
        assert_eq!(clean("zażółć"), "zażółć");
    }
}
