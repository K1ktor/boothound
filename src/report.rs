//! Raport tekstowy. Wartości z plików trafiają na terminal bez znaków
//! sterujących (`clean`); JSON (krok 3) dostanie je dosłownie.

use crate::fact::Fact;
use crate::facts::grub::GrubState;
use crate::facts::sdboot::SdbootState;
use crate::facts::{Facts, TOTAL_FACTS};
use crate::paths::{AttackPath, Severity, State};
use std::fmt::Write;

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
    fact_line(&mut o, "LUKS z TPM2", &f.luks_tpm, |s| s.clone());
    fact_line(
        &mut o,
        "Debug shell w dzienniku",
        &f.journal_debug_shell,
        yes_no,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_strips_escape_and_newline() {
        assert_eq!(clean("a\x1b[31mb\nc"), "a\\x1b[31mb\\x0ac");
        assert_eq!(clean("zażółć"), "zażółć");
    }
}
