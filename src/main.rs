//! BootHound: czy osoba z dostępem do konsoli albo do linii poleceń jądra
//! może przejąć ten system? Tylko czyta, niczego nie zmienia.

mod fact;
mod facts;
mod paths;
mod report;
mod sys;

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
        None => sys::Sys::live(),
    };

    let facts = facts::collect(&sys);
    let paths = paths::evaluate(&facts);
    print!("{}", report::text(&facts, &paths, sys.root()));

    if paths.iter().all(|p| p.state == paths::State::Closed) {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
