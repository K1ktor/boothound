//! debug-shell.service: włączona, działa, zamaskowana.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct UnitState {
    pub enabled: bool,
    pub masked: bool,
    /// `None` w trybie --root: obraz nie ma stanu „działa”.
    pub active: Option<bool>,
    /// Surowa odpowiedź `systemctl is-enabled` albo opis z plików obrazu.
    pub raw: String,
}

pub struct IsEnabled {
    pub enabled: bool,
    pub masked: bool,
}

/// Wynik `systemctl is-enabled debug-shell.service`.
pub fn parse_is_enabled(s: &str) -> IsEnabled {
    let v = s.lines().next().unwrap_or("").trim();
    IsEnabled {
        enabled: matches!(
            v,
            "enabled" | "enabled-runtime" | "linked" | "linked-runtime" | "alias"
        ),
        masked: matches!(v, "masked" | "masked-runtime"),
    }
}

/// Wynik `systemctl is-active debug-shell.service`.
pub fn parse_is_active(s: &str) -> bool {
    matches!(
        s.lines().next().unwrap_or("").trim(),
        "active" | "activating" | "reloading" | "deactivating"
    )
}

/// Cel dowiązania oznaczający maskę.
pub fn is_mask_target(target: &str) -> bool {
    target == "/dev/null"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fx(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/tests/fixtures/unit/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn is_enabled_variants() {
        let m = parse_is_enabled(&fx("is_enabled_masked"));
        assert!(m.masked && !m.enabled);
        let d = parse_is_enabled(&fx("is_enabled_disabled"));
        assert!(!d.masked && !d.enabled);
        let e = parse_is_enabled(&fx("is_enabled_enabled"));
        assert!(e.enabled && !e.masked);
    }

    #[test]
    fn is_active_variants() {
        assert!(parse_is_active(&fx("is_active_active")));
        assert!(!parse_is_active(&fx("is_active_inactive")));
    }
}
