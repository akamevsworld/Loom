use super::numbers::NumberSeparators;

#[derive(Clone, Copy)]
pub(super) enum Plural {
    One,
    BelowTwo,
    Slavic,
}

pub(super) type Forms = &'static [&'static str];

impl Plural {
    pub(super) fn of(language: &str) -> Self {
        match language {
            "fr" | "pt" => Self::BelowTwo,
            "ru" | "uk" => Self::Slavic,
            _ => Self::One,
        }
    }

    pub(super) fn word(self, count: i64, forms: Forms) -> &'static str {
        let form = match (self, count % 100, count % 10) {
            (Self::One, ..) => usize::from(count != 1),
            (Self::BelowTwo, ..) => usize::from(count > 1),
            (Self::Slavic, 11..=14, _) => 2,
            (Self::Slavic, _, 1) => 0,
            (Self::Slavic, _, 2..=4) => 1,
            (Self::Slavic, ..) => 2,
        };
        forms[form.min(forms.len() - 1)]
    }
}

pub(super) fn spoken(name: &str) -> Option<(&str, NumberSeparators)> {
    let numbers = NumberSeparators::named(name)?;
    let language = name.get(..2)?;
    (!name.starts_with("fr_CA") && !name.starts_with("fr-CA")).then_some((language, numbers))
}
