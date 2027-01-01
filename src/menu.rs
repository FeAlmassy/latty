//! Menu iniciar: atalhos para começar e a aparência, que muda na hora.

use gpui::{
    Action, AnyElement, App, Context, EventEmitter, FocusHandle, Focusable, FontWeight,
    KeyDownEvent, MouseButton, ScrollHandle, SharedString, Window, div, prelude::*, px,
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
    Claude,
    Gemini,
    Gpt,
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
}

use Row::*;

const ACTIONS: [Row; 9] = [
    Terminal, Files, Text, Explorer, Git, Claude, Gemini, Gpt, Commands,
];
const LOOK: [Row; 7] = [Theme, Opacity, Blur, Corners, Font, FontSize, Prompt];
const BEHAVIOR: [Row; 5] = [CopySelection, Smart, Format, Alerts, Startup];

/// No Linux quem decide a força do desfoque é o sistema: só dá para ligar e desligar.
const BLUR_STEPS: bool = cfg!(target_os = "macos");

/// Largura das colunas: o que abrir, e as preferências.
const LEFT: f32 = 310.0;
const RIGHT: f32 = 420.0;
const GAP: f32 = 24.0;
/// Espaço interno do menu, e o que sobra entre ele e a borda da janela.
const PAD: f32 = 16.0;
const MARGIN: f32 = 16.0;

/// As duas colunas cabem lado a lado numa janela desta largura?
fn two_columns(window: f32) -> bool {
    window >= LEFT + GAP + RIGHT + 2.0 * (PAD + MARGIN)
}

impl Row {
    fn label(self) -> &'static str {
        match self {
            Continue => "Continuar de onde parei",
            Terminal => "Terminal",
            Files => "Buscar arquivo",
            Text => "Buscar texto no projeto",
            Explorer => "Explorador",
            Git => "Git",
            Claude => "Claude Code",
            Gemini => "Gemini",
            Gpt => "GPT",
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
            Claude => ("c", "\u{f06a9}", Box::new(workspace::OpenClaude)),
            // o G já é do Git
            Gemini => ("m", "\u{f0674}", Box::new(workspace::OpenGemini)),
            Gpt => ("o", "\u{f0b79}", Box::new(workspace::OpenGpt)),
            Commands => ("p", "\u{f0e7}", Box::new(workspace::Palette)),
            _ => return None,
        })
    }

    fn value(self, c: &Config) -> String {
        let on = |b| if b { "sim" } else { "não" }.to_string();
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
            _ => {}
        }
    }
}

/// `session`: há uma sessão guardada para continuar.
fn rows(session: bool) -> Vec<Row> {
    let first = session.then_some(Continue);
    first
        .into_iter()
        .chain(ACTIONS)
        .chain(LOOK)
        .chain(BEHAVIOR)
        .collect()
}

pub struct Menu {
    rows: Vec<Row>,
    selected: usize,
    /// Rolar até a linha escolhida no próximo desenho, se ela estiver escondida.
    reveal: bool,
    scroll: [ScrollHandle; 2],
    focus: FocusHandle,
}

impl EventEmitter<MenuEvent> for Menu {}

impl Menu {
    /// `font`: começa na linha "Fonte", para voltar a ela depois de escolher uma.
    pub fn new(session: bool, font: bool, cx: &mut Context<Self>) -> Self {
        let rows = rows(session);
        let at = rows.iter().position(|r| font && *r == Font);
        Self {
            selected: at.unwrap_or(0),
            rows,
            reveal: true,
            scroll: Default::default(),
            focus: cx.focus_handle(),
        }
    }

    /// Vai para a outra coluna, na linha da mesma altura.
    fn cross(&mut self) {
        let left = self.rows.len() - LOOK.len() - BEHAVIOR.len();
        self.selected = if self.selected < left {
            (left + self.selected).min(self.rows.len() - 1)
        } else {
            (self.selected - left).min(left - 1)
        };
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
        if k.modifiers.modified() {
            return;
        }
        let n = self.rows.len();
        let row = self.rows[self.selected];
        match k.key.as_str() {
            "up" => self.selected = (self.selected + n - 1) % n,
            "down" => self.selected = (self.selected + 1) % n,
            "left" if row.action().is_none() => self.change(row, false, cx),
            "right" if row.action().is_none() => self.change(row, true, cx),
            "right" | "tab" => self.cross(),
            "enter" | "space" => self.enter(row, cx),
            "escape" => cx.emit(MenuEvent::Close),
            key => {
                let hit = self
                    .rows
                    .iter()
                    .copied()
                    .find(|r| r.action().is_some_and(|a| a.0 == key));
                match hit {
                    Some(row) => self.enter(row, cx),
                    None => return,
                }
            }
        }
        self.reveal = true;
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
            .h(px(30.0))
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
        let wide = two_columns(view.width.into());
        let left = self.rows.len() - LOOK.len() - BEHAVIOR.len();
        let behavior = left + LOOK.len();
        // cada coluna rola sozinha se a janela for baixa; estreita, vira uma coluna só
        let mut columns: [Vec<AnyElement>; 2] = Default::default();
        for (i, &row) in self.rows.iter().enumerate() {
            let side = (wide && i >= left) as usize;
            let title = match i {
                0 => Some("Começar"),
                _ if i == left => Some("Aparência"),
                _ if i == behavior => Some("Comportamento"),
                _ => None,
            };
            if let Some(title) = title {
                let first = columns[side].is_empty();
                columns[side].push(
                    div()
                        .flex_none()
                        .px_3()
                        .pb_1()
                        .when(!first, |d| d.pt_3())
                        .text_size(px(12.0))
                        .text_color(theme::c(p.mauve))
                        .child(title)
                        .into_any_element(),
                );
            }
            if self.reveal && i == self.selected {
                // na primeira linha, mostra também o título dela
                let at = columns[side].len();
                self.scroll[side].scroll_to_item(if at == 1 { 0 } else { at });
            }
            columns[side].push(self.render_row(i, row, cx).into_any_element());
        }
        self.reveal = false;
        let [first, second] = columns;
        let column = |side: usize, lines: Vec<AnyElement>| {
            div()
                .id(("coluna", side))
                .flex()
                .flex_col()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.scroll[side])
                .children(lines)
        };
        let body = div().flex().min_h_0().gap(px(GAP));
        let body = if wide {
            body.child(column(0, first).w(px(LEFT)))
                .child(column(1, second).w(px(RIGHT)))
        } else {
            body.child(column(0, first).flex_1().min_w_0())
        };
        div()
            .key_context("Menu")
            .debug_selector(|| "menu".into())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| this.key(e, cx)))
            .occlude()
            .flex()
            .flex_col()
            .when(!wide, |d| d.w(px(RIGHT + 2.0 * PAD)))
            .max_w(view.width - px(2.0 * MARGIN))
            .max_h(view.height - px(2.0 * MARGIN))
            .p(px(PAD))
            .rounded(theme::radius())
            .border_1()
            .border_color(theme::c(p.blue))
            .bg(theme::c(p.mantle))
            .child(
                div()
                    .flex_none()
                    .pb_3()
                    .flex()
                    .justify_center()
                    .text_size(px(30.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::c(p.blue))
                    .child("latty"),
            )
            .child(body)
            .child(
                div()
                    .flex_none()
                    .pt_3()
                    .px_3()
                    .text_size(px(12.0))
                    .text_color(theme::c(p.overlay0))
                    .child(format!(
                        "↑↓ escolhe · ←→ muda · Tab troca de lado · Esc fecha · {}+, abre de novo",
                        config::key_name()
                    )),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passos_da_aparencia() {
        assert_eq!(rows(true)[1..], rows(false));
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
