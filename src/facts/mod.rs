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
use journal::JournalHistory;
use luks::LuksState;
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
    /// Każdy wpis rozruchu to UKI z wbudowaną cmdline (sekcja `.cmdline`).
    pub uki_cmdline: Fact<bool>,
    /// Szyfrowanie dysku z `/` i tokeny TPM2 (PCR-y, PIN).
    pub luks_tpm: Fact<LuksState>,
    /// Ślad uruchomienia debug shella w dzienniku.
    pub journal_debug_shell: Fact<JournalHistory>,
    /// Hasło firmware / rozruch z USB: niesprawdzalne z systemu.
    pub firmware: Fact<String>,
    /// `false` w trybie --root: obraz nie ma bieżącego rozruchu, więc liczy
    /// się tylko konfiguracja na stałe (a nie „nieznana bieżąca cmdline”).
    #[serde(skip)]
    pub live: bool,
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
/// EFI_GLOBAL_VARIABLE: 8be4df61-93ca-11d2-aa0d-00e098032b8c (UEFI spec, rozdz. 3.3).
const SECUREBOOT_VAR: &str = "SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";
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
        uki_cmdline: collect_uki(sys, sd_active),
        luks_tpm: collect_luks(sys),
        journal_debug_shell: collect_journal(sys),
        firmware: Fact::unknown(
            "hasła firmware i kolejności rozruchu nie da się sprawdzić z systemu",
        ),
        live: sys.is_live(),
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
    let var_err = match sys.read_bytes(&path) {
        Ok(b) => match secureboot::parse_secureboot_var(&b) {
            Some(v) => return Fact::known(v, path),
            None => format!("nieczytelna zawartość {path}"),
        },
        Err(ReadErr::NotFound) => {
            return Fact::known(
                false,
                "brak zmiennej EFI SecureBoot: firmware bez Secure Boot",
            );
        }
        Err(e) => e.describe(&path),
    };
    // Zapas: bootctl (bez roota), potem sbctl.
    type P = fn(&str) -> Option<bool>;
    let tools: [(&str, &[&str], P); 2] = [
        (
            "bootctl",
            &["status", "--no-pager"],
            secureboot::parse_bootctl_status,
        ),
        ("sbctl", &["status"], secureboot::parse_sbctl_status),
    ];
    let mut errs = vec![var_err];
    for (cmd, args, parse) in tools {
        match sys.run(cmd, args) {
            Ok(out) => match parse(&out) {
                Some(v) => return Fact::known(v, format!("{cmd} {}", args.join(" "))),
                None => errs.push(format!("{cmd}: brak linii Secure Boot")),
            },
            Err(e) => errs.push(e),
        }
    }
    Fact::unknown(errs.join("; "))
}

/// UKI: pliki `EFI/Linux/*.efi` na partycji EFI. Wbudowana cmdline chroni
/// tylko wtedy, gdy nie ma innej drogi: wpisów typu 1 (`loader/entries`)
/// ani GRUB-a, w których cmdline da się zmienić.
fn collect_uki(sys: &Sys, sd_active: bool) -> Fact<bool> {
    let mut with = Vec::new();
    let mut without = Vec::new();
    let mut type1 = Vec::new();
    let mut errs = Vec::new();
    for esp in ESP_DIRS {
        let dir = format!("{esp}/EFI/Linux");
        match sys.list_dir(&dir) {
            Ok(names) => {
                for n in names
                    .iter()
                    .filter(|n| n.to_ascii_lowercase().ends_with(".efi"))
                {
                    let path = format!("{dir}/{n}");
                    match sys.read_bytes(&path) {
                        Ok(b) => match uki::pe_cmdline(&b) {
                            uki::PeCmdline::Present { .. } => with.push(path),
                            uki::PeCmdline::Absent => without.push(path),
                            uki::PeCmdline::NotPe => {
                                errs.push(format!("{path}: to nie jest plik PE"))
                            }
                        },
                        Err(e) => errs.push(e.describe(&path)),
                    }
                }
            }
            Err(ReadErr::NotFound) => {}
            Err(e) => errs.push(e.describe(&dir)),
        }
        let entries = format!("{esp}/loader/entries");
        if let Ok(names) = sys.list_dir(&entries) {
            type1.extend(
                names
                    .into_iter()
                    .filter(|n| n.ends_with(".conf"))
                    .map(|n| format!("{entries}/{n}")),
            );
        }
    }
    // Na żywym systemie LoaderInfo mówi, czym naprawdę wystartowano; resztki grub.cfg się nie liczą.
    let grub_cfg = GRUB_DIRS
        .iter()
        .filter(|_| !sd_active)
        .map(|d| format!("{d}/grub.cfg"))
        .find(|p| sys.exists(p));

    // Znany fakt rozstrzyga sam: istniejąca słaba droga daje „nie” mimo błędów odczytu.
    if let Some(p) = without.first() {
        return Fact::known(false, format!("UKI bez sekcji .cmdline: {p}"));
    }
    if let Some(p) = type1.first() {
        return Fact::known(false, format!("wpis typu 1 z edytowalną cmdline: {p}"));
    }
    if let Some(p) = grub_cfg {
        return Fact::known(
            false,
            format!("rozruch przez GRUB ({p}): cmdline nie jest w UKI"),
        );
    }
    if !errs.is_empty() {
        return Fact::unknown(errs.join("; "));
    }
    if with.is_empty() {
        return Fact::known(false, "brak UKI w EFI/Linux na /efi, /boot, /boot/efi");
    }
    Fact::known(true, format!(".cmdline w {}", with.join(", ")))
}

/// Pliki konfiguracji cmdline na stałe (do szukania `rd.luks.*`).
fn persistent_cmdline_text(sys: &Sys) -> String {
    let mut parts = Vec::new();
    if let Ok(s) = sys.read("/etc/default/grub") {
        parts.push(cmdline::parse_default_grub(&s));
    }
    if let Ok(s) = sys.read("/etc/kernel/cmdline") {
        parts.push(cmdline::parse_kernel_cmdline(&s));
    }
    for esp in ESP_DIRS {
        let dir = format!("{esp}/loader/entries");
        for n in sys.list_dir(&dir).unwrap_or_default() {
            if let Ok(s) = sys.read(&format!("{dir}/{n}")) {
                parts.push(cmdline::parse_loader_entry(&s));
            }
        }
    }
    parts.join(" ")
}

fn collect_luks(sys: &Sys) -> Fact<LuksState> {
    if !sys.is_live() {
        return collect_luks_image(sys);
    }
    let mountinfo = match sys.read("/proc/self/mountinfo") {
        Ok(s) => s,
        Err(e) => return Fact::unknown(e.describe("/proc/self/mountinfo")),
    };
    let Some((fstype, source)) = luks::parse_mountinfo_root(&mountinfo) else {
        return Fact::unknown("nie znaleziono / w /proc/self/mountinfo");
    };
    if !source.starts_with("/dev/") {
        return Fact::unknown(format!(
            "/ to {fstype} z {source}: nie umiem ustalić urządzenia blokowego"
        ));
    }
    // /dev/mapper/root -> /dev/dm-0 -> dm-0
    let dev = std::fs::canonicalize(&source)
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| source.trim_start_matches("/dev/").to_string());
    let dm_uuid = |d: &str| {
        sys.read(&format!("/sys/class/block/{d}/dm/uuid"))
            .ok()
            .map(|s| s.trim().to_string())
    };
    let slaves = |d: &str| {
        sys.list_dir(&format!("/sys/class/block/{d}/slaves"))
            .unwrap_or_default()
    };
    let backing = luks::crypt_backing(&dev, &dm_uuid, &slaves);
    let Some(luks_dev) = backing.first().map(|d| format!("/dev/{d}")) else {
        return Fact::known(
            LuksState {
                encrypted: false,
                device: None,
                tpm2: vec![],
                other_tokens: vec![],
            },
            format!("/proc/self/mountinfo, /sys/class/block: / na {source} bez dm-crypt"),
        );
    };
    let why = "ścieżka 5 zależy od tego, czy TPM odblokowuje dysk bez PIN-u \
               i bez PCR-u z linią poleceń; widać to tylko w nagłówku LUKS";
    match sys.run_privileged(why, "cryptsetup", &["luksDump", &luks_dev]) {
        Ok(out) => {
            let d = luks::parse_luks_dump(&out);
            if d.version.is_none() {
                return Fact::unknown(format!(
                    "cryptsetup luksDump {luks_dev}: nierozpoznane wyjście"
                ));
            }
            Fact::known(
                LuksState {
                    encrypted: true,
                    device: Some(luks_dev.clone()),
                    tpm2: d.tpm2,
                    other_tokens: d.other_tokens,
                },
                format!("cryptsetup luksDump {luks_dev}"),
            )
        }
        Err(e) => Fact::unknown(format!(
            "dysk zaszyfrowany (dm-crypt na {luks_dev}), ale brak dostępu do nagłówka LUKS: {e}"
        )),
    }
}

/// Tryb --root: nagłówek LUKS jest na urządzeniu, nie w obrazie. Zostaje
/// konfiguracja: crypttab i `rd.luks.*` w cmdline na stałe.
fn collect_luks_image(sys: &Sys) -> Fact<LuksState> {
    let mut found = Vec::new();
    for path in ["/etc/crypttab", "/etc/crypttab.initramfs"] {
        match sys.read(path) {
            Ok(s) => found.extend(
                luks::parse_crypttab(&s)
                    .into_iter()
                    .map(|n| format!("{n} w {path}")),
            ),
            Err(ReadErr::NotFound) => {}
            Err(e) => return Fact::unknown(e.describe(path)),
        }
    }
    found.extend(luks::cmdline_luks_params(&persistent_cmdline_text(sys)));
    if found.is_empty() {
        Fact::known(
            LuksState {
                encrypted: false,
                device: None,
                tpm2: vec![],
                other_tokens: vec![],
            },
            "brak /etc/crypttab i rd.luks.* w konfiguracji obrazu",
        )
    } else {
        Fact::unknown(format!(
            "obraz ma szyfrowanie w konfiguracji ({}), ale nagłówek LUKS z tokenami TPM2 \
             jest na urządzeniu, nie w obrazie",
            found.join(", ")
        ))
    }
}

fn collect_journal(sys: &Sys) -> Fact<JournalHistory> {
    const ARGS: &[&str] = &["-u", "debug-shell.service", "--no-pager", "-o", "short-iso"];
    let (out, source) = if sys.is_live() {
        match sys.run_combined("journalctl", ARGS) {
            Ok(o) => (o, "journalctl -u debug-shell.service".to_string()),
            Err(e) => return Fact::unknown(e),
        }
    } else {
        // Dziennik obrazu: journalctl --directory czyta tylko pliki z obrazu.
        let dir = sys.resolve("/var/log/journal");
        if !dir.is_dir() {
            return Fact::unknown("brak /var/log/journal w obrazie");
        }
        let dir_s = dir.to_string_lossy().into_owned();
        let mut args = vec!["--directory", dir_s.as_str()];
        args.extend_from_slice(ARGS);
        match std::process::Command::new("journalctl")
            .args(&args)
            .output()
        {
            Ok(o) => (
                format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                ),
                "journalctl --directory /var/log/journal (obraz)".to_string(),
            ),
            Err(e) => return Fact::unknown(format!("nie da się uruchomić journalctl: {e}")),
        }
    };
    match journal::parse_journal(&out) {
        JournalHistory::NoAccess => Fact::unknown(
            "brak dostępu do dziennika systemowego (wymaga grupy systemd-journal, adm albo roota)",
        ),
        JournalHistory::NoJournal => {
            Fact::unknown("brak plików dziennika (dziennik wyłączony albo tylko w pamięci)")
        }
        h => Fact::known(h, source),
    }
}
