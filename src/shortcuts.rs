//! O menu de atalhos (Cmd+K): uma aba para cada parte do latty. Em algumas, o Enter mostra como usar, do zero.

use crate::guide::Step;
use gpui::{
    AnyElement, ClipboardItem, Context, FocusHandle, Focusable, FontWeight, IntoElement, Render,
    ScrollHandle, Window, div, point, prelude::*, px,
};
use latty_base::theme;

gpui::actions!(shortcuts, [Next, Previous, Up, Down, Guide]);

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
    /// Como usar, do zero. Vazio nas abas que só têm atalhos.
    pub guide: Vec<Step>,
}

pub struct Keys {
    pages: Vec<Page>,
    at: usize,
    /// Mostrando o como usar, e não os atalhos, nas abas que têm um.
    guide: bool,
    /// O último comando copiado.
    copied: Option<&'static str>,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl Keys {
    pub fn new(pages: Vec<Page>, at: usize, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        Self {
            pages,
            at,
            guide: false,
            copied: None,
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
        self.copied = None;
        self.scroll.set_offset(point(px(0.0), px(0.0)));
        cx.notify();
    }

    fn guiding(&self) -> bool {
        self.guide && !self.pages[self.at].guide.is_empty()
    }

    /// Troca entre os atalhos e o como usar.
    fn switch(&mut self, cx: &mut Context<Self>) {
        if !self.pages[self.at].guide.is_empty() {
            self.guide = !self.guide;
            self.show(self.at, cx);
        }
    }

    fn copy(&mut self, command: &'static str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(command.into()));
        self.copied = Some(command);
        cx.notify();
    }

    /// Os passos, um embaixo do outro.
    fn steps(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette();
        let steps = self.pages[self.at].guide.iter().enumerate();
        let steps = steps.map(|(i, step)| {
            let commands = step.commands.iter().enumerate();
            let commands = commands.map(|(j, &(command, what))| {
                let copied = self.copied == Some(command);
                div()
                    .id(("comando", i * 100 + j))
                    .px_3()
                    .py_1()
                    .flex()
                    .flex_wrap()
                    .gap_x_4()
                    .rounded(theme::small_radius())
                    .bg(theme::c(p.surface0))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.copy(command, cx)))
                    .child(
                        div()
                            .max_w_full()
                            .text_color(theme::c(p.blue))
                            .child(command),
                    )
                    .child(
                        div()
                            .text_color(theme::c(if copied { p.green } else { p.subtext }))
                            .child(if copied { "copiado" } else { what }),
                    )
            });
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_color(theme::c(p.mauve))
                        .font_weight(FontWeight::BOLD)
                        .child(format!("{}. {}", i + 1, step.title)),
                )
                .when(!step.text.is_empty(), |d| d.child(step.text.clone()))
                .children(commands)
        });
        div()
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap_4()
            .children(steps)
            .into_any_element()
    }

    /// Rola as linhas, parando nas pontas.
    fn roll(&mut self, rows: f32, cx: &mut Context<Self>) {
        // o como usar é texto corrido, e mais comprido
        let rows = if self.guiding() { rows * 2.0 } else { rows };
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
        let steps = self.guiding().then(|| self.steps(cx));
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
        let guiding = self.guiding();
        let has_guide = !self.pages[self.at].guide.is_empty();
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
            .on_action(cx.listener(|this, _: &Guide, _, cx| this.switch(cx)))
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
                    .map(|d| match steps {
                        Some(steps) => d.child(steps),
                        None => d.children(columns),
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap_4()
                    .text_size(px(12.0))
                    .text_color(theme::c(p.overlay0))
                    .when(has_guide, |d| {
                        d.child(
                            div()
                                .id("como-usar")
                                .flex_none()
                                .cursor_pointer()
                                .text_color(theme::c(p.mauve))
                                .font_weight(FontWeight::BOLD)
                                .on_click(cx.listener(|this, _, _, cx| this.switch(cx)))
                                .child(if guiding {
                                    "Enter: ver os atalhos"
                                } else {
                                    "Enter: como usar, do zero"
                                }),
                        )
                    })
                    .child(div().min_w_0().truncate().child(if guiding {
                        "clique copia o comando   ← → trocam de aba   ↑ ↓ rolam   Esc fecha"
                    } else {
                        "← → trocam de aba   ↑ ↓ rolam   Esc fecha"
                    })),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide;
    use gpui::TestAppContext;

    #[gpui::test]
    fn como_usar(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            theme::init(cx);
        });
        let page = |name, guide| Page {
            name,
            keys: vec![("a".into(), "b".into())],
            guide,
        };
        let (keys, cx) = cx.add_window_view(|_, cx| {
            let pages = vec![
                page("Git", guide::git()),
                page("PDF", Vec::new()),
                page("Terminal", guide::terminal()),
                page("Claude", guide::claude()),
                page("Gemini", guide::gemini()),
                page("GPT", guide::gpt()),
            ];
            Keys::new(pages, 0, cx)
        });
        keys.update(cx, |k, cx| {
            assert!(!k.guiding());
            k.switch(cx);
            assert!(k.guiding());
            // numa aba sem ele, ficam os atalhos, e o Enter não faz nada
            k.turn(1, cx);
            assert!(!k.guiding());
            k.switch(cx);
            k.turn(1, cx);
            assert!(k.guiding());
            k.turn(4, cx);
            assert_eq!(k.page(), "Git");
        });
        // numa janela pequena, rola até o fim
        cx.simulate_resize(gpui::size(px(480.0), px(320.0)));
        cx.run_until_parked();
        keys.update(cx, |k, cx| {
            assert!(k.rolled().1 > 0.0);
            for _ in 0..200 {
                k.roll(1.0, cx);
            }
            assert_eq!(k.rolled().0, k.rolled().1);
            k.copy("gh auth login", cx);
        });
        let copied = cx.read_from_clipboard().and_then(|c| c.text());
        assert_eq!(copied.as_deref(), Some("gh auth login"));
    }
}
