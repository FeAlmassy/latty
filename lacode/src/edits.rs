//! Posições e mudanças no texto. Os programas de linguagem contam colunas em
//! caracteres ou em UTF-16 (o que foi combinado com cada um); o editor conta em
//! caracteres, e as mudanças são feitas em bytes.

use std::{ops::Range, path::PathBuf};

use gpui_component::{RopeExt, input::Rope};
use lsp_types::{
    DocumentChangeOperation, DocumentChanges, OneOf, Position, TextEdit, Uri, WorkspaceEdit,
};

/// Trecho (em bytes) e o que entra no lugar.
pub type Change = (Range<usize>, String);

fn width(c: char, utf16: bool) -> u32 {
    if utf16 { c.len_utf16() as u32 } else { 1 }
}

/// Byte dentro da linha. Coluna além do fim vale o fim.
fn byte_in(line: &str, column: u32, utf16: bool) -> usize {
    let mut left = column;
    for (i, c) in line.char_indices() {
        let w = width(c, utf16);
        if left < w {
            return i;
        }
        left -= w;
    }
    line.len()
}

fn line_of(text: &Rope, row: u32) -> String {
    if row as usize >= text.lines_len() {
        return String::new();
    }
    text.slice_line(row as usize).to_string()
}

/// Do programa para o editor.
pub fn from_server(text: &Rope, p: Position, utf16: bool) -> Position {
    if !utf16 {
        return p;
    }
    let line = line_of(text, p.line);
    let chars = line[..byte_in(&line, p.character, true)].chars().count();
    Position::new(p.line, chars as u32)
}

pub fn range_from_server(text: &Rope, r: lsp_types::Range, utf16: bool) -> lsp_types::Range {
    lsp_types::Range::new(
        from_server(text, r.start, utf16),
        from_server(text, r.end, utf16),
    )
}

/// Do editor (em bytes) para o programa.
pub fn to_server(text: &Rope, offset: usize, utf16: bool) -> Position {
    let p = text.offset_to_position(offset);
    if !utf16 {
        return p;
    }
    let line = line_of(text, p.line);
    let units = line.chars().take(p.character as usize);
    Position::new(p.line, units.map(|c| c.len_utf16() as u32).sum())
}

/// Mudanças em bytes de `text`, em ordem. `None` se alguma pisar em outra.
pub fn in_bytes(text: &str, edits: &[TextEdit], utf16: bool) -> Option<Vec<Change>> {
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    let offset = |p: Position| {
        let Some(&start) = starts.get(p.line as usize) else {
            return text.len();
        };
        let line = text[start..].split('\n').next().unwrap_or_default();
        start + byte_in(line.trim_end_matches('\r'), p.character, utf16)
    };
    let mut out: Vec<_> = edits
        .iter()
        .map(|e| {
            let start = offset(e.range.start);
            (start..offset(e.range.end).max(start), e.new_text.clone())
        })
        .collect();
    out.sort_by_key(|(r, _)| (r.start, r.end));
    let clash = out.windows(2).any(|w| w[0].0.end > w[1].0.start);
    (!clash).then_some(out)
}

pub fn apply(text: &str, edits: &[Change]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (range, new) in edits {
        out.push_str(&text[at..range.start]);
        out.push_str(new);
        at = range.end;
    }
    out.push_str(&text[at..]);
    out
}

/// O trecho é este nome, ou fica colado nele?
pub fn is_about(text: &str, range: &Range<usize>, name: &str) -> bool {
    let here = &text[range.clone()];
    here == name
        || (here.is_empty()
            && (text[range.start..].starts_with(name) || text[..range.start].ends_with(name)))
}

/// O texto inteiro mudou: devolve só os trechos de linhas diferentes no começo
/// e no fim, para o cursor não pular.
pub fn difference(old: &str, new: &str) -> Option<Change> {
    if old == new {
        return None;
    }
    let same = |a: &mut dyn Iterator<Item = (&str, &str)>, limit: usize| {
        let mut n = 0;
        for (x, y) in a {
            if x != y || n + x.len() > limit {
                break;
            }
            n += x.len();
        }
        n
    };
    let limit = old.len().min(new.len());
    let head = same(
        &mut old.split_inclusive('\n').zip(new.split_inclusive('\n')),
        limit,
    );
    let tail = same(
        &mut old[head..]
            .split_inclusive('\n')
            .rev()
            .zip(new[head..].split_inclusive('\n').rev()),
        limit - head,
    );
    Some((head..old.len() - tail, new[head..new.len() - tail].into()))
}

pub fn to_uri(path: &std::path::Path) -> Option<Uri> {
    let mut s = String::from("file://");
    for b in path.to_str()?.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'.' | b'_' | b'~' => {
                s.push(b as char)
            }
            _ => s.push_str(&format!("%{b:02X}")),
        }
    }
    s.parse().ok()
}

pub fn to_path(uri: &Uri) -> Option<PathBuf> {
    let s = uri.as_str().strip_prefix("file://")?;
    let s = s.strip_prefix("localhost").unwrap_or(s).as_bytes();
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        let hex = (s[i] == b'%')
            .then(|| std::str::from_utf8(s.get(i + 1..i + 3)?).ok())
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(s[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).ok().map(PathBuf::from)
}

/// Separa por arquivo. Recusa quando pede para criar, renomear ou apagar arquivos.
pub fn by_file(edit: WorkspaceEdit) -> Result<Vec<(PathBuf, Vec<TextEdit>)>, String> {
    let mut out: Vec<(PathBuf, Vec<TextEdit>)> = Vec::new();
    let mut add = |uri: &Uri, edits: Vec<TextEdit>| {
        let path = to_path(uri).ok_or("mexeria em algo que não é um arquivo")?;
        match out.iter_mut().find(|(p, _)| *p == path) {
            Some((_, all)) => all.extend(edits),
            None => out.push((path, edits)),
        }
        Ok::<_, String>(())
    };
    let documents = match edit.document_changes {
        Some(DocumentChanges::Edits(edits)) => edits,
        Some(DocumentChanges::Operations(ops)) => ops
            .into_iter()
            .map(|op| match op {
                DocumentChangeOperation::Edit(e) => Ok(e),
                DocumentChangeOperation::Op(_) => Err("precisaria criar ou renomear arquivos"),
            })
            .collect::<Result<_, _>>()?,
        None => {
            for (uri, edits) in edit.changes.unwrap_or_default() {
                add(&uri, edits)?;
            }
            return Ok(out);
        }
    };
    for doc in documents {
        let edits = doc.edits.into_iter().map(|e| match e {
            OneOf::Left(e) => e,
            OneOf::Right(e) => e.text_edit,
        });
        add(&doc.text_document.uri, edits.collect())?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(line: u32, from: u32, to: u32, new: &str) -> TextEdit {
        TextEdit::new(
            lsp_types::Range::new(Position::new(line, from), Position::new(line, to)),
            new.into(),
        )
    }

    #[test]
    fn colunas_com_acento_e_emoji() {
        // 😀 vale 1 caractere, 2 em UTF-16 e 4 bytes
        let text = "um\na😀é = b\r\nfim";
        let rope = Rope::from(text);
        let at = text.find("é").unwrap();
        assert_eq!(to_server(&rope, at, false), Position::new(1, 2));
        assert_eq!(to_server(&rope, at, true), Position::new(1, 3));
        assert_eq!(
            from_server(&rope, Position::new(1, 3), true),
            Position::new(1, 2)
        );
        for (utf16, from) in [(false, 2), (true, 3)] {
            let e = in_bytes(
                text,
                &[edit(1, from, from + 1, "x"), edit(0, 0, 2, "UM")],
                utf16,
            );
            assert_eq!(apply(text, &e.unwrap()), "UM\na😀x = b\r\nfim");
        }
        // além do fim da linha não invade o \r\n
        let e = in_bytes(text, &[edit(1, 99, 99, ";")], false).unwrap();
        assert_eq!(apply(text, &e), "um\na😀é = b;\r\nfim");
        assert!(in_bytes("abc", &[edit(0, 0, 2, ""), edit(0, 1, 3, "")], false).is_none());
        // linha que não existe
        assert_eq!(from_server(&rope, Position::new(9, 4), true).character, 0);
    }

    #[test]
    fn so_o_que_mudou() {
        assert_eq!(difference("a\nb\n", "a\nb\n"), None);
        for (old, new) in [
            ("a\nb\nc\n", "a\nB\nc\n"),
            ("a\na\n", "a\na\na\n"),
            ("a\na\na\n", "a\n"),
            ("", "x\n"),
            ("x", "x\n"),
            ("a\nb", "b"),
        ] {
            let d = difference(old, new).unwrap();
            assert_eq!(apply(old, &[d]), new, "{old:?} -> {new:?}");
        }
        assert_eq!(difference("a\nb\nc\n", "a\nB\nc\n").unwrap().0, 2..4);
    }

    #[test]
    fn caminhos_e_enderecos() {
        let p = PathBuf::from("/tmp/meu projeto/ação#1%.rs");
        let uri = to_uri(&p).unwrap();
        assert!(!uri.as_str().contains(' '));
        assert_eq!(to_path(&uri), Some(p));
        assert_eq!(to_path(&"https://a.b/c".parse().unwrap()), None);
    }
}
