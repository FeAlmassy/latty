//! Abre CSV, Excel, Parquet e DuckDB, sem trazer a tabela para a memória. O Parquet e o
//! DuckDB são lidos de onde estão. O CSV grande é convertido uma vez para um arquivo rápido
//! (a cópia fica guardada). Nunca escreve no arquivo da pessoa.

use std::{
    fs::{self, File},
    hash::{Hash, Hasher},
    io::{BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime},
};

use calamine::{Data, Reader, Sheets, open_workbook_auto};

use crate::{
    db::{Control, Db, Link, STOPPED, name, quote},
    formula,
    value::{self, DayOrder, Decimal},
};

/// O Excel é lido inteiro de uma vez, e cresce muito ao abrir.
const MAX_EXCEL: u64 = 60 * 1024 * 1024;
/// A partir daqui vale guardar a cópia convertida, e mostrar o começo enquanto converte.
pub const BIG: u64 = 20 * 1024 * 1024;
/// Quanto do começo serve para descobrir o formato.
const SAMPLE: u64 = 1024 * 1024;
/// As cópias guardadas: quanto podem ocupar, e por quanto tempo sem uso.
const KEEP_BYTES: u64 = 10 * 1024 * 1024 * 1024;
const KEEP_DAYS: u64 = 15;
/// Muda quando o jeito de converter muda, para as cópias antigas não valerem.
const VERSION: u32 = 1;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Text,
    Number,
    Date,
}

/// Uma coluna: o nome, o tipo, e como pedir cada coisa dela ao motor.
#[derive(Clone, Debug)]
pub struct Column {
    pub name: String,
    pub kind: Kind,
    pub decimal: Decimal,
    pub order: DayOrder,
    /// O texto a mostrar. Nunca nulo.
    pub text: String,
    /// O número, ou a data em segundos. Nulo = vazio.
    pub value: String,
    /// O tipo do número no motor, para comparar sem arredondar.
    pub unit: &'static str,
}

impl Column {
    /// A condição de estar vazia.
    pub fn empty(&self) -> String {
        match self.kind {
            Kind::Text => format!("(trim({}) = '')", self.text),
            _ => format!("({} IS NULL)", self.value),
        }
    }
}

pub struct Table {
    pub columns: Vec<Column>,
    pub rows: usize,
    /// As abas da planilha (ou as tabelas do banco), e qual é esta.
    pub sheets: Vec<String>,
    pub sheet: usize,
    /// É só o começo: o resto ainda está sendo convertido.
    pub partial: bool,
    /// Letras da célula mais larga do começo, por coluna.
    pub letters: Vec<usize>,
    /// De onde ler, e o que numera as linhas a partir de 0.
    pub from: String,
    pub id: &'static str,
    /// Faltam números na conta: um banco em que já se apagaram linhas.
    pub holes: bool,
    pub db: Db,
    /// Foi feita para um resultado: sai do motor junto com ele.
    passing: bool,
}

impl Drop for Table {
    fn drop(&mut self) {
        if self.passing
            && let Ok(link) = self.db.link(&Control::default())
        {
            link.run(&format!("DROP TABLE IF EXISTS {}", self.from))
                .ok();
        }
    }
}

fn extension(path: &Path) -> String {
    let ext = path.extension().unwrap_or_default();
    ext.to_string_lossy().to_lowercase()
}

/// As extensões que viram tabela.
pub fn is(path: &Path) -> bool {
    let ext = extension(path);
    is_sheet(path) || ext == "duckdb" || is_bank(path)
}

/// Uma tabela num arquivo só dela, e não um banco.
pub fn is_sheet(path: &Path) -> bool {
    let ext = extension(path);
    is_text(path) || ["xlsx", "xlsm", "xlsb", "xls", "ods", "parquet"].contains(&&*ext)
}

/// Um banco SQLite ou DuckDB. O nome não basta: `.db` pode ser qualquer coisa.
pub fn is_bank(path: &Path) -> bool {
    let ext = extension(path);
    ["db", "db3", "sqlite", "sqlite3", "duckdb"].contains(&&*ext) && engine(path).is_some()
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Engine {
    Sqlite,
    Duck,
}

/// Que banco é, pelo começo do arquivo.
fn engine(path: &Path) -> Option<Engine> {
    let mut head = [0; 16];
    File::open(path).ok()?.read_exact(&mut head).ok()?;
    match &head {
        b"SQLite format 3\0" => Some(Engine::Sqlite),
        h if &h[8..12] == b"DUCK" => Some(Engine::Duck),
        _ => None,
    }
}

/// Liga um banco ao motor com o nome `alias`.
pub fn attach(link: &Link, path: &Path, alias: &str, writing: bool) -> Result<(), String> {
    let sqlite = match engine(path) {
        Some(engine) => engine == Engine::Sqlite,
        None => return Err("o arquivo não é um banco SQLite nem DuckDB".into()),
    };
    if sqlite {
        load_sqlite(link)?;
    }
    let mode = match (sqlite, writing) {
        (true, true) => "(TYPE sqlite)",
        (true, false) => "(TYPE sqlite, READ_ONLY)",
        (false, true) => "",
        (false, false) => "(READ_ONLY)",
    };
    let file = quote(&path.to_string_lossy());
    link.run(&format!("ATTACH {file} AS {} {mode}", name(alias)))
}

/// O leitor de SQLite é um complemento oficial do motor, baixado uma vez só.
fn load_sqlite(link: &Link) -> Result<(), String> {
    if let Some(dir) = cache() {
        let dir = dir.with_file_name("motor");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        link.run(&format!(
            "SET extension_directory = {}",
            quote(&dir.to_string_lossy())
        ))?;
    }
    if link.run("LOAD sqlite").is_ok() {
        return Ok(());
    }
    link.run("INSTALL sqlite; LOAD sqlite").map_err(|e| {
        format!("na primeira vez, o leitor de SQLite é baixado da internet, e não deu: {e}")
    })
}

/// As que também abrem no editor.
pub fn is_text(path: &Path) -> bool {
    ["csv", "tsv"].contains(&&*extension(path))
}

/// O começo de um CSV grande que ainda não foi convertido, para mostrar na hora.
pub fn preview(path: &Path, control: &Control) -> Option<Table> {
    let size = fs::metadata(path).ok()?.len();
    if !is_text(path) || size < BIG || cached(path).is_some_and(|c| c.exists()) {
        return None;
    }
    let sample = Sample::read(path, SAMPLE).ok()?;
    let temp = Temp::new();
    sample.write(&temp.0).ok()?;
    let db = Db::new().ok()?;
    let link = db.link(control).ok()?;
    let mut table = import(db, link, &temp.0, &sample.whole(), None).ok()?;
    table.partial = true;
    Some(table)
}

pub fn load(path: &Path, sheet: usize, control: &Control) -> Result<Table, String> {
    let size = fs::metadata(path).map_err(|e| e.to_string())?.len();
    match &*extension(path) {
        "csv" | "tsv" => csv(path, size, control),
        "parquet" => parquet(path, control),
        "duckdb" | "db" | "db3" | "sqlite" | "sqlite3" => match engine(path) {
            Some(Engine::Sqlite) => sqlite(path, sheet, control),
            _ => duckdb(path, sheet, control),
        },
        _ if size > MAX_EXCEL => Err(
            "planilha grande demais (mais de 60 MB). Salve como CSV, que abre de qualquer tamanho"
                .into(),
        ),
        _ => excel(path, sheet, control),
    }
}

/// Um arquivo de passagem, apagado no fim.
struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join("ladata");
        fs::create_dir_all(&dir).ok();
        Self(dir.join(format!("{}-{n}.csv", std::process::id())))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_file(&self.0).ok();
    }
}

/// O que se descobre olhando o começo.
struct Shape {
    separator: u8,
    names: Option<Vec<String>>,
    width: usize,
    /// Os formatos em que cada coluna coube até agora, do mais provável ao menos.
    guesses: Vec<Vec<Guess>>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Guess {
    Number(Decimal),
    Date(DayOrder),
}

impl Guess {
    fn fits(self, text: &str) -> bool {
        let read = match self {
            Guess::Number(d) => value::number(text, d),
            Guess::Date(o) => value::date(text, o),
        };
        read.is_some() || value::empty(text)
    }

    fn sql(self, x: &str) -> String {
        match self {
            Guess::Number(d) => formula::number(x, d),
            Guess::Date(o) => formula::date(x, o),
        }
    }
}

/// As primeiras linhas de um texto separado.
struct Sample {
    separator: u8,
    header: bool,
    rows: Vec<Vec<String>>,
}

impl Sample {
    fn read(path: &Path, size: u64) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        let all = file.metadata().map_err(|e| e.to_string())?.len();
        let mut bytes = Vec::new();
        file.take(size)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        let encoding = encoding(&bytes, all > size);
        let mut text = encoding.decode(&bytes).0.into_owned();
        if all > size {
            // a última linha veio cortada
            text.truncate(text.rfind('\n').map_or(0, |i| i + 1));
        }
        let separator = separator(&text[..text.floor_char_boundary(64 * 1024)]);
        let mut rows = Vec::new();
        for row in reader(separator, text.as_bytes()).records() {
            let row = row.map_err(|e| e.to_string())?;
            rows.push(row.iter().map(String::from).collect());
        }
        let header = rows.first().is_some_and(|r: &Vec<String>| is_header(r));
        Ok(Self {
            separator,
            header,
            rows,
        })
    }

    fn shape(&self) -> Shape {
        let width = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        let body = &self.rows[usize::from(self.header)..];
        let commas = match self.separator {
            b';' => [Decimal::Comma, Decimal::Dot],
            _ => [Decimal::Dot, Decimal::Comma],
        };
        let all = [
            Guess::Number(commas[0]),
            Guess::Number(commas[1]),
            Guess::Date(DayOrder::DayFirst),
            Guess::Date(DayOrder::MonthFirst),
        ];
        let cell = |row: &'_ Vec<String>, i: usize| row.get(i).cloned().unwrap_or_default();
        let guesses = (0..width)
            .map(|i| {
                let fits = |g: &Guess| body.iter().all(|row| g.fits(&cell(row, i)));
                all.into_iter().filter(fits).collect()
            })
            .collect();
        Shape {
            separator: self.separator,
            names: self.header.then(|| self.rows[0].clone()),
            width,
            guesses,
        }
    }

    /// O formato de um arquivo escrito por `write`.
    fn whole(&self) -> Shape {
        Shape {
            separator: b',',
            ..self.shape()
        }
    }

    /// Grava as linhas de um jeito que o motor sempre entende.
    fn write(&self, to: &Path) -> Result<(), String> {
        let width = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        let mut out = writer(to)?;
        for row in &self.rows {
            let empty = std::iter::repeat_n("", width - row.len());
            let cells = row.iter().map(String::as_str).chain(empty);
            out.write_record(cells).map_err(|e| e.to_string())?;
        }
        out.flush().map_err(|e| e.to_string())
    }
}

fn reader<R: Read>(separator: u8, from: R) -> csv::Reader<R> {
    csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(separator)
        .from_reader(from)
}

fn writer(to: &Path) -> Result<csv::Writer<BufWriter<File>>, String> {
    let file = File::create(to).map_err(|e| e.to_string())?;
    Ok(csv::WriterBuilder::new()
        .quote_style(csv::QuoteStyle::Always)
        .from_writer(BufWriter::with_capacity(1 << 20, file)))
}

/// O Excel brasileiro ainda salva CSV no formato antigo do Windows.
fn encoding(bytes: &[u8], cut: bool) -> &'static encoding_rs::Encoding {
    if let Some((encoding, _)) = encoding_rs::Encoding::for_bom(bytes) {
        return encoding;
    }
    match std::str::from_utf8(bytes) {
        Ok(_) => encoding_rs::UTF_8,
        // o corte caiu no meio de uma letra
        Err(e) if cut && e.error_len().is_none() => encoding_rs::UTF_8,
        Err(_) => encoding_rs::WINDOWS_1252,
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

fn csv(path: &Path, size: u64, control: &Control) -> Result<Table, String> {
    csv_kept(path, size, cached(path).filter(|_| size >= BIG), control)
}

/// `keep`: onde guardar a cópia convertida.
fn csv_kept(
    path: &Path,
    size: u64,
    keep: Option<PathBuf>,
    control: &Control,
) -> Result<Table, String> {
    if let Some(keep) = &keep
        && keep.exists()
    {
        match reopen(keep, control) {
            Ok(table) => return Ok(table),
            Err(e) if e == STOPPED => return Err(e),
            // uma cópia estragada não pode impedir de abrir
            Err(_) => drop(fs::remove_file(keep)),
        }
    }
    let sample = Sample::read(path, SAMPLE)?;
    let keep = keep.as_deref();
    if size > SAMPLE {
        let db = Db::new()?;
        let link = db.link(control)?;
        match import(db, link, path, &sample.shape(), keep) {
            Err(_) if !control.stopped() => {}
            done => return done,
        }
        // linhas tortas, aspas soltas ou letras antigas: arruma numa cópia e tenta de novo
        let temp = Temp::new();
        let width = repair(path, &temp.0, sample.separator, control)?;
        let mut shape = sample.whole();
        shape.width = width;
        shape.guesses.resize(width, Vec::new());
        let db = Db::new()?;
        let link = db.link(&Control::default())?;
        return import(db, link, &temp.0, &shape, keep);
    }
    let temp = Temp::new();
    sample.write(&temp.0)?;
    let db = Db::new()?;
    let link = db.link(control)?;
    import(db, link, &temp.0, &sample.whole(), keep)
}

/// Passa o arquivo inteiro para UTF-8, com todas as linhas do mesmo tamanho.
fn repair(path: &Path, to: &Path, separator: u8, control: &Control) -> Result<usize, String> {
    let plain = Temp::new();
    let text = |e: std::io::Error| e.to_string();
    {
        let mut bytes = Vec::new();
        File::open(path)
            .map_err(text)?
            .take(3)
            .read_to_end(&mut bytes)
            .map_err(text)?;
        let encoding = match encoding_rs::Encoding::for_bom(&bytes) {
            Some((encoding, _)) => encoding,
            None if is_utf8(path)? => encoding_rs::UTF_8,
            None => encoding_rs::WINDOWS_1252,
        };
        let mut decoder = encoding.new_decoder();
        let mut from = File::open(path).map_err(text)?;
        let mut out = File::create(&plain.0).map_err(text)?;
        let mut piece = vec![0; 1 << 20];
        let mut letters = String::with_capacity(4 << 20);
        loop {
            if control.stopped() {
                return Err(STOPPED.into());
            }
            let n = from.read(&mut piece).map_err(text)?;
            letters.clear();
            let _ = decoder.decode_to_string(&piece[..n], &mut letters, n == 0);
            out.write_all(letters.as_bytes()).map_err(text)?;
            if n == 0 {
                break;
            }
        }
    }
    let open = || -> Result<_, String> {
        let file = File::open(&plain.0).map_err(text)?;
        Ok(reader(separator, BufReader::with_capacity(1 << 20, file)))
    };
    let mut row = csv::ByteRecord::new();
    let mut width = 0;
    let mut from = open()?;
    while from.read_byte_record(&mut row).map_err(|e| e.to_string())? {
        width = width.max(row.len());
    }
    let mut from = open()?;
    let mut out = writer(to)?;
    while from.read_byte_record(&mut row).map_err(|e| e.to_string())? {
        if control.stopped() {
            return Err(STOPPED.into());
        }
        for _ in row.len()..width {
            row.push_field(b"");
        }
        out.write_byte_record(&row).map_err(|e| e.to_string())?;
    }
    out.flush().map_err(text)?;
    Ok(width)
}

fn is_utf8(path: &Path) -> Result<bool, String> {
    let mut from = File::open(path).map_err(|e| e.to_string())?;
    let mut piece = vec![0; 1 << 20];
    let mut kept = 0;
    loop {
        let n = from.read(&mut piece[kept..]).map_err(|e| e.to_string())?;
        let end = kept + n;
        match std::str::from_utf8(&piece[..end]) {
            Ok(_) => kept = 0,
            Err(e) if n > 0 && e.error_len().is_none() => {
                piece.copy_within(e.valid_up_to()..end, 0);
                kept = end - e.valid_up_to();
            }
            Err(_) => return Ok(false),
        }
        if n == 0 {
            return Ok(true);
        }
    }
}

/// Converte um CSV para dentro do motor: em `keep`, ou só na memória.
fn import(
    db: Db,
    link: Link,
    path: &Path,
    shape: &Shape,
    keep: Option<&Path>,
) -> Result<Table, String> {
    if shape.width == 0 {
        link.run("CREATE SCHEMA src; CREATE TABLE src.t (c0 VARCHAR)")?;
        return Ok(Table::new(db, Vec::new(), "src.t".into(), "rowid"));
    }
    // escreve ao lado e troca o nome no fim, para nunca sobrar uma cópia pela metade
    let part = keep.map(|k| k.with_extension(format!("parte-{}", std::process::id())));
    let result = fill(&link, path, shape, part.as_deref());
    if let (Some(part), Some(keep)) = (&part, keep) {
        let moved = result
            .and_then(|()| link.run("DETACH src"))
            .and_then(|()| fs::rename(part, keep).map_err(|e| e.to_string()));
        if let Err(e) = moved {
            drop((link, db));
            fs::remove_file(part).ok();
            return Err(e);
        }
        clean(keep);
        return attach_kept(db, link, keep);
    }
    result?;
    converted(db, link)
}

fn fill(link: &Link, path: &Path, shape: &Shape, part: Option<&Path>) -> Result<(), String> {
    match part {
        Some(part) => {
            fs::remove_file(part).ok();
            link.run(&format!("ATTACH {} AS src", quote(&part.to_string_lossy())))?;
        }
        None => link.run("CREATE SCHEMA src")?,
    }
    let types: Vec<_> = (0..shape.width)
        .map(|i| format!("'c{i}': 'VARCHAR'"))
        .collect();
    let values = shape.guesses.iter().enumerate().filter_map(|(i, g)| {
        let sql = g.first()?.sql(&format!("c{i}"));
        Some(format!(", {sql} AS v{i}"))
    });
    link.run(&format!(
        "CREATE TABLE src.t AS SELECT *{} FROM read_csv({}, auto_detect = false, header = {}, \
         delim = {}, quote = '\"', escape = '\"', columns = {{{}}})",
        values.collect::<String>(),
        quote(&path.to_string_lossy()),
        shape.names.is_some(),
        quote(&(shape.separator as char).to_string()),
        types.join(", "),
    ))?;
    link.run(
        "CREATE TABLE src.meta (i INTEGER, name VARCHAR, kind VARCHAR, comma BOOLEAN, \
         month BOOLEAN, value VARCHAR)",
    )?;
    for (i, guesses) in shape.guesses.iter().enumerate() {
        let found = fitting(link, i, guesses)?;
        let given = shape.names.as_ref().and_then(|n| n.get(i));
        let named = given.map_or("", |n| n.trim());
        let named = match named.is_empty() {
            true => format!("coluna {}", i + 1),
            false => named.to_string(),
        };
        let (kind, comma, month) = match found {
            None => ("texto", false, false),
            Some((Guess::Number(d), _)) => ("numero", d == Decimal::Comma, false),
            Some((Guess::Date(o), _)) => ("data", false, o == DayOrder::MonthFirst),
        };
        let value = found.map(|f| f.1).unwrap_or_default();
        link.run(&format!(
            "INSERT INTO src.meta VALUES ({i}, {}, '{kind}', {comma}, {month}, {})",
            quote(&named),
            quote(&value)
        ))?;
    }
    Ok(())
}

/// O primeiro formato que serve para a coluna inteira, e não só para o começo.
fn fitting(link: &Link, i: usize, guesses: &[Guess]) -> Result<Option<(Guess, String)>, String> {
    for (n, guess) in guesses.iter().enumerate() {
        // o mais provável já foi calculado na conversão
        let value = match n {
            0 => format!("v{i}"),
            _ => guess.sql(&format!("c{i}")),
        };
        let empty = formula::empty(&format!("c{i}"));
        let sql = format!(
            "SELECT count(v), count(*) FILTER (v IS NULL AND NOT coalesce({empty}, true)) \
             FROM (SELECT c{i}, {value} AS v FROM src.t)"
        );
        let (good, bad): (i64, i64) = link.one(&sql, |r| Ok((r.get(0)?, r.get(1)?)))?;
        if good > 0 && bad == 0 {
            return Ok(Some((*guess, value)));
        }
    }
    Ok(None)
}

fn reopen(keep: &Path, control: &Control) -> Result<Table, String> {
    let db = Db::new()?;
    let link = db.link(control)?;
    let table = attach_kept(db, link, keep)?;
    // marca o uso, para a limpeza saber qual é a mais antiga
    if let Ok(file) = File::options().append(true).open(keep) {
        file.set_modified(SystemTime::now()).ok();
    }
    Ok(table)
}

fn attach_kept(db: Db, link: Link, keep: &Path) -> Result<Table, String> {
    let file = quote(&keep.to_string_lossy());
    link.run(&format!("ATTACH {file} AS src (READ_ONLY)"))?;
    converted(db, link)
}

/// A tabela que `fill` montou.
fn converted(db: Db, link: Link) -> Result<Table, String> {
    let columns = link.all(
        "SELECT i, name, kind, comma, month, value FROM src.meta ORDER BY i",
        [],
        |r| {
            let (i, kind, value): (i32, String, String) = (r.get(0)?, r.get(2)?, r.get(5)?);
            Ok(Column {
                name: r.get(1)?,
                kind: match &*kind {
                    "numero" => Kind::Number,
                    "data" => Kind::Date,
                    _ => Kind::Text,
                },
                decimal: if r.get(3)? {
                    Decimal::Comma
                } else {
                    Decimal::Dot
                },
                order: if r.get(4)? {
                    DayOrder::MonthFirst
                } else {
                    DayOrder::DayFirst
                },
                text: format!("coalesce(c{i}, '')"),
                value: if value.is_empty() {
                    "NULL::DOUBLE".into()
                } else {
                    value
                },
                unit: "DOUBLE",
            })
        },
    )?;
    Table::new(db, columns, "src.t".into(), "rowid").measure(link)
}

/// Onde ficam as cópias convertidas.
pub fn cache() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("LADATA_CACHE") {
        return Some(dir.into());
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let base = match std::env::var_os("XDG_CACHE_HOME") {
        Some(dir) => dir.into(),
        None if cfg!(target_os = "macos") => home.join("Library/Caches"),
        None => home.join(".cache"),
    };
    Some(base.join("latty/tabelas"))
}

/// A cópia deste arquivo, do jeito que ele está agora.
fn cached(path: &Path) -> Option<PathBuf> {
    let path = path.canonicalize().ok()?;
    let data = fs::metadata(&path).ok()?;
    let mut hash = std::hash::DefaultHasher::new();
    (VERSION, &path, data.len(), data.modified().ok()?).hash(&mut hash);
    let dir = cache()?;
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join(format!("{:016x}.duckdb", hash.finish())))
}

/// Apaga as cópias velhas, e as mais antigas se ocuparem demais. `keep` fica.
fn clean(keep: &Path) {
    let Some(files) = keep.parent().and_then(|d| fs::read_dir(d).ok()) else {
        return;
    };
    let mut files: Vec<_> = files
        .flatten()
        .filter_map(|f| {
            let data = f.metadata().ok()?;
            Some((data.modified().ok()?, data.len(), f.path()))
        })
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    let mut total = 0;
    for (when, size, path) in files {
        total += size;
        let old = when.elapsed().unwrap_or_default() > Duration::from_secs(KEEP_DAYS * 86400);
        // "parte" recente pode ser de outra janela, ainda convertendo
        let busy = path.extension().is_some_and(|e| e != "duckdb") && !old;
        if path != keep && !busy && (old || total > KEEP_BYTES) {
            fs::remove_file(path).ok();
        }
    }
}

impl Table {
    fn new(db: Db, columns: Vec<Column>, from: String, id: &'static str) -> Self {
        Self {
            letters: vec![0; columns.len()],
            columns,
            rows: 0,
            sheets: Vec::new(),
            sheet: 0,
            partial: false,
            from,
            id,
            holes: false,
            db,
            passing: false,
        }
    }

    /// Conta as linhas e mede a largura das primeiras.
    fn measure(self, link: Link) -> Result<Self, String> {
        self.measured(&link)
    }

    fn measured(mut self, link: &Link) -> Result<Self, String> {
        let (from, id) = (&self.from, self.id);
        let rows: i64 = link.one(&format!("SELECT count(*) FROM {from}"), |r| r.get(0))?;
        self.rows = rows as usize;
        let sizes = self
            .columns
            .iter()
            .map(|c| format!("coalesce(max(length(left({}, 40))), 0)::BIGINT", c.text));
        let sizes = sizes.collect::<Vec<_>>().join(", ");
        if !sizes.is_empty() {
            let n = self.columns.len();
            self.letters = link.one(
                &format!("SELECT {sizes} FROM (SELECT * FROM {from} WHERE {id} < 300)"),
                |r| (0..n).map(|i| Ok(r.get::<_, i64>(i)? as usize)).collect(),
            )?;
        }
        Ok(self)
    }
}

/// As colunas de uma tabela que já tem tipos.
fn typed(link: &Link, from: &str) -> Result<Vec<Column>, String> {
    let sql = format!("SELECT column_name, column_type FROM (DESCRIBE SELECT * FROM {from})");
    let columns = link.all(&sql, [], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    let columns = columns.into_iter().filter(|c| c.0 != "file_row_number");
    Ok(columns
        .map(|(title, kind)| {
            let c = name(&title);
            let text = |sql: String| format!("coalesce({sql}, '')");
            let plain = text(format!("{c}::VARCHAR"));
            let whole = ["TINYINT", "SMALLINT", "INTEGER", "BIGINT", "HUGEINT"];
            let whole = whole.contains(&kind.trim_start_matches('U'));
            let (kind, text, value, unit) = match &*kind {
                "VARCHAR" => (Kind::Text, text(c.clone()), None, "DOUBLE"),
                "BOOLEAN" => {
                    let sql = format!("CASE WHEN {c} THEN 'verdadeiro' WHEN NOT {c} THEN 'falso' END");
                    (Kind::Text, text(sql), None, "DOUBLE")
                }
                "FLOAT" | "DOUBLE" => {
                    let value = format!("CASE WHEN isfinite({c}) THEN {c} END");
                    let unit = if kind == "FLOAT" { "FLOAT" } else { "DOUBLE" };
                    (Kind::Number, plain, Some(value), unit)
                }
                "DATE" => (Kind::Date, plain, Some(format!("epoch({c})")), "DOUBLE"),
                k if k.starts_with("TIMESTAMP") => {
                    let t = format!("{c}::TIMESTAMP");
                    // meia-noite em ponto é só uma data
                    let sql = format!(
                        "CASE WHEN {t} = date_trunc('day', {t}) THEN ({t})::DATE::VARCHAR ELSE ({t})::VARCHAR END"
                    );
                    (Kind::Date, text(sql), Some(format!("epoch({t})")), "DOUBLE")
                }
                k if whole || k.starts_with("DECIMAL") => (Kind::Number, plain, Some(c.clone()), "DOUBLE"),
                _ => (Kind::Text, plain, None, "DOUBLE"),
            };
            Column {
                name: title,
                kind,
                decimal: Decimal::Dot,
                order: DayOrder::DayFirst,
                text,
                value: value.unwrap_or_else(|| "NULL::DOUBLE".into()),
                unit,
            }
        })
        .collect())
}

fn parquet(path: &Path, control: &Control) -> Result<Table, String> {
    let db = Db::new()?;
    let link = db.link(control)?;
    let file = quote(&path.to_string_lossy());
    let from = format!("read_parquet({file}, file_row_number = true)");
    let columns = typed(&link, &from)?;
    Table::new(db, columns, from, "file_row_number").measure(link)
}

fn duckdb(path: &Path, sheet: usize, control: &Control) -> Result<Table, String> {
    let db = Db::new()?;
    let link = db.link(control)?;
    let file = quote(&path.to_string_lossy());
    link.run(&format!("ATTACH {file} AS src (READ_ONLY)"))?;
    let tables = link.all(
        "SELECT schema_name, table_name FROM duckdb_tables() WHERE database_name = 'src' ORDER BY ALL",
        [],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    )?;
    let sheet = sheet.min(tables.len().saturating_sub(1));
    let (schema, table) = tables.get(sheet).ok_or("o banco não tem tabelas")?;
    let from = format!("src.{}.{}", name(schema), name(table));
    let columns = typed(&link, &from)?;
    let db_link = db.link(control)?;
    let mut table = Table::new(db, columns, from, "rowid").measure(db_link)?;
    let last: i64 = link.one(
        &format!("SELECT coalesce(max(rowid), -1) FROM {}", table.from),
        |r| r.get(0),
    )?;
    table.holes = last + 1 != table.rows as i64;
    table.sheets = tables.into_iter().map(|t| t.1).collect();
    table.sheet = sheet;
    Ok(table)
}

/// As linhas de um SQLite não são numeradas em sequência: copia a tabela para o motor.
fn sqlite(path: &Path, sheet: usize, control: &Control) -> Result<Table, String> {
    let db = Db::new()?;
    let link = db.link(control)?;
    attach(&link, path, "src", false)?;
    let tables = link.all(
        "SELECT table_name FROM information_schema.tables WHERE table_catalog = 'src' ORDER BY ALL",
        [],
        |r| r.get::<_, String>(0),
    )?;
    let sheet = sheet.min(tables.len().saturating_sub(1));
    let table = tables.get(sheet).ok_or("o banco não tem tabelas")?;
    let copy = format!(
        "CREATE OR REPLACE TABLE memory.main.t AS SELECT * FROM src.main.{}",
        name(table)
    );
    if let Err(e) = link.run(&copy) {
        if control.stopped() {
            return Err(e);
        }
        // o SQLite aceita texto numa coluna de números: aí vem tudo como texto
        link.run("DETACH src; SET sqlite_all_varchar = true")?;
        attach(&link, path, "src", false)?;
        link.run(&copy)?;
    }
    link.run("DETACH src")?;
    let columns = typed(&link, "memory.main.t")?;
    let mut table = Table::new(db, columns, "memory.main.t".into(), "rowid").measure(link)?;
    (table.sheets, table.sheet) = (tables, sheet);
    Ok(table)
}

/// Guarda o que um comando devolve, para mostrar como qualquer tabela. Diz se cortou.
pub fn result(db: &Db, link: &Link, source: &str, most: usize) -> Result<(Table, bool), String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let from = format!("memory.main.latty_resultado{n}");
    link.run(&format!(
        "CREATE TABLE {from} AS SELECT * FROM {source} LIMIT {}",
        most + 1
    ))?;
    let mut table = Table::new(db.share()?, Vec::new(), from.clone(), "rowid");
    table.passing = true;
    table.columns = typed(link, &from)?;
    table.letters = vec![0; table.columns.len()];
    let mut table = table.measured(link)?;
    let cut = table.rows > most;
    if cut {
        link.run(&format!("DELETE FROM {from} WHERE rowid >= {most}"))?;
        table.rows = most;
    }
    Ok((table, cut))
}

/// O tipo de uma coluna do motor.
pub fn kind(kind: &str) -> Kind {
    let number = [
        "TINYINT", "SMALLINT", "INTEGER", "BIGINT", "HUGEINT", "FLOAT", "DOUBLE",
    ];
    match kind {
        k if number.contains(&k.trim_start_matches('U')) || k.starts_with("DECIMAL") => {
            Kind::Number
        }
        k if k == "DATE" || k.starts_with("TIMESTAMP") => Kind::Date,
        _ => Kind::Text,
    }
}

/// Mostra uma planilha aos comandos com o nome `title`, e cada coluna com o seu tipo.
pub fn view(
    link: &Link,
    path: &Path,
    sheet: usize,
    n: usize,
    title: &str,
    control: &Control,
) -> Result<(), String> {
    let title = format!("memory.main.{}", name(title));
    if extension(path) == "parquet" {
        let file = quote(&path.to_string_lossy());
        return link.run(&format!(
            "CREATE VIEW {title} AS SELECT * FROM read_parquet({file})"
        ));
    }
    let size = fs::metadata(path).map_err(|e| e.to_string())?.len();
    let keep = cached(path).ok_or("não há onde guardar a cópia convertida")?;
    let keep = match is_text(path) {
        true => keep,
        false => keep.with_extension(format!("aba{sheet}.duckdb")),
    };
    // as colunas já vêm conferidas de quem abre a tabela
    let columns = match is_text(path) {
        true => csv_kept(path, size, Some(keep.clone()), control)?
            .columns
            .clone(),
        false => match reopen(&keep, control) {
            Ok(table) => table.columns.clone(),
            Err(_) if size > MAX_EXCEL => return Err("planilha grande demais".into()),
            Err(_) => excel_kept(path, sheet, Some(&keep), control)?
                .columns
                .clone(),
        },
    };
    let alias = format!("latty_arquivo{n}");
    let file = quote(&keep.to_string_lossy());
    link.run(&format!(
        "ATTACH IF NOT EXISTS {file} AS {alias} (READ_ONLY)"
    ))?;
    let from = format!("{alias}.main.t");
    // inteiro aparece sem vírgula, e dia sem hora
    let whole: Vec<String> = columns
        .iter()
        .map(|c| {
            let v = &c.value;
            let test = match c.kind {
                Kind::Number => format!("{v} = floor({v}) AND abs({v}) < 9e15"),
                Kind::Date => format!("{v} % 86400 = 0"),
                Kind::Text => "true".into(),
            };
            format!("coalesce(bool_and({test}), false)")
        })
        .collect();
    let whole: Vec<bool> = match whole.is_empty() {
        true => return Err("está vazia".into()),
        false => link.one(&format!("SELECT {} FROM {from}", whole.join(", ")), |r| {
            (0..columns.len()).map(|i| r.get(i)).collect()
        })?,
    };
    let mut used: Vec<String> = Vec::new();
    let mut parts = Vec::new();
    for (c, whole) in columns.iter().zip(whole) {
        let (v, x) = (&c.value, &c.text);
        let sql = match (c.kind, whole) {
            (Kind::Text, _) => format!("nullif({x}, '')"),
            (Kind::Number, true) => format!("({v})::BIGINT"),
            (Kind::Number, false) => format!("({v})::DOUBLE"),
            (Kind::Date, true) => format!("make_timestamp((({v}) * 1000000)::BIGINT)::DATE"),
            (Kind::Date, false) => format!("make_timestamp((({v}) * 1000000)::BIGINT)"),
        };
        // dois nomes iguais não cabem numa tabela
        let mut title = c.name.clone();
        let mut n = 2;
        while used.contains(&title.to_lowercase()) {
            title = format!("{}_{n}", c.name);
            n += 1;
        }
        used.push(title.to_lowercase());
        parts.push(format!("{sql} AS {}", name(&title)));
    }
    link.run(&format!(
        "CREATE VIEW {title} AS SELECT {} FROM {from}",
        parts.join(", ")
    ))
}

fn excel(path: &Path, sheet: usize, control: &Control) -> Result<Table, String> {
    excel_kept(path, sheet, None, control)
}

fn excel_kept(
    path: &Path,
    sheet: usize,
    keep: Option<&Path>,
    control: &Control,
) -> Result<Table, String> {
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
    let rows: Vec<Vec<String>> = range
        .rows()
        .map(|row| row.iter().map(show).collect())
        .collect();
    let sample = Sample {
        separator: b',',
        header: rows.first().is_some_and(|r| is_header(r)),
        rows,
    };
    let temp = Temp::new();
    sample.write(&temp.0)?;
    let db = Db::new()?;
    let link = db.link(control)?;
    let mut table = import(db, link, &temp.0, &sample.shape(), keep)?;
    table.sheets = sheets;
    table.sheet = sheet;
    Ok(table)
}

#[cfg(test)]
pub fn from_csv(text: &str) -> std::sync::Arc<Table> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.csv");
    fs::write(&path, text).unwrap();
    load(&path, 0, &Control::default()).unwrap().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::{self, Filter};

    fn names(t: &Table) -> Vec<&str> {
        t.columns.iter().map(|c| &*c.name).collect()
    }

    fn kinds(t: &Table) -> Vec<Kind> {
        t.columns.iter().map(|c| c.kind).collect()
    }

    fn open(path: &Path) -> std::sync::Arc<Table> {
        load(path, 0, &Control::default()).unwrap().into()
    }

    /// As células de uma linha.
    fn row(t: &std::sync::Arc<Table>, at: usize) -> Vec<String> {
        let c = Control::default();
        let all = query::find(t, &Filter::default(), None, false, &c).unwrap();
        let page = query::page(&all, at..at + 1, 0..99, &c).unwrap();
        let cells = (0..t.columns.len()).map(|i| page.cell(at, i).unwrap().text.clone());
        cells.collect()
    }

    #[test]
    fn tipos_e_separador() {
        let t = from_csv(
            "nome;valor;quando;cep\nAna;1.234,50;31/12/2026;01310\n\"Zé; filho\";NA;01/02/2026;04000\n",
        );
        assert_eq!(names(&t), ["nome", "valor", "quando", "cep"]);
        assert_eq!(
            kinds(&t),
            [Kind::Text, Kind::Number, Kind::Date, Kind::Text]
        );
        assert_eq!(row(&t, 0), ["Ana", "1.234,50", "31/12/2026", "01310"]);
        // o texto do arquivo fica como era, mesmo quando conta como vazio
        assert_eq!(row(&t, 1), ["Zé; filho", "NA", "01/02/2026", "04000"]);
    }

    #[test]
    fn linhas_tortas_e_sem_cabecalho() {
        let t = from_csv("a,b\n1\n1,2,3\n");
        assert_eq!(names(&t), ["a", "b", "coluna 3"]);
        assert_eq!(
            (t.rows, row(&t, 0), row(&t, 1)),
            (
                2,
                vec!["1".into(), "".into(), "".into()],
                vec!["1".into(), "2".into(), "3".into()]
            )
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
        fs::write(&path, b"cidade\nS\xe3o Paulo\n").unwrap();
        assert_eq!(row(&open(&path), 0), ["São Paulo"]);
        fs::write(&path, b"\xef\xbb\xbfcidade\nRecife\n").unwrap();
        assert_eq!(names(&open(&path)), ["cidade"]);
    }

    /// Passou do pedaço que serve de amostra: o que só aparece depois também vale.
    #[test]
    fn surpresas_no_fim_de_um_arquivo_maior() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.csv");
        let head = "dia,valor,codigo,nome\n";
        let body = "01/02/2026,10,7,Ana\n".repeat(80_000);
        assert!((head.len() + body.len()) as u64 > SAMPLE);
        let with = |end: &[u8]| {
            fs::write(&path, [head.as_bytes(), body.as_bytes(), end].concat()).unwrap();
            open(&path)
        };
        let t = with(b"03/02/2026,11,8,Bia\n");
        assert_eq!(
            kinds(&t),
            [Kind::Date, Kind::Number, Kind::Number, Kind::Text]
        );
        assert_eq!((t.rows, row(&t, 80_000)[3].as_str()), (80_001, "Bia"));
        // mês primeiro, milhar, código com zero, letra do Windows, e uma célula a mais
        let t = with(b"12/31/2026,\"1,000\",007,S\xe3o,mais\n");
        assert_eq!(kinds(&t)[..3], [Kind::Date, Kind::Number, Kind::Text]);
        assert_eq!(t.columns[0].order, DayOrder::MonthFirst);
        assert_eq!(
            row(&t, 80_000),
            ["12/31/2026", "1,000", "007", "São", "mais"]
        );
        assert_eq!(row(&t, 0), ["01/02/2026", "10", "7", "Ana", ""]);
    }

    #[test]
    fn copia_guardada() {
        let dir = tempfile::tempdir().unwrap();
        let (path, keep) = (dir.path().join("t.csv"), dir.path().join("c/k.duckdb"));
        fs::create_dir(dir.path().join("c")).unwrap();
        fs::write(&path, "nome;valor\nAna;1,5\nBia;2,5\n").unwrap();
        let sample = Sample::read(&path, SAMPLE).unwrap();
        let control = Control::default();
        let db = Db::new().unwrap();
        let link = db.link(&control).unwrap();
        let first: std::sync::Arc<Table> = import(db, link, &path, &sample.shape(), Some(&keep))
            .unwrap()
            .into();
        // abre de novo, mesmo com a primeira ainda aberta
        let second: std::sync::Arc<Table> = reopen(&keep, &control).unwrap().into();
        for t in [&first, &second] {
            assert_eq!((t.rows, kinds(t)), (2, vec![Kind::Text, Kind::Number]));
            assert_eq!(
                (t.columns[1].decimal, row(t, 1)),
                (Decimal::Comma, vec!["Bia".into(), "2,5".into()])
            );
        }
        assert_eq!(fs::read_dir(keep.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn arquivo_estragado_nao_derruba() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.xlsx", "a.parquet", "a.xls", "a.duckdb"] {
            let path = dir.path().join(name);
            fs::write(&path, "isto não é uma planilha").unwrap();
            assert!(load(&path, 0, &Control::default()).is_err(), "{name}");
        }
    }
}

/// `TABELA=arquivo cargo test --release -p ladata pesa -- --ignored --nocapture`
#[cfg(test)]
#[test]
#[ignore = "mede um arquivo grande"]
fn pesa() {
    use crate::query::{self, Filter, Sort};
    use std::{sync::Arc, time::Instant};
    let path = PathBuf::from(std::env::var("TABELA").unwrap());
    let mut last = Instant::now();
    let mut took = |what: &str| {
        println!("{what}: {:.2} s", last.elapsed().as_secs_f32());
        last = Instant::now();
    };
    let c = &Control::default();
    if preview(&path, c).is_some() {
        took("mostrar o começo");
    }
    let t = Arc::new(load(&path, 0, c).unwrap());
    took(&format!("abrir {} linhas", t.rows));
    drop(load(&path, 0, c).unwrap());
    took("abrir de novo");
    let none = Filter::default();
    let all = query::find(&t, &none, None, false, c).unwrap();
    query::page(&all, t.rows / 2..t.rows / 2 + 400, 0..40, c).unwrap();
    took("pular para o meio");
    for column in 0..t.columns.len() {
        let name = &t.columns[column].name;
        let sort = Some(Sort {
            column,
            down: false,
        });
        query::find(&t, &none, sort, true, c).unwrap();
        took(&format!("ordenar {name}, primeiras"));
        let rows = query::find(&t, &none, sort, false, c).unwrap();
        took(&format!("ordenar {name}, todas"));
        query::page(&rows, t.rows / 2..t.rows / 2 + 400, 0..40, c).unwrap();
        took("  pular para o meio");
        query::summary(&t, &none, column, c).unwrap();
        took(&format!("resumir {name}"));
        query::median(&t, &none, column, c).unwrap();
        took("  mediana");
    }
    let rows = query::find(&t, &Filter::read("recife", &t).unwrap(), None, false, c).unwrap();
    took(&format!("buscar recife: {} linhas", rows.len));
}
