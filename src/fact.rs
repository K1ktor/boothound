//! Fakt: wartość ze źródłem albo „nieznany” z powodem.
//! Logika trójwartościowa (Kleene) dla warunków ścieżek ataku.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Fact<T> {
    Known { value: T, source: String },
    Unknown { reason: String },
}

impl<T> Fact<T> {
    pub fn known(value: T, source: impl Into<String>) -> Self {
        Fact::Known {
            value,
            source: source.into(),
        }
    }
    pub fn unknown(reason: impl Into<String>) -> Self {
        Fact::Unknown {
            reason: reason.into(),
        }
    }
    pub fn value(&self) -> Option<&T> {
        match self {
            Fact::Known { value, .. } => Some(value),
            Fact::Unknown { .. } => None,
        }
    }
    pub fn is_known(&self) -> bool {
        matches!(self, Fact::Known { .. })
    }
    /// Warunek na fakcie: `None`, gdy fakt jest nieznany.
    pub fn test(&self, f: impl FnOnce(&T) -> bool) -> Tri {
        self.value().map(f)
    }
}

/// Wartość logiczna z trzecim stanem „nieznane” (`None`).
pub type Tri = Option<bool>;

pub fn and(a: Tri, b: Tri) -> Tri {
    match (a, b) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        (Some(true), Some(true)) => Some(true),
        _ => None,
    }
}

pub fn or(a: Tri, b: Tri) -> Tri {
    match (a, b) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (Some(false), Some(false)) => Some(false),
        _ => None,
    }
}

pub fn not(a: Tri) -> Tri {
    a.map(|v| !v)
}

pub fn any(items: impl IntoIterator<Item = Tri>) -> Tri {
    items.into_iter().fold(Some(false), or)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kleene_known_fact_decides_alone() {
        assert_eq!(and(Some(false), None), Some(false));
        assert_eq!(or(Some(true), None), Some(true));
        assert_eq!(and(Some(true), None), None);
        assert_eq!(or(Some(false), None), None);
        assert_eq!(not(None), None);
        assert_eq!(any([]), Some(false));
        assert_eq!(any([Some(false), None]), None);
    }
}
