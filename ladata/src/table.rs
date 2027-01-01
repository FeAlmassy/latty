//! Lê CSV, Excel e Parquet para a memória, coluna por coluna. Nunca escreve no arquivo.

use std::{fs::File, path::Path};

use calamine::{Data, Reader, Sheets, open_workbook_auto};
use parquet::{
    file::reader::{FileReader, SerializedFileReader},
    record::Field,
};

use crate::value::{self, DayOrder, Decimal};

/// Até aqui cabe bem na memória de um computador comum. Passou disto, mostra o começo.
const MAX_TEXT: usize = 300 * 1024 * 1024;
const MAX_CELLS: usize = 40_000_000;
/// O Excel é lido inteiro de uma vez, e cresce muito ao abrir.
const MAX_EXCEL: u64 = 60 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Text,
    Number,
    Date,
}

/// Os textos de uma coluna, um atrás do outro: gasta bem menos que um `String` por célula.
#[derive(Default)]
struct Texts {
    all: String,
    ends: Vec<u32>,
}

impl Texts {
    fn push(&mut self, text: &str) {
        self.all += text;
        self.ends.push(self.all.len() as u32);
    }

    fn get(&self, row: usize) -> &str {
        let from = match row {
            0 => 0,
            _ => self.ends[row - 1] as usize,
        };
        &self.all[from..self.ends[row] as usize]
    }
}

pub struct Column {
    pub name: String,
    pub kind: Kind,
    texts: Texts,
    /// O valor de cada número ou data, para ordenar e comparar. NaN = vazio.
    values: Vec<f64>,
    pub decimal: Decimal,
    pub order: DayOrder,
}

impl Column {
    fn new(name: String, rows: usize) -> Self {
        let mut texts = Texts::default();
        for _ in 0..rows {
            texts.push("");
        }
        Self {
            name,
            kind: Kind::Text,
            texts,
            values: Vec::new(),
            decimal: Decimal::Dot,
            order: DayOrder::DayFirst,
        }
    }

    pub fn text(&self, row: usize) -> &str {
        self.texts.get(row)
    }

    /// O número ou a data da linha. `None` se estiver vazia ou a coluna for de texto.
    pub fn value(&self, row: usize) -> Option<f64> {
        self.values.get(row).copied().filter(|v| !v.is_nan())
    }

    pub fn empty(&self, row: usize) -> bool {
        match self.kind {
            Kind::Text => self.text(row).trim().is_empty(),
            _ => self.value(row).is_none(),
        }
    }

    /// Descobre o tipo: só é número ou data se todas as células preenchidas forem.
    fn guess(&mut self, comma_first: bool) {
        let styles = match comma_first {
            true => [Decimal::Comma, Decimal::Dot],
            false => [Decimal::Dot, Decimal::Comma],
        };
        for decimal in styles {
            if let Some(values) = self.all(|t| value::number(t, decimal)) {
                self.decimal = decimal;
                return self.become_kind(Kind::Number, values);
            }
        }
        for order in [DayOrder::DayFirst, DayOrder::MonthFirst] {
            if let Some(values) = self.all(|t| value::date(t, order)) {
                self.order = order;
                return self.become_kind(Kind::Date, values);
            }
        }
    }

    fn become_kind(&mut self, kind: Kind, values: Vec<f64>) {
        self.kind = kind;
        self.values = values;
    }

    /// `None` na primeira célula que não serve, ou se todas estão vazias.
    fn all(&self, read: impl Fn(&str) -> Option<f64>) -> Option<Vec<f64>> {
        let mut some = false;
        let mut values = Vec::new();
        for row in 0..self.texts.ends.len() {
            let text = self.text(row);
            values.push(match read(text) {
                Some(v) => {
                    some = true;
                    v
                }
                None if value::empty(text) => f64::NAN,
                None => return None,
            });
        }
        some.then_some(values)
    }
}

pub struct Table {
    pub columns: Vec<Column>,
    pub rows: usize,
    /// As abas da planilha, e qual é esta.
    pub sheets: Vec<String>,
    pub sheet: usize,
    /// O arquivo é grande demais: só o começo está aqui.
    pub partial: bool,
}

/// As extensões que viram tabela.
pub fn is(path: &Path) -> bool {
    let ext = extension(path);
    is_text(path) || ["xlsx", "xlsm", "xlsb", "xls", "ods", "parquet"].contains(&&*ext)
}

/// As que também abrem no editor.
pub fn is_text(path: &Path) -> bool {
    ["csv", "tsv"].contains(&&*extension(path))
}

fn extension(path: &Path) -> String {
    let ext = path.extension().unwrap_or_default();
    ext.to_string_lossy().to_lowercase()
}

pub fn load(path: &Path, sheet: usize) -> Result<Table, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    match &*extension(path) {
        "csv" | "tsv" => csv(path),
        "parquet" => parquet(path),
        _ if size > MAX_EXCEL => Err("planilha grande demais (mais de 60 MB)".into()),
        _ => excel(path, sheet),
    }
}

/// Monta a tabela linha por linha.
#[derive(Default)]
struct Builder {
    columns: Vec<Column>,
    rows: usize,
    size: usize,
}

impl Builder {
    fn names(&mut self, names: impl IntoIterator<Item = String>) {
        for name in names {
            self.add_column(name);
        }
    }

    fn add_column(&mut self, name: String) {
        let name = name.trim().to_string();
        let n = self.columns.len() + 1;
        let name = match name.is_empty() {
            true => format!("coluna {n}"),
            false => name,
        };
        self.columns.push(Column::new(name, self.rows));
    }

    fn row<'a>(&mut self, cells: impl Iterator<Item = &'a str>) {
        let mut seen = 0;
        for (i, cell) in cells.enumerate() {
            // linha mais comprida que o cabeçalho: nada se perde
            if i == self.columns.len() {
                self.add_column(String::new());
            }
            self.columns[i].texts.push(cell);
            self.size += cell.len();
            seen = i + 1;
        }
        for column in &mut self.columns[seen..] {
            column.texts.push("");
        }
        self.rows += 1;
    }

    fn full(&self) -> bool {
        self.size > MAX_TEXT || self.rows * self.columns.len() > MAX_CELLS
    }

    fn done(mut self, comma_first: bool, partial: bool) -> Table {
        for column in &mut self.columns {
            column.guess(comma_first);
        }
        Table {
            columns: self.columns,
            rows: self.rows,
            sheets: Vec::new(),
            sheet: 0,
            partial,
        }
    }
}

/// Uma primeira linha só de números não é cabeçalho.
fn is_header(cells: &[String]) -> bool {
    let number = |c: &String| {
        value::number(c, Decimal::Dot).is_some() || value::number(c, Decimal::Comma).is_some()
    };
    !cells.iter().filter(|c| !c.trim().is_empty()).all(number)
}

/// O que separa as colunas: o que aparece mais, e igual, nas primeiras linhas. O que está
/// entre aspas não conta.
fn separator(text: &str) -> u8 {
    let count = |sep: char| {
        let mut quoted = false;
        let lines = text.lines().filter(|l| !l.trim().is_empty()).take(10);
        let counts: Vec<usize> = lines
            .map(|line| {
                line.chars()
                    .filter(|c| {
                        quoted ^= *c == '"';
                        *c == sep && !quoted
                    })
                    .count()
            })
            .collect();
        let first = counts.first().copied().unwrap_or(0);
        let same = counts.iter().filter(|c| **c == first).count();
        (first > 0, same, first)
    };
    let best = [',', ';', '\t', '|']
        .into_iter()
        .rev()
        .max_by_key(|s| count(*s));
    match best {
        Some(sep) if count(sep).0 => sep as u8,
        _ => b',',
    }
}

fn csv(path: &Path) -> Result<Table, String> {
    use std::io::Read;
    let file = File::open(path).map_err(|e| e.to_string())?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    let mut bytes = Vec::new();
    file.take(MAX_TEXT as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let mut partial = size > bytes.len() as u64;
    if partial {
        // a última linha veio cortada
        let end = bytes.iter().rposition(|b| *b == b'\n').unwrap_or(0);
        bytes.truncate(end + 1);
    }
    let text = decode(bytes);
    let sep = separator(&text[..text.floor_char_boundary(64 * 1024)]);
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(sep)
        .from_reader(text.as_bytes());
    let mut b = Builder::default();
    let mut record = csv::StringRecord::new();
    while reader.read_record(&mut record).map_err(|e| e.to_string())? {
        if b.columns.is_empty() {
            let first: Vec<String> = record.iter().map(String::from).collect();
            if is_header(&first) {
                b.names(first);
                continue;
            }
        }
        b.row(record.iter());
        if b.full() {
            partial = true;
            break;
        }
    }
    Ok(b.done(sep == b';', partial))
}

/// O Excel brasileiro ainda salva CSV no formato antigo do Windows.
fn decode(bytes: Vec<u8>) -> String {
    if let Some((encoding, _)) = encoding_rs::Encoding::for_bom(&bytes) {
        return encoding.decode(&bytes).0.into_owned();
    }
    String::from_utf8(bytes).unwrap_or_else(|e| {
        encoding_rs::WINDOWS_1252
            .decode(e.as_bytes())
            .0
            .into_owned()
    })
}

fn excel(path: &Path, sheet: usize) -> Result<Table, String> {
    let mut book: Sheets<_> = open_workbook_auto(path).map_err(|e| e.to_string())?;
    let sheets = book.sheet_names();
    let sheet = sheet.min(sheets.len().saturating_sub(1));
    let name = sheets.get(sheet).ok_or("a planilha não tem abas")?;
    let range = book.worksheet_range(name).map_err(|e| e.to_string())?;
    let show = |cell: &Data| match cell {
        Data::Empty => String::new(),
        Data::DateTime(d) if d.is_duration() => {
            let s = (d.as_f64() * 86400.0).round() as i64;
            format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
        }
        Data::DateTime(d) => {
            let (y, m, d, h, min, s, _) = d.to_ymd_hms_milli();
            match (h, min, s) {
                (0, 0, 0) => format!("{y:04}-{m:02}-{d:02}"),
                _ => format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}:{s:02}"),
            }
        }
        Data::Bool(b) => if *b { "verdadeiro" } else { "falso" }.into(),
        other => other.to_string(),
    };
    let mut b = Builder::default();
    let mut partial = false;
    for row in range.rows() {
        let cells: Vec<String> = row.iter().map(show).collect();
        if b.columns.is_empty() && is_header(&cells) {
            b.names(cells);
            continue;
        }
        b.row(cells.iter().map(String::as_str));
        if b.full() {
            partial = true;
            break;
        }
    }
    let mut table = b.done(false, partial);
    table.sheets = sheets;
    table.sheet = sheet;
    Ok(table)
}

fn parquet(path: &Path) -> Result<Table, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let reader = SerializedFileReader::new(file).map_err(|e| e.to_string())?;
    let schema = reader
        .metadata()
        .file_metadata()
        .schema_descr()
        .root_schema();
    let mut b = Builder::default();
    b.names(schema.get_fields().iter().map(|f| f.name().to_string()));
    // as datas do pandas vêm em bilionésimos de segundo, e a biblioteca as entrega cruas
    let nanos: Vec<bool> = schema
        .get_fields()
        .iter()
        .map(|f| {
            let kind = format!("{:?}", f.get_basic_info().logical_type_ref()).to_uppercase();
            kind.contains("TIMESTAMP") && kind.contains("NANOS")
        })
        .collect();
    let mut partial = false;
    for row in reader.get_row_iter(None).map_err(|e| e.to_string())? {
        let row = row.map_err(|e| e.to_string())?;
        let cells: Vec<String> = row
            .get_column_iter()
            .zip(&nanos)
            .map(|((_, field), nanos)| match field {
                Field::Null => String::new(),
                Field::Str(s) => s.clone(),
                Field::Bool(b) => if *b { "verdadeiro" } else { "falso" }.into(),
                Field::Long(n) if *nanos => value::iso(*n as f64 / 1e9),
                Field::TimestampMillis(n) => value::iso(*n as f64 / 1e3),
                Field::TimestampMicros(n) => value::iso(*n as f64 / 1e6),
                Field::Date(days) => value::iso(f64::from(*days) * 86400.0),
                other => other.to_string(),
            })
            .collect();
        b.row(cells.iter().map(String::as_str));
        if b.full() {
            partial = true;
            break;
        }
    }
    Ok(b.done(false, partial))
}

#[cfg(test)]
pub fn from_csv(text: &str) -> Table {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.csv");
    std::fs::write(&path, text).unwrap();
    load(&path, 0).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(t: &Table) -> Vec<&str> {
        t.columns.iter().map(|c| &*c.name).collect()
    }

    #[test]
    fn tipos_e_separador() {
        let t = from_csv(
            "nome;valor;quando;cep\nAna;1.234,50;31/12/2026;01310\n\"Zé; filho\";NA;01/02/2026;04000\n",
        );
        assert_eq!(names(&t), ["nome", "valor", "quando", "cep"]);
        let kinds: Vec<_> = t.columns.iter().map(|c| c.kind).collect();
        assert_eq!(kinds, [Kind::Text, Kind::Number, Kind::Date, Kind::Text]);
        assert_eq!(t.columns[0].text(1), "Zé; filho");
        assert_eq!(t.columns[1].value(0), Some(1234.5));
        // o texto do arquivo fica como era, mesmo quando conta como vazio
        assert_eq!((t.columns[1].value(1), t.columns[1].text(1)), (None, "NA"));
    }

    #[test]
    fn linhas_tortas_e_sem_cabecalho() {
        let t = from_csv("a,b\n1\n1,2,3\n");
        assert_eq!(names(&t), ["a", "b", "coluna 3"]);
        assert_eq!(
            (t.rows, t.columns[2].text(0), t.columns[2].text(1)),
            (2, "", "3")
        );
        let t = from_csv("1,2\n3,4\n");
        assert_eq!((names(&t), t.rows), (vec!["coluna 1", "coluna 2"], 2));
        assert_eq!(from_csv("").rows, 0);
        assert_eq!(names(&from_csv("só uma\nx\n")), ["só uma"]);
    }

    #[test]
    fn letras_do_windows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.csv");
        std::fs::write(&path, b"cidade\nS\xe3o Paulo\n").unwrap();
        assert_eq!(load(&path, 0).unwrap().columns[0].text(0), "São Paulo");
        std::fs::write(&path, b"\xef\xbb\xbfcidade\nRecife\n").unwrap();
        assert_eq!(load(&path, 0).unwrap().columns[0].name, "cidade");
    }

    #[test]
    fn arquivo_estragado_nao_derruba() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.xlsx", "a.parquet", "a.xls"] {
            let path = dir.path().join(name);
            std::fs::write(&path, "isto não é uma planilha").unwrap();
            assert!(load(&path, 0).is_err(), "{name}");
        }
    }
}

/// `TABELA=arquivo cargo test --release -p ladata pesa -- --ignored --nocapture`
#[cfg(test)]
#[test]
#[ignore = "mede um arquivo grande"]
fn pesa() {
    use crate::query::{self, Filter, Sort};
    use std::time::Instant;
    let path = std::env::var("TABELA").unwrap();
    let mut last = Instant::now();
    let mut took = |what: &str| {
        println!("{what}: {:.2} s", last.elapsed().as_secs_f32());
        last = Instant::now();
    };
    let t = load(Path::new(&path), 0).unwrap();
    took(&format!("abrir {} linhas", t.rows));
    let all = query::rows(&t, &Filter::default(), None);
    for column in 0..t.columns.len() {
        let name = &t.columns[column].name;
        let down = false;
        query::rows(&t, &Filter::default(), Some(Sort { column, down }));
        took(&format!("ordenar {name}"));
        query::summary(&t, &all, column);
        took(&format!("resumir {name}"));
    }
    query::rows(&t, &Filter::read("recife", &t).unwrap(), None);
    took("buscar recife");
}
