//! Filtrar, ordenar e resumir, sem tela.

use std::{cmp::Ordering, collections::HashMap};

use crate::{
    table::{Column, Kind, Table},
    value::{self, fold},
};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Op {
    Is,
    Not,
    More,
    Less,
    MoreOrIs,
    LessOrIs,
    Has,
}

/// Na ordem de procurar: os de duas letras antes.
const OPS: [(&str, Op); 7] = [
    ("!=", Op::Not),
    (">=", Op::MoreOrIs),
    ("<=", Op::LessOrIs),
    (">", Op::More),
    ("<", Op::Less),
    ("=", Op::Is),
    (":", Op::Has),
];

/// O que foi escrito, e como comparar.
#[derive(Clone, PartialEq, Debug)]
struct Word {
    shown: String,
    plain: String,
}

impl Word {
    fn new(text: &str) -> Self {
        Self {
            shown: text.into(),
            plain: fold(text),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Test {
    /// Em qualquer coluna.
    Anywhere(Word),
    Column {
        column: usize,
        op: Op,
        text: Word,
        value: Option<f64>,
    },
}

/// O que foi pedido no filtro. Vazio deixa passar tudo.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Filter(Vec<Test>);

impl Filter {
    /// `ana`, `idade > 30`, `cidade = Recife e idade > 30`. Entre aspas é sempre texto.
    pub fn read(text: &str, table: &Table) -> Result<Self, String> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(Self::default());
        }
        if let Some(exact) = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
            return Ok(Self(vec![Test::Anywhere(Word {
                shown: text.into(),
                plain: fold(exact),
            })]));
        }
        // "e" só separa se houver uma condição dos dois lados: "pão e leite" é texto
        let mut parts: Vec<String> = Vec::new();
        for piece in text.split(" e ") {
            match parts.last_mut() {
                Some(last) if split(piece).is_none() || split(last).is_none() => {
                    *last += " e ";
                    *last += piece;
                }
                _ => parts.push(piece.into()),
            }
        }
        let tests = parts.iter().map(|p| Self::test(p, table));
        Ok(Self(tests.collect::<Result<_, _>>()?))
    }

    fn test(text: &str, table: &Table) -> Result<Test, String> {
        let Some((name, op, wanted)) = split(text) else {
            return Ok(Test::Anywhere(Word::new(text.trim())));
        };
        let same = |c: &Column| fold(&c.name) == fold(name);
        let column = table.columns.iter().position(same).ok_or_else(|| {
            format!("Não há coluna \"{name}\". Para buscar esse texto, ponha entre aspas.")
        })?;
        let c = &table.columns[column];
        let value = match c.kind {
            Kind::Text => None,
            // a pessoa pode escrever com vírgula ou com ponto, seja como for o arquivo
            Kind::Number => value::number(wanted, c.decimal)
                .or_else(|| value::number(wanted, value::Decimal::Comma))
                .or_else(|| value::number(wanted, value::Decimal::Dot)),
            Kind::Date => value::date(wanted, c.order),
        };
        if c.kind != Kind::Text && value.is_none() && op != Op::Has && !wanted.is_empty() {
            let kind = match c.kind {
                Kind::Date => "datas, como 31/12/2026",
                _ => "números",
            };
            return Err(format!("A coluna \"{}\" é de {kind}.", c.name));
        }
        Ok(Test::Column {
            column,
            op,
            text: Word::new(wanted),
            value,
        })
    }

    /// Só as linhas com o mesmo valor desta célula.
    pub fn same(table: &Table, column: usize, row: usize) -> Self {
        let c = &table.columns[column];
        let empty = c.empty(row);
        Self(vec![Test::Column {
            column,
            op: Op::Is,
            text: Word::new(if empty { "" } else { c.text(row).trim() }),
            value: c.value(row),
        }])
    }

    pub fn and(mut self, other: Self) -> Self {
        for test in other.0 {
            if !self.0.contains(&test) {
                self.0.push(test);
            }
        }
        self
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Como escrever o filtro, para mostrar e editar.
    pub fn show(&self, table: &Table) -> String {
        let name = |op: &Op| OPS.iter().find(|o| o.1 == *op).map_or("", |o| o.0);
        let parts = self.0.iter().map(|t| match t {
            Test::Anywhere(text) => text.shown.clone(),
            Test::Column {
                column, op, text, ..
            } => format!(
                "{} {} {}",
                table.columns[*column].name,
                name(op),
                text.shown
            ),
        });
        parts.collect::<Vec<_>>().join(" e ").trim().into()
    }

    fn passes(&self, table: &Table, row: usize) -> bool {
        self.0.iter().all(|test| match test {
            Test::Anywhere(text) => table.columns.iter().any(|c| has(c.text(row), &text.plain)),
            Test::Column {
                column,
                op,
                text,
                value,
            } => {
                let c = &table.columns[*column];
                if *op == Op::Has {
                    return has(c.text(row), &text.plain);
                }
                // "coluna =" acha as vazias, e "coluna !=" as preenchidas
                if text.plain.is_empty() {
                    return c.empty(row) == (*op == Op::Is);
                }
                if c.empty(row) {
                    return *op == Op::Not;
                }
                let order = match (c.value(row), value) {
                    (Some(a), Some(b)) => a.total_cmp(b),
                    _ => fold(c.text(row).trim()).cmp(&text.plain),
                };
                match op {
                    Op::Is => order == Ordering::Equal,
                    Op::Not => order != Ordering::Equal,
                    Op::More => order == Ordering::Greater,
                    Op::Less => order == Ordering::Less,
                    Op::MoreOrIs => order != Ordering::Less,
                    Op::LessOrIs => order != Ordering::Greater,
                    Op::Has => unreachable!("já visto acima"),
                }
            }
        })
    }
}

fn has(text: &str, folded: &str) -> bool {
    if text.is_ascii() && folded.is_ascii() {
        // o caso comum, sem criar um texto por célula
        let (t, f) = (text.as_bytes(), folded.as_bytes());
        return f.is_empty() || t.windows(f.len()).any(|w| w.eq_ignore_ascii_case(f));
    }
    fold(text).contains(folded)
}

/// "idade >= 30" em coluna, comparação e valor.
fn split(text: &str) -> Option<(&str, Op, &str)> {
    let at = text.find(['!', '>', '<', '=', ':'])?;
    let (name, rest) = text.split_at(at);
    let (sign, op) = OPS.iter().find(|(sign, _)| rest.starts_with(sign))?;
    let name = name.trim();
    (!name.is_empty()).then_some((name, *op, rest[sign.len()..].trim()))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sort {
    pub column: usize,
    pub down: bool,
}

/// As linhas que passam, na ordem pedida. Vazias ficam sempre no fim.
pub fn rows(table: &Table, filter: &Filter, sort: Option<Sort>) -> Vec<u32> {
    let mut rows: Vec<u32> = (0..table.rows as u32)
        .filter(|r| filter.passes(table, *r as usize))
        .collect();
    let Some(Sort { column, down }) = sort else {
        return rows;
    };
    let c = &table.columns[column];
    let (mut full, empty): (Vec<u32>, Vec<u32>) =
        rows.drain(..).partition(|r| !c.empty(*r as usize));
    let turn = |o: Ordering| if down { o.reverse() } else { o };
    match c.kind {
        Kind::Text => {
            let mut keys: Vec<(String, u32)> = full
                .iter()
                .map(|r| (fold(c.text(*r as usize)), *r))
                .collect();
            keys.sort_by(|a, b| turn(a.0.cmp(&b.0)));
            full = keys.into_iter().map(|k| k.1).collect();
        }
        _ => full.sort_by(|a, b| {
            let v = |r: &u32| c.value(*r as usize).unwrap_or(f64::NAN);
            turn(v(a).total_cmp(&v(b)))
        }),
    }
    full.extend(empty);
    full
}

/// Uma barra do gráfico.
#[derive(Clone, PartialEq, Debug)]
pub struct Bar {
    pub label: String,
    pub count: usize,
}

/// O resumo de uma coluna, só com as linhas que estão à vista.
#[derive(Clone, PartialEq, Debug)]
pub struct Summary {
    pub column: usize,
    pub kind: Kind,
    /// Nome e valor: "média", "12,5".
    pub facts: Vec<(&'static str, String)>,
    pub bars: Vec<Bar>,
    /// Quantas categorias ficaram de fora das barras.
    pub others: usize,
}

const BINS: usize = 20;
pub const TOP: usize = 12;

pub fn summary(table: &Table, rows: &[u32], column: usize) -> Summary {
    let c = &table.columns[column];
    let full: Vec<usize> = rows
        .iter()
        .map(|r| *r as usize)
        .filter(|r| !c.empty(*r))
        .collect();
    let count = |n: usize| value::show(n as f64);
    let mut facts = vec![("preenchidas", count(full.len()))];
    if full.len() < rows.len() {
        facts.push(("vazias", count(rows.len() - full.len())));
    }
    let mut others = 0;
    let bars = if c.kind == Kind::Text {
        let mut groups: HashMap<&str, usize> = HashMap::new();
        for r in &full {
            *groups.entry(c.text(*r).trim()).or_default() += 1;
        }
        facts.push(("diferentes", count(groups.len())));
        let mut groups: Vec<_> = groups.into_iter().collect();
        groups.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        others = groups.len().saturating_sub(TOP);
        groups.truncate(TOP);
        let bar = |(label, count): (&str, usize)| Bar {
            label: label.into(),
            count,
        };
        groups.into_iter().map(bar).collect()
    } else {
        let mut values: Vec<f64> = full.iter().filter_map(|r| c.value(*r)).collect();
        values.sort_by(f64::total_cmp);
        let show = |v: f64| match c.kind {
            Kind::Date => value::day(v),
            _ => value::show(v),
        };
        if let (Some(min), Some(max)) = (values.first(), values.last()) {
            let n = values.len();
            facts.push(("menor", show(*min)));
            facts.push(("maior", show(*max)));
            let middle = (values[(n - 1) / 2] + values[n / 2]) / 2.0;
            facts.push(("mediana", show(middle)));
            if c.kind == Kind::Number {
                let sum: f64 = values.iter().sum();
                facts.push(("média", show(sum / n as f64)));
                facts.push(("soma", show(sum)));
            }
        }
        bins(&values, c.kind, show)
    };
    Summary {
        column,
        kind: c.kind,
        facts,
        bars,
        others,
    }
}

/// Divide os valores (já em ordem) em faixas de tamanho redondo.
fn bins(values: &[f64], kind: Kind, show: impl Fn(f64) -> String) -> Vec<Bar> {
    let (Some(min), Some(max)) = (values.first().copied(), values.last().copied()) else {
        return Vec::new();
    };
    if min == max {
        return vec![Bar {
            label: show(min),
            count: values.len(),
        }];
    }
    let step = match kind {
        Kind::Date => (((max - min) / 86400.0 / BINS as f64).ceil() * 86400.0).max(86400.0),
        _ => {
            let raw = (max - min) / BINS as f64;
            let unit = 10f64.powf(raw.log10().floor());
            let step = [1.0, 2.0, 5.0, 10.0]
                .into_iter()
                .map(|m| m * unit)
                .find(|s| *s >= raw * 0.7)
                .unwrap_or(raw);
            // quantidades inteiras não têm faixa de meio
            let whole = values.iter().all(|v| v.fract() == 0.0);
            if whole { step.max(1.0) } else { step }
        }
    };
    // as datas começam no primeiro dia que existe; os números, num valor redondo
    let origin = match kind {
        Kind::Date => (min / 86400.0).floor() * 86400.0,
        _ => 0.0,
    };
    let at = |v: f64| ((v - origin) / step).floor();
    let start = at(min);
    let n = (at(max) - start) as usize + 1;
    let mut counts = vec![0; n.min(BINS * 2)];
    let last = counts.len() - 1;
    for v in values {
        counts[((at(*v) - start) as usize).min(last)] += 1;
    }
    let one = kind == Kind::Number && step == 1.0 && values.iter().all(|v| v.fract() == 0.0);
    let label = |i: usize| {
        let from = origin + (start + i as f64) * step;
        match kind {
            _ if one => show(from),
            Kind::Date if step == 86400.0 => show(from),
            Kind::Date => format!("{} a {}", show(from), show(from + step - 86400.0)),
            _ => format!("{} a {}", show(from), show(from + step)),
        }
    };
    let bars = counts.iter().enumerate();
    bars.map(|(i, count)| Bar {
        label: label(i),
        count: *count,
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::from_csv;

    fn people() -> Table {
        from_csv(
            "nome,idade,cidade,dia\nAna,30,São Paulo,01/02/2026\nbia,9,Recife,03/01/2026\n\
             Caio,,Recife,\nÉlio,100,pão e leite,10/01/2026\n",
        )
    }

    fn names(text: &str) -> String {
        let t = people();
        let rows = rows(&t, &Filter::read(text, &t).unwrap(), None);
        let names: Vec<_> = rows
            .iter()
            .map(|r| t.columns[0].text(*r as usize))
            .collect();
        names.join(" ")
    }

    #[test]
    fn filtra() {
        assert_eq!(names(""), "Ana bia Caio Élio");
        assert_eq!(names("sao"), "Ana");
        assert_eq!(names("ELIO"), "Élio");
        assert_eq!(names("idade > 9"), "Ana Élio");
        assert_eq!(names("idade>=9,0 e cidade = recife"), "bia");
        assert_eq!(names("pão e leite"), "Élio");
        assert_eq!(names("cidade = pão e leite e idade > 50"), "Élio");
        assert_eq!(names("idade ="), "Caio");
        assert_eq!(names("idade !="), "Ana bia Élio");
        assert_eq!(names("dia < 15/01/2026"), "bia Élio");
        assert_eq!(names("cidade : rec"), "bia Caio");
        assert_eq!(names("\"a > b\""), "");
        let t = people();
        let error = |text| Filter::read(text, &t).unwrap_err();
        assert!(error("altura > 3").starts_with("Não há coluna \"altura\""));
        assert!(error("idade > x").contains("números"));
    }

    #[test]
    fn filtro_da_celula_se_escreve_igual() {
        let t = people();
        let f = Filter::same(&t, 2, 1).and(Filter::same(&t, 1, 1));
        assert_eq!(f.show(&t), "cidade = Recife e idade = 9");
        let again = Filter::read(&f.show(&t), &t).unwrap();
        assert_eq!(rows(&t, &again, None), [1]);
        let empty = Filter::same(&t, 1, 2);
        assert_eq!(rows(&t, &empty, None), [2]);
    }

    #[test]
    fn ordena_com_vazias_no_fim() {
        let t = people();
        let by = |column, down| rows(&t, &Filter::default(), Some(Sort { column, down }));
        assert_eq!(by(1, false), [1, 0, 3, 2]);
        assert_eq!(by(1, true), [3, 0, 1, 2]);
        assert_eq!(by(0, false), [0, 1, 2, 3]);
        assert_eq!(by(3, false), [1, 3, 0, 2]);
    }

    #[test]
    fn resume() {
        let t = people();
        let all = [0, 1, 2, 3];
        let s = summary(&t, &all, 1);
        let fact = |name| s.facts.iter().find(|f| f.0 == name).unwrap().1.clone();
        assert_eq!((fact("vazias"), fact("mediana")), ("1".into(), "30".into()));
        assert_eq!(fact("média"), "46,33");
        assert_eq!(s.bars.iter().map(|b| b.count).sum::<usize>(), 3);
        let s = summary(&t, &all, 2);
        assert_eq!((s.bars[0].label.as_str(), s.bars[0].count), ("Recife", 2));
        for column in 0..4 {
            summary(&t, &[], column);
        }
    }

    #[test]
    fn faixas_cobrem_tudo() {
        let t = from_csv("d\n2026-01-01\n2026-12-31\n");
        let first = &summary(&t, &[0, 1], 0).bars[0].label;
        assert!(first.starts_with("01/01/2026"), "{first}");
        for text in [
            "v\n0.1\n0.25\n0.3\n",
            "v\n-5\n5\n1000000\n",
            "v\n1\n2\n3\n",
            "v\n7\n7\n",
        ] {
            let t = from_csv(text);
            let all: Vec<u32> = (0..t.rows as u32).collect();
            let s = summary(&t, &all, 0);
            assert_eq!(
                s.bars.iter().map(|b| b.count).sum::<usize>(),
                t.rows,
                "{text}"
            );
            assert!(s.bars.len() <= BINS * 2);
        }
    }
}
