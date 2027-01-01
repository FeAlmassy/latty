//! O arquivo `.ipynb`, sem tela. Guarda tudo o que não entendemos como estava,
//! para o Git só mostrar o que a pessoa mudou.

use std::io;

use serde::Serialize;
use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Code,
    Markdown,
    Raw,
}

pub struct Book {
    /// Tudo menos as células.
    rest: Map<String, Value>,
    pub cells: Vec<Value>,
    indent: String,
    newline: bool,
}

fn invalid(text: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, text.into())
}

impl Book {
    pub fn read(text: &str) -> io::Result<Self> {
        if text.trim().is_empty() {
            return Ok(Self::new());
        }
        let whole: Value = serde_json::from_str(text)
            .map_err(|e| invalid(format!("o notebook está com defeito ({e})")))?;
        let Value::Object(mut rest) = whole else {
            return Err(invalid("não é um notebook"));
        };
        if rest.get("nbformat").and_then(Value::as_u64) != Some(4) {
            return Err(invalid("notebook de um formato que o latty não conhece"));
        }
        // fica o lugar dela, para salvar na mesma ordem
        let cells = match rest.get_mut("cells").map(Value::take) {
            Some(Value::Array(cells)) if cells.iter().all(Value::is_object) => cells,
            _ => return Err(invalid("notebook sem células")),
        };
        let second = text.lines().nth(1).unwrap_or(" ");
        let indent: String = second.chars().take_while(|c| c.is_whitespace()).collect();
        Ok(Self {
            rest,
            cells,
            indent,
            newline: text.ends_with('\n'),
        })
    }

    pub fn new() -> Self {
        let rest = json!({
            "cells": null,
            "metadata": {
                "kernelspec": {
                    "display_name": "Python 3",
                    "language": "python",
                    "name": "python3"
                },
                "language_info": { "name": "python" }
            },
            "nbformat": 4,
            "nbformat_minor": 5
        });
        let Value::Object(rest) = rest else {
            unreachable!()
        };
        let mut book = Self {
            rest,
            cells: Vec::new(),
            indent: " ".into(),
            newline: true,
        };
        let first = book.cell(Kind::Code);
        book.cells.push(first);
        book
    }

    pub fn write(&self) -> String {
        let mut whole = self.rest.clone();
        whole.insert("cells".into(), Value::Array(self.cells.clone()));
        let mut out = Vec::new();
        let style = serde_json::ser::PrettyFormatter::with_indent(self.indent.as_bytes());
        let mut to = serde_json::Serializer::with_formatter(&mut out, style);
        whole.serialize(&mut to).expect("JSON em memória");
        let mut text = String::from_utf8(out).expect("JSON é UTF-8");
        if self.newline {
            text.push('\n');
        }
        text
    }

    /// A linguagem do notebook, se ele disser.
    pub fn language(&self) -> &str {
        let meta = &self.rest["metadata"];
        let named = meta["kernelspec"]["language"].as_str();
        named
            .or(meta["language_info"]["name"].as_str())
            .unwrap_or("python")
    }

    /// Uma célula nova, vazia.
    pub fn cell(&self, kind: Kind) -> Value {
        let mut cell = json!({ "cell_type": "code" });
        // só a partir do 4.5 as células têm nome
        if self.rest["nbformat_minor"].as_u64() >= Some(5) {
            cell["id"] = new_id().into();
        }
        cell["metadata"] = json!({});
        cell["source"] = json!([]);
        set_kind(&mut cell, kind);
        cell
    }

    /// A mesma célula, para colar: duas não podem ter o mesmo nome.
    pub fn copy(&self, cell: &Value) -> Value {
        let mut cell = cell.clone();
        if cell.get("id").is_some() {
            cell["id"] = new_id().into();
        }
        cell
    }
}

fn new_id() -> String {
    use std::hash::{BuildHasher, RandomState};
    format!("{:08x}", RandomState::new().hash_one(0) as u32)
}

pub fn kind(cell: &Value) -> Kind {
    match cell["cell_type"].as_str() {
        Some("code") => Kind::Code,
        Some("markdown") => Kind::Markdown,
        _ => Kind::Raw,
    }
}

pub fn set_kind(cell: &mut Value, kind: Kind) {
    let Some(map) = cell.as_object_mut() else {
        return;
    };
    let name = match kind {
        Kind::Code => "code",
        Kind::Markdown => "markdown",
        Kind::Raw => "raw",
    };
    map.insert("cell_type".into(), name.into());
    if kind == Kind::Code {
        map.entry("execution_count").or_insert(Value::Null);
        map.entry("outputs").or_insert(json!([]));
    } else {
        // shift_remove: o outro jeito de tirar embaralha a ordem
        map.shift_remove("execution_count");
        map.shift_remove("outputs");
    }
}

/// Textos podem vir inteiros ou como lista de linhas.
pub fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
        _ => String::new(),
    }
}

pub fn lines(text: &str) -> Value {
    text.split_inclusive('\n').collect::<Vec<_>>().into()
}

/// Troca o texto da célula. Igual ao que era, não mexe em nada.
pub fn set_source(cell: &mut Value, new: &str) {
    if text(&cell["source"]) != new {
        cell["source"] = lines(new);
    }
}

fn outputs(cell: &mut Value) -> Option<&mut Vec<Value>> {
    cell.get_mut("outputs")?.as_array_mut()
}

pub fn clear(cell: &mut Value) {
    if kind(cell) == Kind::Code {
        cell["outputs"] = json!([]);
        cell["execution_count"] = Value::Null;
    }
}

/// Guarda um resultado que chegou do Python.
pub fn receive(cell: &mut Value, message: &Value) {
    let data = || {
        let mut data = message["data"].clone();
        for (mime, v) in data.as_object_mut().into_iter().flatten() {
            // as imagens ficam numa linha só, como o Jupyter faz
            if mime.starts_with("text/") || mime == "image/svg+xml" {
                *v = lines(&text(v));
            }
        }
        data
    };
    let new = match message["kind"].as_str() {
        Some("clear") => {
            if let Some(list) = outputs(cell) {
                list.clear();
            }
            return;
        }
        Some("stream") => {
            let more = message["text"].as_str().unwrap_or("");
            let last = outputs(cell).and_then(|l| l.last_mut());
            if let Some(last) =
                last.filter(|o| o["output_type"] == "stream" && o["name"] == message["name"])
            {
                extend(&mut last["text"], more);
                return;
            }
            json!({
                "name": message["name"], "output_type": "stream", "text": lines(more),
            })
        }
        Some("display") => json!({
            "data": data(), "metadata": message["metadata"], "output_type": "display_data",
        }),
        Some("result") => json!({
            "data": data(), "execution_count": message["count"],
            "metadata": message["metadata"], "output_type": "execute_result",
        }),
        Some("error") => json!({
            "ename": message["ename"], "evalue": message["evalue"],
            "output_type": "error", "traceback": message["traceback"],
        }),
        _ => return,
    };
    if let Some(list) = outputs(cell) {
        list.push(new);
    }
}

/// Junta texto no fim sem refazer o que já havia.
fn extend(old: &mut Value, more: &str) {
    let Some(list) = old.as_array_mut() else {
        *old = lines(&(text(old) + more));
        return;
    };
    let mut more = more.split_inclusive('\n');
    if let Some(Value::String(last)) = list.last_mut()
        && !last.ends_with('\n')
        && let Some(first) = more.next()
    {
        last.push_str(first);
    }
    list.extend(more.map(Value::from));
}

/// Como um terminal mostraria: sem os códigos de cor, e com o `\r` voltando ao
/// começo da linha (as barras de progresso usam isso).
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = 0;
    let mut back = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => {
                if chars.next_if_eq(&'[').is_some() {
                    while chars.next().is_some_and(|c| !('@'..='~').contains(&c)) {}
                }
            }
            '\r' => back = true,
            '\n' => {
                out.push('\n');
                start = out.len();
                back = false;
            }
            '\x08' => {
                if out.len() > start {
                    out.pop();
                }
            }
            c if c.is_control() && c != '\t' => {}
            c => {
                if std::mem::take(&mut back) {
                    out.truncate(start);
                }
                out.push(c);
            }
        }
    }
    out
}

/// Uma tabela em HTML (como as do pandas) vira linhas de textos. `None`: não é só uma tabela.
pub fn table(html: &str) -> Option<Vec<Vec<String>>> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<table")?;
    let end = start + lower[start..].find("</table")?;
    // mais de uma tabela: fica o texto
    if lower[end + 1..].contains("<table") {
        return None;
    }
    let mut rows: Vec<Vec<String>> = Vec::new();
    // até onde cada coluna está ocupada por uma célula alta, de linhas acima
    let mut tall: Vec<usize> = Vec::new();
    let mut inside = false;
    let mut rest = &html[start..end];
    while let Some(open) = rest.find('<') {
        if inside && let Some(cell) = rows.last_mut().and_then(|r| r.last_mut()) {
            cell.push_str(&rest[..open]);
        }
        let close = open + rest[open..].find('>')?;
        let tag = &rest[open + 1..close];
        rest = &rest[close + 1..];
        let name = tag.split_whitespace().next().unwrap_or("");
        let name = name.trim_end_matches('/').to_ascii_lowercase();
        match name.as_str() {
            "tr" => rows.push(Vec::new()),
            "td" | "th" => {
                let span = |what: &str| -> usize {
                    let n = tag.split(what).nth(1).and_then(|t| {
                        let t = t.trim_start_matches(['=', '"', '\'', ' ']);
                        t.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
                    });
                    n.unwrap_or(1).clamp(1, 1000)
                };
                let at = rows.len();
                let row = rows.last_mut()?;
                while tall.get(row.len()).is_some_and(|end| *end >= at) {
                    row.push(String::new());
                }
                let (wide, high) = (span("colspan"), span("rowspan"));
                // o texto fica na última das colunas juntadas
                for _ in 0..wide {
                    let i = row.len();
                    tall.resize(tall.len().max(i + 1), 0);
                    tall[i] = at + high - 1;
                    row.push(String::new());
                }
                inside = true;
            }
            "/td" | "/th" => inside = false,
            "br" if inside => {
                if let Some(cell) = rows.last_mut().and_then(|r| r.last_mut()) {
                    cell.push(' ');
                }
            }
            _ => {}
        }
    }
    rows.retain(|r| !r.is_empty());
    for cell in rows.iter_mut().flatten() {
        *cell = unescape(cell.trim());
    }
    (!rows.is_empty()).then_some(rows)
}

fn unescape(text: &str) -> String {
    // o & por último, para não trocar duas vezes
    [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#x27;", "'"),
        ("&#39;", "'"),
        ("&nbsp;", " "),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(text.to_string(), |t, (from, to)| t.replace(from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOOK: &str = r##"{
 "cells": [
  {
   "cell_type": "markdown",
   "id": "a1",
   "metadata": {},
   "source": [
    "# Olá\n",
    "fim"
   ]
  },
  {
   "cell_type": "code",
   "execution_count": 3,
   "id": "b2",
   "metadata": {
    "z": 1,
    "a": 2
   },
   "outputs": [],
   "source": "x = 1"
  }
 ],
 "metadata": {},
 "nbformat": 4,
 "nbformat_minor": 5
}
"##;

    #[test]
    fn salva_igual() {
        let mut book = Book::read(BOOK).unwrap();
        assert_eq!(book.write(), BOOK);
        for cell in &mut book.cells {
            let same = text(&cell["source"]);
            set_source(cell, &same);
        }
        assert_eq!(book.write(), BOOK);
        set_source(&mut book.cells[1], "x = 2\ny");
        assert_eq!(book.cells[1]["source"], json!(["x = 2\n", "y"]));
        // trocar de tipo e voltar mantém o resto
        set_kind(&mut book.cells[1], Kind::Markdown);
        assert!(book.cells[1].get("outputs").is_none());
        assert_eq!(book.cells[1]["metadata"]["a"], 2);
        let new = Book::new();
        assert_eq!(Book::read(&new.write()).unwrap().cells, new.cells);
        assert!(Book::read("").is_ok());
        assert!(Book::read("{}").is_err() && Book::read("{\"nbformat\": 3}").is_err());
    }

    /// Notebooks de verdade, se houver: `NOTEBOOKS=pasta cargo test -p lacode`
    #[test]
    fn salva_igual_os_de_verdade() {
        let Some(folder) = std::env::var_os("NOTEBOOKS") else {
            return;
        };
        let mut n = 0;
        for entry in ignore::Walk::new(folder).flatten() {
            if entry.path().extension().is_some_and(|e| e == "ipynb") {
                let text = std::fs::read_to_string(entry.path()).unwrap();
                assert!(
                    Book::read(&text).unwrap().write() == text,
                    "{}",
                    entry.path().display()
                );
                n += 1;
            }
        }
        assert!(n > 0);
    }

    #[test]
    fn resultados() {
        let mut cell = Book::new().cell(Kind::Code);
        let say = |t: &str| json!({ "kind": "stream", "name": "stdout", "text": t });
        receive(&mut cell, &say("a"));
        receive(&mut cell, &say("b\nc"));
        receive(&mut cell, &say("d\n"));
        assert_eq!(cell["outputs"].as_array().unwrap().len(), 1);
        assert_eq!(cell["outputs"][0]["text"], json!(["ab\n", "cd\n"]));
        receive(&mut cell, &json!({ "kind": "clear" }));
        assert_eq!(cell["outputs"], json!([]));
    }

    #[test]
    fn texto_de_terminal() {
        assert_eq!(clean("\x1b[31mvermelho\x1b[0m\n"), "vermelho\n");
        assert_eq!(clean("10%\r50%\r100%\nfim\r\n"), "100%\nfim\n");
        assert_eq!(clean("ação\x08\x08o"), "aço");
    }

    #[test]
    fn tabelas() {
        let html = "<div><style>x</style><table><thead><tr><th></th><th>a</th></tr></thead>\
                    <tr><th>0</th><td>1 &lt; 2 &amp;lt;</td></tr></table></div>";
        let t = table(html).unwrap();
        assert_eq!(t, [["", "a"], ["0", "1 < 2 &lt;"]]);
        let html = "<table><tr><th rowspan=\"2\">g</th><td>1</td></tr><tr><td>2</td></tr>\
                    <tr><td colspan='2'>t</td></tr></table>";
        assert_eq!(table(html).unwrap(), [["g", "1"], ["", "2"], ["", "t"]]);
        assert_eq!(table("<b>oi</b>"), None);
    }
}
