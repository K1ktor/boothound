//! Zbieranie faktów. Każdy obszar ma swój moduł z parserami na tekście;
//! tutaj jest tylko I/O (przez `Sys`) i składanie faktów.

pub mod cmdline;
pub mod grub;
pub mod journal;
pub mod luks;
pub mod sdboot;
pub mod secureboot;
pub mod uki;
pub mod unit;

use crate::fact::Fact;
use crate::sys::{ReadErr, Sys};
use cmdline::Hit;
use grub::GrubState;
use sdboot::SdbootState;
use serde::Serialize;
use unit::UnitState;

/// Liczba faktów w planie (patrz docs/plan.md, „Co sprawdza”).
pub const TOTAL_FACTS: usize = 11;

#[derive(Debug, Serialize)]
pub struct Facts {
    /// Groźne parametry w bieżącym rozruchu.
    pub cmdline_now: Fact<Vec<Hit>>,
    /// Groźne parametry w konfiguracji na stałe.
    pub cmdline_persistent: Fact<Vec<Hit>>,
    /// Debug shell skierowany na konsolę szeregową (ttyS*, hvc*...).
    pub serial_debug_shell: Fact<bool>,
    pub debug_shell_unit: Fact<UnitState>,
    pub grub: Fact<GrubState>,
    pub sdboot: Fact<SdbootState>,
    pub secure_boot: Fact<bool>,
    /// UKI z wbudowaną cmdline (krok 3).
    pub uki_cmdline: Fact<bool>,
    /// LUKS z TPM2 (krok 3).
    pub luks_tpm: Fact<String>,
    /// Ślad uruchomienia debug shella w dzienniku (krok 3).
    pub journal_debug_shell: Fact<bool>,
    /// Hasło firmware / rozruch z USB: niesprawdzalne z systemu.
    pub firmware: Fact<String>,
}

impl Facts {
    pub fn known_count(&self) -> usize {
        [
            self.cmdline_now.is_known(),
            self.cmdline_persistent.is_known(),
            self.serial_debug_shell.is_known(),
            self.debug_shell_unit.is_known(),
            self.grub.is_known(),
            self.sdboot.is_known(),
            self.secure_boot.is_known(),
            self.uki_cmdline.is_known(),
            self.luks_tpm.is_known(),
            self.journal_debug_shell.is_known(),
            self.firmware.is_known(),
        ]
        .iter()
        .filter(|k| **k)
        .count()
    }
}

const EFIVARS: &str = "/sys/firmware/efi/efivars";
const SECUREBOOT_VAR: &str = "SecureBoot-8be4df61-93ca-11d0-aa39-00e098032b8c";
const LOADER_INFO_VAR: &str = "LoaderInfo-4a67b082-0a4c-41cf-b6c7-440b29bb8c4f";
const ESP_DIRS: &[&str] = &["/efi", "/boot", "/boot/efi"];
const GRUB_DIRS: &[&str] = &["/boot/grub", "/boot/grub2"];

pub fn collect(sys: &Sys) -> Facts {
    let cmdline_now = collect_cmdline_now(sys);
    let cmdline_persistent = collect_cmdline_persistent(sys);
    let serial_debug_shell = derive_serial(&cmdline_now, &cmdline_persistent, sys);
    let sd_active = live_loader_is_sdboot(sys);
    Facts {
        cmdline_now,
        cmdline_persistent,
        serial_debug_shell,
        debug_shell_unit: collect_unit(sys),
        grub: collect_grub(sys, sd_active),
        sdboot: collect_sdboot(sys, sd_active),
        secure_boot: collect_secure_boot(sys),
        uki_cmdline: Fact::unknown("jeszcze nie sprawdzane (krok 3: ukify inspect)"),
        luks_tpm: Fact::unknown("jeszcze nie sprawdzane (krok 3: cryptsetup luksDump)"),
        journal_debug_shell: Fact::unknown("jeszcze nie sprawdzane (krok 3: journalctl)"),
        firmware: Fact::unknown(
            "hasła firmware i kolejności rozruchu nie da się sprawdzić z systemu",
        ),
    }
}

fn collect_cmdline_now(sys: &Sys) -> Fact<Vec<Hit>> {
    if !sys.is_live() {
        return Fact::unknown("tryb --root: obraz nie ma bieżącego rozruchu");
    }
    match sys.read("/proc/cmdline") {
        Ok(s) => Fact::known(cmdline::scan(&s, "/proc/cmdline"), "/proc/cmdline"),
        Err(e) => Fact::unknown(e.describe("/proc/cmdline")),
    }
}

fn collect_cmdline_persistent(sys: &Sys) -> Fact<Vec<Hit>> {
    let mut hits = Vec::new();
    let mut read = Vec::new();
    let mut unreadable = Vec::new();

    type Parser = fn(&str) -> String;
    let mut files: Vec<(String, Parser)> = vec![
        ("/etc/default/grub".into(), cmdline::parse_default_grub),
        ("/etc/kernel/cmdline".into(), cmdline::parse_kernel_cmdline),
    ];
    for esp in ESP_DIRS {
        let dir = format!("{esp}/loader/entries");
        match sys.list_dir(&dir) {
            Ok(names) => files.extend(
                names
                    .into_iter()
                    .filter(|n| n.ends_with(".conf"))
                    .map(|n| (format!("{dir}/{n}"), cmdline::parse_loader_entry as Parser)),
            ),
            Err(ReadErr::NotFound) => {}
            Err(e) => unreadable.push(e.describe(&dir)),
        }
    }
    for (path, parse) in files {
        match sys.read(&path) {
            Ok(s) => {
                hits.extend(cmdline::scan(&parse(&s), &path));
                read.push(path);
            }
            Err(ReadErr::NotFound) => {}
            Err(e) => unreadable.push(e.describe(&path)),
        }
    }

    if !hits.is_empty() || unreadable.is_empty() {
        let source = if read.is_empty() {
            "nie znaleziono plików konfiguracji cmdline".to_string()
        } else {
            read.join(", ")
        };
        Fact::known(hits, source)
    } else {
        Fact::unknown(unreadable.join("; "))
    }
}

fn derive_serial(now: &Fact<Vec<Hit>>, pers: &Fact<Vec<Hit>>, sys: &Sys) -> Fact<bool> {
    let serial = |h: &&&Hit| {
        h.kind == cmdline::Danger::DebugShell
            && h.tty.as_deref().is_some_and(cmdline::is_serial_tty)
    };
    let all: Vec<&Hit> = now
        .value()
        .into_iter()
        .chain(pers.value())
        .flatten()
        .collect();
    if let Some(h) = all.iter().find(serial) {
        return Fact::known(true, format!("{} w {}", h.param, h.source));
    }
    // W trybie --root bieżący rozruch nie istnieje, więc liczy się tylko konfiguracja.
    let now_ok = now.is_known() || !sys.is_live();
    if now_ok && pers.is_known() {
        Fact::known(false, "brak systemd.debug_shell=tty szeregowy w cmdline")
    } else {
        Fact::unknown("nie wszystkie źródła cmdline są czytelne")
    }
}

fn collect_unit(sys: &Sys) -> Fact<UnitState> {
    const UNIT: &str = "debug-shell.service";
    if sys.is_live() {
        let enabled = match sys.run("systemctl", &["is-enabled", UNIT]) {
            Ok(s) => s,
            Err(e) => return Fact::unknown(e),
        };
        let active = match sys.run("systemctl", &["is-active", UNIT]) {
            Ok(s) => s,
            Err(e) => return Fact::unknown(e),
        };
        let ie = unit::parse_is_enabled(&enabled);
        return Fact::known(
            UnitState {
                enabled: ie.enabled,
                masked: ie.masked,
                active: Some(unit::parse_is_active(&active)),
                raw: format!("is-enabled: {enabled}, is-active: {active}"),
            },
            "systemctl is-enabled/is-active debug-shell.service",
        );
    }
    // Obraz: maska = dowiązanie do /dev/null, włączenie = dowiązanie w *.wants/.
    let masked = ["/etc/systemd/system", "/run/systemd/system"]
        .iter()
        .filter_map(|d| sys.link_target(&format!("{d}/{UNIT}")))
        .any(|t| unit::is_mask_target(&t));
    let wants = match sys.list_dir("/etc/systemd/system") {
        Ok(dirs) => dirs
            .into_iter()
            .filter(|d| d.ends_with(".wants") || d.ends_with(".requires"))
            .filter(|d| {
                sys.link_target(&format!("/etc/systemd/system/{d}/{UNIT}"))
                    .is_some()
                    || sys.exists(&format!("/etc/systemd/system/{d}/{UNIT}"))
            })
            .collect::<Vec<_>>(),
        Err(ReadErr::NotFound) => vec![],
        Err(e) => return Fact::unknown(e.describe("/etc/systemd/system")),
    };
    let raw = match (masked, wants.is_empty()) {
        (true, _) => "zamaskowana (dowiązanie do /dev/null)".to_string(),
        (false, false) => format!("włączona przez {}", wants.join(", ")),
        (false, true) => "nie włączona, nie zamaskowana".to_string(),
    };
    Fact::known(
        UnitState {
            enabled: !wants.is_empty(),
            masked,
            active: None,
            raw,
        },
        "/etc/systemd/system",
    )
}

/// Na żywym systemie UEFI: czy rozruch szedł przez systemd-boot (zmienna LoaderInfo).
fn live_loader_is_sdboot(sys: &Sys) -> bool {
    sys.is_live()
        && sys
            .read_bytes(&format!("{EFIVARS}/{LOADER_INFO_VAR}"))
            .ok()
            .and_then(|b| sdboot::parse_loader_info(&b))
            .is_some_and(|s| s.contains("systemd-boot"))
}

fn collect_grub(sys: &Sys, sd_active: bool) -> Fact<GrubState> {
    if sd_active {
        return Fact::known(GrubState::NotUsed, "LoaderInfo: rozruch przez systemd-boot");
    }
    let mut denied = Vec::new();
    for dir in GRUB_DIRS {
        let path = format!("{dir}/grub.cfg");
        match sys.read(&path) {
            Ok(s) => {
                let cfg = grub::parse_grub_cfg(&s);
                let user_path = format!("{dir}/user.cfg");
                let user = if cfg.uses_user_cfg {
                    match sys.read(&user_path) {
                        Ok(u) => Some(u),
                        Err(ReadErr::NotFound) => None,
                        Err(e) => return Fact::unknown(e.describe(&user_path)),
                    }
                } else {
                    None
                };
                return Fact::known(grub::evaluate(&cfg, user.as_deref()), path);
            }
            Err(ReadErr::NotFound) => {}
            Err(e) => denied.push(e.describe(&path)),
        }
    }
    if denied.is_empty() {
        Fact::known(
            GrubState::NotUsed,
            "brak grub.cfg w /boot/grub i /boot/grub2",
        )
    } else {
        Fact::unknown(denied.join("; "))
    }
}

fn collect_sdboot(sys: &Sys, sd_active: bool) -> Fact<SdbootState> {
    let mut denied = Vec::new();
    for esp in ESP_DIRS {
        let path = format!("{esp}/loader/loader.conf");
        match sys.read(&path) {
            Ok(s) => {
                let state = match sdboot::parse_editor(&s) {
                    Some(false) => SdbootState::EditorOff {
                        config: path.clone(),
                    },
                    Some(true) => SdbootState::EditorOn {
                        config: path.clone(),
                        explicit: true,
                    },
                    None => SdbootState::EditorOn {
                        config: path.clone(),
                        explicit: false,
                    },
                };
                return Fact::known(state, path);
            }
            Err(ReadErr::NotFound) => {
                // Brak loader.conf przy zainstalowanym systemd-boot = edytor domyślnie włączony.
                if sys.exists(&format!("{esp}/loader/entries"))
                    || sys.exists(&format!("{esp}/EFI/systemd"))
                {
                    return Fact::known(
                        SdbootState::EditorOn {
                            config: path.clone(),
                            explicit: false,
                        },
                        format!("brak {path}: edytor domyślnie włączony"),
                    );
                }
            }
            Err(e) => denied.push(e.describe(&path)),
        }
    }
    if !denied.is_empty() {
        return Fact::unknown(denied.join("; "));
    }
    if sd_active {
        return Fact::unknown(
            "LoaderInfo wskazuje systemd-boot, ale nie znaleziono partycji EFI (zamontowana?)",
        );
    }
    Fact::known(
        SdbootState::NotUsed,
        "brak loader/loader.conf w /efi, /boot, /boot/efi",
    )
}

fn collect_secure_boot(sys: &Sys) -> Fact<bool> {
    if !sys.is_live() {
        return Fact::unknown("tryb --root: Secure Boot to stan firmware, nie obrazu");
    }
    if !sys.exists("/sys/firmware/efi") {
        return Fact::known(false, "brak /sys/firmware/efi: rozruch BIOS/legacy");
    }
    let path = format!("{EFIVARS}/{SECUREBOOT_VAR}");
    match sys.read_bytes(&path) {
        Ok(b) => match secureboot::parse_secureboot_var(&b) {
            Some(v) => Fact::known(v, path),
            None => Fact::unknown(format!("nieczytelna zawartość {path}")),
        },
        Err(ReadErr::NotFound) => Fact::known(
            false,
            "brak zmiennej EFI SecureBoot: firmware bez Secure Boot",
        ),
        Err(e) => Fact::unknown(e.describe(&path)),
    }
}
