//! Ślad uruchomienia debug shella: `journalctl -u debug-shell.service`.
//!
//! Bez grupy systemd-journal (adm, wheel) albo roota journalctl pokazuje tylko
//! wpisy użytkownika i dopisuje podpowiedź „Hint: You are currently not seeing
//! messages…”. Wtedy brak wpisów nic nie znaczy i fakt jest nieznany.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum JournalHistory {
    /// Brak uprawnień do dziennika systemowego.
    NoAccess,
    /// Brak plików dziennika (dziennik wyłączony albo pusty obraz).
    NoJournal,
    /// W zachowanym dzienniku jednostka nigdy nie startowała.
    NeverStarted,
    /// Jednostka startowała: liczba startów i linia ostatniego.
    Started { count: usize, last: String },
}

/// Parsuje połączone stdout i stderr journalctl.
pub fn parse_journal(text: &str) -> JournalHistory {
    let mut count = 0;
    let mut last = None;
    let mut no_access = false;
    let mut no_journal = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("No journal files were found") {
            no_journal = true;
            continue;
        }
        if t.starts_with("Hint: You are currently not seeing messages")
            || t.contains("No journal files were opened due to insufficient permissions")
        {
            no_access = true;
            continue;
        }
        // Nowsze systemd: "Started debug-shell.service - Early root shell on /dev/tty9 …".
        // Starsze: "Started Early root shell on /dev/tty9 FOR DEBUGGING ONLY."
        if t.contains("Started debug-shell.service") || t.contains("Started Early root shell") {
            count += 1;
            last = Some(t.to_string());
        }
    }
    match (count, no_access, no_journal) {
        (0, true, _) => JournalHistory::NoAccess,
        (0, _, true) => JournalHistory::NoJournal,
        (0, false, false) => JournalHistory::NeverStarted,
        (count, _, _) => JournalHistory::Started {
            count,
            last: last.unwrap_or_default(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fx(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/tests/fixtures/journal/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn never() {
        assert_eq!(
            parse_journal(&fx("journal_never.txt")),
            JournalHistory::NeverStarted
        );
    }

    #[test]
    fn no_access_is_not_never() {
        assert_eq!(
            parse_journal(&fx("journal_no_access.txt")),
            JournalHistory::NoAccess
        );
    }

    #[test]
    fn no_journal_files() {
        assert_eq!(
            parse_journal("No journal files were found.\n-- No entries --\n"),
            JournalHistory::NoJournal
        );
    }

    #[test]
    fn started() {
        match parse_journal(&fx("journal_started.txt")) {
            JournalHistory::Started { count, last } => {
                assert_eq!(count, 1);
                assert!(last.starts_with("2026-12-12T10:41:07"));
            }
            o => panic!("{o:?}"),
        }
        let old = "gru 01 10:00:01 vm systemd[1]: Started Early root shell on /dev/tty9 FOR DEBUGGING ONLY.\n";
        assert!(matches!(
            parse_journal(old),
            JournalHistory::Started { count: 1, .. }
        ));
    }
}
