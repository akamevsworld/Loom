use super::{
    numbers::{Decimal, NumberSeparators},
    plural::{Forms, Plural},
};

#[derive(Clone, Copy)]
pub(super) struct FileSizes {
    numbers: NumberSeparators,
    plural: Plural,
    bytes: Forms,
    units: [&'static str; 5],
}

impl FileSizes {
    pub(super) fn named(name: &str) -> Option<Self> {
        let numbers = NumberSeparators::named(name)?;
        let language = name.get(..2)?;
        let bytes: Forms = match language {
            "de" => &["\u{a0}Byte", " Byte"],
            "fr" => &["\u{a0}octet", "\u{a0}octets"],
            "hu" => &[" bájt"],
            "it" | "nl" => &[" byte"],
            "ja" => &["バイト"],
            "ko" => &["바이트"],
            "ru" => &[" байт", " байта", " байт"],
            "uk" => &[" байт", " байти", " байтів"],
            "zh" => &["字节"],
            _ => &[" byte", " bytes"],
        };
        let units = match language {
            "de" => [" kB", " MB", "\u{a0}GB", " TB", " PB"],
            "fr" => [
                "\u{202f}ko",
                "\u{202f}Mo",
                "\u{202f}Go",
                "\u{202f}To",
                "\u{202f}Po",
            ],
            "ko" => ["kB", "MB", "GB", "TB", "PB"],
            "ru" | "uk" => [" кБ", " МБ", " ГБ", " ТБ", " ПБ"],
            _ => [" kB", " MB", " GB", " TB", " PB"],
        };
        Some(Self {
            numbers,
            plural: Plural::of(language),
            bytes,
            units,
        })
    }

    pub(super) fn write(&self, count: f64, exponent: usize) -> String {
        let unit = match exponent.checked_sub(1) {
            Some(unit) => self.units[unit.min(4)],
            None => self.plural.word(count.round() as i64, self.bytes),
        };
        Decimal::from(count).write_separated(0, 1, "", unit, self.numbers)
    }
}
