//! BootHound: czy osoba z dostępem do konsoli albo do linii poleceń jądra
//! może przejąć ten system? Tylko czyta, niczego nie zmienia.

mod fact;
mod facts;
mod paths;
mod report;
mod sys;
mod viz;

use clap::Parser;
use std::path::PathBuf;
use std::process::ExitCode;

/// Audyt łańcucha rozruchu pod kątem ataku z konsoli (evil maid, BMC, złoty obraz).
///
/// Kod wyjścia: 0 gdy wszystkie ścieżki ataku są potwierdzone jako zamknięte,
/// 1 gdy któraś jest otwarta albo nieznana, 2 przy błędnym użyciu.
#[derive(Parser, Debug)]
#[command(name = "boothound", version)]
struct Cli {
    /// Czytaj pliki z zamontowanego obrazu VM lub szablonu zamiast z działającego systemu.
    #[arg(long, value_name = "KATALOG")]
    root: Option<PathBuf>,

    /// Zapisz samodzielny raport HTML z rysunkiem łańcucha rozruchu (jedyny zapis, o który prosisz sam).
    #[arg(long, value_name = "PLIK")]
    html: Option<PathBuf>,

    /// Wypisz raport jako JSON (kontrakt maszynowy, pole "schema": 1).
    #[arg(long)]
    json: bool,

    /// Pozwól na sudo do konkretnych odczytów wymagających roota (nagłówek LUKS).
    /// Przed każdym boothound wypisze na stderr, co czyta i po co. Bez tej flagi
    /// takie fakty są nieznane.
    #[arg(long)]
    sudo: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let sys = match &cli.root {
        Some(r) if !r.is_dir() => {
            eprintln!(
                "boothound: --root {}: to nie jest katalog",
                report::clean(&r.display().to_string())
            );
            return ExitCode::from(2);
        }
        Some(r) => sys::Sys::with_root(r.clone()),
        None => sys::Sys::live().with_sudo(cli.sudo),
    };

    let facts = facts::collect(&sys);
    let paths = paths::evaluate(&facts);
    if let Some(out) = &cli.html
        && let Err(e) = std::fs::write(out, viz::html(&facts, &paths, sys.root()))
    {
        eprintln!(
            "boothound: --html {}: {e}",
            report::clean(&out.display().to_string())
        );
        return ExitCode::from(2);
    }

    if cli.json {
        let host = hostname(&sys);
        let v = report::json(&facts, &paths, sys.root(), host.as_deref());
        println!("{}", serde_json::to_string_pretty(&v).expect("JSON"));
    } else {
        print!("{}", report::text(&facts, &paths, sys.root()));
        let color = std::io::IsTerminal::is_terminal(&std::io::stdout())
            && std::env::var_os("NO_COLOR").is_none();
        print!("\n{}", viz::ascii(&facts, &paths, color));
    }
    ExitCode::from(paths::exit_code(&paths))
}

/// Nazwa hosta: na żywo z jądra, w obrazie z /etc/hostname.
fn hostname(sys: &sys::Sys) -> Option<String> {
    let path = if sys.is_live() {
        "/proc/sys/kernel/hostname"
    } else {
        "/etc/hostname"
    };
    sys.read(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}
