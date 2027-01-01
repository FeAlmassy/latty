//! Busca no que já passou no terminal. Aqui fica o achar; a barra e o rolar são do `terminal.rs`.

use alacritty_terminal::{
    grid::Dimensions,
    index::{Column, Line, Point},
    term::{Term, cell::Flags},
};
use latty_base::fuzzy;

/// Um achado: a primeira e a última célula. Numa linha comprida, podem estar em linhas
/// diferentes da tela.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hit {
    pub start: Point,
    pub end: Point,
}

impl Hit {
    pub fn contains(&self, p: Point) -> bool {
        self.start <= p && p <= self.end
    }
}

/// O que foi digitado, pronto para comparar: sem acento e em minúsculas.
pub fn query(text: &str) -> Vec<char> {
    text.chars().filter_map(fuzzy::plain).collect()
}

/// Todos os achados entre duas linhas, de cima para baixo. As linhas que o terminal
/// quebrou contam como uma só.
pub fn hits<T>(term: &Term<T>, query: &[char], from: Line, to: Line) -> Vec<Hit> {
    let mut found = Vec::new();
    let Some(&first) = query.first() else {
        return found;
    };
    let grid = term.grid();
    let last = Column(term.columns() - 1);
    let wraps = |line: Line| grid[line][last].flags.contains(Flags::WRAPLINE);
    let (mut line, mut to) = (from, to);
    while line > term.topmost_line() && wraps(line - 1i32) {
        line -= 1;
    }
    while to < term.bottommost_line() && wraps(to) {
        to += 1;
    }
    let spacer = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER;
    let (mut text, mut cells): (Vec<char>, Vec<Point>) = Default::default();
    while line <= to {
        for c in 0..term.columns() {
            let cell = &grid[line][Column(c)];
            if !cell.flags.intersects(spacer) {
                text.push(fuzzy::plain(cell.c).unwrap_or(' '));
                cells.push(Point::new(line, Column(c)));
            }
        }
        if line == to || !wraps(line) {
            let mut at = 0;
            while at + query.len() <= text.len() {
                if text[at] == first && text[at..].starts_with(query) {
                    found.push(Hit {
                        start: cells[at],
                        end: cells[at + query.len() - 1],
                    });
                    at += query.len();
                } else {
                    at += 1;
                }
            }
            text.clear();
            cells.clear();
        }
        line += 1;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::{event::VoidListener, term::Config, term::test::TermSize, vte::ansi};

    fn term(cols: usize, rows: usize, text: &str) -> Term<VoidListener> {
        let mut term = Term::new(Config::default(), &TermSize::new(cols, rows), VoidListener);
        let mut parser: ansi::Processor = ansi::Processor::new();
        parser.advance(&mut term, text.as_bytes());
        term
    }

    fn all(term: &Term<VoidListener>, text: &str) -> Vec<(i32, usize, i32, usize)> {
        let found = hits(
            term,
            &query(text),
            term.topmost_line(),
            term.bottommost_line(),
        );
        let cells = |h: Hit| {
            let (a, b) = (h.start, h.end);
            (a.line.0, a.column.0, b.line.0, b.column.0)
        };
        found.into_iter().map(cells).collect()
    }

    #[test]
    fn acha_no_que_ja_passou() {
        // duas linhas na tela, as outras já subiram
        let t = term(20, 2, "Ação um\r\ndois\r\numa AÇÃO\r\nfim");
        assert_eq!(all(&t, "acao"), [(-2, 0, -2, 3), (0, 4, 0, 7)]);
        assert_eq!(all(&t, "AÇÃO"), all(&t, "acao"));
        assert!(all(&t, "nada").is_empty());
        assert!(all(&t, "").is_empty());
        // uma linha não continua na outra
        assert!(all(&t, "dois uma").is_empty());
    }

    #[test]
    fn linha_quebrada_e_letra_larga() {
        let t = term(5, 4, "abcdefgh");
        assert_eq!(all(&t, "defg"), [(0, 3, 1, 1)]);
        // começando a olhar pela segunda parte, acha igual
        assert_eq!(hits(&t, &query("defg"), Line(1), Line(1)).len(), 1);
        assert_eq!(hits(&t, &query("defg"), Line(0), Line(0)).len(), 1);
        // a letra larga ocupa duas células
        let t = term(10, 2, "a世b世b");
        assert_eq!(all(&t, "世b"), [(0, 1, 0, 3), (0, 4, 0, 6)]);
        // sem contar a mesma letra duas vezes
        assert_eq!(all(&term(10, 2, "aaaa"), "aa").len(), 2);
    }

    /// `cargo test -p latty --release busca_rapida -- --ignored --nocapture`
    #[test]
    #[ignore = "mede o tempo"]
    fn busca_rapida() {
        let line = "uma linha comprida de registro com várias palavras ".repeat(4);
        let t = term(200, 50, &format!("{}\r\n", &line[..190]).repeat(10_100));
        for text in ["a", "palavras", "não existe"] {
            let start = std::time::Instant::now();
            let n = all(&t, text).len();
            println!("{text}: {n} em {:?}", start.elapsed());
        }
    }
}
