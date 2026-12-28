use super::{
    numbers::{Decimal, NumberSeparators},
    plural::{Forms, Plural},
};

pub(super) struct Distance {
    pub(super) count: i64,
    pub(super) unit: usize,
    pub(super) ahead: bool,
}

#[derive(Clone, Copy)]
pub(super) struct RelativeDates {
    numbers: NumberSeparators,
    plural: Plural,
    ahead: (&'static str, &'static str),
    ago: (&'static str, &'static str),
    units: [Forms; 7],
    past: Option<[Forms; 7]>,
}

impl RelativeDates {
    pub(super) fn named(name: &str) -> Option<Self> {
        let numbers = NumberSeparators::named(name)?;
        let language = name.get(..2)?;
        let (ahead, ago, units): (_, _, [Forms; 7]) = match language {
            "de" => (
                ("in ", ""),
                ("vor ", ""),
                [
                    &[" Jahr", " Jahren"],
                    &[" Monat", " Monaten"],
                    &[" Woche", " Wochen"],
                    &[" Tag", " Tagen"],
                    &[" Stunde", " Stunden"],
                    &[" Minute", " Minuten"],
                    &[" Sekunde", " Sekunden"],
                ],
            ),
            "es" => (
                ("dentro de ", ""),
                ("hace ", ""),
                [
                    &[" año", " años"],
                    &[" mes", " meses"],
                    &[" semana", " semanas"],
                    &[" día", " días"],
                    &[" hora", " horas"],
                    &[" minuto", " minutos"],
                    &[" segundo", " segundos"],
                ],
            ),
            "fr" => (
                ("dans ", ""),
                ("il y a ", ""),
                [
                    &[" an", " ans"],
                    &[" mois"],
                    &[" semaine", " semaines"],
                    &[" jour", " jours"],
                    &[" heure", " heures"],
                    &[" minute", " minutes"],
                    &[" seconde", " secondes"],
                ],
            ),
            "hu" => (
                ("", " múlva"),
                ("", " ezelőtt"),
                [
                    &[" év"],
                    &[" hónap"],
                    &[" hét"],
                    &[" nap"],
                    &[" óra"],
                    &[" perc"],
                    &[" másodperc"],
                ],
            ),
            "it" => (
                ("tra ", ""),
                ("", " fa"),
                [
                    &[" anno", " anni"],
                    &[" mese", " mesi"],
                    &[" settimana", " settimane"],
                    &[" giorno", " giorni"],
                    &[" ora", " ore"],
                    &[" minuto", " minuti"],
                    &[" secondo", " secondi"],
                ],
            ),
            "ja" => (
                ("", "後"),
                ("", "前"),
                [
                    &[" 年"],
                    &[" か月"],
                    &[" 週間"],
                    &[" 日"],
                    &[" 時間"],
                    &[" 分"],
                    &[" 秒"],
                ],
            ),
            "ko" => (
                ("", " 후"),
                ("", " 전"),
                [
                    &["년"],
                    &["개월"],
                    &["주"],
                    &["일"],
                    &["시간"],
                    &["분"],
                    &["초"],
                ],
            ),
            "nl" => (
                ("over ", ""),
                ("", " geleden"),
                [
                    &[" jaar"],
                    &[" maand", " maanden"],
                    &[" week", " weken"],
                    &[" dag", " dagen"],
                    &[" uur"],
                    &[" minuut", " minuten"],
                    &[" seconde", " seconden"],
                ],
            ),
            "pt" => (
                ("em ", ""),
                ("há ", ""),
                [
                    &[" ano", " anos"],
                    &[" mês", " meses"],
                    &[" semana", " semanas"],
                    &[" dia", " dias"],
                    &[" hora", " horas"],
                    &[" minuto", " minutos"],
                    &[" segundo", " segundos"],
                ],
            ),
            "ru" => (
                ("через ", ""),
                ("", " назад"),
                [
                    &[" год", " года", " лет"],
                    &[" месяц", " месяца", " месяцев"],
                    &[" неделю", " недели", " недель"],
                    &[" день", " дня", " дней"],
                    &[" час", " часа", " часов"],
                    &[" минуту", " минуты", " минут"],
                    &[" секунду", " секунды", " секунд"],
                ],
            ),
            "uk" => (
                ("через ", ""),
                ("", " тому"),
                [
                    &[" рік", " роки", " років"],
                    &[" місяць", " місяці", " місяців"],
                    &[" тиждень", " тижні", " тижнів"],
                    &[" день", " дні", " днів"],
                    &[" годину", " години", " годин"],
                    &[" хвилину", " хвилини", " хвилин"],
                    &[" секунду", " секунди", " секунд"],
                ],
            ),
            "zh" => (
                ("", "后"),
                ("", "前"),
                [
                    &["年"],
                    &["个月"],
                    &["周"],
                    &["天"],
                    &["小时"],
                    &["分钟"],
                    &["秒钟"],
                ],
            ),
            _ => (
                ("in ", ""),
                ("", " ago"),
                [
                    &[" year", " years"],
                    &[" month", " months"],
                    &[" week", " weeks"],
                    &[" day", " days"],
                    &[" hour", " hours"],
                    &[" minute", " minutes"],
                    &[" second", " seconds"],
                ],
            ),
        };
        Some(Self {
            numbers,
            plural: Plural::of(language),
            ahead,
            ago,
            units,
            past: (language == "hu").then_some([
                &[" évvel"],
                &[" hónappal"],
                &[" héttel"],
                &[" nappal"],
                &[" órával"],
                &[" perccel"],
                &[" másodperccel"],
            ]),
        })
    }

    pub(super) fn write(&self, distance: &Distance) -> String {
        let ((before, after), units) = if distance.ahead {
            (self.ahead, self.units)
        } else {
            (self.ago, self.past.unwrap_or(self.units))
        };
        let unit = self.plural.word(distance.count, units[distance.unit]);
        let number =
            Decimal::from(distance.count).write_separated(0, 0, before, unit, self.numbers);
        number + after
    }
}
