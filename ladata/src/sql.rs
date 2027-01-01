//! SQL, sem tela: separa os comandos de um texto, liga o banco e as planilhas da pasta, roda
//! e explica os erros. O banco é aberto só para leitura, a não ser que a pessoa libere.

use std::{
    fs,
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};

use crate::{
    db::{Control, Db, Link, STOPPED, name, quote},
    table::{self, Kind, Table},
    value::fold,
};

/// Um resultado maior que isto vem cortado. Filtrar no SQL é melhor do que rolar tudo.
pub const MOST: usize = 1_000_000;
/// Até que tamanho, e quantos, os arquivos são lidos só para mostrar as colunas.
const PEEK: u64 = 5 * 1024 * 1024;
const PEEK_FILES: usize = 20;
/// Quantas cópias de um banco ficam guardadas.
const COPIES: usize = 5;

/// Os comandos do texto: sem o `;`, sem espaço nas pontas, e sem os que são só comentário.
pub fn split(text: &str) -> Vec<Range<usize>> {
    let (mut all, mut start) = (Vec::new(), 0);
    let mut add = |range: Range<usize>| {
        let piece = &text[range.clone()];
        if !words(piece).is_empty() {
            let from = range.start + piece.len() - piece.trim_start().len();
            all.push(from..range.start + piece.trim_end().len());
        }
    };
    for (at, piece) in pieces(text) {
        if piece == ";" {
            add(start..at);
            start = at + 1;
        }
    }
    add(start..text.len());
    all
}

/// O comando onde está o cursor; entre dois, o de antes.
pub fn at(text: &str, cursor: usize) -> Option<Range<usize>> {
    let all = split(text);
    let before = all.iter().rposition(|r| r.start <= cursor).unwrap_or(0);
    // no começo de uma linha em branco antes do próximo, a pessoa ainda fala do de cima
    all.get(before).cloned()
}

/// O texto em pedaços: palavras, sinais, e cada texto entre aspas ou comentário inteiro.
fn pieces(text: &str) -> Vec<(usize, &str)> {
    let bytes = text.as_bytes();
    let mut all = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &text[i..];
        let until = |skip: usize, end: &str| {
            let found = rest.get(skip..).and_then(|r| r.find(end));
            found.map_or(rest.len(), |n| skip + n + end.len())
        };
        let first = rest.chars().next().unwrap_or(' ');
        let len = match first {
            '-' if rest.starts_with("--") => until(2, "\n"),
            '/' if rest.starts_with("/*") => until(2, "*/"),
            // aspas dobradas dentro do texto viram dois textos colados, o que não muda nada
            '\'' => until(1, "'"),
            '"' => until(1, "\""),
            '$' => match rest[1..].find('$') {
                Some(n)
                    if rest[1..1 + n]
                        .chars()
                        .all(|c| c.is_alphanumeric() || c == '_') =>
                {
                    until(n + 2, &rest[..n + 2])
                }
                _ => 1,
            },
            c if c.is_alphanumeric() || c == '_' => rest
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(rest.len()),
            c => c.len_utf8(),
        };
        all.push((i, &rest[..len]));
        i += len;
    }
    all
}

/// Só o que conta: sem espaços nem comentários.
fn words(text: &str) -> Vec<&str> {
    let all = pieces(text).into_iter().map(|p| p.1);
    all.filter(|p| !p.trim().is_empty() && !p.starts_with("--") && !p.starts_with("/*"))
        .collect()
}

const BANK: &str = "-- banco:";

/// O banco escrito no começo do arquivo: `-- banco: loja.db`.
pub fn bank(text: &str) -> Option<&str> {
    let mut head = text.lines().take_while(|l| {
        let l = l.trim();
        l.is_empty() || l.starts_with("--")
    });
    head.find_map(|l| {
        let l = l.trim();
        let same = l.get(..BANK.len())?.eq_ignore_ascii_case(BANK);
        let file = l[BANK.len()..].trim();
        (same && !file.is_empty()).then_some(file)
    })
}

/// O mesmo texto, com outro banco no começo (ou nenhum).
pub fn with_bank(text: &str, file: Option<&str>) -> String {
    let line = file.map(|f| format!("{BANK} {f}\n")).unwrap_or_default();
    let Some(old) = bank(text) else {
        return line + text;
    };
    // `old` é um pedaço de `text`: dá para achar a linha dele
    let at = old.as_ptr() as usize - text.as_ptr() as usize;
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i + 1);
    format!("{}{line}{}", &text[..start], &text[end..])
}

/// Um nome que se escreve sem aspas: "Vendas 2026" vira `vendas_2026`.
pub fn plain_name(text: &str) -> String {
    let mut out = String::new();
    for c in fold(text).chars() {
        match c {
            'a'..='z' | '0'..='9' => out.push(c),
            _ if out.is_empty() || out.ends_with('_') => {}
            _ => out.push('_'),
        }
    }
    let out = out.trim_end_matches('_');
    match out.chars().next() {
        None => "tabela".into(),
        Some(c) if c.is_ascii_digit() => format!("t_{out}"),
        _ => out.into(),
    }
}

/// Como escrever um nome dentro de um comando: com aspas só se precisar.
pub fn written(text: &str) -> String {
    const TAKEN: [&str; 24] = [
        "all", "and", "as", "case", "default", "desc", "end", "from", "group", "having", "in",
        "limit", "not", "null", "on", "or", "order", "select", "table", "then", "to", "user",
        "when", "where",
    ];
    let easy = text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !text.starts_with(|c: char| c.is_ascii_digit())
        && !text.is_empty()
        && !TAKEN.contains(&&*text.to_lowercase());
    if easy { text.into() } else { name(text) }
}

/// Uma tabela que dá para usar nos comandos.
#[derive(Clone, PartialEq, Debug)]
pub struct Known {
    pub name: String,
    /// De um arquivo da pasta; senão, está no banco.
    pub file: Option<PathBuf>,
    /// Nome e tipo. Vazio num arquivo que ainda não foi lido.
    pub columns: Vec<(String, Kind)>,
}

struct Source {
    name: String,
    path: PathBuf,
    sheet: usize,
    ready: bool,
}

/// O banco e as planilhas da pasta, ligados e prontos para os comandos.
pub struct Session {
    db: Db,
    /// Uma ligação só, para o que é criado num comando valer no seguinte.
    link: Mutex<Option<Link>>,
    sources: Mutex<Vec<Source>>,
    bank: Option<PathBuf>,
    writing: bool,
}

pub enum Done {
    /// As linhas pedidas. `cut`: havia mais do que `MOST`.
    Rows { table: Box<Table>, cut: bool },
    /// Quantas linhas mudaram.
    Changed(usize),
}

/// O que o arquivo de comandos usa.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Setup {
    pub folder: PathBuf,
    pub bank: Option<PathBuf>,
    /// Pode mudar o banco.
    pub writing: bool,
    /// A planilha de onde a pessoa veio, e a aba.
    pub sheet: Option<(PathBuf, usize)>,
    /// Onde guardar uma cópia do banco antes de liberar mudanças.
    pub copies: Option<PathBuf>,
}

/// O começo do comando diz o que ele faz.
fn verb(sql: &str) -> String {
    let words = words(sql);
    let first = words.iter().find(|w| **w != "(");
    first.map(|w| w.to_lowercase()).unwrap_or_default()
}

fn answers(sql: &str) -> bool {
    let verbs = [
        "select",
        "with",
        "from",
        "values",
        "table",
        "describe",
        "show",
        "summarize",
        "pivot",
        "unpivot",
    ];
    verbs.contains(&&*verb(sql))
}

/// O que nunca é preciso para consultar, e mexe em arquivos fora do banco.
fn refused(sql: &str, writing: bool) -> Option<String> {
    let verb = verb(sql);
    let to = || words(sql).iter().any(|w| w.eq_ignore_ascii_case("to"));
    match &*verb {
        "install" | "load" | "force" => Some(format!(
            "O latty não deixa um arquivo SQL usar {}.",
            verb.to_uppercase()
        )),
        "attach" => Some("Para usar outro banco, escolha com F2.".into()),
        "export" if !writing => Some(protected("Isto grava arquivos.")),
        "copy" if !writing && to() => Some(protected("Isto grava um arquivo.")),
        _ => None,
    }
}

fn protected(why: &str) -> String {
    format!("{why} Está em só leitura: F9 libera mudanças.")
}

impl Session {
    pub fn open(setup: &Setup, control: &Control) -> Result<Self, String> {
        let db = Db::new()?;
        let link = db.link(control)?;
        let mut places = vec![setup.folder.clone()];
        places.extend(table::cache());
        if let Some(bank) = &setup.bank {
            if !bank.is_file() {
                return Err(format!("não achei o banco {}", bank.display()));
            }
            if let Some(copies) = setup.copies.as_ref().filter(|_| setup.writing) {
                copy(bank, copies).map_err(|e| {
                    format!("não consegui guardar uma cópia do banco, então não liberei: {e}")
                })?;
            }
            table::attach(&link, bank, "banco", setup.writing)?;
            link.run("SET search_path = 'banco.main,memory.main'")?;
            places.extend(bank.parent().map(PathBuf::from));
        }
        // daqui em diante os comandos só alcançam a pasta do arquivo e a do banco
        let places: Vec<_> = places.iter().map(|p| quote(&p.to_string_lossy())).collect();
        link.run(&format!(
            "SET allowed_directories = [{}]; SET enable_external_access = false;",
            places.join(", ")
        ))?;
        Ok(Self {
            db,
            link: Mutex::new(Some(link)),
            sources: Mutex::new(sources(setup)),
            bank: setup.bank.clone(),
            writing: setup.writing,
        })
    }

    /// Empresta a ligação para um trabalho, um de cada vez.
    fn with<T>(
        &self,
        control: &Control,
        work: impl FnOnce(&Link) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut place = self.link.lock().map_err(|e| e.to_string())?;
        let link = place.take().ok_or("a ligação com o banco caiu")?;
        let link = link.under(control);
        let done = match control.stopped() {
            true => Err(STOPPED.into()),
            false => work(&link),
        };
        // um erro no meio de um BEGIN trava tudo o que vem depois
        let open = link.undo();
        *place = Some(link);
        match done {
            Ok(_) if open => Err(
                "Faltou o COMMIT depois do BEGIN, então nada foi guardado. Rode do BEGIN ao COMMIT de uma vez (Shift + F5)."
                    .into(),
            ),
            done => done,
        }
    }

    /// Roda os comandos em ordem, e entrega o resultado do último que tem linhas.
    pub fn run(&self, commands: &[String], control: &Control) -> Result<(Done, Duration), String> {
        let start = Instant::now();
        let done = self.with(control, |link| {
            let (mut rows, mut changed) = (None, 0);
            for (i, sql) in commands.iter().enumerate() {
                let mut one = || {
                    if let Some(why) = refused(sql, self.writing) {
                        return Err(why);
                    }
                    self.ready(link, sql, control)?;
                    if answers(sql) {
                        return Ok(Some(self.rows(link, sql)?));
                    }
                    let n = link.change(sql)?;
                    if ["insert", "update", "delete", "merge", "copy", "with"]
                        .contains(&&*verb(sql))
                    {
                        changed += n;
                    }
                    Ok(None)
                };
                match one() {
                    Ok(Some(found)) => rows = Some(found),
                    Ok(None) => {}
                    Err(e) if e == STOPPED => return Err(e),
                    Err(e) => {
                        // o comando roda entre parênteses: o fim dele é o que fecha o nosso
                        let e = match e.contains("near \")\"") && !sql.contains(')') {
                            true => "O comando está incompleto: falta alguma coisa no fim.".into(),
                            false => explain(&e),
                        };
                        return Err(match commands.len() {
                            1 => e,
                            n => format!("No comando {} de {n}: {e}", i + 1),
                        });
                    }
                }
            }
            Ok(rows.unwrap_or(Done::Changed(changed)))
        })?;
        Ok((done, start.elapsed()))
    }

    fn rows(&self, link: &Link, sql: &str) -> Result<Done, String> {
        // a quebra de linha: o comando pode terminar num comentário
        let source = format!("(\n{sql}\n)");
        let (table, cut) = table::result(&self.db, link, &source, MOST)?;
        Ok(Done::Rows {
            table: Box::new(table),
            cut,
        })
    }

    /// Lê as planilhas que o comando usa, na primeira vez que aparecem.
    fn ready(&self, link: &Link, sql: &str, control: &Control) -> Result<(), String> {
        let used: Vec<String> = words(sql)
            .into_iter()
            .map(|w| w.trim_matches('"').to_lowercase())
            .collect();
        let mut sources = self.sources.lock().map_err(|e| e.to_string())?;
        for (i, source) in sources.iter_mut().enumerate() {
            if !source.ready && used.contains(&source.name) {
                let file = source.path.file_name().unwrap_or_default();
                table::view(link, &source.path, source.sheet, i, &source.name, control).map_err(
                    |e| match e == STOPPED {
                        true => e,
                        false => format!("não consegui ler {}: {e}", file.display()),
                    },
                )?;
                source.ready = true;
            }
        }
        Ok(())
    }

    /// As tabelas do banco e da pasta. `peek`: lê os arquivos pequenos, para saber as colunas.
    pub fn known(&self, peek: bool, control: &Control) -> Result<Vec<Known>, String> {
        self.with(control, |link| {
            if peek {
                let sources = self.sources.lock().map_err(|e| e.to_string())?;
                let small = |s: &&Source| fs::metadata(&s.path).is_ok_and(|m| m.len() < PEEK);
                let names = sources.iter().filter(small).take(PEEK_FILES);
                let names: Vec<_> = names.map(|s| s.name.clone()).collect();
                drop(sources);
                for name in names {
                    // um arquivo estragado não esconde os outros
                    match self.ready(link, &name, control) {
                        Err(e) if e == STOPPED => return Err(e),
                        _ => {}
                    }
                }
            }
            let found = link.all(
                "SELECT table_name, column_name, data_type, database_name = 'banco' \
                 FROM duckdb_columns() WHERE NOT internal AND database_name IN ('banco', 'memory') \
                 AND NOT starts_with(table_name, 'latty_') \
                 ORDER BY database_name, table_name, column_index",
                [],
                |r| {
                    let row: (String, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
                    Ok(row)
                },
            )?;
            let mut known: Vec<Known> = Vec::new();
            let sources = self.sources.lock().map_err(|e| e.to_string())?;
            for (table, column, kind) in found {
                let column = (column, table::kind(&kind));
                match known.last_mut() {
                    Some(last) if last.name == table => last.columns.push(column),
                    _ => known.push(Known {
                        file: sources
                            .iter()
                            .find(|s| s.name == table)
                            .map(|s| s.path.clone()),
                        name: table,
                        columns: vec![column],
                    }),
                }
            }
            for source in sources.iter().filter(|s| !s.ready) {
                if !known.iter().any(|k| k.name == source.name) {
                    known.push(Known {
                        name: source.name.clone(),
                        file: Some(source.path.clone()),
                        columns: Vec::new(),
                    });
                }
            }
            Ok(known)
        })
    }

    pub fn bank(&self) -> Option<&Path> {
        self.bank.as_deref()
    }
}

/// As planilhas da pasta, cada uma com um nome fácil.
fn sources(setup: &Setup) -> Vec<Source> {
    let listed = fs::read_dir(&setup.folder).into_iter().flatten().flatten();
    let mut files: Vec<PathBuf> = listed
        .map(|f| f.path())
        .filter(|p| table::is_sheet(p) && p.is_file())
        .collect();
    files.sort();
    let mut all: Vec<(PathBuf, usize)> = files.into_iter().map(|f| (f, 0)).collect();
    if let Some(from) = &setup.sheet {
        // a de onde a pessoa veio fica com o nome mais simples
        all.retain(|f| f.0 != from.0);
        all.insert(0, from.clone());
    }
    let mut found: Vec<Source> = Vec::new();
    for (path, sheet) in all {
        let stem = plain_name(&path.file_stem().unwrap_or_default().to_string_lossy());
        let ext = plain_name(&path.extension().unwrap_or_default().to_string_lossy());
        let taken = |name: &String| found.iter().any(|s| s.name == *name);
        let more = (2..).map(|n| format!("{stem}_{ext}_{n}"));
        let names = [stem.clone(), format!("{stem}_{ext}")]
            .into_iter()
            .chain(more);
        let Some(name) = names.into_iter().find(|n| !taken(n)) else {
            continue;
        };
        found.push(Source {
            name,
            path,
            sheet,
            ready: false,
        });
    }
    found
}

/// Os bancos da pasta, para escolher.
pub fn banks(folder: &Path) -> Vec<PathBuf> {
    let listed = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<_> = listed
        .map(|f| f.path())
        .filter(|p| table::is_bank(p))
        .collect();
    all.sort();
    all
}

/// Um arquivo de comandos.
pub fn is(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("sql"))
}

/// Cria um banco vazio, se ainda não houver nada com esse nome.
pub fn create(path: &Path) -> Result<(), String> {
    if path.exists() {
        return Err("já existe um arquivo com esse nome".into());
    }
    Db::create(path)
}

/// Guarda o banco como está agora, antes de alguém mudar.
fn copy(bank: &Path, copies: &Path) -> std::io::Result<()> {
    fs::create_dir_all(copies)?;
    let stem = bank.file_name().unwrap_or_default().to_string_lossy();
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let now = now.map_or(0, |d| d.as_millis());
    let to = copies.join(format!("{now:014}-{stem}"));
    fs::copy(bank, &to)?;
    // o que o SQLite e o DuckDB ainda não juntaram ao arquivo principal
    for tail in ["-wal", ".wal"] {
        let with = |p: &Path| PathBuf::from(format!("{}{tail}", p.display()));
        if with(bank).is_file() {
            fs::copy(with(bank), with(&to))?;
        }
    }
    let same = format!("-{stem}");
    let mut old: Vec<_> = fs::read_dir(copies)?
        .flatten()
        .map(|f| f.path())
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            name.get(14..) == Some(&same)
        })
        .collect();
    old.sort();
    for path in old.iter().rev().skip(COPIES) {
        fs::remove_file(path)?;
        for tail in ["-wal", ".wal"] {
            fs::remove_file(format!("{}{tail}", path.display())).ok();
        }
    }
    Ok(())
}

/// O erro do motor em português, com o que fazer. O que não se conhece fica como veio.
pub fn explain(e: &str) -> String {
    let after = |mark: &str| {
        let rest = &e[e.find(mark)? + mark.len()..];
        let rest = rest.trim_start_matches(['"', ' ']);
        let end = rest.find(['"', ' ', '!', '\n']).unwrap_or(rest.len());
        Some(rest[..end].trim_end_matches('!'))
    };
    if e.contains("read-only mode") {
        return protected("Este comando muda o banco.");
    }
    if e.contains("does not exist")
        && let Some(table) = after("Table with name ")
    {
        return format!("Não existe a tabela \"{table}\". F3 mostra as que existem.");
    }
    if let Some(column) = after("Referenced column ") {
        return format!(
            "Não existe a coluna \"{column}\". F3 mostra as colunas. Um texto vai entre aspas simples: '{column}'."
        );
    }
    if e.contains("must appear in the GROUP BY")
        && let Some(column) = after("column ")
    {
        return format!(
            "A coluna \"{column}\" precisa entrar no GROUP BY, ou numa conta como sum({column}) ou count({column})."
        );
    }
    if let Some(near) = after("syntax error at or near ") {
        return format!(
            "Não entendi o comando perto de \"{near}\". Confira as vírgulas, a ordem (SELECT, FROM, WHERE, GROUP BY, ORDER BY, LIMIT) e se falta um ; antes."
        );
    }
    if e.contains("syntax error at end of input") {
        return "O comando está incompleto: falta alguma coisa no fim.".into();
    }
    if e.contains("Ambiguous reference to column name")
        && let Some(column) = after("column name ")
    {
        return format!(
            "Mais de uma tabela tem a coluna \"{column}\". Diga de qual: tabela.{column}"
        );
    }
    if e.contains("disabled by configuration") || e.contains("Permission Error") {
        return format!("Os comandos só alcançam os arquivos desta pasta. ({e})");
    }
    if e.contains("lock on file") || e.contains("already attached") || e.contains("already open") {
        return format!("O banco está em uso em outro lugar. Feche-o lá e tente de novo. ({e})");
    }
    e.into()
}

/// Um exemplo pronto, com as tabelas e colunas da pessoa.
#[derive(Clone, PartialEq, Debug)]
pub struct Example {
    pub title: String,
    pub sql: String,
}

/// O primeiro comando de um arquivo novo.
pub fn starter(table: &str) -> String {
    format!("SELECT *\nFROM {}\nLIMIT 100;\n", written(table))
}

/// Sem nenhuma tabela ainda: como se cria uma.
pub fn first_steps() -> Vec<Example> {
    let all = [
        (
            "Criar uma tabela",
            "CREATE TABLE clientes (\n  id INTEGER PRIMARY KEY,\n  nome TEXT,\n  cidade TEXT\n)",
        ),
        (
            "Pôr linhas na tabela",
            "INSERT INTO clientes VALUES\n  (1, 'Ana', 'Recife'),\n  (2, 'Bia', 'Natal')",
        ),
        ("Fazer uma conta", "SELECT 2 + 2 AS conta"),
    ];
    let all = all.into_iter().map(|(title, sql)| Example {
        title: title.into(),
        sql: format!("-- {title}\n{sql};\n"),
    });
    all.collect()
}

pub fn examples(table: &Known, others: &[Known]) -> Vec<Example> {
    let from = written(&table.name);
    let of = |kind: Kind| {
        let mut all = table.columns.iter().filter(move |c| c.1 == kind);
        all.next().map(|c| written(&c.0))
    };
    let any = table.columns.first().map(|c| written(&c.0));
    let text = of(Kind::Text).or(any.clone()).unwrap_or("coluna".into());
    // um número de identificação não se soma; dinheiro, sim
    let code = |c: &str| {
        let c = fold(c);
        let whole = [
            "id", "pedido", "numero", "nota", "cep", "ano", "cpf", "cnpj", "telefone",
        ];
        whole.contains(&&*c) || c.ends_with("_id") || c.starts_with("id_") || c.starts_with("cod")
    };
    let money = |c: &str| {
        let c = fold(c);
        let parts = [
            "valor", "preco", "total", "receita", "custo", "salario", "price", "amount",
        ];
        parts.iter().any(|p| c.contains(p))
    };
    let numbers = table.columns.iter().filter(|c| c.1 == Kind::Number);
    let numbers: Vec<_> = numbers.map(|c| &c.0).filter(|c| !code(c)).collect();
    let amount = numbers.iter().find(|c| money(c)).or(numbers.first());
    let amount = amount.map(|c| written(c));
    let mut all = Vec::new();
    let mut add = |title: &str, sql: String| {
        all.push(Example {
            title: title.into(),
            sql: format!("-- {title}\n{sql};\n"),
        })
    };
    add(
        "Ver as primeiras linhas",
        format!("SELECT *\nFROM {from}\nLIMIT 100"),
    );
    add("Escolher colunas", {
        let some: Vec<_> = table
            .columns
            .iter()
            .take(3)
            .map(|c| written(&c.0))
            .collect();
        let some = if some.is_empty() {
            text.clone()
        } else {
            some.join(", ")
        };
        format!("SELECT {some}\nFROM {from}")
    });
    add(
        "Contar as linhas",
        format!("SELECT count(*) AS quantas\nFROM {from}"),
    );
    add(
        "Filtrar por um texto",
        format!("SELECT *\nFROM {from}\nWHERE {text} ILIKE '%escreva aqui%'"),
    );
    if let Some(n) = &amount {
        add(
            "Filtrar por um número",
            format!("SELECT *\nFROM {from}\nWHERE {n} > 100"),
        );
        add(
            "Do maior para o menor",
            format!("SELECT *\nFROM {from}\nORDER BY {n} DESC\nLIMIT 10"),
        );
    }
    if let Some(d) = of(Kind::Date) {
        add(
            "Filtrar por data",
            format!("SELECT *\nFROM {from}\nWHERE {d} >= '2026-01-01' AND {d} < '2027-01-01'"),
        );
        let sum = amount
            .as_ref()
            .map_or(String::new(), |n| format!(", sum({n}) AS total"));
        add(
            "Resumo por mês",
            format!(
                "SELECT date_trunc('month', {d}) AS mes, count(*) AS quantas{sum}\nFROM {from}\nGROUP BY mes\nORDER BY mes"
            ),
        );
    }
    add(
        "Quantas linhas de cada tipo",
        format!(
            "SELECT {text}, count(*) AS quantas\nFROM {from}\nGROUP BY {text}\nORDER BY quantas DESC"
        ),
    );
    if let Some(n) = &amount {
        add(
            "Soma e média de cada tipo",
            format!(
                "SELECT {text}, sum({n}) AS total, avg({n}) AS media\nFROM {from}\nGROUP BY {text}\nORDER BY total DESC"
            ),
        );
    }
    add(
        "Sem repetir",
        format!("SELECT DISTINCT {text}\nFROM {from}\nORDER BY {text}"),
    );
    // junta pelas colunas de mesmo nome, ou `cliente_id` com o `id` de `clientes`
    let joined = others
        .iter()
        .filter(|o| o.name != table.name)
        .find_map(|o| {
            let has = |t: &Known, c: &str| t.columns.iter().any(|x| fold(&x.0) == fold(c));
            let one = |t: &Known| {
                let name = fold(&t.name);
                let one = name.strip_suffix('s').unwrap_or(&name).to_string();
                [format!("{one}_id"), format!("id_{one}")]
            };
            let found = |a: &Known, b: &Known| {
                let named = one(b).into_iter().find(|c| has(a, c));
                named.filter(|_| has(b, "id"))
            };
            let (a, b) = match (found(table, o), found(o, table)) {
                (Some(c), _) => (c, "id".to_string()),
                (_, Some(c)) => ("id".to_string(), c),
                _ => {
                    let same = table.columns.iter().map(|c| &c.0);
                    let same = same.filter(|c| fold(c) != "id").find(|c| has(o, c))?;
                    (same.clone(), same.clone())
                }
            };
            Some((o, a, b))
        });
    if let Some((other, a, b)) = joined {
        let o = written(&other.name);
        add(
            &format!("Juntar com {}", other.name),
            format!(
                "SELECT *\nFROM {from}\nJOIN {o} ON {from}.{} = {o}.{}\nLIMIT 100",
                written(&a),
                written(&b)
            ),
        );
    }
    all
}

/// A tabela de que o comando fala.
pub fn about<'a>(sql: &str, known: &'a [Known]) -> Option<&'a Known> {
    let words = words(sql);
    let used = words.iter().map(|w| w.trim_matches('"').to_lowercase());
    let found = used.filter_map(|w| known.iter().find(|k| k.name.to_lowercase() == w));
    found.into_iter().next().or(known.first())
}

/// Grava o resultado como CSV ao lado do arquivo de comandos, sem nunca apagar outro.
pub fn export(table: &Arc<Table>, near: &Path, control: &Control) -> Result<PathBuf, String> {
    let stem = near.file_stem().unwrap_or_default().to_string_lossy();
    let names = (1..).map(|n| match n {
        1 => format!("{stem}-resultado.csv"),
        n => format!("{stem}-resultado-{n}.csv"),
    });
    let to = names
        .map(|n| near.with_file_name(n))
        .find(|p| !p.exists())
        .ok_or("sem nome livre")?;
    let link = table.db.link(control)?;
    link.run(&format!(
        "COPY (SELECT * FROM {} ORDER BY rowid) TO {} (FORMAT csv, HEADER)",
        table.from,
        quote(&to.to_string_lossy())
    ))?;
    Ok(to)
}

#[cfg(test)]
#[path = "sql_tests.rs"]
mod tests;
