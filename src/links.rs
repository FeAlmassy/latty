//! Links no terminal: achar o que está embaixo do mouse. Abrir é com o `terminal.rs`.

use alacritty_terminal::{
    grid::Dimensions,
    index::{Column, Line, Point},
    term::{Term, cell::Flags},
};
use gpui::Modifiers;
use latty_base::config;

/// Até quantas linhas para cima e para baixo um link pode continuar.
const REACH: i32 = 50;

#[derive(Clone, PartialEq, Debug)]
pub struct Link {
    pub url: String,
    /// As células dele, para sublinhar.
    pub cells: Vec<Point>,
}

/// A tecla que transforma o clique em "abrir o link" está apertada.
pub fn key_held(m: &Modifiers) -> bool {
    match config::get().tecla.as_str() {
        "cmd" => m.platform,
        "ctrl" => m.control,
        // no Linux, muitos sistemas usam Alt+clique para mover a janela
        _ => m.alt || (cfg!(not(target_os = "macos")) && m.control),
    }
}

/// Só páginas e e-mail: o texto de um link pode esconder outro endereço, e
/// `file:` ou o de um aplicativo abriria coisas no computador.
fn allowed(url: &str) -> bool {
    let url = url.to_ascii_lowercase();
    ["http://", "https://", "mailto:"]
        .iter()
        .any(|s| url.len() > s.len() && url.starts_with(s))
}

pub fn link_at<T>(term: &Term<T>, at: Point) -> Option<Link> {
    let grid = term.grid();
    let first = Line((at.line.0 - REACH).max(term.topmost_line().0));
    let last = Line((at.line.0 + REACH).min(term.bottommost_line().0));
    let row = |line: Line| (0..term.columns()).map(move |c| Point::new(line, Column(c)));

    // link escondido num texto, que o próprio programa marcou (OSC 8)
    if let Some(link) = grid[at].hyperlink() {
        if !allowed(link.uri()) {
            return None;
        }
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
        return Some(Link {
            url: link.uri().to_string(),
            cells,
        });
    }

    // endereço escrito na tela, que pode continuar na linha de baixo
    let start = term.line_search_left(at).line.max(first);
    let end = term.line_search_right(at).line.min(last);
    let spacer = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER;
    let (text, points): (Vec<char>, Vec<Point>) = (start.0..=end.0)
        .flat_map(|l| row(Line(l)))
        .filter(|p| !grid[*p].flags.intersects(spacer))
        .map(|p| (grid[p].c, p))
        .unzip();
    let index = points.iter().position(|p| *p == at)?;
    let found = urls(&text).into_iter().find(|r| r.contains(&index))?;
    Some(Link {
        url: text[found.clone()].iter().collect(),
        cells: points[found].to_vec(),
    })
}

/// Onde estão os endereços num texto.
fn urls(text: &[char]) -> Vec<std::ops::Range<usize>> {
    let starts = |i: usize, s: &str| {
        s.chars()
            .enumerate()
            .all(|(n, c)| text.get(i + n).is_some_and(|t| t.eq_ignore_ascii_case(&c)))
    };
    let mut found = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let Some(scheme) = ["https://", "http://"].into_iter().find(|s| starts(i, s)) else {
            i += 1;
            continue;
        };
        let body = i + scheme.len();
        let len = text[body..].iter().take_while(|c| is_part(**c)).count();
        let end = trim(text, body, body + len);
        if end > body {
            found.push(i..end);
        }
        i = body + len;
    }
    found
}

fn is_part(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_graphic() && !matches!(c, '<' | '>' | '"' | '`' | '{' | '}' | '|' | '\\' | '^')
    } else {
        // acentos sim; molduras, setas e reticências não
        c.is_alphanumeric()
    }
}

/// Tira do fim a pontuação da frase e o parêntese que abriu antes do link.
fn trim(text: &[char], start: usize, mut end: usize) -> usize {
    let count = |end: usize, c: char| text[start..end].iter().filter(|t| **t == c).count();
    while end > start {
        let drop = match text[end - 1] {
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '*' => true,
            ')' => count(end, ')') > count(end, '('),
            ']' => count(end, ']') > count(end, '['),
            _ => false,
        };
        if !drop {
            break;
        }
        end -= 1;
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &str) -> Vec<String> {
        let text: Vec<char> = text.chars().collect();
        let found = urls(&text);
        found
            .into_iter()
            .map(|r| text[r].iter().collect())
            .collect()
    }

    #[test]
    fn acha_enderecos_no_texto() {
        let one = [
            (
                "veja https://a.com/b?c=1&d=2#e agora",
                "https://a.com/b?c=1&d=2#e",
            ),
            ("em http://localhost:3000/.", "http://localhost:3000/"),
            ("(https://a.com/x).", "https://a.com/x"),
            (
                "https://pt.wikipedia.org/wiki/Rio_(filme)",
                "https://pt.wikipedia.org/wiki/Rio_(filme)",
            ),
            ("[texto](https://a.com)", "https://a.com"),
            ("'https://a.com/x',", "https://a.com/x"),
            ("<a href=\"https://a.com\">", "https://a.com"),
            ("│https://a.com/ação│", "https://a.com/ação"),
            ("HTTPS://A.com", "HTTPS://A.com"),
            (
                "https://web.archive.org/web/https://a.com",
                "https://web.archive.org/web/https://a.com",
            ),
        ];
        for (text, want) in one {
            assert_eq!(all(text), [want], "{text}");
        }
        assert_eq!(
            all("https://a.com, https://b.com"),
            ["https://a.com", "https://b.com"]
        );
        for text in ["", "https://", "http:// a", "a.com", "file:///etc"] {
            assert!(all(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn so_abre_paginas_e_email() {
        assert!(allowed("https://a.com") && allowed("mailto:a@b.com"));
        for url in [
            "file:///Applications/Calculator.app",
            "ssh://a",
            "https://",
            "javascript:1",
        ] {
            assert!(!allowed(url), "{url}");
        }
    }
}
