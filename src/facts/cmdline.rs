//! Parametry linii poleceń jądra: teraz (/proc/cmdline) i na stałe
//! (/etc/default/grub, wpisy systemd-boot, /etc/kernel/cmdline).
//! Parsery dostają tekst, nie ścieżki.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Param {
    pub key: String,
    pub value: Option<String>,
}

impl Param {
    /// systemd traktuje `-` i `_` w nazwach parametrów tak samo.
    fn norm_key(&self) -> String {
        if self.key.starts_with("systemd.") || self.key.starts_with("rd.systemd.") {
            self.key.replace('-', "_")
        } else {
            self.key.clone()
        }
    }

    pub fn raw(&self) -> String {
        match &self.value {
            Some(v) => format!("{}={}", self.key, v),
            None => self.key.clone(),
        }
    }
}

/// Groźny parametr znaleziony w konkretnym źródle.
#[derive(Debug, Clone, Serialize)]
pub struct Hit {
    pub source: String,
    pub param: String,
    pub kind: Danger,
    /// Terminal debug shella (tty9, ttyS0...), tylko dla `DebugShell`/`InitrdDebugShell`.
    pub tty: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Danger {
    DebugShell,
    InitrdDebugShell,
    Init,
    RdBreak,
    SystemdBreak,
    SystemdUnit,
    SystemdMask,
}

impl Danger {
    pub fn note(self) -> &'static str {
        match self {
            Danger::DebugShell => {
                "powłoka roota bez hasła na tty9 (Ctrl+Alt+F9) lub wskazanym terminalu"
            }
            Danger::InitrdDebugShell => "powłoka roota w initrd, przed odblokowaniem dysku",
            Danger::Init => "własny init zamiast systemd, np. init=/bin/sh",
            Danger::RdBreak => "przerwanie w initrd z powłoką",
            Danger::SystemdBreak => "przerwanie rozruchu z powłoką",
            Danger::SystemdUnit => "rozruch do innego celu, np. emergency.target",
            Danger::SystemdMask => "maskowanie jednostek przy starcie (np. zabezpieczeń)",
        }
    }
}

/// Dzieli linię poleceń jądra na słowa, z obsługą cudzysłowów `"..."`.
pub fn tokenize(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    let mut has = false;
    for c in s.chars() {
        match c {
            '"' => {
                in_q = !in_q;
                has = true;
            }
            c if c.is_whitespace() && !in_q => {
                if has {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            c => {
                cur.push(c);
                has = true;
            }
        }
    }
    if has {
        out.push(cur);
    }
    out
}

pub fn parse_params(s: &str) -> Vec<Param> {
    tokenize(s)
        .into_iter()
        .map(|t| match t.split_once('=') {
            Some((k, v)) => Param {
                key: k.to_string(),
                value: Some(v.to_string()),
            },
            None => Param {
                key: t,
                value: None,
            },
        })
        .collect()
}

/// Wartość logiczna w stylu systemd (`parse_boolean`).
pub fn parse_bool(v: &str) -> Option<bool> {
    match v.to_ascii_lowercase().as_str() {
        "1" | "yes" | "y" | "true" | "t" | "on" => Some(true),
        "0" | "no" | "n" | "false" | "f" | "off" => Some(false),
        _ => None,
    }
}

/// Terminal debug shella, jeśli parametr go włącza. `systemd.debug_shell=0` wyłącza.
fn debug_shell_tty(value: &Option<String>) -> Option<String> {
    match value {
        None => Some("tty9".into()),
        Some(v) => match parse_bool(v) {
            Some(true) => Some("tty9".into()),
            Some(false) => None,
            None => Some(v.trim_start_matches("/dev/").to_string()),
        },
    }
}

const STANDARD_INITS: &[&str] = &[
    "/sbin/init",
    "/lib/systemd/systemd",
    "/usr/lib/systemd/systemd",
    "/usr/sbin/init",
];

/// Klasyfikacja parametru. `None` = parametr nieszkodliwy.
pub fn classify(p: &Param) -> Option<(Danger, Option<String>)> {
    match p.norm_key().as_str() {
        "systemd.debug_shell" => debug_shell_tty(&p.value).map(|t| (Danger::DebugShell, Some(t))),
        "rd.systemd.debug_shell" => {
            debug_shell_tty(&p.value).map(|t| (Danger::InitrdDebugShell, Some(t)))
        }
        "init" | "rd.init" => match &p.value {
            Some(v) if STANDARD_INITS.contains(&v.as_str()) => None,
            _ => Some((Danger::Init, None)),
        },
        "rd.break" => Some((Danger::RdBreak, None)),
        "systemd.break" | "rd.systemd.break" => Some((Danger::SystemdBreak, None)),
        "systemd.unit" | "rd.systemd.unit" => match p.value.as_deref() {
            Some("default.target" | "graphical.target" | "multi-user.target") => None,
            _ => Some((Danger::SystemdUnit, None)),
        },
        "systemd.mask" | "rd.systemd.mask" => Some((Danger::SystemdMask, None)),
        _ => None,
    }
}

/// Groźne parametry w danej linii poleceń.
pub fn scan(cmdline: &str, source: &str) -> Vec<Hit> {
    parse_params(cmdline)
        .iter()
        .filter_map(|p| {
            classify(p).map(|(kind, tty)| Hit {
                source: source.to_string(),
                param: p.raw(),
                kind,
                tty,
            })
        })
        .collect()
}

/// Z /etc/default/grub: połączone wartości GRUB_CMDLINE_LINUX i GRUB_CMDLINE_LINUX_DEFAULT.
pub fn parse_default_grub(s: &str) -> String {
    let mut parts = Vec::new();
    for line in s.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        for key in ["GRUB_CMDLINE_LINUX=", "GRUB_CMDLINE_LINUX_DEFAULT="] {
            if let Some(v) = line.strip_prefix(key) {
                let v = v.trim();
                let v = v
                    .strip_prefix('"')
                    .and_then(|x| x.strip_suffix('"'))
                    .or_else(|| v.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')))
                    .unwrap_or(v);
                parts.push(v.to_string());
            }
        }
    }
    parts.join(" ")
}

/// Z wpisu systemd-boot (Boot Loader Specification): wszystkie linie `options`.
pub fn parse_loader_entry(s: &str) -> String {
    s.lines()
        .map(str::trim)
        .filter_map(|l| l.strip_prefix("options"))
        .filter(|rest| rest.starts_with(char::is_whitespace))
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" ")
}

/// /etc/kernel/cmdline: cały plik bez komentarzy.
pub fn parse_kernel_cmdline(s: &str) -> String {
    s.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Terminal szeregowy lub konsola zdalna (BMC/IPMI, hypervisor).
pub fn is_serial_tty(tty: &str) -> bool {
    ["ttyS", "ttyAMA", "ttyUSB", "hvc"]
        .iter()
        .any(|p| tty.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fx(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/tests/fixtures/cmdline/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn clean_cmdline_has_no_hits() {
        assert!(scan(&fx("proc_cmdline_clean.txt"), "/proc/cmdline").is_empty());
    }

    #[test]
    fn bare_debug_shell_goes_to_tty9() {
        let hits = scan(&fx("proc_cmdline_debug.txt"), "/proc/cmdline");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, Danger::DebugShell);
        assert_eq!(hits[0].tty.as_deref(), Some("tty9"));
    }

    #[test]
    fn serial_and_initrd_debug_shell() {
        let hits = scan(&fx("proc_cmdline_serial.txt"), "/proc/cmdline");
        let kinds: Vec<_> = hits.iter().map(|h| h.kind).collect();
        assert_eq!(kinds, vec![Danger::DebugShell, Danger::InitrdDebugShell]);
        assert!(is_serial_tty(hits[0].tty.as_deref().unwrap()));
    }

    #[test]
    fn disabled_shell_and_standard_init_are_fine() {
        assert!(scan(&fx("proc_cmdline_disabled.txt"), "/proc/cmdline").is_empty());
    }

    #[test]
    fn dash_spelling_and_init_sh() {
        let hits = scan("systemd.debug-shell=1 init=/bin/sh rd.break", "x");
        let kinds: Vec<_> = hits.iter().map(|h| h.kind).collect();
        assert_eq!(
            kinds,
            vec![Danger::DebugShell, Danger::Init, Danger::RdBreak]
        );
    }

    #[test]
    fn quoted_values_stay_one_token() {
        assert_eq!(tokenize(r#"a "b c" d="e f""#), ["a", "b c", "d=e f"]);
    }

    #[test]
    fn default_grub_joins_both_variables() {
        let cl = parse_default_grub(&fx("default_grub_debug"));
        assert!(cl.contains("quiet splash"));
        assert!(cl.contains("systemd.debug_shell"));
        assert!(!cl.contains("commented"));
    }

    #[test]
    fn loader_entry_options() {
        let cl = parse_loader_entry(&fx("loader_entry_debug.conf"));
        assert_eq!(scan(&cl, "e")[0].kind, Danger::DebugShell);
    }

    #[test]
    fn kernel_cmdline_file() {
        let cl = parse_kernel_cmdline(&fx("kernel_cmdline_serial"));
        assert_eq!(scan(&cl, "e")[0].tty.as_deref(), Some("ttyS0"));
    }
}
