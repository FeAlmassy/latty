//! As regras de `value.rs` escritas para o motor, que as aplica a milhões de linhas.
//! Os testes conferem que os dois lados dizem o mesmo.

use crate::value::{DayOrder, Decimal};

/// Sem acento e em minúsculas.
pub fn fold(x: &str) -> String {
    format!("strip_accents(lower({x}))")
}

/// O que conta como vazio numa coluna de números ou datas.
pub fn empty(x: &str) -> String {
    format!(
        "({x} IS NULL OR lower(trim({x})) IN ('', 'na', 'n/a', 'nan', 'null', 'none', 'nat', '#n/d', '-'))"
    )
}

pub fn number(x: &str, decimal: Decimal) -> String {
    let (group, point, zero) = match decimal {
        Decimal::Dot => (",", r"\.", "0."),
        Decimal::Comma => (r"\.", ",", "0,"),
    };
    // o caso comum, sem a conferência demorada lá de baixo
    let (fast, odd) = match decimal {
        Decimal::Dot => (x.to_string(), format!("contains({x}, '_')")),
        Decimal::Comma => (
            format!("replace({x}, ',', '.')"),
            format!("contains({x}, '.') OR contains({x}, '_')"),
        ),
    };
    let fast = format!("TRY_CAST({fast} AS DOUBLE)");
    let starts = format!(
        "({x} >= '1' AND {x} < ':') OR starts_with({x}, '{zero}') OR {x} = '0' OR ({x} >= '-1' AND {x} < '-:')"
    );
    let shape = format!(
        r"\s*-?\s*(R\$|\$)?\s*((0|[1-9]\d*|[1-9]\d{{0,2}}({group}\d{{3}})+)({point}\d*)?|{point}\d+)([eE][+-]?\d+)?\s*%?\s*"
    );
    let clean = match decimal {
        Decimal::Dot => format!("translate({x}, ',R$% ', '')"),
        Decimal::Comma => format!("replace(translate({x}, '.R$% ', ''), ',', '.')"),
    };
    format!(
        "CASE WHEN ({starts}) AND isfinite({fast}) AND NOT ({odd}) THEN {fast} \
         WHEN regexp_full_match({x}, '{shape}') THEN TRY_CAST(trim({clean}) AS DOUBLE) END"
    )
}

/// Segundos desde 1970.
pub fn date(x: &str, order: DayOrder) -> String {
    let time = r"([T ]\d{1,2}:\d{1,2}(:\d{1,2}(\.\d*)?)?\s*(Z|[+-][\d:]+)?)?";
    let iso = format!(r"\d{{4}}[-/]\d{{1,2}}[-/]\d{{1,2}}{time}");
    let other = format!(r"(\d{{1,2}})[-/](\d{{1,2}})[-/](\d{{4}}){time}");
    let (short, long) = match order {
        DayOrder::DayFirst => (
            format!("{x}[7:10] || '-' || {x}[4:5] || '-' || {x}[1:2]"),
            r"\3-\2-\1\4",
        ),
        DayOrder::MonthFirst => (
            format!("{x}[7:10] || '-' || {x}[1:2] || '-' || {x}[4:5]"),
            r"\3-\1-\2\4",
        ),
    };
    // o fuso não muda a hora que está escrita
    let local = |x: &str| {
        format!(
            r"TRY_CAST(regexp_replace({x}, '(:\d+(\.\d*)?)\s*(Z|[+-][\d:]+)$', '\1') AS TIMESTAMP)"
        )
    };
    let turned = format!("regexp_replace(trim({x}), '^{other}$', '{long}')");
    format!(
        "CASE WHEN strlen({x}) = 10 AND {x}[5] = '-' AND {x}[8] = '-' THEN epoch(TRY_CAST({x} AS DATE)) \
         WHEN strlen({x}) = 10 AND {x}[3] = '/' AND {x}[6] = '/' THEN epoch(TRY_CAST({short} AS DATE)) \
         WHEN regexp_full_match(trim({x}), '{iso}') THEN epoch({iso_value}) \
         WHEN regexp_full_match(trim({x}), '{other}') THEN epoch({other_value}) END",
        iso_value = local(&format!("trim({x})")),
        other_value = local(&turned),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::{Control, Db},
        value,
    };

    #[test]
    fn iguais_as_de_value() {
        let db = Db::new().unwrap();
        let link = db.link(&Control::default()).unwrap();
        let ask = |sql: String, text: &str| -> Option<f64> {
            let sql = format!("SELECT {sql} FROM (SELECT ?::VARCHAR AS x)");
            link.all(&sql, [text], |r| r.get(0)).unwrap()[0]
        };
        for text in [
            "1,234.5",
            "1.234,5",
            "-R$ 1.000",
            "R$ 10",
            "$5",
            "12%",
            "-3e5",
            "0.5",
            "0,5",
            "0",
            "-5",
            "-0.5",
            "01310",
            "-05",
            "1,23",
            "abc",
            "",
            "1 2",
            "inf",
            "nan",
            "1.2.3",
            "-",
            "12/10",
            "1_000",
            ".5",
            ",5",
            "1.",
            "1234567",
            "1.234.567",
            "1.23.456",
            " 7 ",
            "0x10",
            "1e3",
            "é1",
        ] {
            for d in [Decimal::Dot, Decimal::Comma] {
                assert_eq!(
                    ask(number("x", d), text),
                    value::number(text, d),
                    "{text:?} {d:?}"
                );
            }
            let empty: bool = link
                .all(
                    &format!("SELECT {} FROM (SELECT ?::VARCHAR AS x)", empty("x")),
                    [text],
                    |r| r.get(0),
                )
                .unwrap()[0];
            assert_eq!(empty, value::empty(text), "{text:?}");
        }
        for text in [
            "1970-01-02",
            "02/01/1970",
            "2/1/1970",
            "01-02-1970",
            "1970/01/02",
            "1970-01-01T01:00:00Z",
            "1970-01-01T01:00:00-03:00",
            "1970-01-01 00:01:02.5",
            "1970-01-01 01:00",
            "31/12/2026 23:59",
            "30/02/2026",
            "12/31/2026",
            "1-2-3",
            "2026-01",
            "a/b/2026",
            "2026-01-01 25:00",
            "1899-12-30",
            "2024-02-29",
            "01/02.2026",
            "",
            "12345678-0",
        ] {
            for o in [DayOrder::DayFirst, DayOrder::MonthFirst] {
                assert_eq!(
                    ask(date("x", o), text),
                    value::date(text, o),
                    "{text:?} {o:?}"
                );
            }
        }
        for text in ["São JOSÉ", "Élio", "ÇÑ"] {
            let sql = format!("SELECT {} FROM (SELECT ?::VARCHAR AS x)", fold("x"));
            let folded: String = link.all(&sql, [text], |r| r.get(0)).unwrap().remove(0);
            assert_eq!(folded, value::fold(text));
        }
    }
}
