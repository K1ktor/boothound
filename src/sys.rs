//! Dostęp do systemu: pliki (z opcjonalnym --root) i polecenia (tylko na żywym systemie).
//! Wszystko tylko do odczytu.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug)]
pub enum ReadErr {
    NotFound,
    Denied,
    Other(String),
}

impl ReadErr {
    pub fn describe(&self, path: &str) -> String {
        match self {
            ReadErr::NotFound => format!("brak pliku {path}"),
            ReadErr::Denied => format!("brak uprawnień do odczytu {path} (wymaga roota)"),
            ReadErr::Other(e) => format!("błąd odczytu {path}: {e}"),
        }
    }
}

fn map_err(e: std::io::Error) -> ReadErr {
    match e.kind() {
        ErrorKind::NotFound => ReadErr::NotFound,
        ErrorKind::PermissionDenied => ReadErr::Denied,
        _ => ReadErr::Other(e.to_string()),
    }
}

pub struct Sys {
    root: Option<PathBuf>,
}

impl Sys {
    pub fn live() -> Self {
        Sys { root: None }
    }

    pub fn with_root(root: PathBuf) -> Self {
        Sys { root: Some(root) }
    }

    pub fn is_live(&self) -> bool {
        self.root.is_none()
    }

    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    /// Ścieżka logiczna (np. `/etc/default/grub`) -> ścieżka na dysku.
    /// W trybie --root dowiązania symboliczne na ostatnim elemencie są
    /// rozwiązywane wewnątrz katalogu obrazu, żeby nie czytać plików hosta.
    pub fn resolve(&self, logical: &str) -> PathBuf {
        let Some(root) = &self.root else {
            return PathBuf::from(logical);
        };
        let mut cur = logical.to_string();
        for _ in 0..8 {
            let p = root.join(cur.trim_start_matches('/'));
            match std::fs::read_link(&p) {
                Ok(target) => {
                    let t = target.to_string_lossy().to_string();
                    cur = if t.starts_with('/') {
                        t
                    } else {
                        let parent = Path::new(&cur).parent().unwrap_or(Path::new("/"));
                        parent.join(t).to_string_lossy().to_string()
                    };
                }
                Err(_) => return p,
            }
        }
        root.join(cur.trim_start_matches('/'))
    }

    pub fn read_bytes(&self, logical: &str) -> Result<Vec<u8>, ReadErr> {
        std::fs::read(self.resolve(logical)).map_err(map_err)
    }

    pub fn read(&self, logical: &str) -> Result<String, ReadErr> {
        self.read_bytes(logical)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    pub fn exists(&self, logical: &str) -> bool {
        self.resolve(logical).exists()
    }

    /// Cel dowiązania (bez podążania za nim), np. do wykrycia maski -> /dev/null.
    pub fn link_target(&self, logical: &str) -> Option<String> {
        let p = match &self.root {
            Some(r) => r.join(logical.trim_start_matches('/')),
            None => PathBuf::from(logical),
        };
        std::fs::read_link(p)
            .ok()
            .map(|t| t.to_string_lossy().into_owned())
    }

    /// Nazwy plików w katalogu (logicznym), posortowane.
    pub fn list_dir(&self, logical: &str) -> Result<Vec<String>, ReadErr> {
        let mut out: Vec<String> = std::fs::read_dir(self.resolve(logical))
            .map_err(map_err)?
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        out.sort();
        Ok(out)
    }

    /// Uruchamia polecenie tylko na żywym systemie. Zwraca stdout (przycięte).
    pub fn run(&self, cmd: &str, args: &[&str]) -> Result<String, String> {
        if !self.is_live() {
            return Err("tryb --root: polecenie dotyczy działającego systemu, nie obrazu".into());
        }
        let out = Command::new(cmd)
            .args(args)
            .output()
            .map_err(|e| format!("nie da się uruchomić {cmd}: {e}"))?;
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if stdout.is_empty() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("{cmd} {}: brak wyniku ({stderr})", args.join(" ")));
        }
        Ok(stdout)
    }
}
