//! Edytor systemd-boot: `editor no` w loader.conf. Brak linii = edytor włączony.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SdbootState {
    NotUsed,
    EditorOff { config: String },
    EditorOn { config: String, explicit: bool },
}

/// `Some(true/false)` przy jawnej linii `editor`, `None` gdy jej brak (domyślnie włączony).
pub fn parse_editor(loader_conf: &str) -> Option<bool> {
    let mut result = None;
    for line in loader_conf.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let mut it = line.splitn(2, char::is_whitespace);
        if it.next() == Some("editor") {
            let v = it.next().unwrap_or("").trim();
            if let Some(b) = super::cmdline::parse_bool(v) {
                result = Some(b);
            }
        }
    }
    result
}

/// LoaderInfo (zmienna EFI ustawiana przez systemd-boot): 4 bajty atrybutów + UTF-16LE.
pub fn parse_loader_info(bytes: &[u8]) -> Option<String> {
    let body = bytes.get(4..)?;
    let u16s: Vec<u16> = body
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|&c| c != 0)
        .collect();
    Some(String::from_utf16_lossy(&u16s))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fx(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/tests/fixtures/sdboot/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn editor_settings() {
        assert_eq!(parse_editor(&fx("loader_editor_no.conf")), Some(false));
        assert_eq!(parse_editor(&fx("loader_default.conf")), None);
        assert_eq!(parse_editor(&fx("loader_editor_yes.conf")), Some(true));
    }

    #[test]
    fn loader_info_utf16() {
        let mut b = vec![6, 0, 0, 0];
        for c in "systemd-boot 256".encode_utf16() {
            b.extend_from_slice(&c.to_le_bytes());
        }
        b.extend_from_slice(&[0, 0]);
        assert_eq!(parse_loader_info(&b).as_deref(), Some("systemd-boot 256"));
    }
}
