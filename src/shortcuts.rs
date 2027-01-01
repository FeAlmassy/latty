//! O menu de atalhos (Cmd+K): uma aba para cada parte do latty.

use gpui::{
    Context, FocusHandle, Focusable, FontWeight, IntoElement, Render, Window, div, prelude::*, px,
};
use latty_base::theme;

gpui::actions!(shortcuts, [Next, Previous]);

pub struct Page {
    pub name: &'static str,
    /// Tecla e o que ela faz.
    pub keys: Vec<(String, String)>,
}

pub struct Keys {
    pages: Vec<Page>,
    at: usize,
    focus: FocusHandle,
}

impl Keys {
    pub fn new(pages: Vec<Page>, at: usize, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        Self { pages, at, focus }
    }

    fn turn(&mut self, by: usize, cx: &mut Context<Self>) {
        self.at = (self.at + by) % self.pages.len();
        cx.notify();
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette();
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
                    this.at = i;
                    cx.notify();
                }))
                .child(page.name)
        });
        let keys = &self.pages[self.at].keys;
        let rows = self.pages.iter().map(|p| p.keys.len().div_ceil(2)).max();
        let rows = rows.unwrap_or(0);
        let columns = keys.chunks(keys.len().div_ceil(2).max(1)).map(|part| {
            div()
                .flex_1()
                .min_w_0()
                .children(part.iter().map(|(k, what)| {
                    div()
                        .flex()
                        .h(px(27.0))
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
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Next, _, cx| this.turn(1, cx)))
            .on_action(cx.listener(|this, _: &Previous, _, cx| this.turn(this.pages.len() - 1, cx)))
            .occlude()
            .w(px(920.0))
            .max_w_full()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .rounded(theme::radius())
            .border_1()
            .border_color(theme::c(p.mauve))
            .bg(theme::c(p.mantle))
            .child(div().flex().flex_wrap().gap_1().children(tabs))
            // altura fixa: a janelinha não pula ao trocar de aba
            .child(
                div()
                    .flex()
                    .gap_6()
                    .h(px(27.0 * rows as f32))
                    .children(columns),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme::c(p.overlay0))
                    .child("← → trocam de aba   Esc fecha"),
            )
    }
}
