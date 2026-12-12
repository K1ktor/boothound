//! Fakty -> ścieżki ataku. Nieznane się przenosi (logika Kleene'ego):
//! ścieżka zależna od nieznanego faktu jest nieznana, chyba że znany fakt
//! rozstrzyga sam.

use crate::fact::{Tri, and, any, not, or};
use crate::facts::Facts;
use crate::facts::cmdline::{Danger, Hit};
use crate::facts::grub::GrubState;
use crate::facts::sdboot::SdbootState;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Open,
    Closed,
    Unknown,
}

impl From<Tri> for State {
    fn from(t: Tri) -> Self {
        match t {
            Some(true) => State::Open,
            Some(false) => State::Closed,
            None => State::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Critical,
    High,
}

#[derive(Debug, Clone, Serialize)]
pub struct AttackPath {
    pub id: u8,
    pub name: &'static str,
    pub severity: Severity,
    pub state: State,
    /// Dlaczego taki stan: fakty, które o nim zdecydowały.
    pub why: Vec<String>,
    /// Gotowe komendy naprawy (tylko dla otwartych).
    pub fix: Vec<String>,
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn hits_of<'a>(f: &'a Facts, pred: impl Fn(&Hit) -> bool + 'a) -> Vec<&'a Hit> {
    f.cmdline_now
        .value()
        .into_iter()
        .chain(f.cmdline_persistent.value())
        .flatten()
        .filter(|h| pred(h))
        .collect()
}

/// Komendy usuwające parametr z plików, w których go znaleziono.
fn removal_fixes(hits: &[&Hit], pattern: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for h in hits {
        if !seen.insert(h.source.clone()) {
            continue;
        }
        let q = sh_quote(&h.source);
        match h.source.as_str() {
            "/proc/cmdline" => out.push(
                "# parametr tylko w bieżącym rozruchu (np. dopisany w menu): restart go usunie; \
                 sprawdź ślad: journalctl -u debug-shell.service"
                    .to_string(),
            ),
            "/etc/default/grub" => out.push(format!(
                "sudo sed -i -E 's/ ?{pattern}[^ \"]*//g' {q} && \
                 (sudo update-grub || sudo grub2-mkconfig -o /boot/grub2/grub.cfg)"
            )),
            "/etc/kernel/cmdline" => out.push(format!(
                "sudo sed -i -E 's/ ?{pattern}[^ ]*//g' {q}  # potem przebuduj UKI/wpisy (kernel-install)"
            )),
            _ => out.push(format!("sudo sed -i -E '/^options/ s/ ?{pattern}[^ ]*//g' {q}")),
        }
    }
    out
}

pub fn evaluate(f: &Facts) -> Vec<AttackPath> {
    vec![path1(f), path2(f), path3(f), todo(4), todo(5), todo(6)]
}

fn debug_param(f: &Facts, from_now: bool) -> Tri {
    let fact = if from_now {
        &f.cmdline_now
    } else {
        &f.cmdline_persistent
    };
    fact.test(|hits| hits.iter().any(|h| h.kind == Danger::DebugShell))
}

/// Ścieżka 1: zapomniany debug shell.
fn path1(f: &Facts) -> AttackPath {
    let unit = &f.debug_shell_unit;
    let masked = unit.test(|u| u.masked);
    let started = any([
        debug_param(f, true),
        debug_param(f, false),
        unit.test(|u| u.enabled),
        unit.value()
            .and_then(|u| u.active)
            .or(if unit.is_known() { Some(false) } else { None }),
    ]);
    let state: State = and(started, not(masked)).into();

    let hits = hits_of(f, |h| h.kind == Danger::DebugShell);
    let mut why: Vec<String> = hits
        .iter()
        .map(|h| format!("{} w {}", h.param, h.source))
        .collect();
    match unit.value() {
        Some(u) => why.push(format!("debug-shell.service: {}", u.raw)),
        None => why.push("stan debug-shell.service nieznany".into()),
    }
    if !f.cmdline_now.is_known() && state != State::Closed {
        why.push("bieżąca cmdline nieznana".into());
    }
    if !f.cmdline_persistent.is_known() && state != State::Closed {
        why.push("konfiguracja cmdline na stałe nieznana".into());
    }

    let mut fix = Vec::new();
    if state == State::Open {
        fix.push("sudo systemctl disable --now debug-shell.service && sudo systemctl mask debug-shell.service".into());
        fix.extend(removal_fixes(&hits, r"systemd\.debug[_-]shell"));
    }
    AttackPath {
        id: 1,
        name: "Zapomniany debug shell: Ctrl+Alt+F9 daje roota",
        severity: Severity::Critical,
        state,
        why,
        fix,
    }
}

/// Ścieżka 2: edycja wpisu w menu rozruchu.
fn path2(f: &Facts) -> AttackPath {
    let grub_open: Tri = f.grub.test(|g| matches!(g, GrubState::Unlocked { .. }));
    let sd_open: Tri = f.sdboot.test(|s| matches!(s, SdbootState::EditorOn { .. }));
    let none_found = matches!(f.grub.value(), Some(GrubState::NotUsed))
        && matches!(f.sdboot.value(), Some(SdbootState::NotUsed));
    let editor_open = if none_found {
        None
    } else {
        or(grub_open, sd_open)
    };
    let sb_uki = and(
        f.secure_boot.value().copied(),
        f.uki_cmdline.value().copied(),
    );
    let state: State = and(editor_open, not(sb_uki)).into();

    let mut why = Vec::new();
    match f.grub.value() {
        Some(GrubState::Locked { how }) => why.push(format!("GRUB: edycja wymaga hasła ({how})")),
        Some(GrubState::Unlocked { why: w }) => why.push(format!("GRUB: edycja bez hasła ({w})")),
        Some(GrubState::NotUsed) => {}
        None => why.push("GRUB: stan hasła nieznany".into()),
    }
    match f.sdboot.value() {
        Some(SdbootState::EditorOff { config }) => {
            why.push(format!("systemd-boot: editor no w {config}"))
        }
        Some(SdbootState::EditorOn {
            config,
            explicit: true,
        }) => why.push(format!("systemd-boot: editor włączony w {config}")),
        Some(SdbootState::EditorOn {
            config,
            explicit: false,
        }) => why.push(format!(
            "systemd-boot: brak linii editor w {config}, czyli edytor włączony"
        )),
        Some(SdbootState::NotUsed) => {}
        None => why.push("systemd-boot: stan edytora nieznany".into()),
    }
    if none_found {
        why.push("nie znaleziono konfiguracji GRUB ani systemd-boot".into());
    }
    if editor_open != Some(false) {
        match f.secure_boot.value() {
            Some(true) => why.push("Secure Boot włączony".into()),
            Some(false) => why.push("Secure Boot wyłączony: zmieniona cmdline przejdzie".into()),
            None => why.push("Secure Boot nieznany".into()),
        }
        if f.secure_boot.value() != Some(&false) && !f.uki_cmdline.is_known() {
            why.push("UKI z wbudowaną cmdline nieznane".into());
        }
    }

    let mut fix = Vec::new();
    if state == State::Open {
        if matches!(f.grub.value(), Some(GrubState::Unlocked { .. })) {
            fix.push(
                "grub-mkpasswd-pbkdf2  # (Fedora/RHEL: sudo grub2-setpassword i gotowe)\n\
                 sudo tee -a /etc/grub.d/40_custom <<'EOF'\n\
                 set superusers=\"admin\"\n\
                 password_pbkdf2 admin grub.pbkdf2.sha512.WKLEJ_HASH\n\
                 EOF\n\
                 sudo update-grub || sudo grub2-mkconfig -o /boot/grub2/grub.cfg"
                    .into(),
            );
        }
        if let Some(SdbootState::EditorOn { config, .. }) = f.sdboot.value() {
            let q = sh_quote(config);
            fix.push(format!(
                "sudo sed -i '/^editor/d' {q} 2>/dev/null; echo 'editor no' | sudo tee -a {q}"
            ));
        }
        fix.push(
            "# mocniej: Secure Boot z własnymi kluczami (sbctl) + UKI z wbudowaną cmdline".into(),
        );
    }
    AttackPath {
        id: 2,
        name: "Edycja wpisu w menu: dopisanie systemd.debug_shell albo init=/bin/sh",
        severity: Severity::Critical,
        state,
        why,
        fix,
    }
}

/// Ścieżka 3: root na konsoli szeregowej (zdalnie przez BMC/IPMI).
fn path3(f: &Facts) -> AttackPath {
    let serial = f.serial_debug_shell.value().copied();
    let masked = f.debug_shell_unit.test(|u| u.masked);
    let state: State = and(serial, not(masked)).into();

    let hits = hits_of(f, |h| {
        h.kind == Danger::DebugShell
            && h.tty
                .as_deref()
                .is_some_and(crate::facts::cmdline::is_serial_tty)
    });
    let mut why: Vec<String> = match &f.serial_debug_shell {
        crate::fact::Fact::Known { source, .. } => vec![source.clone()],
        crate::fact::Fact::Unknown { reason } => vec![reason.clone()],
    };
    if serial == Some(true) {
        match masked {
            Some(true) => why.push("debug-shell.service zamaskowana".into()),
            Some(false) => why.push("debug-shell.service nie jest zamaskowana".into()),
            None => why.push("stan maski debug-shell.service nieznany".into()),
        }
    }
    let mut fix = Vec::new();
    if state == State::Open {
        fix.extend(removal_fixes(&hits, r"systemd\.debug[_-]shell"));
        fix.push("sudo systemctl mask debug-shell.service".into());
    }
    AttackPath {
        id: 3,
        name: "Root na konsoli szeregowej, czyli zdalnie przez BMC/IPMI",
        severity: Severity::Critical,
        state,
        why,
        fix,
    }
}

/// Ścieżki 4–6: krok 3 planu.
fn todo(id: u8) -> AttackPath {
    let (name, severity) = match id {
        4 => (
            "Root w initrd przed odblokowaniem dysku: podsłuch hasła LUKS",
            Severity::High,
        ),
        5 => ("Dane przy zmienionym rozruchu", Severity::Critical),
        _ => (
            "Złoty obraz: diagnostyka powielona na całą flotę",
            Severity::High,
        ),
    };
    AttackPath {
        id,
        name,
        severity,
        state: State::Unknown,
        why: vec!["jeszcze nie oceniane w tej wersji (krok 3 planu)".into()],
        fix: vec![],
    }
}
