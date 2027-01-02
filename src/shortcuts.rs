//! O menu de atalhos (Cmd+K): uma aba para cada parte do latty.

use gpui::{
    Context, FocusHandle, Focusable, FontWeight, IntoElement, Render, ScrollHandle, Window, div,
    point, prelude::*, px,
};
use latty_base::theme;

gpui::actions!(shortcuts, [Next, Previous, Up, Down]);

const WIDTH: f32 = 920.0;
/// Altura de uma linha.
const ROW: f32 = 27.0;
/// Espaço entre o menu e a borda da janela.
const MARGIN: f32 = 16.0;
/// Com a janela mais estreita que isto, os atalhos ficam numa coluna só.
const NARROW: f32 = 720.0;

pub struct Page {
    pub name: &'static str,
    /// Tecla e o que ela faz.
    pub keys: Vec<(String, String)>,
}

pub struct Keys {
    pages: Vec<Page>,
    at: usize,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl Keys {
    pub fn new(pages: Vec<Page>, at: usize, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        Self {
            pages,
            at,
            scroll: ScrollHandle::new(),
            focus,
        }
    }

    fn turn(&mut self, by: usize, cx: &mut Context<Self>) {
        self.show((self.at + by) % self.pages.len(), cx);
    }

    /// Mostra uma aba, do começo.
    fn show(&mut self, at: usize, cx: &mut Context<Self>) {
        self.at = at;
        self.scroll.set_offset(point(px(0.0), px(0.0)));
        cx.notify();
    }

    /// Rola as linhas, parando nas pontas.
    fn roll(&mut self, rows: f32, cx: &mut Context<Self>) {
        let most = self.scroll.max_offset().y;
        let y = (self.scroll.offset().y - px(ROW * rows)).clamp(-most, px(0.0));
        self.scroll.set_offset(point(px(0.0), y));
        cx.notify();
    }

    /// Quanto já rolou e quanto dá para rolar.
    #[cfg(test)]
    pub fn rolled(&self) -> (f32, f32) {
        let (at, most) = (self.scroll.offset().y, self.scroll.max_offset().y);
        (-f32::from(at), f32::from(most))
    }

    #[cfg(test)]
    pub fn page(&self) -> &'static str {
        self.pages[self.at].name
    }
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().into_iter().flat_map(char::to_uppercase);
    first.chain(chars).collect()
}

impl Focusable for Keys {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Keys {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette();
        let view = window.viewport_size();
        let parts = if view.width < px(NARROW) { 1 } else { 2 };
        let tabs = self.pages.iter().enumerate().map(|(i, page)| {
            div()
                .id(i)
                .px_3()
                .h(px(26.0))
                .flex()
                .items_center()
                .rounded(theme::pill_radius())
                .cursor_pointer()
                .text_color(theme::c(p.subtext))
                .when(i == self.at, |d| {
                    d.bg(theme::c(p.mauve))
                        .text_color(theme::c(p.on_accent))
                        .font_weight(FontWeight::BOLD)
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.show(i, cx);
                }))
                .child(page.name)
        });
        let keys = &self.pages[self.at].keys;
        let rows = self
            .pages
            .iter()
            .map(|p| p.keys.len().div_ceil(parts))
            .max();
        let rows = rows.unwrap_or(0);
        let columns = keys.chunks(keys.len().div_ceil(parts).max(1)).map(|part| {
            div()
                .flex_1()
                .min_w_0()
                .children(part.iter().map(|(k, what)| {
                    div()
                        .flex()
                        .h(px(ROW))
                        .child(
                            div()
                                .w(px(150.0))
                                .flex_none()
                                .text_color(theme::c(p.blue))
                                .child(k.clone()),
                        )
                        .child(div().truncate().child(capital(what)))
                }))
        });
        div()
            .key_context("Help")
            .debug_selector(|| "atalhos".into())
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Next, _, cx| this.turn(1, cx)))
            .on_action(cx.listener(|this, _: &Previous, _, cx| this.turn(this.pages.len() - 1, cx)))
            .on_action(cx.listener(|this, _: &Up, _, cx| this.roll(-1.0, cx)))
            .on_action(cx.listener(|this, _: &Down, _, cx| this.roll(1.0, cx)))
            .occlude()
            .w(px(WIDTH))
            .max_w(view.width - px(2.0 * MARGIN))
            .max_h(view.height - px(2.0 * MARGIN))
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .rounded(theme::radius())
            .border_1()
            .border_color(theme::c(p.mauve))
            .bg(theme::c(p.mantle))
            .child(div().flex_none().flex().flex_wrap().gap_1().children(tabs))
            // altura fixa: a janelinha não pula ao trocar de aba, e rola se a janela for baixa
            .child(
                div()
                    .id("linhas")
                    .debug_selector(|| "atalhos-linhas".into())
                    .h(px(ROW * rows as f32))
                    .min_h_0()
                    .flex()
                    .items_start()
                    .gap_6()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(columns),
            )
            .child(
                div()
                    .flex_none()
                    .truncate()
                    .text_size(px(12.0))
                    .text_color(theme::c(p.overlay0))
                    .child("← → trocam de aba   ↑ ↓ rolam   Esc fecha"),
            )
    }
}
