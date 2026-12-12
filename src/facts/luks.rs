//! LUKS: czy dysk z `/` jest zaszyfrowany i czy TPM2 odblokowuje go sam.
//!
//! Źródła: `/proc/self/mountinfo` i `/sys/class/block` (bez roota) mówią,
//! czy pod `/` jest dm-crypt; `cryptsetup luksDump` (nagłówek, zwykle root)
//! mówi, z którymi PCR-ami związano klucz TPM2 i czy jest PIN. W trybie
//! --root zostaje konfiguracja: `/etc/crypttab` i `rd.luks.*` w cmdline.
//! Parsery dostają tekst, nie ścieżki.

use serde::Serialize;

/// Stan szyfrowania dysku z `/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LuksState {
    pub encrypted: bool,
    /// Urządzenie z nagłówkiem LUKS, np. `/dev/vda2`.
    pub device: Option<String>,
    /// Tokeny systemd-tpm2 z nagłówka.
    pub tpm2: Vec<Tpm2Token>,
    /// Tokeny innego typu (np. `clevis`, `systemd-fido2`).
    pub other_tokens: Vec<String>,
}

/// Token TPM2 (systemd-cryptenroll).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tpm2Token {
    /// PCR-y polityki (`tpm2-hash-pcrs`, w starszych wersjach `tpm2-pcrs`).
    pub pcrs: Vec<u32>,
    /// PCR-y podpisanej polityki (`tpm2-pubkey-pcrs`), zwykle 11 przy UKI.
    pub pubkey_pcrs: Vec<u32>,
    /// Czy wymagany jest PIN (`tpm2-pin: true`).
    pub pin: bool,
}

/// Wynik `cryptsetup luksDump`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LuksDump {
    pub version: Option<u32>,
    pub keyslots: usize,
    pub tpm2: Vec<Tpm2Token>,
    pub other_tokens: Vec<String>,
}

fn parse_pcrs(v: &str) -> Vec<u32> {
    v.split(['+', ','])
        .filter_map(|p| p.trim().parse().ok())
        .collect()
}

/// Parsuje wyjście `cryptsetup luksDump URZĄDZENIE`.
///
/// Sekcje zaczynają się od kolumny 0 (`Keyslots:`, `Tokens:`), elementy od
/// dwóch spacji (`  0: systemd-tpm2`), pola elementów od tabulatora.
pub fn parse_luks_dump(text: &str) -> LuksDump {
    #[derive(PartialEq)]
    enum Sec {
        Other,
        Keyslots,
        Tokens,
    }
    let mut d = LuksDump::default();
    let mut sec = Sec::Other;
    let mut cur: Option<Tpm2Token> = None;
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if !line.starts_with([' ', '\t']) {
            d.tpm2.extend(cur.take());
            sec = match t {
                "Keyslots:" => Sec::Keyslots,
                "Tokens:" => Sec::Tokens,
                _ => Sec::Other,
            };
            if let Some(v) = t.strip_prefix("Version:") {
                d.version = v.trim().parse().ok();
            }
            continue;
        }
        let item = (!line.starts_with('\t'))
            .then(|| t.split_once(':'))
            .flatten()
            .filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
            .map(|(_, ty)| ty.trim());
        match sec {
            Sec::Keyslots if item.is_some() => d.keyslots += 1,
            Sec::Tokens => {
                if let Some(ty) = item {
                    d.tpm2.extend(cur.take());
                    if ty == "systemd-tpm2" {
                        cur = Some(Tpm2Token {
                            pcrs: vec![],
                            pubkey_pcrs: vec![],
                            pin: false,
                        });
                    } else {
                        d.other_tokens.push(ty.to_string());
                    }
                } else if let (Some(tok), Some((k, v))) = (cur.as_mut(), t.split_once(':')) {
                    match k.trim() {
                        "tpm2-hash-pcrs" | "tpm2-pcrs" => tok.pcrs = parse_pcrs(v),
                        "tpm2-pubkey-pcrs" => tok.pubkey_pcrs = parse_pcrs(v),
                        "tpm2-pin" => tok.pin = v.trim() == "true",
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    d.tpm2.extend(cur.take());
    d
}

/// Wpisy `/etc/crypttab` (bez komentarzy): pierwsze słowo, nazwa urządzenia.
pub fn parse_crypttab(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_whitespace().next().map(str::to_string))
        .collect()
}

/// Parametry cmdline, które włączają odblokowanie LUKS w initrd.
pub fn cmdline_luks_params(cmdline: &str) -> Vec<String> {
    super::cmdline::tokenize(cmdline)
        .into_iter()
        .filter(|t| {
            t.starts_with("rd.luks.uuid=")
                || t.starts_with("rd.luks.name=")
                || t.starts_with("luks.uuid=")
                || t.starts_with("luks.name=")
                || t.starts_with("cryptdevice=")
        })
        .collect()
}

/// Z `/proc/self/mountinfo`: typ systemu plików i źródło montowania `/`.
pub fn parse_mountinfo_root(text: &str) -> Option<(String, String)> {
    text.lines().find_map(|l| {
        let (pre, post) = l.split_once(" - ")?;
        if pre.split_whitespace().nth(4)? != "/" {
            return None;
        }
        let mut p = post.split_whitespace();
        Some((p.next()?.to_string(), p.next()?.to_string()))
    })
}

/// Idzie od urządzenia blokowego w dół (przez `slaves`, np. LVM na LUKS)
/// i zwraca urządzenia pod mapowaniami dm-crypt (`dm/uuid` = `CRYPT-…`).
pub fn crypt_backing(
    dev: &str,
    dm_uuid: &dyn Fn(&str) -> Option<String>,
    slaves: &dyn Fn(&str) -> Vec<String>,
) -> Vec<String> {
    fn walk(
        dev: &str,
        dm_uuid: &dyn Fn(&str) -> Option<String>,
        slaves: &dyn Fn(&str) -> Vec<String>,
        depth: u8,
        out: &mut Vec<String>,
    ) {
        if depth > 8 {
            return;
        }
        let is_crypt = dm_uuid(dev).is_some_and(|u| u.starts_with("CRYPT-"));
        for s in slaves(dev) {
            if is_crypt {
                out.push(s);
            } else {
                walk(&s, dm_uuid, slaves, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(dev, dm_uuid, slaves, 0, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn fx(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/tests/fixtures/luks/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn dump_tpm2_pcr7_without_pin() {
        let d = parse_luks_dump(&fx("luksdump_tpm2_pcr7.txt"));
        assert_eq!(d.version, Some(2));
        assert_eq!(d.keyslots, 2);
        assert_eq!(
            d.tpm2,
            vec![Tpm2Token {
                pcrs: vec![7],
                pubkey_pcrs: vec![],
                pin: false
            }]
        );
        assert!(d.other_tokens.is_empty());
    }

    #[test]
    fn dump_tpm2_pcr7_12_with_pin() {
        let d = parse_luks_dump(&fx("luksdump_tpm2_pcr7_12_pin.txt"));
        assert_eq!(d.tpm2.len(), 1);
        assert_eq!(d.tpm2[0].pcrs, vec![7, 12]);
        assert!(d.tpm2[0].pin);
    }

    #[test]
    fn dump_password_only() {
        let d = parse_luks_dump(&fx("luksdump_password_only.txt"));
        assert_eq!(d.keyslots, 1);
        assert!(d.tpm2.is_empty());
    }

    #[test]
    fn dump_other_tokens() {
        let t = "Version:\t2\nTokens:\n  0: clevis\n\tKeyslot:    1\n  1: systemd-fido2\n\tKeyslot:    2\nDigests:\n";
        let d = parse_luks_dump(t);
        assert_eq!(d.other_tokens, vec!["clevis", "systemd-fido2"]);
        assert!(d.tpm2.is_empty());
    }

    #[test]
    fn crypttab_and_cmdline() {
        assert_eq!(parse_crypttab(&fx("crypttab_tpm2.txt")), vec!["luks-root"]);
        assert!(parse_crypttab("# nic\n\n").is_empty());
        assert_eq!(
            cmdline_luks_params("quiet rd.luks.name=abc=root root=/dev/mapper/root"),
            vec!["rd.luks.name=abc=root"]
        );
        assert!(cmdline_luks_params("root=/dev/vda2 quiet").is_empty());
    }

    #[test]
    fn mountinfo() {
        assert_eq!(
            parse_mountinfo_root(&fx("mountinfo_crypt_root.txt")),
            Some(("ext4".into(), "/dev/mapper/root".into()))
        );
        assert_eq!(
            parse_mountinfo_root(&fx("mountinfo_plain_root.txt")),
            Some(("ext4".into(), "/dev/vda2".into()))
        );
    }

    #[test]
    fn walk_lvm_on_luks() {
        let uuids: HashMap<&str, &str> = [
            ("dm-1", "LVM-abc"),
            ("dm-0", "CRYPT-LUKS2-3f1c2a8e-luks-root"),
        ]
        .into();
        let sl: HashMap<&str, Vec<String>> =
            [("dm-1", vec!["dm-0".into()]), ("dm-0", vec!["vda2".into()])].into();
        let u = |d: &str| uuids.get(d).map(|s| s.to_string());
        let s = |d: &str| sl.get(d).cloned().unwrap_or_default();
        assert_eq!(crypt_backing("dm-1", &u, &s), vec!["vda2"]);
        assert!(crypt_backing("vda2", &u, &s).is_empty());
    }
}
