mod bundle;
mod dates;
mod durations;
mod languages;
mod library;
mod names;
mod numbers;
mod plural;
mod relative;
mod sizes;
mod zones;

use dates::{Language, Moment};
use durations::Durations;
use loom_compiler::Builtin;
use loom_runtime::{
    environment::{Answer, FactHost, FormatBatch, Query, cube_root_inputs},
    model::Value,
    session::Input,
    values::{Error, Result, Values},
};
use numbers::{Decimal, NumberSeparators};
use relative::RelativeDates;
use sizes::FileSizes;
use std::{
    env,
    sync::{Arc, OnceLock},
};
use zones::Zone;

const SYMBOL: u8 = Builtin::SymbolAvailable as u8;
const SIZE: u8 = Builtin::ImageSize as u8;
const NUMBER: u8 = Builtin::FormatNumber as u8;
const CURRENCY: u8 = Builtin::FormatCurrency as u8;
const DATE: u8 = Builtin::FormatDate as u8;
const RELATIVE: u8 = Builtin::RelativeDate as u8;
const FILE_SIZE: u8 = Builtin::FormatFileSize as u8;
const DURATION: u8 = Builtin::FormatDuration as u8;
const ISO: u8 = Builtin::DateFormat as u8;
const DAY: u8 = Builtin::DateDayRange as u8;
const PARTS: u8 = Builtin::DateParts as u8;
const SHORT_TIME: u8 = Builtin::ShortTime as u8;
const CLOCK: u8 = Builtin::Uses12HourClock as u8;
const TEMPLATE: u8 = Builtin::DatePattern as u8;
const PERCENT: u8 = Builtin::FormatPercent as u8;
const UNITS: u8 = Builtin::FormatUnits as u8;
const COMPACT: u8 = Builtin::FormatCompactNumber as u8;
const PATTERN: u8 = Builtin::FormatDatePattern as u8;
const OKLCH: u8 = Builtin::Oklch as u8;
const CURRENCY_NAME: u8 = Builtin::CurrencyName as u8;
const MAX_DURATION_SECONDS: f64 = 253_402_300_799.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum English {
    American,
    British,
    World,
}

fn refused<T>() -> Result<T> {
    Err(Error::Unsupported("locale formatter"))
}

fn russian_locale(name: &str) -> bool {
    matches!(
        name,
        "ru" | "ru_RU" | "ru-RU" | "ru_RU.UTF-8" | "ru_RU.utf8"
    )
}

fn field(values: Values<'_>, record: Value, name: &str) -> Result<Value> {
    let Value::Record(id) = record else {
        return Ok(Value::Null);
    };
    let (keys, items) = values.record(id)?;
    for (&key, &item) in keys.iter().zip(items) {
        if values.string(key)? == name {
            return Ok(item);
        }
    }
    Ok(Value::Null)
}

impl English {
    fn named(name: &str) -> Option<Self> {
        match name {
            "en" | "en_US" | "en-US" => Some(Self::American),
            "en_GB" | "en-GB" => Some(Self::British),
            "en_001" | "en-001" => Some(Self::World),
            _ => None,
        }
    }

    fn day_first(self) -> bool {
        self != Self::American
    }

    fn half_day(self) -> bool {
        self != Self::British
    }
}

fn chosen_locale<T>(own: &str, category: &str, named: impl FnOnce(&str) -> T) -> T {
    let read = |name| env::var(name).ok().filter(|value| !value.is_empty());
    if let Some(name) = read(own) {
        return named(&name);
    }
    let setting = ["LC_ALL", category, "LANG"].into_iter().find_map(read);
    let name = match setting.as_deref().and_then(|name| name.split('.').next()) {
        None | Some("C" | "POSIX") if cfg!(target_os = "linux") => "en_001",
        None | Some("C" | "POSIX") => "en_US",
        Some(name) => name,
    };
    named(name)
}

pub(super) struct Formats {
    english: Option<English>,
    document_numbers: Option<NumberSeparators>,
    system_numbers: Option<NumberSeparators>,
    language: Option<Language>,
    durations: Option<Durations>,
    file_sizes: Option<FileSizes>,
    relative_dates: Option<RelativeDates>,
    clock: Option<English>,
    zone: Result<Zone>,
    local: Result<Zone>,
}

impl Formats {
    pub(super) const OPCODES: [u8; 20] = [
        SYMBOL, SIZE, NUMBER, CURRENCY, DATE, RELATIVE, FILE_SIZE, DURATION, ISO, DAY, PARTS,
        SHORT_TIME, CLOCK, TEMPLATE, PERCENT, UNITS, COMPACT, PATTERN, OKLCH, CURRENCY_NAME,
    ];

    pub(super) fn system() -> &'static Arc<Self> {
        static SYSTEM: OnceLock<Arc<Formats>> = OnceLock::new();
        SYSTEM.get_or_init(|| {
            let (english, document_numbers, language, durations, file_sizes, relative_dates) =
                chosen_locale("LOOM_LOCALE", "LC_TIME", |name| {
                    (
                        English::named(name),
                        NumberSeparators::named(name),
                        Language::named(name),
                        Durations::named(name),
                        FileSizes::named(name),
                        RelativeDates::named(name),
                    )
                });
            Arc::new(Self {
                english,
                document_numbers,
                system_numbers: chosen_locale("LOOM_LOCALE", "LC_NUMERIC", NumberSeparators::named),
                language,
                durations,
                file_sizes,
                relative_dates,
                clock: chosen_locale("LOOM_CLOCK_LOCALE", "LC_TIME", English::named),
                zone: Zone::chosen(&["LOOM_TIMEZONE", "TZFILE", "TZ"]),
                local: Zone::chosen(&["TZFILE", "TZ"]),
            })
        })
    }

    fn add(&self, batch: &mut FormatBatch, values: Values<'_>, query: &Query<'_>) -> Result<()> {
        let argument = |at: usize| query.arguments.get(at).copied().unwrap_or(Value::Null);
        let text = |at: usize| match argument(at) {
            Value::String(id) => values.string(id).map(Some),
            _ => Ok(None),
        };
        let english = |at: usize| {
            match text(at)? {
                Some(name) => English::named(name),
                None => self.english,
            }
            .map_or_else(refused, Ok)
        };
        let numbers = |at: usize| {
            match text(at)? {
                Some(name) => NumberSeparators::named(name),
                None => self.document_numbers,
            }
            .map_or_else(refused, Ok)
        };
        let language = |at: usize| {
            match text(at)? {
                Some(name) => Language::named(name),
                None => self.language,
            }
            .map_or_else(refused, Ok)
        };
        let zone = |at: usize| match text(at)? {
            Some(name) => Zone::named(name),
            None => self.zone.clone().map(Some),
        };
        let double = |at: usize| values.double(argument(at)).ok_or(Error::InvalidReference);
        let decimal = |at: usize| match argument(at) {
            Value::Int(value) => Ok(Decimal::from(value)),
            _ => double(at).map(Decimal::from),
        };
        let places = |at: usize| values.integer(argument(at)).map(|n| n.clamp(0, 12) as i32);
        let dated = |zone: Option<Zone>, write: &dyn Fn(&Moment) -> Result<String>| {
            zone.map(|zone| write(&Moment::new(double(0)?, &zone)?))
                .transpose()
        };
        let made = match query.opcode {
            SYMBOL => return batch.push(&[Input::Bool(false)]),
            SIZE => None,
            OKLCH => match cube_root_inputs(values, argument(0)) {
                Ok([l, m, s]) => {
                    let roots = [l, m, s, l.cbrt(), m.cbrt(), s.cbrt()];
                    return batch.push(&roots.map(Input::Double));
                }
                Err(_) => None,
            },
            NUMBER => {
                let separators = numbers(usize::MAX)?;
                Some(decimal(0)?.write_separated(0, places(1).unwrap_or(3), "", "", separators))
            }
            CURRENCY => {
                let code = text(1)?.ok_or(Error::InvalidReference)?;
                Some(decimal(0)?.currency(code, english(usize::MAX)?))
            }
            PERCENT => {
                let separators = numbers(2)?;
                let number = Decimal::from(double(0)? * 100.0);
                let digits = places(1).unwrap_or(0);
                Some(number.write_separated(0, digits, "", separators.percent, separators))
            }
            UNITS => {
                let separators = numbers(usize::MAX)?;
                return batch.push(&[
                    Input::Text(separators.decimal),
                    Input::Text(separators.grouping),
                ]);
            }
            COMPACT => Some(numbers(1)?.decimal.to_owned()),
            CURRENCY_NAME => {
                let code = text(0)?.ok_or(Error::InvalidReference)?;
                let name = names::named("currency", code, english(1)?)?;
                return batch.push(&[name.map_or(Input::Null, Input::Text), Input::Null]);
            }
            FILE_SIZE => {
                let sizes = self.file_sizes.map_or_else(refused, Ok)?;
                let (count, exponent) = numbers::scaled(double(0)?);
                return batch.push(&[
                    Input::Double(count),
                    Input::Int(exponent as i64),
                    Input::Text(&sizes.write(count, exponent)),
                ]);
            }
            DURATION => {
                let durations = self.durations.map_or_else(refused, Ok)?;
                let seconds = double(0)?;
                Some(if text(1)? == Some("full") {
                    if !(0.0..=MAX_DURATION_SECONDS).contains(&seconds) {
                        return batch.push(&[Input::Null]);
                    }
                    durations.full(seconds as i64)
                } else {
                    durations.short(seconds)
                })
            }
            DATE => {
                let language = language(2)?;
                let option = argument(1);
                let named = |value| match value {
                    Value::String(id) => values.string(id).map(Some),
                    _ => Ok(None),
                };
                let mut pattern = None;
                let mut style = named(option)?;
                if let Value::Record(_) = option {
                    pattern = named(field(values, option, "pattern")?)?;
                    style = named(field(values, option, "style")?)?;
                }
                let style = style.unwrap_or("medium");
                let pattern = match pattern {
                    Some(pattern) => pattern.to_owned(),
                    None => language
                        .style(style)
                        .map_or_else(|| language.template(style), Ok)?,
                };
                dated(zone(3)?, &|moment| moment.pattern(&pattern, language))?
            }
            PATTERN => {
                let language = language(2)?;
                let pattern = text(1)?.ok_or(Error::InvalidReference)?;
                dated(zone(3)?, &|moment| moment.pattern(pattern, language))?
            }
            SHORT_TIME => {
                let field = |at, limit| {
                    values
                        .integer(argument(at))
                        .filter(|n| (0..limit).contains(n))
                };
                let (Some(hour), Some(minute)) = (field(0, 24), field(1, 60)) else {
                    return batch.push(&[Input::Null]);
                };
                Some(language(2)?.short_time(hour, minute)?)
            }
            CLOCK => Some(language(0)?.template("j")?),
            TEMPLATE => {
                let template = text(0)?.ok_or(Error::InvalidReference)?;
                Some(language(1)?.template(template)?)
            }
            RELATIVE => {
                let dates = self.relative_dates.map_or_else(refused, Ok)?;
                let zone = self.zone.clone()?;
                Some(dates.write(&dates::relative(double(0)?, double(1)?, &zone)?))
            }
            PARTS => match zone(1)? {
                Some(zone) => {
                    let offset = zone.offset(dates::whole(double(0)?));
                    return batch.push(&[Input::Int(offset)]);
                }
                None => None,
            },
            ISO | DAY => {
                let seconds = values
                    .double(field(values, argument(0), "seconds")?)
                    .ok_or(Error::InvalidReference)?;
                let zone = match text(1)? {
                    Some(name) => Zone::named(name)?,
                    None => Some(Zone::Fixed(0)),
                };
                match zone {
                    Some(zone) if query.opcode == ISO => {
                        Some(Moment::new(seconds, &zone)?.iso(seconds.fract() != 0.0))
                    }
                    Some(zone) => {
                        let at = dates::whole(seconds);
                        dates::checked(at + zone.offset(at) - 86_400)?;
                        let (start, end) = zone.day(at);
                        return batch
                            .push(&[Input::Double(start as f64), Input::Double(end as f64)]);
                    }
                    None => None,
                }
            }
            _ => return Err(Error::InvalidReference),
        };
        batch.push(&[made.as_deref().map_or(Input::Null, Input::Text)])
    }
}

impl FactHost for Formats {
    fn formats(&self, values: Values<'_>, queries: &[Query<'_>]) -> Result<Option<FormatBatch>> {
        let mut batch = FormatBatch::default();
        for query in queries {
            self.add(&mut batch, values, query)?;
        }
        Ok(Some(batch))
    }

    fn resolve(&self, _: Values<'_>, _: &[Query<'_>]) -> Result<Vec<Answer<'_>>> {
        Err(Error::InvalidReference)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Decimal, Durations, FileSizes, Language, NumberSeparators, RelativeDates,
        relative::Distance,
    };

    #[test]
    fn russian_integer_grouping_uses_a_nonbreaking_space() {
        for locale in ["ru", "ru_RU", "ru-RU", "ru_RU.UTF-8", "ru_RU.utf8"] {
            let separators = NumberSeparators::named(locale).unwrap();
            assert_eq!(
                Decimal::from(99_999_i64).write_separated(0, 0, "", "", separators),
                "99\u{a0}999",
                "{locale}"
            );
        }

        let separators = NumberSeparators::named("ru_RU").unwrap();
        assert_eq!(
            Decimal::from(-9_007_199_254_740_993_i64).write_separated(0, 0, "", "", separators),
            "-9\u{a0}007\u{a0}199\u{a0}254\u{a0}740\u{a0}993"
        );
    }

    #[test]
    fn document_number_separators_match_swift() {
        let separators = NumberSeparators::named("ru_RU").unwrap();
        assert_eq!((separators.decimal, separators.grouping), (",", "\u{a0}"));
        assert_eq!(
            Decimal::from(1_234_567.5).write_separated(0, 3, "", "", separators),
            "1\u{a0}234\u{a0}567,5"
        );
        assert_eq!(
            Decimal::from(1_234_567.5).write(0, 3, "", ""),
            "1,234,567.5"
        );
    }

    #[test]
    fn german_number_separators_match_swift() {
        for locale in ["de", "de_DE", "de-DE", "de_DE.UTF-8", "de_DE.utf8"] {
            let separators = NumberSeparators::named(locale).expect(locale);
            assert_eq!((separators.decimal, separators.grouping), (",", "."));
            assert_eq!(
                Decimal::from(99_999_i64).write_separated(0, 0, "", "", separators),
                "99.999",
                "{locale}"
            );
            assert_eq!(
                Decimal::from(1_234_567.5).write_separated(0, 3, "", "", separators),
                "1.234.567,5",
                "{locale}"
            );
        }
        assert!(NumberSeparators::named("de_CH").is_none());
    }

    #[test]
    fn numbers_and_percentages_are_those_of_foundation() {
        for (locale, expected) in [
            ("en_US", ["1,234.5", "12,345,678.25", "-12.3%", "1,250%"]),
            (
                "de_DE",
                ["1.234,5", "12.345.678,25", "-12,3\u{a0}%", "1.250\u{a0}%"],
            ),
            (
                "es_ES",
                ["1234,5", "12.345.678,25", "-12,3\u{a0}%", "1250\u{a0}%"],
            ),
            (
                "fr_FR",
                [
                    "1\u{202f}234,5",
                    "12\u{202f}345\u{202f}678,25",
                    "-12,3\u{a0}%",
                    "1\u{202f}250\u{a0}%",
                ],
            ),
            (
                "hu_HU",
                ["1234,5", "12\u{a0}345\u{a0}678,25", "-12,3%", "1250%"],
            ),
            ("it_IT", ["1234,5", "12.345.678,25", "-12,3%", "1250%"]),
            ("ja_JP", ["1,234.5", "12,345,678.25", "-12.3%", "1,250%"]),
            ("ko_KR", ["1,234.5", "12,345,678.25", "-12.3%", "1,250%"]),
            ("nl_NL", ["1.234,5", "12.345.678,25", "-12,3%", "1.250%"]),
            ("pt_BR", ["1.234,5", "12.345.678,25", "-12,3%", "1.250%"]),
            (
                "ru_RU",
                [
                    "1\u{a0}234,5",
                    "12\u{a0}345\u{a0}678,25",
                    "-12,3\u{a0}%",
                    "1\u{a0}250\u{a0}%",
                ],
            ),
            (
                "uk_UA",
                [
                    "1\u{a0}234,5",
                    "12\u{a0}345\u{a0}678,25",
                    "-12,3%",
                    "1\u{a0}250%",
                ],
            ),
            ("zh_CN", ["1,234.5", "12,345,678.25", "-12.3%", "1,250%"]),
        ] {
            let separators = NumberSeparators::named(locale).expect(locale);
            let write = |number: f64, digits, after| {
                Decimal::from(number).write_separated(0, digits, "", after, separators)
            };
            let made = [
                write(1_234.5, 3, ""),
                write(12_345_678.25, 3, ""),
                write(-12.34, 1, separators.percent),
                write(1_250.0, 0, separators.percent),
            ];
            assert_eq!(made, expected, "{locale}");
        }
    }

    #[test]
    fn decimal_grouping_honors_the_selected_locale() {
        for (locale, grouping, grouped_thousand) in [
            ("es_ES", ".", "1000"),
            ("it_IT", ".", "1000"),
            ("nl_NL", ".", "1.000"),
            ("pt_BR", ".", "1.000"),
            ("uk_UA", "\u{a0}", "1\u{a0}000"),
        ] {
            let (language, region) = locale.split_once('_').expect(locale);
            for name in [
                language.to_owned(),
                locale.to_owned(),
                format!("{language}-{region}"),
                format!("{locale}.UTF-8"),
                format!("{locale}.utf8"),
            ] {
                let separators = NumberSeparators::named(&name).expect(&name);
                assert_eq!((separators.decimal, separators.grouping), (",", grouping));
                assert_eq!(
                    Decimal::from(1_000_i64).write_separated(0, 0, "", "", separators),
                    grouped_thousand,
                    "{name}"
                );
                assert_eq!(
                    Decimal::from(-1_000.025).write_separated(0, 3, "", "", separators),
                    format!("-{grouped_thousand},025"),
                    "{name}"
                );
                assert_eq!(
                    Decimal::from(9_999.9999).write_separated(0, 3, "", "", separators),
                    format!("10{grouping}000"),
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn short_time_uses_padded_twenty_four_hour_labels_in_russian() {
        let russian = Language::named("ru_RU").unwrap();
        for (hour, minute, expected) in [
            (0, 0, "00:00"),
            (9, 5, "09:05"),
            (12, 0, "12:00"),
            (23, 59, "23:59"),
        ] {
            assert_eq!(russian.short_time(hour, minute).unwrap(), expected);
        }
        let english = Language::named("en_US").unwrap();
        assert_eq!(english.short_time(9, 5).unwrap(), "9:05\u{202f}AM");
    }

    #[test]
    fn full_duration_matches_russian_word_forms_and_separators() {
        let russian = Durations::named("ru_RU").unwrap();
        for (seconds, expected) in [
            (0, "0 секунд"),
            (12, "12 секунд"),
            (21, "21 секунда"),
            (22, "22 секунды"),
            (61, "1 минута 1 секунда"),
            (3_661, "1 час, 1 минута, 1 секунда"),
            (3_600_001, "1\u{a0}000 часов 1 секунда"),
        ] {
            assert_eq!(russian.full(seconds), expected);
        }
        assert_eq!(
            Durations::named("en_US").unwrap().full(61),
            "1 minute, 1 second"
        );
    }

    #[test]
    fn durations_are_those_of_foundation() {
        for (name, short, full, day, long) in [
            (
                "en_US",
                "2m 2s",
                "2 minutes, 2 seconds",
                "1d 1h",
                "5 hours, 5 minutes, 5 seconds",
            ),
            (
                "ru_RU",
                "2 мин 2 с",
                "2 минуты 2 секунды",
                "1 д. 1 ч",
                "5 часов, 5 минут, 5 секунд",
            ),
            (
                "uk_UA",
                "2\u{202f}хв 2\u{202f}с",
                "2 хвилини і 2 секунди",
                "1\u{202f}д 1\u{202f}г",
                "5 годин, 5 хвилин і 5 секунд",
            ),
            (
                "de_DE",
                "2min 2s",
                "2 Minuten und 2 Sekunden",
                "1d 1h",
                "5 Stunden, 5 Minuten und 5 Sekunden",
            ),
            (
                "es_ES",
                "2 min 2 s",
                "2 minutos y 2 segundos",
                "1 d 1 h",
                "5 horas, 5 minutos y 5 segundos",
            ),
            (
                "fr_FR",
                "2min 2s",
                "2 minutes et 2\u{a0}secondes",
                "1j 1h",
                "5\u{a0}heures, 5 minutes et 5\u{a0}secondes",
            ),
            (
                "hu_HU",
                "2 p 2 mp",
                "2 perc és 2 másodperc",
                "1 nap 1 ó",
                "5 óra, 5 perc és 5 másodperc",
            ),
            (
                "it_IT",
                "2 min 2 s",
                "2 minuti e 2 secondi",
                "1 g 1 h",
                "5 ore, 5 minuti e 5 secondi",
            ),
            (
                "nl_NL",
                "2 m, 2 s",
                "2 minuten en 2 seconden",
                "1 d, 1 u",
                "5 uur, 5 minuten en 5 seconden",
            ),
            (
                "pt_BR",
                "2min 2s",
                "2 minutos e 2 segundos",
                "1 dia 1h",
                "5 horas, 5 minutos e 5 segundos",
            ),
            ("ja_JP", "2分2秒", "2分 2秒", "1日1時間", "5時間 5分 5秒"),
            ("ko_KR", "2분 2초", "2분 2초", "1일 1시간", "5시간 5분 5초"),
            (
                "zh_CN",
                "2分钟2秒",
                "2分钟2秒钟",
                "1天1小时",
                "5小时5分钟5秒钟",
            ),
        ] {
            let durations = Durations::named(name).unwrap();
            assert_eq!(durations.short(122.0), short);
            assert_eq!(durations.full(122), full);
            assert_eq!(durations.short(90_000.0), day);
            assert_eq!(durations.full(18_305), long);
        }
        let french = Durations::named("fr_FR").unwrap();
        assert_eq!(french.full(0), "0\u{a0}seconde");
        assert_eq!(
            french.full(3_600_001),
            "1\u{202f}000\u{a0}heures et 1\u{a0}seconde"
        );
        assert_eq!(french.short(86_399.0), "1j");
    }

    #[test]
    fn file_sizes_and_relative_dates_are_those_of_foundation() {
        for (name, sizes, dates) in [
            (
                "en_US",
                ["1 byte", "122 bytes", "2.5 GB"],
                ["in 1 year", "3 days ago", "25 minutes ago"],
            ),
            (
                "ru_RU",
                ["1 байт", "122 байта", "2,5 ГБ"],
                ["через 1 год", "3 дня назад", "25 минут назад"],
            ),
            (
                "uk_UA",
                ["1 байт", "122 байти", "2,5 ГБ"],
                ["через 1 рік", "3 дні тому", "25 хвилин тому"],
            ),
            (
                "de_DE",
                ["1\u{a0}Byte", "122 Byte", "2,5\u{a0}GB"],
                ["in 1 Jahr", "vor 3 Tagen", "vor 25 Minuten"],
            ),
            (
                "es_ES",
                ["1 byte", "122 bytes", "2,5 GB"],
                ["dentro de 1 año", "hace 3 días", "hace 25 minutos"],
            ),
            (
                "fr_FR",
                ["1\u{a0}octet", "122\u{a0}octets", "2,5\u{202f}Go"],
                ["dans 1 an", "il y a 3 jours", "il y a 25 minutes"],
            ),
            (
                "hu_HU",
                ["1 bájt", "122 bájt", "2,5 GB"],
                ["1 év múlva", "3 nappal ezelőtt", "25 perccel ezelőtt"],
            ),
            (
                "it_IT",
                ["1 byte", "122 byte", "2,5 GB"],
                ["tra 1 anno", "3 giorni fa", "25 minuti fa"],
            ),
            (
                "nl_NL",
                ["1 byte", "122 byte", "2,5 GB"],
                ["over 1 jaar", "3 dagen geleden", "25 minuten geleden"],
            ),
            (
                "pt_BR",
                ["1 byte", "122 bytes", "2,5 GB"],
                ["em 1 ano", "há 3 dias", "há 25 minutos"],
            ),
            (
                "ja_JP",
                ["1バイト", "122バイト", "2.5 GB"],
                ["1 年後", "3 日前", "25 分前"],
            ),
            (
                "ko_KR",
                ["1바이트", "122바이트", "2.5GB"],
                ["1년 후", "3일 전", "25분 전"],
            ),
            (
                "zh_CN",
                ["1字节", "122字节", "2.5 GB"],
                ["1年后", "3天前", "25分钟前"],
            ),
        ] {
            let writer = FileSizes::named(name).unwrap();
            let written =
                [(1.0, 0), (122.0, 0), (2.5, 3)].map(|(count, at)| writer.write(count, at));
            assert_eq!(written, sizes);
            let writer = RelativeDates::named(name).unwrap();
            let written = [(1, 0, true), (3, 3, false), (25, 5, false)]
                .map(|(count, unit, ahead)| writer.write(&Distance { count, unit, ahead }));
            assert_eq!(written, dates);
        }
    }
}
