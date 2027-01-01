//! As barras do tile, no jeito do lagit: em cima, o que aparece, a página e o zoom; embaixo,
//! as teclas do momento.

use gpui::{Context, Div, FontWeight, SharedString, Stateful, div, prelude::*, px};
use gpui_component::{Sizable, input::Input};
use latty_base::{Act, Tip, ask, config, theme};

use super::*;

/// Mais estreito que isto, o zoom sai da barra; e mais que o outro, os nomes das abas.
const NO_ZOOM: f32 = 600.0;
const NO_NAMES: f32 = 420.0;

impl PdfView {
    pub(super) fn render_head(&self, cx: &mut Context<Self>) -> Div {
        let wide = self.area.get().0;
        let only = self.only_marked();
        let names = wide >= NO_NAMES;
        let book = tab("livro", "\u{f02d}", "Livro", None, !only, names)
            .on_click(cx.listener(|this, _, _, cx| this.leave(cx)));
        let marks = Some(self.marks.len());
        let marked = tab("marcadas", "\u{f02e}", "Marcadas", marks, only, names).on_click(
            cx.listener(|this, _, _, cx| {
                if !this.only_marked() {
                    this.only(cx)
                }
            }),
        );
        div()
            .flex_none()
            .w_full()
            .h(px(30.0))
            .flex()
            .items_center()
            .gap_1()
            .overflow_hidden()
            .text_size(px(13.0))
            .child(book)
            .child(marked)
            .child(div().flex_1())
            .child(self.render_place(cx))
            .when(wide >= NO_ZOOM, |d| d.child(self.render_zoom(cx)))
    }

    /// "‹ 30 de 1059 ›": um clique no número deixa escrever outro.
    fn render_place(&self, cx: &mut Context<Self>) -> Div {
        let p = theme::palette();
        let pages = self.doc().map_or(0, |d| d.sizes.len());
        let page = self.page().map_or(0, |page| page + 1);
        let wrong = self.wrong_page(cx);
        let width = px(pages.to_string().len().max(3) as f32 * 9.0 + 20.0);
        let border = match (&self.typing, wrong) {
            (_, true) => p.red,
            (Some(_), _) => p.blue,
            _ => p.surface1,
        };
        let field = div()
            .id("pagina")
            .debug_selector(|| "pdf-pagina".into())
            .flex_none()
            .w(width)
            .h(px(24.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme::small_radius())
            .border_1()
            .border_color(theme::c(border))
            .bg(theme::c(p.mantle));
        let field = match &self.typing {
            Some(typing) => field
                .key_context("Ask")
                .on_action(
                    cx.listener(|this, _: &ask::Cancel, window, cx| this.stop_typing(window, cx)),
                )
                .child(Input::new(&typing.input).xsmall().appearance(false)),
            None => field
                .cursor_text()
                .hover(|d| d.border_color(theme::c(p.blue)))
                .font_weight(FontWeight::BOLD)
                .child(page.to_string())
                .on_click(cx.listener(|this, _, window, cx| this.type_page(None, window, cx))),
        };
        let total = match wrong {
            true => label(format!("de 1 a {pages}"), p.red),
            false => label(format!("de {pages}"), p.overlay0),
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .child(
                button("anterior", "\u{f104}")
                    .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))),
            )
            .child(field)
            .child(total.px_1())
            .child(
                button("proxima", "\u{f105}")
                    .on_click(cx.listener(|this, _, _, cx| this.step(1, cx))),
            )
    }

    fn render_zoom(&self, cx: &mut Context<Self>) -> Div {
        let p = theme::palette();
        let now = format!("{:.0}%", self.zoom * 100.0);
        div()
            .flex_none()
            .ml_2()
            .flex()
            .items_center()
            .child(
                button("menos", "\u{2212}")
                    .on_click(cx.listener(|this, _, _, cx| this.zoom(this.zoom / 1.15, cx))),
            )
            .child(
                button("normal", now)
                    .w(px(48.0))
                    .text_color(theme::c(p.subtext))
                    .on_click(cx.listener(|this, _, _, cx| this.zoom(1.0, cx))),
            )
            .child(
                button("mais", "+")
                    .on_click(cx.listener(|this, _, _, cx| this.zoom(this.zoom * 1.15, cx))),
            )
    }

    /// As teclas do momento, com nomes curtos. A lista inteira é a de `tips`.
    fn keys(&self) -> Vec<Tip> {
        if self.typing.is_some() {
            return vec![
                Tip::show("Enter", "ir para a página"),
                Tip::show("Esc", "desistir"),
            ];
        }
        let mark = match self.page().is_some_and(|page| self.marks.contains(&page)) {
            true => "desmarcar",
            false => "marcar",
        };
        let mut keys = vec![Tip::run("m", mark, Mark)];
        if self.only_marked() {
            keys.extend([
                Tip::run("Enter", "abrir no livro", OpenHere),
                Tip::run("Esc", "voltar para onde estava", Leave),
            ]);
        } else {
            keys.push(Tip::run("1-9", "ir para a página", GoTo));
            if !self.marks.is_empty() {
                keys.extend([
                    Tip::run("v", "só as marcadas", OnlyMarked),
                    Tip::run("n", "próxima marcada", NextMark),
                    Tip::run("b", "marcada anterior", PreviousMark),
                ]);
            }
        }
        keys.extend([
            Tip::show("← →", "página"),
            Tip::run("espaço", "descer", ScreenDown),
            Tip::run("=", "aumentar", ZoomIn),
            Tip::run("-", "diminuir", ZoomOut),
        ]);
        keys
    }

    /// Só as teclas que cabem; um clique faz o mesmo.
    pub(super) fn render_keys(&self) -> Div {
        let p = theme::palette();
        let keys = self.keys().into_iter().enumerate().map(|(i, tip)| {
            let key = div()
                .id(("tecla", i))
                .flex_none()
                .h(px(20.0))
                .flex()
                .items_center()
                .gap_1()
                .child(label(tip.key, p.peach))
                .child(label(tip.what, p.subtext));
            let Act::Run(action) = tip.act else {
                return key;
            };
            let focus = self.focus.clone();
            key.cursor_pointer()
                .hover(|d| d.bg(theme::c(p.surface0)))
                .on_click(move |_, window, cx| focus.dispatch_action(&*action, window, cx))
        });
        let all = format!("{}+J todas", config::key_name());
        div()
            .flex_none()
            .w_full()
            .h(px(20.0))
            .px_1()
            .flex()
            .gap_3()
            .text_size(px(12.0))
            .child(
                // o que não cabe desce para a linha de baixo, que fica escondida
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_wrap()
                    .gap_x_3()
                    .overflow_hidden()
                    .children(keys),
            )
            .child(label(all, p.overlay0))
    }
}

fn label(text: impl Into<SharedString>, color: u32) -> Div {
    div()
        .flex_none()
        .text_color(theme::c(color))
        .child(text.into())
}

fn button(id: &'static str, text: impl Into<SharedString>) -> Stateful<Div> {
    let p = theme::palette();
    div()
        .id(id)
        .debug_selector(|| format!("pdf-{id}"))
        .flex_none()
        .w(px(24.0))
        .h(px(24.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::small_radius())
        .cursor_pointer()
        .hover(|d| d.bg(theme::c(p.surface0)))
        .child(text.into())
}

fn tab(
    id: &'static str,
    icon: &'static str,
    name: &'static str,
    count: Option<usize>,
    on: bool,
    named: bool,
) -> Stateful<Div> {
    let p = theme::palette();
    let tint = if on { p.blue } else { p.overlay0 };
    div()
        .id(id)
        .debug_selector(|| format!("pdf-{id}"))
        .flex_none()
        .h(px(28.0))
        .px(px(if named { 12.0 } else { 8.0 }))
        .flex()
        .items_center()
        .gap_2()
        .rounded(theme::small_radius())
        .cursor_pointer()
        .text_color(theme::c(if on { p.text } else { p.overlay0 }))
        .when(on, |d| d.bg(theme::c(p.surface0)))
        .child(icon)
        .when(named, |d| d.child(name))
        .children(count.filter(|n| *n > 0).map(|n| {
            label(n.to_string(), tint)
                .px_2()
                .rounded(theme::small_radius())
                .bg(theme::c(tint).opacity(0.15))
                .text_size(px(11.0))
        }))
}
