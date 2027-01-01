//! Filtrar, ordenar e resumir, sem tela.

use std::{
    collections::HashMap,
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use crate::{
    db::{Control, Link, quote},
    formula,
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
    pub fn same(column: usize, cell: &Cell) -> Self {
        Self(vec![Test::Column {
            column,
            op: Op::Is,
            text: Word::new(if cell.empty { "" } else { cell.text.trim() }),
            value: cell.value,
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

    /// A condição para o motor.
    fn sql(&self, table: &Table) -> String {
        if self.0.is_empty() {
            return "true".into();
        }
        let tests = self.0.iter().map(|test| match test {
            Test::Anywhere(text) => {
                let any = table.columns.iter().map(|c| has(c, text));
                format!("({})", any.collect::<Vec<_>>().join(" OR "))
            }
            Test::Column {
                column,
                op,
                text,
                value,
            } => one(&table.columns[*column], *op, text, *value),
        });
        tests.collect::<Vec<_>>().join(" AND ")
    }
}

fn has(c: &Column, text: &Word) -> String {
    format!(
        "contains({}, {})",
        formula::fold(&c.text),
        formula::fold(&quote(&text.plain))
    )
}

fn one(c: &Column, op: Op, text: &Word, value: Option<f64>) -> String {
    let empty = c.empty();
    let sign = match op {
        Op::Has => return has(c, text),
        // "coluna =" acha as vazias, e "coluna !=" as preenchidas
        Op::Is if text.plain.is_empty() => return empty,
        _ if text.plain.is_empty() => return format!("(NOT {empty})"),
        Op::Is => "=",
        Op::Not => "<>",
        Op::More => ">",
        Op::Less => "<",
        Op::MoreOrIs => ">=",
        Op::LessOrIs => "<=",
    };
    let compared = match value {
        Some(v) => {
            let code = text.shown.trim();
            let digits = code.strip_prefix('-').unwrap_or(code);
            // códigos compridos: o número não guarda todos os algarismos
            let long = v.abs() >= EXACT && digits.bytes().all(|b| b.is_ascii_digit());
            match op {
                Op::Is | Op::Not if long => format!("trim({}) {sign} {}", c.text, quote(code)),
                _ if v.fract() == 0.0 && v.abs() < EXACT => format!("{} {sign} {v:.0}", c.value),
                _ => format!("{} {sign} {v:e}::{}", c.value, c.unit),
            }
        }
        None => format!(
            "{} {sign} {}",
            formula::fold(&format!("trim({})", c.text)),
            formula::fold(&quote(text.shown.trim()))
        ),
    };
    match op {
        Op::Not => format!("({empty} OR {compared})"),
        _ => format!("(NOT {empty} AND {compared})"),
    }
}

/// Até aqui um número guarda todos os algarismos.
const EXACT: f64 = 9_007_199_254_740_992.0;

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

/// As linhas que passam, na ordem pedida. A lista fica no motor: aqui só se sabe onde.
pub struct Rows {
    pub len: usize,
    list: List,
    table: Arc<Table>,
}

enum List {
    /// Todas, como no arquivo.
    All,
    /// Só as primeiras, enquanto a ordem completa não sai.
    First(Vec<i64>),
    Table(String),
}

impl Drop for Rows {
    fn drop(&mut self) {
        if let List::Table(name) = &self.list
            && let Ok(link) = self.table.db.link(&Control::default())
        {
            link.run(&format!("DROP TABLE IF EXISTS {name}")).ok();
        }
    }
}

impl Rows {
    pub fn partial(&self) -> bool {
        matches!(self.list, List::First(_))
    }
}

/// Quantas linhas a primeira resposta traz.
const FIRST: usize = 400;
/// Abaixo disto a ordem completa sai na hora.
pub const MANY: usize = 300_000;

/// `quick`: só as primeiras, que saem bem antes da ordem completa.
pub fn find(
    table: &Arc<Table>,
    filter: &Filter,
    sort: Option<Sort>,
    quick: bool,
    control: &Control,
) -> Result<Rows, String> {
    let done = |len: usize, list| Rows {
        len,
        list,
        table: table.clone(),
    };
    if filter.is_empty() && sort.is_none() && !table.holes {
        return Ok(done(table.rows, List::All));
    }
    let link = table.db.link(control)?;
    let (from, id, test) = (&table.from, table.id, filter.sql(table));
    let order = sort.map_or(String::new(), |Sort { column, down }| {
        let c = &table.columns[column];
        let key = match c.kind {
            Kind::Text => format!(
                "nullif({}, '')",
                formula::fold(&format!("trim({})", c.text))
            ),
            _ => c.value.clone(),
        };
        let way = if down { "DESC" } else { "ASC" };
        // as vazias ficam sempre no fim
        format!("ORDER BY {key} {way} NULLS LAST, {id}")
    });
    if quick {
        let len = if filter.is_empty() {
            table.rows
        } else {
            let sql = format!("SELECT count(*) FROM {from} WHERE {test}");
            link.one(&sql, |r| r.get::<_, i64>(0))? as usize
        };
        let sql = format!("SELECT {id}::BIGINT FROM {from} WHERE {test} {order} LIMIT {FIRST}");
        return Ok(done(len, List::First(link.all(&sql, [], |r| r.get(0))?)));
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = format!("memory.main.lista{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let size = if table.rows < u32::MAX as usize && !table.holes {
        "UINTEGER"
    } else {
        "BIGINT"
    };
    link.run(&format!(
        "CREATE TABLE {name} AS SELECT {id}::{size} AS r FROM {from} WHERE {test} {order}"
    ))?;
    let mut rows = done(0, List::Table(name.clone()));
    let sql = format!("SELECT count(*) FROM {name}");
    rows.len = link.one(&sql, |r| r.get::<_, i64>(0))? as usize;
    Ok(rows)
}

#[derive(Clone, PartialEq, Debug)]
pub struct Cell {
    pub text: String,
    pub value: Option<f64>,
    pub empty: bool,
}

/// Um pedaço da tabela, pronto para a tela.
#[derive(Default)]
pub struct Page {
    pub rows: Range<usize>,
    pub columns: Range<usize>,
    /// A linha no arquivo, a partir de 0, e as células.
    lines: Vec<(i64, Vec<Cell>)>,
}

impl Page {
    pub fn line(&self, at: usize) -> Option<i64> {
        Some(self.lines.get(at.checked_sub(self.rows.start)?)?.0)
    }

    pub fn cell(&self, at: usize, column: usize) -> Option<&Cell> {
        let (_, cells) = self.lines.get(at.checked_sub(self.rows.start)?)?;
        cells.get(column.checked_sub(self.columns.start)?)
    }
}

pub fn page(
    rows: &Rows,
    wanted: Range<usize>,
    columns: Range<usize>,
    control: &Control,
) -> Result<Page, String> {
    let table = &rows.table;
    let wanted = wanted.start.min(rows.len)..wanted.end.min(rows.len);
    let columns = columns.start.min(table.columns.len())..columns.end.min(table.columns.len());
    let (from, id) = (&table.from, table.id);
    let link = table.db.link(control)?;
    let ids: Vec<i64> = match &rows.list {
        List::All => (wanted.start as i64..wanted.end as i64).collect(),
        List::First(ids) => ids[wanted.start.min(ids.len())..wanted.end.min(ids.len())].to_vec(),
        List::Table(name) => link.all(
            &format!(
                "SELECT r::BIGINT FROM {name} WHERE rowid >= {} AND rowid < {} ORDER BY rowid",
                wanted.start, wanted.end
            ),
            [],
            |r| r.get(0),
        )?,
    };
    let mut page = Page {
        rows: wanted.start..wanted.start + ids.len(),
        columns: columns.clone(),
        lines: Vec::new(),
    };
    let (Some(min), Some(max)) = (ids.iter().min(), ids.iter().max()) else {
        return Ok(page);
    };
    let chosen = &table.columns[columns];
    let cells = chosen
        .iter()
        .map(|c| format!(", {}, ({})::DOUBLE", c.text, c.value));
    // as linhas espalhadas são pedidas uma a uma; os limites já descartam o resto do arquivo
    let listed = match max - min + 1 == ids.len() as i64 {
        true => String::new(),
        false => {
            let ids: Vec<_> = ids.iter().map(i64::to_string).collect();
            format!(" AND {id} IN ({})", ids.join(", "))
        }
    };
    let sql = format!(
        "SELECT {id}::BIGINT{} FROM {from} WHERE {id} BETWEEN {min} AND {max}{listed}",
        cells.collect::<String>()
    );
    let found = link.all(&sql, [], |r| {
        let cells = chosen.iter().enumerate().map(|(i, c)| {
            let text: String = r.get(1 + i * 2)?;
            let value: Option<f64> = r.get(2 + i * 2)?;
            let empty = match c.kind {
                Kind::Text => text.trim().is_empty(),
                _ => value.is_none(),
            };
            Ok(Cell { text, value, empty })
        });
        Ok((
            r.get::<_, i64>(0)?,
            cells.collect::<duckdb::Result<Vec<_>>>()?,
        ))
    })?;
    let mut found: HashMap<i64, Vec<Cell>> = found.into_iter().collect();
    page.lines = ids
        .into_iter()
        .map(|id| (id, found.remove(&id).unwrap_or_default()))
        .collect();
    Ok(page)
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

/// O resumo, sem a mediana: ela exige ordenar tudo, e vem depois por `median`.
pub fn summary(
    table: &Table,
    filter: &Filter,
    column: usize,
    control: &Control,
) -> Result<Summary, String> {
    let link = table.db.link(control)?;
    let (c, test, from) = (&table.columns[column], filter.sql(table), &table.from);
    let count = |n: i64| value::show(n as f64);
    let mut facts = Vec::new();
    let mut counts = |all: i64, full: i64| {
        facts.push(("preenchidas", count(full)));
        if full < all {
            facts.push(("vazias", count(all - full)));
        }
    };
    let mut others = 0;
    let bars = if c.kind == Kind::Text {
        let sql = format!(
            "WITH g AS MATERIALIZED (SELECT trim({}) AS k, count(*) AS n FROM {from} WHERE {test} GROUP BY 1) \
             SELECT '', coalesce(sum(n), 0)::BIGINT, 0::BIGINT FROM g \
             UNION ALL SELECT '', count(*), 1 FROM g WHERE k <> '' \
             UNION ALL SELECT '', coalesce(sum(n), 0)::BIGINT, 2 FROM g WHERE k <> '' \
             UNION ALL (SELECT k, n, 3 FROM g WHERE k <> '' ORDER BY n DESC, k LIMIT {TOP})",
            c.text
        );
        let (mut all, mut different, mut full, mut bars) = (0, 0, 0, Vec::new());
        for (label, n, what) in link.all(&sql, [], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })? {
            match what {
                0 => all = n,
                1 => different = n,
                2 => full = n,
                _ => bars.push(Bar {
                    label,
                    count: n as usize,
                }),
            }
        }
        bars.sort_by(|a, b| b.count.cmp(&a.count).then(a.label.cmp(&b.label)));
        counts(all, full);
        facts.push(("diferentes", count(different)));
        others = (different as usize).saturating_sub(TOP);
        bars
    } else {
        let source = format!(
            "(SELECT ({})::DOUBLE AS v FROM {from} WHERE {test})",
            c.value
        );
        let sql = format!(
            "SELECT count(*), count(v), min(v), max(v), sum(v), coalesce(bool_and(v = floor(v)), false) FROM {source}"
        );
        type Row = (i64, i64, Option<f64>, Option<f64>, Option<f64>, bool);
        let (all, full, min, max, sum, whole): Row = link.one(&sql, |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?;
        counts(all, full);
        match (min, max) {
            (Some(min), Some(max)) => {
                facts.push(("menor", show(c.kind, min)));
                facts.push(("maior", show(c.kind, max)));
                if let (Kind::Number, Some(sum)) = (c.kind, sum) {
                    facts.push(("média", value::show(sum / full as f64)));
                    facts.push(("soma", value::show(sum)));
                }
                bins(&link, &source, c.kind, (min, max), whole, full as usize)?
            }
            _ => Vec::new(),
        }
    };
    Ok(Summary {
        column,
        kind: c.kind,
        facts,
        bars,
        others,
    })
}

fn show(kind: Kind, v: f64) -> String {
    match kind {
        Kind::Date => value::day(v),
        _ => value::show(v),
    }
}

/// O valor do meio. `None` em coluna de texto ou vazia.
pub fn median(
    table: &Table,
    filter: &Filter,
    column: usize,
    control: &Control,
) -> Result<Option<(&'static str, String)>, String> {
    let c = &table.columns[column];
    if c.kind == Kind::Text {
        return Ok(None);
    }
    let link = table.db.link(control)?;
    let sql = format!(
        "SELECT median(({})::DOUBLE) FROM {} WHERE {}",
        c.value,
        table.from,
        filter.sql(table)
    );
    let middle: Option<f64> = link.one(&sql, |r| r.get(0))?;
    Ok(middle.map(|v| ("mediana", show(c.kind, v))))
}

/// Divide os valores em faixas de tamanho redondo.
fn bins(
    link: &Link,
    source: &str,
    kind: Kind,
    (min, max): (f64, f64),
    whole: bool,
    full: usize,
) -> Result<Vec<Bar>, String> {
    if min == max {
        return Ok(vec![Bar {
            label: show(kind, min),
            count: full,
        }]);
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
    let sql = format!(
        "SELECT least(greatest(floor((v - {origin:e}) / {step:e}) - {start:e}, 0), {last})::BIGINT, count(*) \
         FROM {source} WHERE v IS NOT NULL GROUP BY 1"
    );
    for (i, n) in link.all(&sql, [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        counts[i as usize] = n as usize;
    }
    let one = kind == Kind::Number && step == 1.0 && whole;
    let label = |i: usize| {
        let from = origin + (start + i as f64) * step;
        let show = |v| show(kind, v);
        match kind {
            _ if one => show(from),
            Kind::Date if step == 86400.0 => show(from),
            Kind::Date => format!("{} a {}", show(from), show(from + step - 86400.0)),
            _ => format!("{} a {}", show(from), show(from + step)),
        }
    };
    let bars = counts.iter().enumerate();
    Ok(bars
        .map(|(i, count)| Bar {
            label: label(i),
            count: *count,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::{from_csv, load};

    fn people() -> Arc<Table> {
        from_csv(
            "nome,idade,cidade,dia\nAna,30,São Paulo,01/02/2026\nbia,9,Recife,03/01/2026\n\
             Caio,,Recife,\nÉlio,100,pão e leite,10/01/2026\n",
        )
    }

    /// Os números das linhas, a partir de 0.
    fn lines(t: &Arc<Table>, filter: &Filter, sort: Option<Sort>) -> Vec<i64> {
        let control = Control::default();
        let rows = find(t, filter, sort, false, &control).unwrap();
        let p = page(&rows, 0..1000, 0..1000, &control).unwrap();
        let lines: Vec<_> = (0..rows.len).map(|i| p.line(i).unwrap()).collect();
        if sort.is_some() {
            // a resposta rápida começa igual
            let quick = find(t, filter, sort, true, &control).unwrap();
            let p = page(&quick, 0..1000, 0..1, &control).unwrap();
            assert_eq!((quick.len, p.rows.len()), (rows.len, rows.len));
            assert!(lines.iter().enumerate().all(|(i, l)| p.line(i) == Some(*l)));
        }
        lines
    }

    fn cell(t: &Arc<Table>, column: usize, row: usize) -> Cell {
        let control = Control::default();
        let all = find(t, &Filter::default(), None, false, &control).unwrap();
        let p = page(&all, row..row + 1, column..column + 1, &control).unwrap();
        p.cell(row, column).unwrap().clone()
    }

    fn sum(t: &Table, column: usize) -> Summary {
        summary(t, &Filter::default(), column, &Control::default()).unwrap()
    }

    fn names(text: &str) -> String {
        let t = people();
        let lines = lines(&t, &Filter::read(text, &t).unwrap(), None);
        let names: Vec<_> = lines
            .iter()
            .map(|r| cell(&t, 0, *r as usize).text)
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
        let f = Filter::same(2, &cell(&t, 2, 1)).and(Filter::same(1, &cell(&t, 1, 1)));
        assert_eq!(f.show(&t), "cidade = Recife e idade = 9");
        let again = Filter::read(&f.show(&t), &t).unwrap();
        assert_eq!(lines(&t, &again, None), [1]);
        let empty = Filter::same(1, &cell(&t, 1, 2));
        assert_eq!(lines(&t, &empty, None), [2]);
    }

    #[test]
    fn ordena_com_vazias_no_fim() {
        let t = people();
        let by = |column, down| lines(&t, &Filter::default(), Some(Sort { column, down }));
        assert_eq!(by(1, false), [1, 0, 3, 2]);
        assert_eq!(by(1, true), [3, 0, 1, 2]);
        assert_eq!(by(0, false), [0, 1, 2, 3]);
        assert_eq!(by(3, false), [1, 3, 0, 2]);
    }

    #[test]
    fn resume() {
        let t = people();
        let s = sum(&t, 1);
        let fact = |name| s.facts.iter().find(|f| f.0 == name).unwrap().1.clone();
        assert_eq!(fact("vazias"), "1");
        let none = Filter::read("nome = ninguém", &t).unwrap();
        let control = Control::default();
        let middle = |f: &Filter, c| median(&t, f, c, &control).unwrap().map(|m| m.1);
        assert_eq!(middle(&Filter::default(), 1), Some("30".into()));
        assert_eq!(middle(&none, 1), None);
        assert_eq!(fact("média"), "46,33");
        assert_eq!(s.bars.iter().map(|b| b.count).sum::<usize>(), 3);
        let s = sum(&t, 2);
        assert_eq!((s.bars[0].label.as_str(), s.bars[0].count), ("Recife", 2));
        for column in 0..4 {
            let s = summary(&t, &none, column, &control).unwrap();
            assert_eq!(s.facts[0].1, "0");
        }
    }

    #[test]
    fn faixas_cobrem_tudo() {
        let t = from_csv("d\n2026-01-01\n2026-12-31\n");
        let first = &sum(&t, 0).bars[0].label;
        assert!(first.starts_with("01/01/2026"), "{first}");
        for text in [
            "v\n0.1\n0.25\n0.3\n",
            "v\n-5\n5\n1000000\n",
            "v\n1\n2\n3\n",
            "v\n7\n7\n",
        ] {
            let t = from_csv(text);
            let s = sum(&t, 0);
            assert_eq!(
                s.bars.iter().map(|b| b.count).sum::<usize>(),
                t.rows,
                "{text}"
            );
            assert!(s.bars.len() <= BINS * 2);
        }
    }

    #[test]
    fn banco_com_linhas_apagadas() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("b.duckdb");
        let conn = duckdb::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE t AS SELECT range AS n FROM range(1000); DELETE FROM t WHERE n % 3 = 0 OR n < 500",
        )
        .unwrap();
        drop(conn);
        let c = Control::default();
        let t = Arc::new(load(&path, 0, &c).unwrap());
        assert_eq!(t.rows, 333);
        for quick in [true, false] {
            let rows = find(&t, &Filter::default(), None, quick, &c).unwrap();
            assert_eq!(rows.len, 333);
            let page = page(&rows, 0..333, 0..1, &c).unwrap();
            let seen: Vec<_> = (0..333)
                .map(|r| page.cell(r, 0).unwrap().text.clone())
                .collect();
            let all = (500..1000)
                .filter(|n| n % 3 != 0)
                .map(|n: i32| n.to_string());
            assert_eq!(seen, all.collect::<Vec<_>>());
        }
    }

    #[test]
    fn tipos_do_parquet_e_do_duckdb() {
        let dir = tempfile::tempdir().unwrap();
        let conn = duckdb::Connection::open(dir.path().join("b.duckdb")).unwrap();
        let file = dir.path().join("p.parquet");
        conn.execute_batch(&format!(
            "CREATE TABLE p AS SELECT * FROM (VALUES \
             (123456789012345678, 0.1::FLOAT, 1.50::DECIMAL(9,2), DATE '2026-12-31', TIMESTAMP '2026-01-01', true, 'São'), \
             (123456789012345679, 'nan'::FLOAT, NULL, NULL, TIMESTAMP '2026-01-01 10:30:00', false, NULL)) \
             t(\"o id\", f, d, dia, quando, sim, \"te\"\"xto\"); CREATE TABLE z (a INTEGER); COPY p TO {}",
            quote(&file.to_string_lossy())
        ))
        .unwrap();
        drop(conn);
        for path in [file, dir.path().join("b.duckdb")] {
            let t = Arc::new(load(&path, 0, &Control::default()).unwrap());
            assert_eq!((t.rows, t.columns.len()), (2, 7));
            let row = |r| {
                (0..7)
                    .map(|c| cell(&t, c, r).text)
                    .collect::<Vec<_>>()
                    .join("|")
            };
            assert_eq!(
                row(0),
                "123456789012345678|0.1|1.50|2026-12-31|2026-01-01|verdadeiro|São"
            );
            assert_eq!(
                row(1),
                "123456789012345679|nan||||2026-01-01 10:30:00|falso|".replace("||||", "|||")
            );
            let count = |text: &str| lines(&t, &Filter::read(text, &t).unwrap(), None).len();
            for text in [
                "o id = 123456789012345678",
                "f = 0,1",
                "d = 1,5",
                "dia = 31/12/2026",
                "sim = falso",
                "sao",
                "te\"xto =",
                "f =",
                "quando = 01/01/2026",
            ] {
                assert_eq!(count(text), 1, "{text}");
            }
            // cada célula acha a própria linha
            for c in 0..7 {
                assert_eq!(
                    lines(&t, &Filter::same(c, &cell(&t, c, 1)), None),
                    [1],
                    "{c}"
                );
                sum(&t, c);
            }
        }
    }
}
