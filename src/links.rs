//! Links no terminal: achar o que está embaixo do mouse. Abrir é com o `terminal.rs`.

use alacritty_terminal::{
    grid::Dimensions,
    index::{Column, Line, Point},
    term::{Term, cell::Flags},
};
use latty_base::links::{allowed, urls};

/// Até quantas linhas para cima e para baixo um link pode continuar.
const REACH: i32 = 50;

#[derive(Clone, PartialEq, Debug)]
pub struct Link {
    pub url: String,
    /// As células dele, para sublinhar.
    pub cells: Vec<Point>,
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
