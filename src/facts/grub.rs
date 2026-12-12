//! Hasło GRUB: `set superusers=` + `password_pbkdf2` w grub.cfg
//! (albo GRUB2_PASSWORD w user.cfg, jak w Fedorze/RHEL).

use serde::Serialize;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GrubCfg {
    pub superusers: Option<String>,
    pub pbkdf2_users: Vec<String>,
    pub plain_users: Vec<String>,
    /// `password_pbkdf2 root ${GRUB2_PASSWORD}`: hasło zależy od user.cfg.
    pub uses_user_cfg: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum GrubState {
    NotUsed,
    Locked { how: String },
    Unlocked { why: String },
}

fn unquote(s: &str) -> &str {
    let s = s.trim();
    s.strip_prefix('"')
        .and_then(|x| x.strip_suffix('"'))
        .or_else(|| s.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')))
        .unwrap_or(s)
}

pub fn parse_grub_cfg(s: &str) -> GrubCfg {
    let mut cfg = GrubCfg::default();
    for line in s.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let mut words = line.split_whitespace();
        match words.next() {
            Some("set") => {
                let rest = line["set".len()..].trim();
                if let Some(v) = rest.strip_prefix("superusers=") {
                    let v = unquote(v).trim();
                    if !v.is_empty() {
                        cfg.superusers = Some(v.to_string());
                    }
                }
            }
            Some("password_pbkdf2") => {
                if let (Some(user), Some(hash)) = (words.next(), words.next()) {
                    if hash.contains("GRUB2_PASSWORD") {
                        cfg.uses_user_cfg = true;
                    }
                    cfg.pbkdf2_users.push(user.to_string());
                }
            }
            Some("password") => {
                if let Some(user) = words.next() {
                    cfg.plain_users.push(user.to_string());
                }
            }
            _ => {}
        }
    }
    cfg
}

/// user.cfg z `GRUB2_PASSWORD=grub.pbkdf2...`.
pub fn user_cfg_has_password(s: &str) -> bool {
    s.lines()
        .filter_map(|l| l.trim().strip_prefix("GRUB2_PASSWORD="))
        .any(|v| unquote(v).starts_with("grub.pbkdf2."))
}

/// Ocena: czy edycja wpisów wymaga hasła. `user_cfg`: zawartość user.cfg, jeśli istnieje.
pub fn evaluate(cfg: &GrubCfg, user_cfg: Option<&str>) -> GrubState {
    let Some(su) = &cfg.superusers else {
        return GrubState::Unlocked {
            why: "brak `set superusers=` w grub.cfg".into(),
        };
    };
    let sus: Vec<&str> = su
        .split([' ', ',', ';', '|'])
        .filter(|x| !x.is_empty())
        .collect();
    let has_pw = |u: &str| {
        let pb = cfg.pbkdf2_users.iter().any(|p| p == u);
        let plain = cfg.plain_users.iter().any(|p| p == u);
        (pb, plain)
    };
    for u in &sus {
        let (pb, plain) = has_pw(u);
        if pb {
            if cfg.uses_user_cfg {
                if user_cfg.is_some_and(user_cfg_has_password) {
                    return GrubState::Locked {
                        how: format!("superuser {u}, hasło pbkdf2 w user.cfg (GRUB2_PASSWORD)"),
                    };
                }
                continue;
            }
            return GrubState::Locked {
                how: format!("superuser {u}, password_pbkdf2"),
            };
        }
        if plain {
            return GrubState::Locked {
                how: format!("superuser {u}, hasło jawnym tekstem (lepiej password_pbkdf2)"),
            };
        }
    }
    GrubState::Unlocked {
        why: format!("superusers={su}, ale żaden z nich nie ma ustawionego hasła"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fx(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/tests/fixtures/grub/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn no_password() {
        let cfg = parse_grub_cfg(&fx("grub_nopass.cfg"));
        assert!(matches!(evaluate(&cfg, None), GrubState::Unlocked { .. }));
    }

    #[test]
    fn pbkdf2_password() {
        let cfg = parse_grub_cfg(&fx("grub_pbkdf2.cfg"));
        assert_eq!(cfg.superusers.as_deref(), Some("admin"));
        assert!(matches!(evaluate(&cfg, None), GrubState::Locked { .. }));
    }

    #[test]
    fn fedora_user_cfg() {
        let cfg = parse_grub_cfg(&fx("grub_fedora.cfg"));
        assert!(cfg.uses_user_cfg);
        assert!(matches!(evaluate(&cfg, None), GrubState::Unlocked { .. }));
        let user = fx("user.cfg");
        assert!(matches!(
            evaluate(&cfg, Some(&user)),
            GrubState::Locked { .. }
        ));
    }
}
