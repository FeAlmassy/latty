//! Links e arquivos no terminal: achar o que está embaixo do mouse. Abrir é com o `terminal.rs`.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use alacritty_terminal::{
    grid::Dimensions,
    index::{Column, Line, Point},
    term::{Term, cell::Flags},
};
use latty_base::links::{allowed, is_part, urls};

/// Até quantas linhas para cima e para baixo um link pode continuar.
const REACH: i32 = 50;
/// A que distância da borda direita uma linha conta como cheia: os programas deixam margens e molduras.
const MARGIN: usize = 8;

#[derive(Clone, PartialEq, Debug)]
pub enum Target {
    Url(String),
    /// Um arquivo que existe, e a linha (a partir de 1).
    File(PathBuf, Option<u32>),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Link {
    pub target: Target,
    /// As células dele, para sublinhar.
    pub cells: Vec<Point>,
}

/// `files` procura também arquivos; `folder` é a pasta do terminal, de onde partem os caminhos.
pub fn link_at<T>(term: &Term<T>, at: Point, files: bool, folder: Option<&Path>) -> Option<Link> {
    let grid = term.grid();
    let first = Line((at.line.0 - REACH).max(term.topmost_line().0));
    let last = Line((at.line.0 + REACH).min(term.bottommost_line().0));
    let row = |line: Line| (0..term.columns()).map(move |c| Point::new(line, Column(c)));

    // link escondido num texto, que o próprio programa marcou (OSC 8)
    if let Some(link) = grid[at].hyperlink() {
        let target = if allowed(link.uri()) {
            Target::Url(link.uri().to_string())
        } else if files {
            local(link.uri())?
        } else {
            return None;
        };
        let has = |line: Line| row(line).any(|p| grid[p].hyperlink().as_ref() == Some(&link));
        let (mut top, mut bottom) = (at.line, at.line);
        while top > first && has(top - 1i32) {
            top -= 1;
        }
        while bottom < last && has(bottom + 1i32) {
            bottom += 1;
        }
        let cells = (top.0..=bottom.0)
            .flat_map(|l| row(Line(l)))
            .filter(|p| grid[*p].hyperlink().as_ref() == Some(&link))
            .collect();
        return Some(Link { target, cells });
    }

    // endereço escrito na tela, que pode continuar na linha de baixo
    let start = term.line_search_left(at).line.max(first);
    let end = term.line_search_right(at).line.min(last);
    let spacer = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER;
    let read = |start: Line, end: Line| -> Vec<(char, Point)> {
        (start.0..=end.0)
            .flat_map(|l| row(Line(l)))
            .filter(|p| !grid[*p].flags.intersects(spacer))
            .map(|p| (grid[p].c, p))
            .collect()
    };
    let here = read(start, end);

    // o programa pode ter quebrado o endereço ele mesmo, sem contar ao terminal: junta os pedaços
    let full = |line: &[(char, Point)]| {
        inside(line)
            .last()
            .is_some_and(|(_, p)| p.column.0 + MARGIN >= term.columns())
    };
    let mut above = vec![here.clone()];
    let mut top = start;
    while top > first {
        let low = top - 1i32;
        let high = term
            .line_search_left(Point::new(low, Column(0)))
            .line
            .max(first);
        let line = read(high, low);
        if !full(&line) {
            break;
        }
        above.push(line);
        top = high;
    }
    let mut lines = above.into_iter().rev();
    let mut piece = lines.next()?;
    let mut bottom = end;
    loop {
        let has = piece.iter().any(|(_, p)| *p == at);
        let next = lines.next().or_else(|| {
            // passou de onde o mouse está: só segue se o endereço continuar
            let low = (has && bottom < last).then_some(bottom + 1i32)?;
            bottom = term
                .line_search_right(Point::new(low, Column(0)))
                .line
                .min(last);
            Some(read(low, bottom))
        });
        let more = next.as_deref().map(inside).unwrap_or_default();
        if full(&piece) && goes_on(inside(&piece), more) {
            piece.truncate(
                piece
                    .iter()
                    .rposition(|(c, _)| !blank(*c))
                    .map_or(0, |i| i + 1),
            );
            piece.extend_from_slice(more);
            continue;
        }
        if has {
            break;
        }
        piece = next?;
    }
    let (text, points): (Vec<char>, Vec<Point>) = piece.into_iter().unzip();
    if let Some(index) = points.iter().position(|p| *p == at)
        && let Some(r) = urls(&text).into_iter().find(|r| r.contains(&index))
    {
        return Some(Link {
            target: Target::Url(text[r.clone()].iter().collect()),
            cells: points[r].to_vec(),
        });
    }
    if !files {
        return None;
    }
    let (text, points): (Vec<char>, Vec<Point>) = here.into_iter().unzip();
    let index = points.iter().position(|p| *p == at)?;
    let (found, path, line) = file_at(&text, index, &|name| resolve(name, folder))?;
    Some(Link {
        target: Target::File(path, line),
        cells: points[found].to_vec(),
    })
}

/// Espaço ou moldura.
fn blank(c: char) -> bool {
    c.is_whitespace() || c == '\0' || matches!(c, '\u{2500}'..='\u{259f}')
}

/// A linha sem as margens e as molduras dos lados.
fn inside(line: &[(char, Point)]) -> &[(char, Point)] {
    let start = line.iter().position(|(c, _)| !blank(*c)).unwrap_or(0);
    let end = line
        .iter()
        .rposition(|(c, _)| !blank(*c))
        .map_or(0, |i| i + 1);
    line.get(start..end).unwrap_or_default()
}

/// O endereço que chega ao fim de `line` continua em `next`?
fn goes_on(line: &[(char, Point)], next: &[(char, Point)]) -> bool {
    let word: String = line
        .iter()
        .rev()
        .take_while(|(c, _)| is_part(*c))
        .map(|(c, _)| *c)
        .collect();
    let word: String = word.chars().rev().collect();
    if !word.contains("https://") && !word.contains("http://") {
        return false;
    }
    let rest: String = next
        .iter()
        .take_while(|(c, _)| is_part(*c))
        .map(|(c, _)| *c)
        .collect();
    if rest.is_empty() || rest.starts_with("http") {
        return false;
    }
    // sozinho na linha, é o resto dele; com mais texto depois, uma palavra comum ou o número de
    // uma lista é a frase que segue
    let core = rest.trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
    let common = core.chars().all(char::is_alphabetic) || core.chars().all(|c| c.is_ascii_digit());
    rest.chars().count() == next.len() || (!common && core.chars().any(char::is_alphanumeric))
}

/// Endereço `file://` marcado por um programa. Abre no editor, então só serve arquivo.
fn local(uri: &str) -> Option<Target> {
    let rest = uri.strip_prefix("file://")?;
    // entre as barras pode vir o nome do computador
    let rest = &rest[rest.find('/')?..];
    let (path, line) = match rest.rsplit_once("#L") {
        Some((path, line)) => (path, number(&line.chars().collect::<Vec<_>>())),
        None => (rest, None),
    };
    let mut bytes = Vec::new();
    let mut left = path.as_bytes();
    while let [first, tail @ ..] = left {
        let code = tail.get(..2).and_then(|c| std::str::from_utf8(c).ok());
        let code = code.and_then(|c| u8::from_str_radix(c, 16).ok());
        (left, _) = match (first, code) {
            (b'%', Some(c)) => (&tail[2..], bytes.push(c)),
            _ => (tail, bytes.push(*first)),
        };
    }
    let path = PathBuf::from(String::from_utf8(bytes).ok()?);
    path.is_file().then_some(Target::File(path, line))
}

/// O arquivo com este nome, se existir: na pasta do terminal ou, dentro de um
/// repositório, nas de cima até a dele (o git mostra os caminhos a partir de lá).
fn resolve(name: &str, folder: Option<&Path>) -> Option<PathBuf> {
    if let Some(rest) = name.strip_prefix("~/") {
        return Some(std::env::home_dir()?.join(rest)).filter(|p| p.is_file());
    }
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|p| p.is_file());
    }
    let folder = folder?;
    let repo = folder.ancestors().position(|p| p.join(".git").exists());
    // o git põe a/ e b/ na frente; o Claude, @
    let short = ["a/", "b/", "@"].iter().find_map(|s| name.strip_prefix(s));
    [Some(name), short].into_iter().flatten().find_map(|name| {
        let bases = folder.ancestors().take(repo.unwrap_or(0) + 1);
        bases.map(|b| b.join(name)).find(|p| p.is_file())
    })
}

/// O número no começo do texto.
fn number(text: &[char]) -> Option<u32> {
    let digits: String = text.iter().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok().filter(|n| *n > 0)
}

type Found = (Range<usize>, PathBuf, Option<u32>);

/// O arquivo que passa por `at`. `exists` diz se um nome é de um arquivo.
fn file_at(text: &[char], at: usize, exists: &dyn Fn(&str) -> Option<PathBuf>) -> Option<Found> {
    // entre aspas, o nome pode ter espaços
    for quote in ['"', '\'', '`'] {
        let marks: Vec<usize> = (0..text.len()).filter(|i| text[*i] == quote).collect();
        let pair = marks
            .as_chunks::<2>()
            .0
            .iter()
            .find(|p| p[0] < at && at < p[1]);
        if let Some(found) = pair.and_then(|p| file_in(text, p[0] + 1..p[1], at, exists)) {
            return Some(found);
        }
    }
    let edge = |c: char| {
        c.is_whitespace()
            || c.is_control()
            || matches!(c, '"' | '\'' | '`' | '\u{2500}'..='\u{259f}')
    };
    let tight = |c: char| edge(c) || "()[]{}<>,;|=".contains(c);
    let edges: [&dyn Fn(char) -> bool; 2] = [&edge, &tight];
    edges.into_iter().find_map(|edge| {
        if edge(text[at]) {
            return None;
        }
        let start = text[..at]
            .iter()
            .rposition(|c| edge(*c))
            .map_or(0, |i| i + 1);
        let end = text[at..].iter().position(|c| edge(*c));
        file_in(text, start..end.map_or(text.len(), |i| at + i), at, exists)
    })
}

/// O arquivo no começo deste pedaço, com a linha se vier junto: `a.rs:3:5`,
/// `a.ts(3,5)`, `a.md#L3`, `"a.py", line 3`.
fn file_in(
    text: &[char],
    range: Range<usize>,
    at: usize,
    exists: &dyn Fn(&str) -> Option<PathBuf>,
) -> Option<Found> {
    /// Nenhum caminho de verdade passa disto.
    const LONG: usize = 1024;
    if range.is_empty() || range.len() > LONG {
        return None;
    }
    let (start, full) = (range.start, range.end);
    let get = |end: usize| exists(&text[start..end].iter().collect::<String>());
    let mut end = full;
    loop {
        if let Some(path) = get(end) {
            let after: String = text[full..].iter().take(8).collect();
            let python = after.get(1..).is_some_and(|a| a == ", line ");
            let line = python.then(|| number(&text[full + 8..])).flatten();
            return (at < end).then_some((start..end, path, line));
        }
        // o ponto final da frase
        if end - start < 2 || !".,;:!?)".contains(text[end - 1]) {
            break;
        }
        end -= 1;
    }
    for i in start + 1..full {
        let skip = match text[i] {
            ':' | '(' => 1,
            '#' if text.get(i + 1) == Some(&'L') => 2,
            _ => continue,
        };
        let Some(path) = get(i) else { continue };
        let rest = &text[i + skip..full];
        let line = number(rest);
        // sublinha também os números, mas não o que vem depois deles
        let numbers = |c: &&char| c.is_ascii_digit() || matches!(c, ':' | ',' | '-' | ')');
        let mut end = i;
        if line.is_some() {
            end += skip + rest.iter().take_while(numbers).count();
            while matches!(text[end - 1], ':' | ',' | '-') {
                end -= 1;
            }
        }
        return (at < end).then_some((start..end, path, line));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O que fica sublinhado, o arquivo e a linha, com o mouse em `word`.
    fn find(text: &str, word: &str) -> Option<(String, String, Option<u32>)> {
        let files = [
            "src/a.rs",
            "a.py",
            "com espaço.txt",
            "x (1).md",
            "/etc/hosts",
        ];
        let at = text[..text.find(word).unwrap()].chars().count();
        let text: Vec<char> = text.chars().collect();
        let exists = |n: &str| files.contains(&n).then(|| PathBuf::from(n));
        let (range, path, line) = file_at(&text, at, &exists)?;
        let path = path.to_string_lossy().into_owned();
        Some((text[range].iter().collect(), path, line))
    }

    /// O endereço embaixo de `word`, com a tela escrita linha por linha, como fazem o Gemini e outros.
    fn url(lines: &[&str], word: &str) -> Option<String> {
        use alacritty_terminal::{event::VoidListener, term::Config, vte::ansi::Processor};
        struct Screen;
        impl Dimensions for Screen {
            fn total_lines(&self) -> usize {
                10
            }
            fn screen_lines(&self) -> usize {
                10
            }
            fn columns(&self) -> usize {
                40
            }
        }
        let mut term = Term::new(Config::default(), &Screen, VoidListener);
        let mut parser: Processor = Processor::new();
        for (i, line) in lines.iter().enumerate() {
            parser.advance(&mut term, format!("\x1b[{};1H{line}", i + 1).as_bytes());
        }
        let (row, col) = lines.iter().enumerate().find_map(|(i, l)| {
            let at = l.find(word)?;
            Some((i, l[..at].chars().count()))
        })?;
        let at = Point::new(Line(row as i32), Column(col));
        match link_at(&term, at, false, None)?.target {
            Target::Url(url) => Some(url),
            Target::File(..) => None,
        }
    }

    #[test]
    fn junta_o_link_que_o_programa_quebrou() {
        let long = Some("https://exemplo.com/um/caminho/bem/comprido?id=12345".to_string());
        let plain = [
            "  veja isto:",
            "  https://exemplo.com/um/caminho/bem/c",
            "  omprido?id=12345 e me diga",
        ];
        let boxed = [
            "│ https://exemplo.com/um/caminho/bem/c │",
            "│ omprido?id=12345                     │",
            "╰──────────────────────────────────────╯",
        ];
        let three = [
            "abra https://exemplo.com/um/caminho/bem/",
            "comprido?id=12345aaaaaaaaaaaaaaaaaaaaaaa",
            "bbb",
        ];
        for word in ["exemplo", "omprido"] {
            assert_eq!(url(&plain, word), long, "{word}");
            assert_eq!(url(&boxed, word), long, "{word}");
        }
        for word in ["exemplo", "omprido", "bbb"] {
            let want = format!("{}aaaaaaaaaaaaaaaaaaaaaaabbb", long.clone().unwrap());
            assert_eq!(url(&three, word), Some(want), "{word}");
        }
        assert_eq!(url(&plain, "veja"), None);
        assert_eq!(url(&plain, "diga"), None);
    }

    #[test]
    fn nao_junta_o_link_com_o_resto_da_frase() {
        let short = Some("https://exemplo.com/pagina/inteira".to_string());
        for next in [
            "depois me conte",
            "depois, me conte",
            "- outro item",
            "2. outro item",
            "https://outro.com/a",
            "",
        ] {
            let lines = ["   https://exemplo.com/pagina/inteira", next];
            assert_eq!(url(&lines, "exemplo"), short, "{next}");
        }
        // longe da borda, acabou ali
        let lines = ["https://a.com/b", "c/d.html"];
        assert_eq!(url(&lines, "a.com"), Some("https://a.com/b".into()));
        assert_eq!(url(&lines, "d.html"), None);
    }

    #[test]
    fn acha_arquivos_no_texto() {
        for (text, word, under, path, line) in [
            ("veja src/a.rs.", "a.rs", "src/a.rs", "src/a.rs", None),
            (
                " --> src/a.rs:12:5",
                "src",
                "src/a.rs:12:5",
                "src/a.rs",
                Some(12),
            ),
            (
                "src/a.rs:12:fn main()",
                "src",
                "src/a.rs:12",
                "src/a.rs",
                Some(12),
            ),
            (
                "é ação: src/a.rs:10-20, ok",
                "src",
                "src/a.rs:10-20",
                "src/a.rs",
                Some(10),
            ),
            ("src/a.rs: erro", "src", "src/a.rs", "src/a.rs", None),
            ("Read(src/a.rs)", "a.rs", "src/a.rs", "src/a.rs", None),
            ("(src/a.rs:7)", "src", "src/a.rs:7", "src/a.rs", Some(7)),
            (
                "src/a.rs(3,5): erro",
                "src",
                "src/a.rs(3,5)",
                "src/a.rs",
                Some(3),
            ),
            ("src/a.rs#L9", "src", "src/a.rs#L9", "src/a.rs", Some(9)),
            (
                "  File \"a.py\", line 42, in x",
                "a.py",
                "a.py",
                "a.py",
                Some(42),
            ),
            (
                "abra 'com espaço.txt'",
                "com",
                "com espaço.txt",
                "com espaço.txt",
                None,
            ),
            ("arquivo=a.py", "a.py", "a.py", "a.py", None),
            ("│src/a.rs│", "src", "src/a.rs", "src/a.rs", None),
            ("`src/a.rs:4`", "src", "src/a.rs:4", "src/a.rs", Some(4)),
            ("/etc/hosts", "hosts", "/etc/hosts", "/etc/hosts", None),
        ] {
            let want = Some((under.into(), path.into(), line));
            assert_eq!(find(text, word), want, "{text}");
        }
        for (text, word) in [
            ("nao/existe.rs:3", "nao"),
            ("src/a.rs:12:fn main()", "fn"),
            ("…src/a.rs", "src"),
            ("um texto comum", "texto"),
        ] {
            assert_eq!(find(text, word), None, "{text}");
        }
    }

    #[test]
    fn de_onde_partem_os_caminhos() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("repo/.git")).unwrap();
        std::fs::create_dir_all(root.join("repo/src")).unwrap();
        for name in ["fora.txt", "repo/b.txt", "repo/src/c d.txt"] {
            std::fs::write(root.join(name), "").unwrap();
        }
        let src = root.join("repo/src");
        let get = |name: &str| resolve(name, Some(&src));
        assert_eq!(get("c d.txt"), Some(src.join("c d.txt")));
        assert_eq!(get("b/b.txt"), Some(root.join("repo/b.txt")));
        assert_eq!(get("@b.txt"), Some(root.join("repo/b.txt")));
        // nem pastas, nem o que está acima do repositório
        assert_eq!(get("src"), None);
        assert_eq!(get("fora.txt"), None);

        let uri = format!("file://mac{}/c%20d.txt#L5", src.display());
        assert_eq!(
            local(&uri),
            Some(Target::File(src.join("c d.txt"), Some(5)))
        );
        assert_eq!(local(&format!("file://{}", src.display())), None);
        assert_eq!(local("ssh://a/b"), None);
    }
}
