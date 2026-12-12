//! Secure Boot ze zmiennej EFI `SecureBoot` (bez roota).
//! MVP: tylko zmienna EFI. Krok 3: bootctl status / sbctl status, setup mode.

/// 4 bajty atrybutów + 1 bajt wartości.
pub fn parse_secureboot_var(bytes: &[u8]) -> Option<bool> {
    bytes.get(4).map(|&b| b == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn efivar() {
        assert_eq!(parse_secureboot_var(&[6, 0, 0, 0, 1]), Some(true));
        assert_eq!(parse_secureboot_var(&[6, 0, 0, 0, 0]), Some(false));
        assert_eq!(parse_secureboot_var(&[6, 0]), None);
    }
}
