//! Como um trecho era no último commit, aberto dentro do editor, logo acima do que mudou.

use std::{cell::Cell, ops::Range, rc::Rc};

use gpui::{
    App, Bounds, ContentMask, Entity, Hsla, Pixels, SharedString, TextAlign, TextRun, Window,
    canvas, point, prelude::*,
};
use gpui_component::{
    RopeExt,
    input::{EditorState, Rope, Spacer, SpacerProvider},
};
use latty_base::theme;

use crate::changes::Hunk;

/// Mais que isto não caberia na tela junto com o código.
const MAX_ROWS: usize = 20;

/// O trecho aberto.
#[derive(Clone)]
pub struct Before {
    pub hunk: Hunk,
    /// Linha do editor que fica logo abaixo.
    line: usize,
    /// O que aparece: a explicação e as linhas de antes.
    rows: Rc<Vec<SharedString>>,
    /// Ainda falta garantir que apareça inteiro na tela.
    reveal: Rc<Cell<bool>>,
}

impl Before {
    pub fn new(hunk: Hunk, text: &Rope, tab: usize) -> Self {
        let old: Vec<_> = hunk.old.lines().collect();
        let title = match (old.is_empty(), hunk.new.is_empty()) {
            (true, _) => "Linhas novas, não havia nada aqui.  Enter apaga  Esc fecha",
            (_, true) => "Apagado daqui:  Enter traz de volta  Esc fecha",
            _ => "Era assim:  Enter volta a ser assim  Esc fecha",
        };
        let mut rows = vec![SharedString::from(title)];
        let tab = " ".repeat(tab);
        rows.extend(
            old.iter()
                .take(MAX_ROWS)
                .map(|l| l.replace('\t', &tab).into()),
        );
        if old.len() > MAX_ROWS {
            rows.push(format!("\u{2026} e mais {} linhas", old.len() - MAX_ROWS).into());
        }
        Self {
            line: text.offset_to_position(hunk.new.start).line as usize,
            hunk,
            rows: Rc::new(rows),
            reveal: Rc::new(Cell::new(true)),
        }
    }

    /// O texto antigo, desenhado no espaço que o `SpacerProvider` abriu.
    pub fn layer(&self, state: &Entity<EditorState>) -> impl IntoElement {
        let (this, state) = (self.clone(), state.clone());
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| this.paint(bounds, &state, window, cx),
        )
        .absolute()
        .inset_0()
    }

    fn paint(
        &self,
        bounds: Bounds<Pixels>,
        state: &Entity<EditorState>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let s = state.read(cx);
        let at = self.hunk.new.start;
        let Some(place) = s.range_to_bounds(&(at..at)) else {
            return;
        };
        let scroll = s.scroll_offset();
        let height = place.size.height;
        let top = place.top() - height * self.rows.len() as f32;
        if self.reveal.take() && top < bounds.top() {
            let to = point(scroll.x, scroll.y + bounds.top() - top);
            let state = state.clone();
            window.defer(cx, move |_, cx| {
                state.update(cx, |s, cx| s.set_scroll_offset(to, cx))
            });
        }
        // rolando para o lado, o texto não pode passar por cima dos números das linhas
        let left = place.left() - scroll.x;
        let mask = Bounds::from_corners(point(left, bounds.top()), bounds.bottom_right());
        let p = theme::palette();
        window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
            for (n, row) in self.rows.iter().enumerate() {
                let (x, color) = match n {
                    0 => (left, p.red),
                    _ => (place.left(), p.subtext),
                };
                let run = TextRun {
                    len: row.len(),
                    font: theme::mono(),
                    color: theme::c(color),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let size = theme::font_size();
                let text = window.text_system();
                let line = text.shape_line(row.clone(), size, &[run], None);
                let y = top + height * n as f32;
                line.paint(point(x, y), height, TextAlign::Left, None, window, cx)
                    .ok();
            }
        });
    }
}

impl SpacerProvider for Before {
    fn spacers(&self, lines: Range<usize>, _: &App) -> Vec<Spacer> {
        let red: Hsla = theme::c(theme::palette().red).opacity(0.14);
        let here = lines.contains(&self.line);
        here.then(|| Spacer::above(self.line, self.rows.len()).with_background(red))
            .into_iter()
            .collect()
    }
}
