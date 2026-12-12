//! Fakty -> ścieżki ataku. Nieznane się przenosi (logika Kleene'ego):
//! ścieżka zależna od nieznanego faktu jest nieznana, chyba że znany fakt
//! rozstrzyga sam.

use crate::fact::{Tri, and, any, not, or};
use crate::facts::Facts;
use crate::facts::cmdline::{Danger, Hit};
use crate::facts::grub::GrubState;
use crate::facts::journal::JournalHistory;
use crate::facts::luks::Tpm2Token;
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
    vec![path1(f), path2(f), path3(f), path4(f), path5(f), path6(f)]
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
    // Dziennik nie zmienia stanu ścieżki (opisuje przeszłość), ale to ślad ataku.
    if let Some(JournalHistory::Started { count, last }) = f.journal_debug_shell.value() {
        why.push(format!(
            "dziennik: debug-shell.service uruchomiona {count} raz(y), ostatnio: {last}"
        ));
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

/// Ścieżka 4: root w initrd przed odblokowaniem dysku.
fn path4(f: &Facts) -> AttackPath {
    let initrd = |now: bool| {
        let fact = if now {
            &f.cmdline_now
        } else {
            &f.cmdline_persistent
        };
        fact.test(|hits| hits.iter().any(|h| h.kind == Danger::InitrdDebugShell))
    };
    // W obrazie (--root) nie ma bieżącego rozruchu: liczy się tylko konfiguracja.
    let now = if f.live { initrd(true) } else { Some(false) };
    let state: State = or(now, initrd(false)).into();

    let hits = hits_of(f, |h| h.kind == Danger::InitrdDebugShell);
    let mut why: Vec<String> = hits
        .iter()
        .map(|h| format!("{} w {}", h.param, h.source))
        .collect();
    if hits.is_empty() {
        if (f.cmdline_now.is_known() || !f.live) && f.cmdline_persistent.is_known() {
            why.push("brak rd.systemd.debug_shell w cmdline".into());
        } else if !f.cmdline_now.is_known() && f.cmdline_persistent.is_known() {
            why.push("brak rd.systemd.debug_shell na stałe; bieżąca cmdline nieznana".into());
        } else {
            why.push("cmdline nieznana".into());
        }
    }
    let mut fix = Vec::new();
    if state == State::Open {
        fix.extend(removal_fixes(&hits, r"rd\.systemd\.debug[_-]shell"));
        fix.push(
            "# po usunięciu przebuduj initrd/UKI (mkinitcpio -P, dracut -f albo kernel-install)"
                .into(),
        );
    }
    AttackPath {
        id: 4,
        name: "Root w initrd przed odblokowaniem dysku: podsłuch hasła LUKS",
        severity: Severity::High,
        state,
        why,
        fix,
    }
}

/// PCR-y, które mierzą linię poleceń jądra przy tym rozruchu:
/// 12 przy UKI (systemd-stub) i wpisach systemd-boot, 8 przy GRUB.
/// Podpisana polityka z PCR 11 (systemd-measure) wiąże cały UKI z cmdline.
fn cmdline_bound(t: &Tpm2Token, f: &Facts) -> Tri {
    let has = |p: u32| t.pcrs.contains(&p);
    let uki = f.uki_cmdline.value().copied();
    let grub = f.grub.value().map(|g| !matches!(g, GrubState::NotUsed));
    let sdboot = f.sdboot.value().map(|s| !matches!(s, SdbootState::NotUsed));
    if uki == Some(true) {
        return Some(has(12) || t.pubkey_pcrs.contains(&11));
    }
    if grub == Some(true) {
        return Some(has(8));
    }
    if sdboot == Some(true) {
        return Some(has(12));
    }
    // Bootloader nieznany: rozstrzyga tylko komplet albo brak obu.
    match (has(8), has(12)) {
        (true, true) => Some(true),
        (false, false) if t.pubkey_pcrs.is_empty() => Some(false),
        _ => None,
    }
}

fn pcr_list(p: &[u32]) -> String {
    if p.is_empty() {
        "brak".into()
    } else {
        p.iter().map(u32::to_string).collect::<Vec<_>>().join("+")
    }
}

/// Ścieżka 5: dane przy zmienionym rozruchu.
fn path5(f: &Facts) -> AttackPath {
    let luks = f.luks_tpm.value();
    let not_encrypted: Tri = f.luks_tpm.test(|l| !l.encrypted);
    // Token słaby = TPM odblokuje bez PIN-u i bez PCR z cmdline.
    let weak: Tri = match luks {
        None => None,
        Some(l) if !l.encrypted => Some(false),
        Some(l) => any(l
            .tpm2
            .iter()
            .map(|t| {
                if t.pin {
                    Some(false)
                } else {
                    not(cmdline_bound(t, f))
                }
            })
            // clevis trzyma politykę w JSON-ie tokenu, którego luksDump nie pokazuje.
            .chain(
                l.other_tokens
                    .iter()
                    .map(|t| (t != "clevis").then_some(false)),
            )),
    };
    let state: State = or(not_encrypted, weak).into();

    let mut why = Vec::new();
    let mut fix = Vec::new();
    let grub_used = matches!(
        f.grub.value(),
        Some(GrubState::Locked { .. } | GrubState::Unlocked { .. })
    ) && f.uki_cmdline.value() != Some(&true);
    let pcrs = if grub_used { "7+8" } else { "7+12" };
    match luks {
        None => {
            if let crate::fact::Fact::Unknown { reason } = &f.luks_tpm {
                why.push(reason.clone());
            }
        }
        Some(l) if !l.encrypted => {
            why.push("dysk z / nie jest zaszyfrowany: z innego nośnika dane są do wzięcia".into());
            if state == State::Open {
                fix.push(format!(
                    "# szyfrowanie: reinstalacja z LUKS2 albo offline cryptsetup reencrypt --encrypt (z kopią!),\n\
                     # potem: sudo systemd-cryptenroll --tpm2-device=auto --tpm2-pcrs={pcrs} --tpm2-with-pin=yes /dev/URZĄDZENIE"
                ));
            }
        }
        Some(l) => {
            let dev = l.device.as_deref().unwrap_or("/dev/URZĄDZENIE");
            if l.tpm2.is_empty() && l.other_tokens.is_empty() {
                why.push(format!("{dev}: LUKS tylko z hasłem, bez TPM"));
            }
            for t in &l.tpm2 {
                let bound = cmdline_bound(t, f);
                let pin = if t.pin { "z PIN-em" } else { "bez PIN-u" };
                let b = match bound {
                    Some(true) => "PCR z cmdline jest",
                    Some(false) => "brak PCR z cmdline (zmieniona cmdline nie zmieni pomiaru)",
                    None => "nie wiadomo, który PCR mierzy cmdline (bootloader nieznany)",
                };
                why.push(format!(
                    "{dev}: TPM2 {pin}, PCR: {}, podpisane PCR: {}; {b}",
                    pcr_list(&t.pcrs),
                    pcr_list(&t.pubkey_pcrs)
                ));
            }
            for t in &l.other_tokens {
                why.push(format!("{dev}: token {t}"));
            }
            if state == State::Open {
                let q = sh_quote(dev);
                fix.push(format!(
                    "sudo systemd-cryptenroll --wipe-slot=tpm2 --tpm2-device=auto --tpm2-pcrs={pcrs} --tpm2-with-pin=yes {q}"
                ));
            }
        }
    }
    AttackPath {
        id: 5,
        name: "Dane przy zmienionym rozruchu",
        severity: Severity::Critical,
        state,
        why,
        fix,
    }
}

/// Ścieżka 6: złoty obraz. To samo co ścieżka 1, ale tylko z tego, co leży
/// na dysku i przejdzie do klona: cmdline na stałe i włączona jednostka.
/// Na obrazie sprawdzane przez --root; na żywym systemie to jego konfiguracja.
fn path6(f: &Facts) -> AttackPath {
    let unit = &f.debug_shell_unit;
    let masked = unit.test(|u| u.masked);
    let baked = or(debug_param(f, false), unit.test(|u| u.enabled));
    let state: State = and(baked, not(masked)).into();

    let hits: Vec<&Hit> = f
        .cmdline_persistent
        .value()
        .into_iter()
        .flatten()
        .filter(|h| h.kind == Danger::DebugShell)
        .collect();
    let mut why: Vec<String> = hits
        .iter()
        .map(|h| format!("na stałe: {} w {}", h.param, h.source))
        .collect();
    match unit.value() {
        Some(u) => why.push(format!("debug-shell.service: {}", u.raw)),
        None => why.push("stan debug-shell.service nieznany".into()),
    }
    if !f.cmdline_persistent.is_known() {
        why.push("konfiguracja cmdline na stałe nieznana".into());
    }
    let mut fix = Vec::new();
    if state == State::Open {
        fix.push(
            "# popraw obraz bazowy, nie tylko tę maszynę; w obrazie zamontowanym w $IMG:".into(),
        );
        fix.push("sudo rm -f \"$IMG\"/etc/systemd/system/*.wants/debug-shell.service && sudo ln -sf /dev/null \"$IMG\"/etc/systemd/system/debug-shell.service".into());
        let mut srcs: Vec<&str> = hits.iter().map(|h| h.source.as_str()).collect();
        srcs.dedup();
        if !srcs.is_empty() {
            fix.push(format!(
                "# usuń systemd.debug_shell z {} w obrazie (ścieżki względem $IMG)",
                srcs.join(", ")
            ));
        }
        fix.push(
            "# i dodaj do CI obrazów: boothound --root \"$IMG\" --json (kod 0 = przechodzi)".into(),
        );
    }
    AttackPath {
        id: 6,
        name: "Złoty obraz: diagnostyka powielona na całą flotę",
        severity: Severity::High,
        state,
        why,
        fix,
    }
}

/// Kod wyjścia: 0 tylko gdy wszystkie ścieżki są potwierdzone jako zamknięte.
pub fn exit_code(paths: &[AttackPath]) -> u8 {
    if paths.iter().all(|p| p.state == State::Closed) {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fact::Fact;
    use crate::facts::luks::LuksState;
    use crate::facts::unit::UnitState;

    fn hit(param: &str, kind: Danger, source: &str) -> Hit {
        Hit {
            source: source.into(),
            param: param.into(),
            kind,
            tty: Some("tty9".into()),
        }
    }

    fn luks(tpm2: Vec<Tpm2Token>) -> Fact<LuksState> {
        Fact::known(
            LuksState {
                encrypted: true,
                device: Some("/dev/vda2".into()),
                tpm2,
                other_tokens: vec![],
            },
            "test",
        )
    }

    fn tok(pcrs: &[u32], pin: bool) -> Tpm2Token {
        Tpm2Token {
            pcrs: pcrs.to_vec(),
            pubkey_pcrs: vec![],
            pin,
        }
    }

    /// Maszyna „po”: wszystko znane i zamknięte.
    fn po() -> Facts {
        Facts {
            cmdline_now: Fact::known(vec![], "/proc/cmdline"),
            cmdline_persistent: Fact::known(vec![], "/etc/kernel/cmdline"),
            serial_debug_shell: Fact::known(false, "test"),
            debug_shell_unit: Fact::known(
                UnitState {
                    enabled: false,
                    masked: true,
                    active: Some(false),
                    raw: "masked".into(),
                },
                "test",
            ),
            grub: Fact::known(GrubState::NotUsed, "test"),
            sdboot: Fact::known(
                SdbootState::EditorOff {
                    config: "/efi/loader/loader.conf".into(),
                },
                "test",
            ),
            secure_boot: Fact::known(true, "test"),
            uki_cmdline: Fact::known(true, "test"),
            luks_tpm: luks(vec![tok(&[7, 12], true)]),
            journal_debug_shell: Fact::known(JournalHistory::NeverStarted, "test"),
            firmware: Fact::unknown("zawsze"),
            live: true,
        }
    }

    fn state(f: &Facts, id: u8) -> State {
        evaluate(f)[id as usize - 1].state
    }

    #[test]
    fn po_all_closed_exit_0() {
        let p = evaluate(&po());
        assert!(p.iter().all(|p| p.state == State::Closed), "{p:#?}");
        assert_eq!(exit_code(&p), 0);
    }

    #[test]
    fn path4_initrd_shell() {
        let mut f = po();
        f.cmdline_now = Fact::known(
            vec![hit(
                "rd.systemd.debug_shell",
                Danger::InitrdDebugShell,
                "/proc/cmdline",
            )],
            "/proc/cmdline",
        );
        assert_eq!(state(&f, 4), State::Open);
        assert_eq!(exit_code(&evaluate(&f)), 1);
        // Nieznana bieżąca cmdline na żywym systemie: nieznane, nie zamknięte.
        let mut f = po();
        f.cmdline_now = Fact::unknown("brak");
        assert_eq!(state(&f, 4), State::Unknown);
        // W obrazie liczy się tylko konfiguracja.
        f.live = false;
        assert_eq!(state(&f, 4), State::Closed);
    }

    #[test]
    fn path5_unencrypted_open() {
        let mut f = po();
        f.luks_tpm = Fact::known(
            LuksState {
                encrypted: false,
                device: None,
                tpm2: vec![],
                other_tokens: vec![],
            },
            "test",
        );
        assert_eq!(state(&f, 5), State::Open);
    }

    #[test]
    fn path5_tpm_pcr7_only_open_even_with_encryption() {
        // „Mam szyfrowanie, a i tak przegrywam”: PCR 7 bez PIN-u.
        let mut f = po();
        f.luks_tpm = luks(vec![tok(&[7], false)]);
        assert_eq!(state(&f, 5), State::Open);
        // Z PCR 12 przy UKI: zamknięta.
        f.luks_tpm = luks(vec![tok(&[7, 12], false)]);
        assert_eq!(state(&f, 5), State::Closed);
        // PIN wystarcza.
        f.luks_tpm = luks(vec![tok(&[7], true)]);
        assert_eq!(state(&f, 5), State::Closed);
    }

    #[test]
    fn path5_grub_needs_pcr8() {
        let mut f = po();
        f.uki_cmdline = Fact::known(false, "test");
        f.sdboot = Fact::known(SdbootState::NotUsed, "test");
        f.grub = Fact::known(GrubState::Locked { how: "x".into() }, "test");
        f.luks_tpm = luks(vec![tok(&[7, 12], false)]);
        assert_eq!(state(&f, 5), State::Open);
        f.luks_tpm = luks(vec![tok(&[7, 8], false)]);
        assert_eq!(state(&f, 5), State::Closed);
        let fix = &evaluate(&{
            let mut g = po();
            g.uki_cmdline = Fact::known(false, "test");
            g.sdboot = Fact::known(SdbootState::NotUsed, "test");
            g.grub = Fact::known(GrubState::Locked { how: "x".into() }, "test");
            g.luks_tpm = luks(vec![tok(&[7], false)]);
            g
        })[4]
            .fix;
        assert!(fix[0].contains("--tpm2-pcrs=7+8"), "{fix:?}");
    }

    #[test]
    fn path5_password_only_closes_5_but_not_4() {
        let mut f = po();
        f.luks_tpm = luks(vec![]);
        f.cmdline_persistent = Fact::known(
            vec![hit(
                "rd.systemd.debug_shell",
                Danger::InitrdDebugShell,
                "/etc/kernel/cmdline",
            )],
            "/etc/kernel/cmdline",
        );
        assert_eq!(state(&f, 5), State::Closed);
        assert_eq!(state(&f, 4), State::Open);
    }

    #[test]
    fn path5_unknown_propagates() {
        let mut f = po();
        f.luks_tpm = Fact::unknown("brak uprawnień do nagłówka LUKS");
        assert_eq!(state(&f, 5), State::Unknown);
        // Bootloader nieznany i PCR tylko 12: nie wiadomo, czy to PCR z cmdline.
        let mut f = po();
        f.uki_cmdline = Fact::unknown("x");
        f.grub = Fact::unknown("x");
        f.sdboot = Fact::unknown("x");
        f.luks_tpm = luks(vec![tok(&[7, 12], false)]);
        assert_eq!(state(&f, 5), State::Unknown);
        // Komplet 8 i 12 rozstrzyga sam.
        f.luks_tpm = luks(vec![tok(&[7, 8, 12], false)]);
        assert_eq!(state(&f, 5), State::Closed);
        // clevis: polityka niewidoczna w luksDump.
        let mut f = po();
        f.luks_tpm = Fact::known(
            LuksState {
                encrypted: true,
                device: None,
                tpm2: vec![],
                other_tokens: vec!["clevis".into()],
            },
            "test",
        );
        assert_eq!(state(&f, 5), State::Unknown);
    }

    #[test]
    fn path6_baked_config_not_runtime() {
        // Parametr tylko w bieżącym rozruchu (dopisany w menu): ścieżka 1 tak, 6 nie.
        let mut f = po();
        f.debug_shell_unit = Fact::known(
            UnitState {
                enabled: false,
                masked: false,
                active: Some(true),
                raw: "x".into(),
            },
            "test",
        );
        f.cmdline_now = Fact::known(
            vec![hit(
                "systemd.debug_shell",
                Danger::DebugShell,
                "/proc/cmdline",
            )],
            "/proc/cmdline",
        );
        assert_eq!(state(&f, 1), State::Open);
        assert_eq!(state(&f, 6), State::Closed);
        // Włączona jednostka idzie do klona.
        if let Fact::Known { value, .. } = &mut f.debug_shell_unit {
            value.enabled = true;
        }
        assert_eq!(state(&f, 6), State::Open);
        // Nieznany stan jednostki bez parametru: nieznane.
        f.debug_shell_unit = Fact::unknown("x");
        f.cmdline_now = Fact::known(vec![], "/proc/cmdline");
        assert_eq!(state(&f, 6), State::Unknown);
    }

    #[test]
    fn journal_trace_shown_in_path1() {
        let mut f = po();
        f.journal_debug_shell = Fact::known(
            JournalHistory::Started {
                count: 2,
                last: "2026-12-12 vm systemd[1]: Started debug-shell.service".into(),
            },
            "journalctl",
        );
        let p = &evaluate(&f)[0];
        assert_eq!(p.state, State::Closed);
        assert!(p.why.iter().any(|w| w.contains("2 raz")), "{:?}", p.why);
    }
}
