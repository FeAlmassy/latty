//! Pergunta de uma linha dentro de um tile (nome de arquivo, mensagem de commit).

use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString, Window,
    div, prelude::*, px,
};
use gpui_component::{
    Sizable,
    input::{Input, InputEvent, InputState},
};

use crate::theme;

gpui::actions!(ask, [Cancel]);

pub enum Answer {
    Done(String),
    Canceled,
}

pub struct Ask {
    label: SharedString,
    input: Entity<InputState>,
    pub error: Option<SharedString>,
}

impl EventEmitter<Answer> for Ask {}

impl Ask {
    /// Abre a pergunta já com o teclado nela.
    pub fn open(
        label: impl Into<SharedString>,
        value: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value.to_string()));
        input.focus_handle(cx).focus(window, cx);
        cx.new(|cx| {
            cx.subscribe(&input, |_, input, e: &InputEvent, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    let text = input.read(cx).value().trim().to_string();
                    cx.emit(Answer::Done(text));
                }
            })
            .detach();
            Self {
                label: label.into(),
                input,
                error: None,
            }
        })
    }

    pub fn fail(&mut self, error: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.error = Some(error.into());
        cx.notify();
    }

    pub fn view(ask: &Option<Entity<Self>>) -> Option<AnyElement> {
        ask.clone().map(|a| a.into_any_element())
    }
}

impl Focusable for Ask {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for Ask {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context("Ask")
            .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(Answer::Canceled)))
            .flex_none()
            .w_full()
            .p_2()
            .mb_1()
            .flex()
            .flex_col()
            .gap_1()
            .rounded(theme::small_radius())
            .bg(theme::c(theme::palette().mantle))
            .text_size(px(12.0))
            .child(
                div()
                    .text_color(theme::c(theme::palette().mauve))
                    .child(self.label.clone()),
            )
            .child(Input::new(&self.input).small())
            .children(
                self.error
                    .clone()
                    .map(|e| div().text_color(theme::c(theme::palette().red)).child(e)),
            )
    }
}
