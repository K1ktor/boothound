//! Wizualizacja łańcucha rozruchu: firmware → bootloader → cmdline → initrd → LUKS → system.
//!
//! - [`ascii`]: krótki łańcuch dopisywany do raportu tekstowego,
//! - [`html`]: samodzielny plik HTML z inline SVG (flaga `--html PLIK`).
//!
//! Kolor ogniwa to najgorszy stan ścieżek ataku, które przez nie przechodzą:
//! czerwone = otwarta, szare = nieznana, zielone = zamknięta. Ogniwo bez ścieżek
//! (firmware) jest zielone tylko wtedy, gdy wszystkie jego fakty są znane.
//!
//! Bez nowych zależności. HTML nie ma skryptów ani zasobów z sieci, a CSP blokuje
//! wszystko poza stylami inline. Fakty pokazujemy przez ich serializację serde,
//! więc moduł nie zależy od typów wartości poszczególnych faktów.

use crate::fact::Fact;
use crate::facts::{Facts, TOTAL_FACTS};
use crate::paths::{AttackPath, Severity, State};
use serde::Serialize;
use serde_json::Value;
use std::fmt::Write as _;
use std::path::Path;

/// Kolejność „najgorszości”: otwarta > nieznana > zamknięta.
fn rank(s: State) -> u8 {
    match s {
        State::Closed => 0,
        State::Unknown => 1,
        State::Open => 2,
    }
}

fn worst(a: State, b: State) -> State {
    if rank(a) >= rank(b) { a } else { b }
}

fn mark(s: State) -> &'static str {
    match s {
        State::Open => "X",
        State::Unknown => "?",
        State::Closed => "ok",
    }
}

fn link_word(s: State) -> &'static str {
    match s {
        State::Open => "pęka",
        State::Unknown => "nie wiadomo",
        State::Closed => "trzyma",
    }
}

fn path_word(s: State) -> &'static str {
    match s {
        State::Open => "otwarta",
        State::Unknown => "nieznana",
        State::Closed => "zamknięta",
    }
}

fn css(s: State) -> &'static str {
    match s {
        State::Open => "open",
        State::Unknown => "unknown",
        State::Closed => "closed",
    }
}

fn ansi(s: State) -> &'static str {
    match s {
        State::Open => "\x1b[1;31m",
        State::Unknown => "\x1b[90m",
        State::Closed => "\x1b[32m",
    }
}

/// Fakt w postaci do pokazania, niezależnej od typu wartości.
pub struct FactRow {
    pub label: &'static str,
    pub known: bool,
    /// Wartość (znany) albo powód (nieznany), surowy tekst.
    pub detail: String,
    pub source: Option<String>,
}

fn row<T: Serialize>(label: &'static str, f: &Fact<T>) -> FactRow {
    match f {
        Fact::Known { value, source } => FactRow {
            label,
            known: true,
            detail: value_text(&serde_json::to_value(value).unwrap_or(Value::Null)),
            source: Some(source.clone()),
        },
        Fact::Unknown { reason } => FactRow {
            label,
            known: false,
            detail: reason.clone(),
            source: None,
        },
    }
}

/// Wartość faktu po ludzku: `state: unlocked, why: ...` zamiast surowego JSON-a.
fn value_text(v: &Value) -> String {
    match v {
        Value::Null => "brak".into(),
        Value::Bool(b) => if *b { "tak" } else { "nie" }.into(),
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Array(a) if a.is_empty() => "brak".into(),
        Value::Array(a) => a.iter().map(value_text).collect::<Vec<_>>().join("; "),
        Value::Object(m) => m
            .iter()
            .filter(|(_, v)| !v.is_null())
            .map(|(k, v)| match v {
                Value::Object(_) => format!("{k}: ({})", value_text(v)),
                _ => format!("{k}: {}", value_text(v)),
            })
            .collect::<Vec<_>>()
            .join(", "),
    }
}

pub struct Link<'a> {
    pub id: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub state: State,
    pub paths: Vec<&'a AttackPath>,
    pub facts: Vec<FactRow>,
}

/// Przez które ogniwa przechodzi ścieżka ataku (numery z planu).
pub fn links_of_path(id: u8) -> &'static [&'static str] {
    match id {
        1 => &["cmdline", "system"],     // zapomniany debug shell
        2 => &["bootloader", "cmdline"], // edycja wpisu w menu
        3 => &["cmdline", "system"],     // konsola szeregowa
        4 => &["initrd", "luks"],        // root w initrd przed odblokowaniem dysku
        5 => &["luks"],                  // dane przy zmienionym rozruchu
        6 => &["system"],                // złoty obraz
        _ => &[],
    }
}

/// Ogniwa łańcucha w kolejności rozruchu, ze stanem, ścieżkami i faktami.
pub fn chain<'a>(f: &Facts, paths: &'a [AttackPath]) -> Vec<Link<'a>> {
    let defs: [(&str, &str, &str, Vec<FactRow>); 6] = [
        (
            "firmware",
            "Firmware",
            "UEFI, hasło firmware, rozruch z USB",
            vec![
                row("Hasło firmware, rozruch z USB", &f.firmware),
                row("Secure Boot", &f.secure_boot),
            ],
        ),
        (
            "bootloader",
            "Bootloader",
            "GRUB / systemd-boot, edytor menu",
            vec![
                row("Hasło GRUB", &f.grub),
                row("Edytor systemd-boot", &f.sdboot),
                row("Secure Boot", &f.secure_boot),
                row("UKI z wbudowaną cmdline", &f.uki_cmdline),
            ],
        ),
        (
            "cmdline",
            "Cmdline",
            "parametry jądra teraz i na stałe",
            vec![
                row("Groźne parametry teraz", &f.cmdline_now),
                row("Groźne parametry na stałe", &f.cmdline_persistent),
                row("Debug shell na konsoli szeregowej", &f.serial_debug_shell),
                row("UKI z wbudowaną cmdline", &f.uki_cmdline),
            ],
        ),
        (
            "initrd",
            "Initrd",
            "rd.systemd.debug_shell, rd.break",
            vec![
                row("Groźne parametry teraz", &f.cmdline_now),
                row("Groźne parametry na stałe", &f.cmdline_persistent),
            ],
        ),
        (
            "luks",
            "LUKS",
            "szyfrowanie dysku, TPM2, PCR, PIN",
            vec![row("LUKS z TPM2", &f.luks_tpm)],
        ),
        (
            "system",
            "System",
            "debug-shell.service, dziennik",
            vec![
                row("debug-shell.service", &f.debug_shell_unit),
                row("Debug shell w dzienniku", &f.journal_debug_shell),
            ],
        ),
    ];
    defs.into_iter()
        .map(|(id, label, hint, facts)| {
            let on: Vec<&AttackPath> = paths
                .iter()
                .filter(|p| links_of_path(p.id).contains(&id))
                .collect();
            let state = if on.is_empty() {
                if facts.iter().all(|r| r.known) {
                    State::Closed
                } else {
                    State::Unknown
                }
            } else {
                on.iter().map(|p| p.state).fold(State::Closed, worst)
            };
            Link {
                id,
                label,
                hint,
                state,
                paths: on,
                facts,
            }
        })
        .collect()
}

/// Tekst do pokazania: bez znaków sterujących i znaków zmiany kierunku tekstu
/// (te drugie potrafią odwrócić kolejność wyświetlanej komendy naprawy).
fn display(s: &str) -> String {
    crate::report::clean(s)
        .chars()
        .map(|c| match c {
            '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => {
                '\u{FFFD}'
            }
            c => c,
        })
        .collect()
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in display(s).chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

// ------------------------------------------------------------------ ASCII

/// Łańcuch do raportu tekstowego, np.
/// ```text
/// [Firmware ?]==[Bootloader X]==[Cmdline X]==[Initrd ok]--[LUKS ok]--[System ok]
/// ```
/// Łącznik `==` sąsiaduje z pękniętym ogniwem. `color` dodaje kody ANSI;
/// o tym, czy wyjście to terminal, decyduje wywołujący.
pub fn ascii(f: &Facts, paths: &[AttackPath], color: bool) -> String {
    let links = chain(f, paths);
    let mut line = String::from("Łańcuch rozruchu\n  ");
    for (i, l) in links.iter().enumerate() {
        if i > 0 {
            let w = worst(links[i - 1].state, l.state);
            line.push_str(if w == State::Open { "==" } else { "--" });
        }
        let cell = format!("[{} {}]", l.label, mark(l.state));
        if color {
            let _ = write!(line, "{}{}\x1b[0m", ansi(l.state), cell);
        } else {
            line.push_str(&cell);
        }
    }
    line.push_str("\n  X otwarta ścieżka ataku · ? nieznane (to nie OK) · ok zamknięte\n");
    line
}

// ------------------------------------------------------------------ HTML

const LINK_W: usize = 140;
const LINK_H: usize = 84;
const GAP: usize = 34;
const PAD: usize = 20;

fn svg(links: &[Link<'_>]) -> String {
    let n = links.len();
    let w = PAD * 2 + n * LINK_W + (n - 1) * GAP;
    let h = PAD * 2 + LINK_H;
    let mut s = String::new();
    let _ = write!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" role="img" aria-label="Łańcuch rozruchu">"#
    );
    for (i, l) in links.iter().enumerate() {
        let x = PAD + i * (LINK_W + GAP);
        if i > 0 {
            let _ = write!(
                s,
                r#"<rect class="bar {}" x="{}" y="{}" width="{}" height="10" rx="5"/>"#,
                css(worst(links[i - 1].state, l.state)),
                x - GAP - 6,
                PAD + LINK_H / 2 - 5,
                GAP + 12
            );
        }
        let ids: Vec<String> = l.paths.iter().map(|p| format!("#{}", p.id)).collect();
        let sub = if ids.is_empty() {
            "brak ścieżek".to_string()
        } else {
            ids.join(" ")
        };
        let cx = x + LINK_W / 2;
        let _ = write!(
            s,
            concat!(
                r##"<a href="#{id}"><g class="link {css}"><title>{hint}</title>"##,
                r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="38"/>"#,
                r#"<text class="name" x="{cx}" y="{t1}">{label}</text>"#,
                r#"<text class="state" x="{cx}" y="{t2}">{word}</text>"#,
                r#"<text class="ids" x="{cx}" y="{t3}">{sub}</text></g></a>"#
            ),
            id = l.id,
            css = css(l.state),
            hint = esc(l.hint),
            x = x,
            y = PAD,
            w = LINK_W,
            h = LINK_H,
            cx = cx,
            t1 = PAD + 30,
            t2 = PAD + 50,
            t3 = PAD + 68,
            label = esc(l.label),
            word = link_word(l.state),
            sub = esc(&sub),
        );
    }
    s.push_str("</svg>");
    s
}

const CSS: &str = r#"
:root{color-scheme:light dark;--open:#d43c3c;--unknown:#7d7d7d;--closed:#2f9e5b;--bg:#16181d;--fg:#e4e6eb;--muted:#9aa0ab;--card:#1f2229}
@media (prefers-color-scheme:light){:root{--bg:#f7f7f8;--fg:#1d1f24;--muted:#5d6370;--card:#fff}}
*{box-sizing:border-box}body{margin:0 auto;padding:24px;background:var(--bg);color:var(--fg);font:15px/1.5 system-ui,sans-serif;max-width:1100px}
h1{font-size:22px;margin:0 0 4px}h2{font-size:18px;margin:0 0 4px}.muted{color:var(--muted)}
svg{width:100%;height:auto;margin:18px 0 6px}
.link rect{stroke-width:3}.link text{text-anchor:middle;fill:var(--fg)}.link .name{font-size:17px;font-weight:600}.link .state,.link .ids{font-size:12px;fill:var(--muted)}
.link.open rect{fill:color-mix(in srgb,var(--open) 28%,var(--bg));stroke:var(--open)}
.link.unknown rect{fill:color-mix(in srgb,var(--unknown) 22%,var(--bg));stroke:var(--unknown);stroke-dasharray:7 5}
.link.closed rect{fill:color-mix(in srgb,var(--closed) 18%,var(--bg));stroke:var(--closed)}
.bar.open{fill:var(--open)}.bar.unknown,.bar.closed{fill:var(--muted);opacity:.5}
.legend{display:flex;gap:20px;justify-content:center;flex-wrap:wrap;margin-bottom:18px}.legend span::before{content:"";display:inline-block;width:12px;height:12px;border-radius:3px;margin-right:6px;vertical-align:-1px;background:var(--c)}
section{background:var(--card);border-radius:10px;padding:14px 18px;margin:12px 0;border-left:6px solid var(--c)}
section.open,.tag.open{--c:var(--open)}section.unknown,.tag.unknown{--c:var(--unknown)}section.closed,.tag.closed{--c:var(--closed)}
.path{margin:10px 0}.tag{font-size:12px;font-weight:600;padding:1px 7px;border-radius:9px;background:var(--c);color:#fff}
pre{background:rgba(127,127,127,.15);padding:8px 10px;border-radius:6px;overflow-x:auto;white-space:pre-wrap;margin:4px 0}
ul{margin:4px 0 0;padding-left:20px}li.unknown{color:var(--muted)}
"#;

/// Samodzielny HTML: inline SVG łańcucha i szczegóły każdego ogniwa (ścieżki, powody, naprawy, fakty).
pub fn html(f: &Facts, paths: &[AttackPath], root: Option<&Path>) -> String {
    let links = chain(f, paths);
    let title = match root {
        Some(r) => format!("obraz {}", r.display()),
        None => "ten system".to_string(),
    };
    let count = |st: State| paths.iter().filter(|p| p.state == st).count();
    let known = f.known_count();
    let all_closed = paths.iter().all(|p| p.state == State::Closed);
    let summary = format!(
        "Ścieżki ataku: {} otwarte, {} nieznane, {} zamknięte · sprawdzono {known} z {TOTAL_FACTS} faktów, {} nieznane · kod wyjścia {}",
        count(State::Open),
        count(State::Unknown),
        count(State::Closed),
        TOTAL_FACTS - known,
        if all_closed { 0 } else { 1 },
    );

    let mut o = String::new();
    o.push_str("<!DOCTYPE html>\n<html lang=\"pl\"><head><meta charset=\"utf-8\">");
    o.push_str("<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">");
    o.push_str("<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">");
    let _ = write!(
        o,
        "<title>BootHound · {}</title><style>{CSS}</style></head><body>",
        esc(&title)
    );
    let _ = write!(
        o,
        "<h1>BootHound {} · {}</h1><p class=\"muted\">{}</p>",
        env!("CARGO_PKG_VERSION"),
        esc(&title),
        esc(&summary)
    );
    o.push_str(&svg(&links));
    o.push_str(concat!(
        r#"<div class="legend muted"><span style="--c:var(--open)">otwarta ścieżka ataku</span>"#,
        r#"<span style="--c:var(--unknown)">nieznane (to nie OK)</span>"#,
        r#"<span style="--c:var(--closed)">potwierdzone jako zamknięte</span></div>"#
    ));

    for l in &links {
        let _ = write!(
            o,
            r#"<section id="{}" class="{}"><h2>{} — {}</h2><div class="muted">{}</div>"#,
            l.id,
            css(l.state),
            esc(l.label),
            link_word(l.state),
            esc(l.hint)
        );
        if l.paths.is_empty() {
            o.push_str("<p>Żadna ścieżka ataku nie przechodzi przez to ogniwo. Stan wynika z faktów poniżej.</p>");
        }
        for p in &l.paths {
            let sev = match p.severity {
                Severity::Critical => "krytyczna",
                Severity::High => "wysoka",
            };
            let _ = write!(
                o,
                r#"<div class="path"><span class="tag {}">{}</span> <strong>Ścieżka {}: {}</strong> <span class="muted">waga: {sev}</span>"#,
                css(p.state),
                path_word(p.state),
                p.id,
                esc(p.name)
            );
            if !p.why.is_empty() {
                o.push_str("<ul>");
                for w in &p.why {
                    let _ = write!(o, "<li>{}</li>", esc(w));
                }
                o.push_str("</ul>");
            }
            if p.state == State::Open && !p.fix.is_empty() {
                // Komendy naprawy bywają wieloliniowe (heredoc): czyścimy każdą linię osobno,
                // żeby nowa linia nie zamieniła się w dosłowne \x0a.
                let fixes: Vec<String> =
                    p.fix.iter().flat_map(|x| x.split('\n')).map(esc).collect();
                let _ = write!(o, "<div>Naprawa:</div><pre>{}</pre>", fixes.join("\n"));
            }
            o.push_str("</div>");
        }
        o.push_str(r#"<div class="muted">Fakty:</div><ul>"#);
        for r in &l.facts {
            if r.known {
                let _ = write!(o, "<li>✓ {}: {}", esc(r.label), esc(&r.detail));
                if let Some(src) = &r.source {
                    let _ = write!(o, r#" <span class="muted">(źródło: {})</span>"#, esc(src));
                }
                o.push_str("</li>");
            } else {
                let _ = write!(
                    o,
                    r#"<li class="unknown">? {}: nieznane — {}</li>"#,
                    esc(r.label),
                    esc(&r.detail)
                );
            }
        }
        o.push_str("</ul></section>");
    }
    o.push_str("</body></html>\n");
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sys_free_unknown() -> Facts {
        let u = || "test";
        Facts {
            cmdline_now: Fact::unknown(u()),
            cmdline_persistent: Fact::unknown(u()),
            serial_debug_shell: Fact::unknown(u()),
            debug_shell_unit: Fact::unknown(u()),
            grub: Fact::unknown(u()),
            sdboot: Fact::unknown(u()),
            secure_boot: Fact::unknown(u()),
            uki_cmdline: Fact::unknown(u()),
            luks_tpm: Fact::unknown(u()),
            journal_debug_shell: Fact::unknown(u()),
            firmware: Fact::unknown(u()),
        }
    }

    fn path(id: u8, state: State) -> AttackPath {
        AttackPath {
            id,
            name: "test",
            severity: Severity::Critical,
            state,
            why: vec![],
            fix: vec![],
        }
    }

    fn all(states: [State; 6]) -> Vec<AttackPath> {
        states
            .iter()
            .enumerate()
            .map(|(i, s)| path(i as u8 + 1, *s))
            .collect()
    }

    fn states(f: &Facts, p: &[AttackPath]) -> Vec<(&'static str, State)> {
        chain(f, p).iter().map(|l| (l.id, l.state)).collect()
    }

    use State::*;

    #[test]
    fn vm_przed_breaks_bootloader_cmdline_luks() {
        let f = sys_free_unknown();
        let p = all([Closed, Open, Closed, Closed, Open, Closed]);
        assert_eq!(
            states(&f, &p),
            vec![
                ("firmware", Unknown),
                ("bootloader", Open),
                ("cmdline", Open),
                ("initrd", Closed),
                ("luks", Open),
                ("system", Closed),
            ]
        );
        let a = ascii(&f, &p, false);
        assert_eq!(
            a.lines().nth(1).unwrap(),
            "  [Firmware ?]==[Bootloader X]==[Cmdline X]==[Initrd ok]==[LUKS X]==[System ok]"
        );
        assert!(!a.contains('\x1b'));
        assert!(ascii(&f, &p, true).contains("\x1b[1;31m[Bootloader X]"));
    }

    #[test]
    fn unknown_path_is_grey_not_green() {
        let f = sys_free_unknown();
        let p = all([Closed, Closed, Closed, Closed, Unknown, Closed]);
        let s = states(&f, &p);
        assert_eq!(s[4], ("luks", Unknown));
        assert_eq!(s[3], ("initrd", Closed));
        assert!(ascii(&f, &p, false).contains("[Initrd ok]--[LUKS ?]--[System ok]"));
    }

    #[test]
    fn firmware_without_paths_needs_known_facts() {
        let mut f = sys_free_unknown();
        let p = all([Closed; 6]);
        assert_eq!(states(&f, &p)[0], ("firmware", Unknown));
        f.firmware = Fact::known("hasło ustawione".to_string(), "test");
        f.secure_boot = Fact::known(true, "test");
        assert_eq!(states(&f, &p)[0], ("firmware", Closed));
    }

    #[test]
    fn values_read_like_text() {
        let v = serde_json::json!({"n": {"a": [1, 2]}, "state": "unlocked", "why": "brak hasła", "x": null});
        assert_eq!(
            value_text(&v),
            "n: (a: 1; 2), state: unlocked, why: brak hasła"
        );
        assert_eq!(value_text(&serde_json::json!([])), "brak");
    }

    #[test]
    fn html_escapes_and_strips_control_chars() {
        let mut f = sys_free_unknown();
        f.secure_boot = Fact::unknown("<script>alert(1)</script>\u{1b}[31m");
        let mut p = all([Open, Closed, Closed, Closed, Closed, Closed]);
        p[0].why = vec!["x\u{202e}y".into()];
        p[0].fix = vec!["echo '<b>'".into()];
        let h = html(&f, &p, None);
        assert!(!h.contains("<script>"));
        assert!(h.contains("&lt;script&gt;"));
        assert!(!h.contains('\u{1b}'));
        assert!(!h.contains('\u{202e}'));
        assert!(h.contains("echo &#39;&lt;b&gt;&#39;"));
        assert!(h.contains("default-src 'none'"));
    }

    #[test]
    fn html_has_every_link_and_fix_only_for_open() {
        let f = sys_free_unknown();
        let mut p = all([Open, Closed, Closed, Closed, Closed, Closed]);
        p[0].fix = vec![
            "sudo systemctl mask debug-shell.service".into(),
            "cat <<'EOF'\nlinia 2\nEOF".into(),
        ];
        p[1].fix = vec!["nie-pokazuj-mnie".into()];
        let h = html(&f, &p, Some(Path::new("/mnt/obraz")));
        for id in [
            "firmware",
            "bootloader",
            "cmdline",
            "initrd",
            "luks",
            "system",
        ] {
            assert!(h.contains(&format!(r#"<section id="{id}""#)), "{id}");
        }
        assert!(h.contains("systemctl mask"));
        assert!(h.contains("cat &lt;&lt;&#39;EOF&#39;\nlinia 2\nEOF</pre>"));
        assert!(!h.contains("\\x0a"));
        assert!(!h.contains("nie-pokazuj-mnie"));
        assert!(h.contains("obraz /mnt/obraz"));
        assert!(h.contains(r#"class="link open""#));
        assert!(h.contains(r#"class="link unknown""#));
    }
}
