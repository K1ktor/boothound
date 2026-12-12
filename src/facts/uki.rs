//! UKI (Unified Kernel Image) z wbudowaną linią poleceń: sekcja `.cmdline`
//! w pliku PE. Przy Secure Boot systemd-stub ignoruje cmdline podaną z menu,
//! gdy UKI ma własną, więc dopisanie `systemd.debug_shell` nic nie da.
//!
//! Zamiast `ukify inspect` czytamy nagłówek PE wprost: bez zależności
//! od ukify i tak samo w trybie --root. Parser dostaje bajty, nie ścieżkę.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PeCmdline {
    /// Plik nie jest poprawnym PE.
    NotPe,
    /// Plik PE bez sekcji `.cmdline` (zwykłe jądro, bootloader, UKI bez cmdline).
    Absent,
    /// Sekcja `.cmdline`, bez końcowych NUL-i i białych znaków.
    Present { cmdline: String },
}

fn u16_at(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        b.get(off..off.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn u32_at(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        b.get(off..off.checked_add(4)?)?.try_into().ok()?,
    ))
}

/// Czyta sekcję `.cmdline` z bajtów pliku PE/COFF.
pub fn pe_cmdline(bytes: &[u8]) -> PeCmdline {
    pe_cmdline_inner(bytes).unwrap_or(PeCmdline::NotPe)
}

fn pe_cmdline_inner(b: &[u8]) -> Option<PeCmdline> {
    if b.get(0..2)? != b"MZ" {
        return None;
    }
    let pe = u32_at(b, 0x3c)? as usize;
    if b.get(pe..pe.checked_add(4)?)? != b"PE\0\0" {
        return None;
    }
    let coff = pe + 4;
    let nsections = u16_at(b, coff + 2)? as usize;
    let opt_size = u16_at(b, coff + 16)? as usize;
    let table = coff + 20 + opt_size;
    for i in 0..nsections {
        let sh = table + i * 40;
        let name = b.get(sh..sh + 8)?;
        let name_end = name.iter().position(|&c| c == 0).unwrap_or(8);
        if &name[..name_end] != b".cmdline" {
            continue;
        }
        let vsize = u32_at(b, sh + 8)? as usize;
        let raw_size = u32_at(b, sh + 16)? as usize;
        let raw_ptr = u32_at(b, sh + 20)? as usize;
        let len = if vsize > 0 {
            vsize.min(raw_size)
        } else {
            raw_size
        };
        let data = b.get(raw_ptr..raw_ptr.checked_add(len)?)?;
        let end = data.iter().position(|&c| c == 0).unwrap_or(data.len());
        let cmdline = String::from_utf8_lossy(&data[..end]).trim().to_string();
        return Some(PeCmdline::Present { cmdline });
    }
    Some(PeCmdline::Absent)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fx(name: &str) -> Vec<u8> {
        std::fs::read(format!(
            "{}/tests/fixtures/uki/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn uki_with_cmdline() {
        assert_eq!(
            pe_cmdline(&fx("uki_cmdline.efi")),
            PeCmdline::Present {
                cmdline: "rd.luks.name=3f1c2a8e=root root=/dev/mapper/root rw quiet".into()
            }
        );
    }

    #[test]
    fn uki_without_cmdline() {
        assert_eq!(pe_cmdline(&fx("uki_no_cmdline.efi")), PeCmdline::Absent);
    }

    #[test]
    fn not_pe_and_truncated() {
        assert_eq!(pe_cmdline(b"\x7fELF\x02\x01"), PeCmdline::NotPe);
        assert_eq!(pe_cmdline(b""), PeCmdline::NotPe);
        let mut pe = fx("uki_cmdline.efi");
        pe.truncate(0x50);
        assert_eq!(pe_cmdline(&pe), PeCmdline::NotPe);
        // Wskaźnik e_lfanew poza plikiem.
        let mut bad = fx("uki_cmdline.efi");
        bad[0x3c..0x40].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(pe_cmdline(&bad), PeCmdline::NotPe);
    }
}
