//! Menu iniciar, em três abas: o que abrir, a aparência (que muda na hora) e o comportamento.

use gpui::{
    Action, App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, KeyDownEvent,
    Modifiers, MouseButton, ScrollHandle, SharedString, Window, div, prelude::*, px,
};
use latty_base::{config, config::Config, theme};

use crate::workspace;

pub enum MenuEvent {
    /// Fecha o menu e faz isto.
    Run(Box<dyn Action>),
    /// Uma preferência mudou: aplicar e guardar.
    Changed(Box<Config>),
    PickFont,
    Close,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    Continue,
    Terminal,
    Files,
    Text,
    Explorer,
    Git,
    Notes,
    Claude,
    Gemini,
    Gpt,
    Overkill,
    Learn,
    Commands,
    Theme,
    Opacity,
    Blur,
    Corners,
    Font,
    FontSize,
    Prompt,
    CopySelection,
    Smart,
    Format,
    Alerts,
    Startup,
    ManyClaude,
    ManyGemini,
    ManyGpt,
}

use Row::*;

const ACTIONS: [Row; 8] = [
    Terminal, Explorer, Git, Notes, Claude, Overkill, Learn, Commands,
];
/// Fora da lista, para ela ficar curta, mas a letra funciona.
const HIDDEN: [Row; 4] = [Files, Text, Gemini, Gpt];
const LOOK: [Row; 7] = [Theme, Opacity, Blur, Corners, Font, FontSize, Prompt];
const BEHAVIOR: [Row; 8] = [
    CopySelection,
    Smart,
    Format,
    Alerts,
    Startup,
    ManyClaude,
    ManyGemini,
    ManyGpt,
];
const TABS: [&str; 3] = ["Começar", "Aparência", "Comportamento"];
const LOOK_TAB: usize = 1;

/// No Linux quem decide a força do desfoque é o sistema: só dá para ligar e desligar.
const BLUR_STEPS: bool = cfg!(target_os = "macos");

const WIDTH: f32 = 480.0;
const ROW: f32 = 34.0;
/// O que sobra entre o menu e a borda da janela.
const MARGIN: f32 = 16.0;

impl Row {
    fn label(self) -> &'static str {
        match self {
            Continue => "Continuar de onde parei",
            Terminal => "Terminal",
            Files => "Buscar arquivo",
            Text => "Buscar texto no projeto",
            Explorer => "lacode",
            Git => "lagit",
            Notes => "lanotes",
            Claude => "Claude Code",
            Gemini => "Gemini",
            Gpt => "GPT",
            Overkill => "overkill",
            Learn => "Tutorial",
            Commands => "Todos os comandos",
            Theme => "Tema",
            Opacity => "Transparência",
            Blur => "Desfoque atrás da janela",
            Corners => "Cantos arredondados",
            Font => "Fonte",
            FontSize => "Tamanho da fonte",
            Prompt => "Prompt minimalista",
            CopySelection => "Copiar ao selecionar",
            Smart => "Sugestões e erros no código",
            Format => "Formatar ao salvar",
            Alerts => "Avisar quando algo terminar",
            Startup => "Telas de início ao abrir",
            ManyClaude => "Claude no overkill",
            ManyGemini => "Gemini no overkill",
            ManyGpt => "GPT no overkill",
        }
    }

    /// Letra que aciona direto e ícone.
    fn action(self) -> Option<(&'static str, &'static str, Box<dyn Action>)> {
        Some(match self {
            Continue => ("r", "\u{f1da}", Box::new(workspace::RestoreSession)),
            Terminal => ("t", "\u{f120}", Box::new(workspace::FocusTerminal)),
            Files => ("b", "\u{f002}", Box::new(workspace::FindFile)),
            Text => ("x", "\u{f0f6}", Box::new(workspace::FindText)),
            Explorer => ("e", "\u{f07b}", Box::new(workspace::ShowExplorer)),
            Git => ("g", "\u{e702}", Box::new(workspace::ShowGit)),
            Notes => ("n", "\u{f249}", Box::new(workspace::ShowNotes)),
            Claude => ("c", "\u{f06a9}", Box::new(workspace::OpenClaude)),
            // o G já é do Git
            Gemini => ("m", "\u{f0674}", Box::new(workspace::OpenGemini)),
            Gpt => ("o", "\u{f0b79}", Box::new(workspace::OpenGpt)),
            Overkill => ("k", "\u{f135}", Box::new(workspace::OpenOverkill)),
            Learn => ("u", "\u{f19d}", Box::new(workspace::Learn)),
            Commands => ("p", "\u{f0e7}", Box::new(workspace::Palette)),
            _ => return None,
        })
    }

    fn value(self, c: &Config) -> String {
        let on = |b| if b { "sim" } else { "não" }.to_string();
        let many = |n: u8| match n {
            0 => "não usar".to_string(),
            n => n.to_string(),
        };
        match self {
            Theme => theme::find(&c.tema)
                .map_or(c.tema.as_str(), |p| p.name)
                .into(),
            Opacity => format!("{:.0}%", (1.0 - c.opacidade) * 100.0),
            Blur if c.desfoque == 0.0 => "não".into(),
            Blur if BLUR_STEPS => format!("{:.0}%", c.desfoque),
            Blur => "sim".into(),
            Corners if c.cantos == 0.0 => "retos".into(),
            Corners => format!("{:.0}", c.cantos),
            Font => c.fonte.clone(),
            FontSize => format!("{:.0}", c.tamanho_fonte),
            Prompt => on(c.prompt_minimo),
            CopySelection => match c.copiar_ao_selecionar.as_str() {
                "nao" => "não".into(),
                "terminal" => "só terminal".into(),
                other => other.into(),
            },
            Smart => on(c.inteligencia),
            Format => on(c.formatar_ao_salvar),
            Alerts => on(c.avisos),
            Startup => on(c.menu_ao_abrir),
            ManyClaude => many(c.overkill_claude),
            ManyGemini => many(c.overkill_gemini),
            ManyGpt => many(c.overkill_gpt),
            _ => String::new(),
        }
    }

    /// Muda o valor um passo para a esquerda ou para a direita.
    fn change(self, c: &mut Config, more: bool) {
        let step = |v: f32, by: f32, min: f32, max: f32| {
            let v = if more { v + by } else { v - by };
            ((v / by).round() * by).clamp(min, max)
        };
        match self {
            Theme => {
                let all = theme::THEMES;
                let now = all.iter().position(|p| p.id == c.tema).unwrap_or(0);
                let next = (now + if more { 1 } else { all.len() - 1 }) % all.len();
                c.tema = all[next].id.into();
            }
            // na tela é "transparência", então mais transparente = menos opaco
            Opacity => {
                c.opacidade = 1.0 - (step((1.0 - c.opacidade) * 20.0, 1.0, 0.0, 20.0) / 20.0)
            }
            Corners => c.cantos = step(c.cantos, 2.0, 0.0, 24.0),
            FontSize => c.tamanho_fonte = step(c.tamanho_fonte, 1.0, 8.0, 32.0),
            Blur if BLUR_STEPS => c.desfoque = step(c.desfoque, 10.0, 0.0, 100.0),
            Blur => c.desfoque = if c.desfoque > 0.0 { 0.0 } else { config::BLUR },
            Prompt => c.prompt_minimo = !c.prompt_minimo,
            CopySelection => {
                let all = ["tudo", "terminal", "nao"];
                let now = all.iter().position(|x| *x == c.copiar_ao_selecionar);
                let next = now.unwrap_or(0) + if more { 1 } else { 2 };
                c.copiar_ao_selecionar = all[next % 3].into();
            }
            Smart => c.inteligencia = !c.inteligencia,
            Format => c.formatar_ao_salvar = !c.formatar_ao_salvar,
            Alerts => c.avisos = !c.avisos,
            Startup => c.menu_ao_abrir = !c.menu_ao_abrir,
            ManyClaude => c.overkill_claude = agents(c.overkill_claude, more),
            ManyGemini => c.overkill_gemini = agents(c.overkill_gemini, more),
            ManyGpt => c.overkill_gpt = agents(c.overkill_gpt, more),
            _ => {}
        }
    }
}

/// Um agente a mais ou a menos no overkill.
fn agents(n: u8, more: bool) -> u8 {
    match more {
        true => (n + 1).min(config::MOST_AGENTS),
        false => n.saturating_sub(1),
    }
}

/// As linhas de cada aba. `session`: há uma sessão guardada para continuar.
fn tabs(session: bool) -> [Vec<Row>; 3] {
    let first = session.then_some(Continue);
    [
        first.into_iter().chain(ACTIONS).collect(),
        LOOK.into(),
        BEHAVIOR.into(),
    ]
}

pub struct Menu {
    tabs: [Vec<Row>; 3],
    tab: usize,
    selected: usize,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl EventEmitter<MenuEvent> for Menu {}

impl Menu {
    /// `look`: começa na aparência. `font`: na linha "Fonte", para voltar a ela depois de
    /// escolher uma.
    pub fn new(session: bool, look: bool, font: bool, cx: &mut Context<Self>) -> Self {
        let at = LOOK.iter().position(|r| font && *r == Font);
        Self {
            tabs: tabs(session),
            tab: if look || font { LOOK_TAB } else { 0 },
            selected: at.unwrap_or(0),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    #[cfg(test)]
    pub fn tab(&self) -> usize {
        self.tab
    }

    fn turn(&mut self, tab: usize) {
        self.tab = tab % TABS.len();
        self.selected = 0;
    }

    fn enter(&mut self, row: Row, cx: &mut Context<Self>) {
        if let Some((_, _, action)) = row.action() {
            cx.emit(MenuEvent::Run(action));
        } else if row == Font {
            cx.emit(MenuEvent::PickFont);
        } else if matches!(
            row,
            Theme | Prompt | CopySelection | Smart | Format | Alerts | Startup
        ) || row == Blur && !BLUR_STEPS
        {
            self.change(row, true, cx);
        }
    }

    fn change(&mut self, row: Row, more: bool, cx: &mut Context<Self>) {
        if row == Font {
            return cx.emit(MenuEvent::PickFont);
        }
        let mut c = (*config::get()).clone();
        row.change(&mut c, more);
        if c != *config::get() {
            cx.emit(MenuEvent::Changed(Box::new(c)));
        }
        cx.notify();
    }

    fn key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if k.key == "tab" && k.modifiers == Modifiers::shift() {
            self.turn(self.tab + TABS.len() - 1);
            cx.stop_propagation();
            return cx.notify();
        }
        if k.modifiers.modified() {
            return;
        }
        let rows = &self.tabs[self.tab];
        let n = rows.len();
        let row = rows[self.selected];
        match k.key.as_str() {
            "up" => self.selected = (self.selected + n - 1) % n,
            "down" => self.selected = (self.selected + 1) % n,
            "left" if row.action().is_none() => self.change(row, false, cx),
            "right" if row.action().is_none() => self.change(row, true, cx),
            "left" => self.turn(self.tab + TABS.len() - 1),
            "right" | "tab" => self.turn(self.tab + 1),
            "enter" | "space" => self.enter(row, cx),
            "escape" => cx.emit(MenuEvent::Close),
            key => {
                // as letras valem em qualquer aba
                let all = self.tabs[0].iter().copied().chain(HIDDEN);
                let hit = all
                    .into_iter()
                    .find(|r| r.action().is_some_and(|a| a.0 == key));
                match hit {
                    Some(row) => self.enter(row, cx),
                    None => return,
                }
            }
        }
        self.scroll.scroll_to_item(self.selected);
        cx.stop_propagation();
        cx.notify();
    }

    fn render_row(&self, i: usize, row: Row, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = theme::palette();
        let arrow = |more: bool, cx: &mut Context<Self>| {
            div()
                .id(("seta", i * 2 + more as usize))
                .px_2()
                .text_color(theme::c(p.overlay0))
                .child(if more { "\u{203a}" } else { "\u{2039}" })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.selected = i;
                        this.change(row, more, cx);
                        cx.stop_propagation();
                    }),
                )
        };
        let line = div()
            .id(("linha", i))
            .h(px(ROW))
            .flex_none()
            .px_3()
            .flex()
            .items_center()
            .gap_3()
            .rounded(theme::small_radius())
            .when(i == self.selected, |d| {
                d.bg(theme::c(p.surface1))
                    .debug_selector(|| "menu-linha".into())
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.selected = i;
                    this.enter(row, cx);
                    cx.notify();
                }),
            );
        match row.action() {
            Some((key, icon, _)) => line
                .child(div().w(px(20.0)).text_color(theme::c(p.blue)).child(icon))
                .child(div().flex_1().min_w_0().truncate().child(row.label()))
                .child(div().text_color(theme::c(p.peach)).child(key)),
            None => line
                .child(div().flex_1().min_w_0().truncate().child(row.label()))
                .child(arrow(false, cx))
                .child(
                    div()
                        .max_w(px(230.0))
                        .truncate()
                        .text_color(theme::c(p.green))
                        .child(SharedString::from(row.value(&config::get()))),
                )
                .child(arrow(true, cx)),
        }
    }
}

impl Focusable for Menu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette();
        let view = window.viewport_size();
        let tabs = TABS.iter().enumerate().map(|(i, name)| {
            div()
                .id(("aba", i))
                .px_3()
                .h(px(26.0))
                .flex()
                .items_center()
                .rounded(theme::pill_radius())
                .cursor_pointer()
                .text_color(theme::c(p.overlay0))
                .when(i == self.tab, |d| {
                    d.bg(theme::c(p.blue))
                        .text_color(theme::c(p.on_accent))
                        .font_weight(FontWeight::BOLD)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.turn(i);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .child(*name)
        });
        let tabs = div()
            .flex_none()
            .flex()
            .justify_center()
            .gap_1()
            .children(tabs);
        let rows: Vec<_> = self.tabs[self.tab].iter().copied().enumerate().collect();
        let rows: Vec<_> = rows
            .into_iter()
            .map(|(i, row)| self.render_row(i, row, cx))
            .collect();
        let most = self.tabs.iter().map(Vec::len).max().unwrap_or(0);
        div()
            .key_context("Menu")
            .debug_selector(|| "menu".into())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| this.key(e, cx)))
            .occlude()
            .flex()
            .flex_col()
            .gap_4()
            .w(px(WIDTH))
            .max_w(view.width - px(2.0 * MARGIN))
            .max_h(view.height - px(2.0 * MARGIN))
            .p_5()
            .rounded(theme::radius())
            .border_1()
            .border_color(theme::c(p.surface1))
            .bg(theme::c(p.mantle))
            .child(tabs)
            // altura fixa: o menu não pula ao trocar de aba, e rola se a janela for baixa
            .child(
                div()
                    .id("linhas")
                    .h(px(ROW * most as f32))
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(rows),
            )
            .child(
                div()
                    .flex_none()
                    .text_center()
                    .truncate()
                    .text_size(px(12.0))
                    .text_color(theme::c(p.overlay0))
                    .child(match self.tab {
                        0 => "Tab troca de aba · Enter abre · Esc fecha",
                        _ => "Tab troca de aba · ←→ muda · Esc fecha",
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passos_da_aparencia() {
        assert_eq!(tabs(true)[0][1..], tabs(false)[0]);
        // nenhuma letra repetida, nem entre as que não aparecem
        let all = tabs(true)[0].clone().into_iter().chain(HIDDEN);
        let keys: Vec<_> = all.map(|r| r.action().unwrap().0).collect();
        assert!((1..keys.len()).all(|i| !keys[i..].contains(&keys[i - 1])));
        let mut c = Config::default();
        for _ in 0..40 {
            Opacity.change(&mut c, true);
            Corners.change(&mut c, true);
        }
        assert_eq!((c.opacidade, c.cantos), (0.0, 24.0));
        Opacity.change(&mut c, false);
        assert_eq!(Opacity.value(&c), "95%");
        for _ in 0..40 {
            Opacity.change(&mut c, false);
            Corners.change(&mut c, false);
        }
        assert_eq!(Opacity.value(&c), "0%");
        assert_eq!(Corners.value(&c), "retos");
        for _ in 0..9 {
            ManyGpt.change(&mut c, true);
        }
        assert_eq!(ManyGpt.value(&c), "4");
        for _ in 0..9 {
            ManyGpt.change(&mut c, false);
        }
        assert_eq!(ManyGpt.value(&c), "não usar");
        // percorre todos os temas e volta ao inicial
        assert_eq!(Theme.value(&c), "Mocha");
        for _ in 0..theme::THEMES.len() {
            Theme.change(&mut c, true);
        }
        assert_eq!(c.tema, "mocha");
        Theme.change(&mut c, false);
        assert_eq!(c.tema, theme::THEMES.last().unwrap().id);
    }
}
