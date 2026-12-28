//! Language of the texts shown to the person.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Pt,
}

impl Lang {
    /// Follows the usual order of the locale variables. Anything but Portuguese is English.
    pub fn from_env() -> Self {
        Self::choose(|name| std::env::var(name).ok())
    }

    fn choose(get: impl Fn(&str) -> Option<String>) -> Self {
        let value = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(|name| get(name).filter(|value| !value.is_empty()));
        match value {
            Some(value) if value.to_lowercase().starts_with("pt") => Self::Pt,
            _ => Self::En,
        }
    }

    pub fn pick<T>(self, en: T, pt: T) -> T {
        match self {
            Self::En => en,
            Self::Pt => pt,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lang(values: &[(&str, &str)]) -> Lang {
        let find = |name: &str| values.iter().find(|(n, _)| *n == name);
        Lang::choose(|name| find(name).map(|(_, value)| (*value).to_owned()))
    }

    #[test]
    fn follows_the_system_language() {
        assert_eq!(lang(&[("LANG", "pt_BR.UTF-8")]), Lang::Pt);
        assert_eq!(lang(&[("LANG", "de_DE.UTF-8")]), Lang::En);
        assert_eq!(lang(&[]), Lang::En);
        assert_eq!(lang(&[("LC_ALL", "C"), ("LANG", "pt_BR.UTF-8")]), Lang::En);
        assert_eq!(lang(&[("LC_ALL", ""), ("LANG", "pt_PT")]), Lang::Pt);
    }
}
