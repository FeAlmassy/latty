//! Lista com campo de busca, no meio da janela: arquivos, comandos, fontes.

use std::ops::Range;

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, HighlightStyle, MouseButton,
    ScrollStrategy, SharedString, StyledText, UniformListScrollHandle, Window, div, prelude::*, px,
    uniform_list,
};
use gpui_component::input::{Input, InputEvent, InputState};

use crate::{fuzzy, theme};

gpui::actions!(picker, [Up, Down, PageUp, PageDown, Cancel]);

const ROW: f32 = 28.0;
const SHOWN: usize = 12;

pub enum PickerEvent {
    /// Posição na lista original.
    Picked(usize),
    /// A seleção parou neste item (serve para mostrar uma prévia).
    Moved(usize),
    /// O texto mudou numa lista em que quem busca é o dono (`searching`).
    Query(String),
    Canceled,
}

pub struct Item {
    pub text: SharedString,
    /// Aparece apagado, à direita.
    pub detail: SharedString,
    folded: String,
    mark: Option<Range<usize>>,
}

impl Item {
    pub fn new(text: impl Into<SharedString>, detail: impl Into<SharedString>) -> Self {
        let (text, detail) = (text.into(), detail.into());
        Self {
            // a busca olha os dois: "salvar" e "Cmd S" acham o mesmo item
            folded: fuzzy::fold(format!("{text} {detail}").trim_end()),
            text,
            detail,
            mark: None,
        }
    }

    /// Destaca um pedaço do texto.
    pub fn marked(mut self, mark: Option<Range<usize>>) -> Self {
        self.mark = mark;
        self
    }
}

pub struct Picker {
    input: Entity<InputState>,
    items: Vec<Item>,
    found: Vec<usize>,
    selected: usize,
    /// O que dizer quando não há nada na lista.
    empty: SharedString,
    scroll: UniformListScrollHandle,
    /// O dono faz a busca e entrega o resultado com `set_results`.
    external: bool,
    /// Os itens na tela são da busca anterior.
    stale: bool,
    /// Linha apagada embaixo da lista.
    note: SharedString,
}

impl EventEmitter<PickerEvent> for Picker {}

impl Picker {
    /// Abre já com o teclado no campo de busca.
    pub fn open(
        placeholder: impl Into<SharedString>,
        items: Vec<Item>,
        empty: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let placeholder = placeholder.into();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        input.focus_handle(cx).focus(window, cx);
        cx.new(|cx| {
            cx.subscribe(&input, |this: &mut Self, _, e: &InputEvent, cx| match e {
                InputEvent::Change if this.external => {
                    this.stale = true;
                    let query = this.input.read(cx).value().to_string();
                    cx.emit(PickerEvent::Query(query));
                }
                InputEvent::Change => {
                    this.filter(cx);
                    this.select(0, cx);
                }
                InputEvent::PressEnter { .. } if !this.stale => {
                    if let Some(i) = this.found.get(this.selected) {
                        cx.emit(PickerEvent::Picked(*i));
                    }
                }
                _ => {}
            })
            .detach();
            let empty = empty.into();
            let mut this = Self {
                input,
                items: Vec::new(),
                found: Vec::new(),
                selected: 0,
                empty: SharedString::default(),
                scroll: UniformListScrollHandle::new(),
                external: false,
                stale: false,
                note: SharedString::default(),
            };
            this.set_items(items, empty, cx);
            this
        })
    }

    pub fn set_items(
        &mut self,
        items: Vec<Item>,
        empty: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.items = items;
        self.empty = empty.into();
        self.filter(cx);
        cx.notify();
    }

    /// Passa a avisar o que foi digitado, em vez de filtrar a lista.
    pub fn searching(&mut self) {
        self.external = true;
    }

    pub fn set_results(
        &mut self,
        items: Vec<Item>,
        empty: impl Into<SharedString>,
        note: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.stale = false;
        self.note = note.into();
        self.set_items(items, empty, cx);
        self.select(0, cx);
    }

    /// Começa com este item escolhido.
    pub fn start_at(&mut self, item: usize, cx: &mut Context<Self>) {
        if let Some(i) = self.found.iter().position(|f| *f == item) {
            self.selected = i;
            self.scroll.scroll_to_item(i, ScrollStrategy::Center);
            cx.notify();
        }
    }

    pub fn text(&self, item: usize) -> Option<SharedString> {
        self.items.get(item).map(|i| i.text.clone())
    }

    fn filter(&mut self, cx: &mut Context<Self>) {
        let query = fuzzy::fold(&self.input.read(cx).value());
        if self.external || query.trim().is_empty() {
            self.found = (0..self.items.len()).collect();
        } else {
            let mut found: Vec<(i32, usize)> = self
                .items
                .iter()
                .enumerate()
                .filter_map(|(i, item)| Some((-fuzzy::score(&query, &item.folded)?, i)))
                .collect();
            found.sort_unstable();
            self.found = found.into_iter().map(|(_, i)| i).collect();
        }
        self.selected = self.selected.min(self.found.len().saturating_sub(1));
    }

    fn select(&mut self, i: usize, cx: &mut Context<Self>) {
        self.selected = i.min(self.found.len().saturating_sub(1));
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
        if let Some(i) = self.found.get(self.selected) {
            cx.emit(PickerEvent::Moved(*i));
        }
        cx.notify();
    }

    fn rows(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows = cx.processor(|this: &mut Self, range: Range<usize>, _, cx| {
            range
                .filter_map(|i| Some((i, *this.found.get(i)?)))
                .map(|(i, item)| {
                    let p = theme::palette();
                    let it = &this.items[item];
                    div()
                        .id(i)
                        .h(px(ROW))
                        .w_full()
                        .px_3()
                        .flex()
                        .items_center()
                        .gap_3()
                        .rounded(theme::small_radius())
                        .when(i == this.selected, |d| d.bg(theme::c(p.surface1)))
                        .child(
                            div().flex_1().truncate().child(match &it.mark {
                                Some(m) => StyledText::new(it.text.clone())
                                    .with_highlights([(
                                        m.clone(),
                                        HighlightStyle::color(theme::c(p.peach)),
                                    )])
                                    .into_any_element(),
                                None => it.text.clone().into_any_element(),
                            }),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(12.0))
                                .text_color(theme::c(p.overlay0))
                                .child(it.detail.clone()),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |_, _, _, cx| cx.emit(PickerEvent::Picked(item))),
                        )
                })
                .collect::<Vec<_>>()
        });
        uniform_list("achados", self.found.len(), rows)
            .h(px(ROW * self.found.len().min(SHOWN) as f32))
            .w_full()
            .track_scroll(&self.scroll)
    }
}

impl Focusable for Picker {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette();
        let page = SHOWN - 1;
        div()
            .key_context("Picker")
            .on_action(
                cx.listener(|this, _: &Up, _, cx| this.select(this.selected.saturating_sub(1), cx)),
            )
            .on_action(cx.listener(|this, _: &Down, _, cx| this.select(this.selected + 1, cx)))
            .on_action(cx.listener(move |this, _: &PageUp, _, cx| {
                this.select(this.selected.saturating_sub(page), cx)
            }))
            .on_action(
                cx.listener(move |this, _: &PageDown, _, cx| this.select(this.selected + page, cx)),
            )
            .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(PickerEvent::Canceled)))
            .occlude()
            .w(px(if self.external { 960.0 } else { 640.0 }))
            .max_w_full()
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .rounded(theme::radius())
            .border_1()
            .border_color(theme::c(p.blue))
            .bg(theme::c(p.mantle))
            .child(Input::new(&self.input))
            .child(if self.found.is_empty() {
                div()
                    .px_3()
                    .pb_1()
                    .text_color(theme::c(p.overlay0))
                    .child(if self.stale {
                        "Procurando…".into()
                    } else {
                        self.empty.clone()
                    })
                    .into_any_element()
            } else {
                self.rows(cx).into_any_element()
            })
            .when(!self.note.is_empty(), |d| {
                d.child(
                    div()
                        .px_3()
                        .text_size(px(12.0))
                        .text_color(theme::c(p.overlay0))
                        .child(self.note.clone()),
                )
            })
    }
}
