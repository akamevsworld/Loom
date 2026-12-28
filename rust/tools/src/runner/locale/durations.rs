use super::numbers::{Decimal, NumberSeparators};

#[derive(Clone, Copy)]
enum Plural {
    One,
    BelowTwo,
    Slavic,
}

impl Plural {
    fn form(self, count: i64) -> usize {
        match (self, count % 100, count % 10) {
            (Self::One, ..) => usize::from(count != 1),
            (Self::BelowTwo, ..) => usize::from(count > 1),
            (Self::Slavic, 11..=14, _) => 2,
            (Self::Slavic, _, 1) => 0,
            (Self::Slavic, _, 2..=4) => 1,
            (Self::Slavic, ..) => 2,
        }
    }
}

type Units<const N: usize> = [&'static [&'static str]; N];

#[derive(Clone, Copy)]
pub(super) struct Durations {
    numbers: NumberSeparators,
    plural: Plural,
    full: Units<3>,
    comma: &'static str,
    last: &'static str,
    pair: &'static str,
    short: Units<4>,
    gap: &'static str,
}

impl Durations {
    pub(super) fn named(name: &str) -> Option<Self> {
        let numbers = NumberSeparators::named(name)?;
        let english = Self {
            numbers,
            plural: Plural::One,
            full: [
                &[" hour", " hours"],
                &[" minute", " minutes"],
                &[" second", " seconds"],
            ],
            comma: ", ",
            last: ", ",
            pair: ", ",
            short: [&["d"], &["h"], &["m"], &["s"]],
            gap: " ",
        };
        Some(match name.get(..2)? {
            "de" => Self {
                full: [
                    &[" Stunde", " Stunden"],
                    &[" Minute", " Minuten"],
                    &[" Sekunde", " Sekunden"],
                ],
                last: " und ",
                pair: " und ",
                short: [&["d"], &["h"], &["min"], &["s"]],
                ..english
            },
            "es" => Self {
                full: [
                    &[" hora", " horas"],
                    &[" minuto", " minutos"],
                    &[" segundo", " segundos"],
                ],
                last: " y ",
                pair: " y ",
                short: [&[" d"], &[" h"], &[" min"], &[" s"]],
                ..english
            },
            "fr" => Self {
                plural: Plural::BelowTwo,
                full: [
                    &["\u{a0}heure", "\u{a0}heures"],
                    &[" minute", " minutes"],
                    &["\u{a0}seconde", "\u{a0}secondes"],
                ],
                last: " et ",
                pair: " et ",
                short: [&["j"], &["h"], &["min"], &["s"]],
                ..english
            },
            "hu" => Self {
                full: [&[" óra"], &[" perc"], &[" másodperc"]],
                last: " és ",
                pair: " és ",
                short: [&[" nap"], &[" ó"], &[" p"], &[" mp"]],
                ..english
            },
            "it" => Self {
                full: [
                    &[" ora", " ore"],
                    &[" minuto", " minuti"],
                    &[" secondo", " secondi"],
                ],
                last: " e ",
                pair: " e ",
                short: [&[" g"], &[" h"], &[" min"], &[" s"]],
                ..english
            },
            "ja" => Self {
                full: [&["時間"], &["分"], &["秒"]],
                comma: " ",
                last: " ",
                pair: " ",
                short: [&["日"], &["時間"], &["分"], &["秒"]],
                gap: "",
                ..english
            },
            "ko" => Self {
                full: [&["시간"], &["분"], &["초"]],
                comma: " ",
                last: " ",
                pair: " ",
                short: [&["일"], &["시간"], &["분"], &["초"]],
                ..english
            },
            "nl" => Self {
                full: [
                    &[" uur"],
                    &[" minuut", " minuten"],
                    &[" seconde", " seconden"],
                ],
                last: " en ",
                pair: " en ",
                short: [&[" d"], &[" u"], &[" m"], &[" s"]],
                gap: ", ",
                ..english
            },
            "pt" => Self {
                plural: Plural::BelowTwo,
                full: [
                    &[" hora", " horas"],
                    &[" minuto", " minutos"],
                    &[" segundo", " segundos"],
                ],
                last: " e ",
                pair: " e ",
                short: [&[" dia", " dias"], &["h"], &["min"], &["s"]],
                ..english
            },
            "ru" => Self {
                plural: Plural::Slavic,
                full: [
                    &[" час", " часа", " часов"],
                    &[" минута", " минуты", " минут"],
                    &[" секунда", " секунды", " секунд"],
                ],
                pair: " ",
                short: [&[" д."], &[" ч"], &[" мин"], &[" с"]],
                ..english
            },
            "uk" => Self {
                plural: Plural::Slavic,
                full: [
                    &[" година", " години", " годин"],
                    &[" хвилина", " хвилини", " хвилин"],
                    &[" секунда", " секунди", " секунд"],
                ],
                last: " і ",
                pair: " і ",
                short: [
                    &["\u{202f}д"],
                    &["\u{202f}г"],
                    &["\u{202f}хв"],
                    &["\u{202f}с"],
                ],
                ..english
            },
            "zh" => Self {
                full: [&["小时"], &["分钟"], &["秒钟"]],
                comma: "",
                last: "",
                pair: "",
                short: [&["天"], &["小时"], &["分钟"], &["秒"]],
                gap: "",
                ..english
            },
            _ => english,
        })
    }

    fn parts<const N: usize>(
        &self,
        mut rest: i64,
        lengths: [i64; N],
        units: Units<N>,
    ) -> Vec<String> {
        let mut parts = Vec::new();
        for (length, forms) in lengths.into_iter().zip(units) {
            if rest >= length || length == 1 && parts.is_empty() {
                let count = rest / length;
                let unit = forms[self.plural.form(count).min(forms.len() - 1)];
                parts.push(Decimal::from(count).write_separated(0, 0, "", unit, self.numbers));
            }
            rest %= length;
        }
        parts
    }

    pub(super) fn full(&self, seconds: i64) -> String {
        let mut parts = self.parts(seconds, [3_600, 60, 1], self.full);
        let last = parts.pop().unwrap_or_default();
        match parts.len() {
            0 => last,
            1 => parts.concat() + self.pair + &last,
            _ => parts.join(self.comma) + self.last + &last,
        }
    }

    pub(super) fn short(&self, seconds: f64) -> String {
        const LENGTHS: [i64; 4] = [86_400, 3_600, 60, 1];
        let total = seconds as i64;
        let mut rest = total;
        let smallest = LENGTHS
            .into_iter()
            .filter(|length| {
                let shown = rest >= *length;
                rest %= length;
                shown
            })
            .take(2)
            .last()
            .unwrap_or(1);
        let rounded = (total + smallest / 2) / smallest * smallest;
        self.parts(rounded, LENGTHS, self.short).join(self.gap)
    }
}
