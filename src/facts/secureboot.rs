//! Secure Boot: zmienna EFI `SecureBoot` (bez roota), a gdy jej nie da się
//! odczytać, wyjście `bootctl status` albo `sbctl status`.
//! Parsery dostają tekst albo bajty zmiennej, nie ścieżki.

/// efivarfs: 4 bajty atrybutów, potem 1 bajt wartości (0 albo 1).
pub fn parse_secureboot_var(bytes: &[u8]) -> Option<bool> {
    match bytes.get(4..) {
        Some([1]) => Some(true),
        Some([0]) => Some(false),
        _ => None,
    }
}

/// Linia `Secure Boot: enabled (user)` / `Secure Boot: disabled (setup)` z `bootctl status`.
pub fn parse_bootctl_status(text: &str) -> Option<bool> {
    let rest = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("Secure Boot:"))?;
    let v = rest.trim().to_ascii_lowercase();
    if v.starts_with("enabled") {
        Some(true)
    } else if v.starts_with("disabled") {
        Some(false)
    } else {
        None
    }
}

/// Linia `Secure Boot:\t✓ Enabled` / `Secure Boot:\t✗ Disabled` z `sbctl status`.
pub fn parse_sbctl_status(text: &str) -> Option<bool> {
    let rest = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("Secure Boot:"))?;
    let v = rest.to_ascii_lowercase();
    if v.contains("disabled") {
        Some(false)
    } else if v.contains("enabled") {
        Some(true)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fx(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/tests/fixtures/secureboot/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn efivar() {
        assert_eq!(parse_secureboot_var(&[6, 0, 0, 0, 1]), Some(true));
        assert_eq!(parse_secureboot_var(&[6, 0, 0, 0, 0]), Some(false));
        assert_eq!(parse_secureboot_var(&[6, 0]), None);
        assert_eq!(parse_secureboot_var(&[6, 0, 0, 0, 2]), None);
        assert_eq!(parse_secureboot_var(&[6, 0, 0, 0, 1, 0]), None);
    }

    #[test]
    fn bootctl() {
        assert_eq!(
            parse_bootctl_status(&fx("bootctl_status_sb_on.txt")),
            Some(true)
        );
        assert_eq!(
            parse_bootctl_status(&fx("bootctl_status_sb_off.txt")),
            Some(false)
        );
        assert_eq!(parse_bootctl_status("Not booted with EFI\n"), None);
    }

    #[test]
    fn sbctl() {
        assert_eq!(parse_sbctl_status(&fx("sbctl_status_on.txt")), Some(true));
        assert_eq!(
            parse_sbctl_status("Secure Boot:\t✗ Disabled\n"),
            Some(false)
        );
        assert_eq!(parse_sbctl_status("Installed:\t✓\n"), None);
    }
}
