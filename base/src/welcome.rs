//! Telas de boas-vindas: o nome da parte em letras grandes e o que dá para fazer dali.

use std::{rc::Rc, time::Duration};

use gpui::{
    Action, App, Bounds, Context, Div, EventEmitter, FocusHandle, Focusable, KeyDownEvent,
    MouseButton, Pixels, Point, ScrollHandle, SharedString, Task, Window, canvas, div, fill, point,
    prelude::*, px, size,
};

use crate::theme;

/// Lado de cada quadradinho das letras, se houver espaço.
const DOT: f32 = 12.0;
const LINES: usize = 8;
/// Numa janela mais baixa que isto, só a lista.
const LOW: f32 = 600.0;
const WIDTH: f32 = 380.0;

/// Os z que sobem ao lado do nome: de quanto em quanto tempo andam, quanto andam, quantos são,
/// e o espaço que pedem à direita.
const TICK: Duration = Duration::from_millis(33);
const STEP: f32 = 0.033 / 6.0;
const SLEEPERS: usize = 3;
const SLEEP_WIDTH: f32 = 120.0;
const Z: [&str; 5] = ["#####", "   ##", "  ## ", "##   ", "#####"];

fn letter(c: char) -> [&'static str; LINES] {
    match c {
        'A' => [
            " ##### ", "#######", "##   ##", "#######", "#######", "##   ##", "##   ##", "##   ##",
        ],
        'C' => [
            " ######", "#######", "##     ", "##     ", "##     ", "##     ", "#######", " ######",
        ],
        'D' => [
            "###### ", "#######", "##   ##", "##   ##", "##   ##", "##   ##", "#######", "###### ",
        ],
        'E' => [
            "#######", "#######", "##     ", "###### ", "###### ", "##     ", "#######", "#######",
        ],
        'G' => [
            " ######", "#######", "##     ", "##  ###", "##  ###", "##   ##", "#######", " ##### ",
        ],
        'I' => [
            "######", "######", "  ##  ", "  ##  ", "  ##  ", "  ##  ", "######", "######",
        ],
        'L' => [
            "##     ", "##     ", "##     ", "##     ", "##     ", "##     ", "#######", "#######",
        ],
        'N' => [
            "##    ##", "###   ##", "####  ##", "########", "## #####", "##  ####", "##   ###",
            "##    ##",
        ],
        'O' => [
            " ##### ", "#######", "##   ##", "##   ##", "##   ##", "##   ##", "#######", " ##### ",
        ],
        'S' => [
            " ######", "#######", "##     ", "###### ", " ######", "     ##", "#######", "###### ",
        ],
        'T' => [
            "########", "########", "   ##   ", "   ##   ", "   ##   ", "   ##   ", "   ##   ",
            "   ##   ",
        ],
        'Y' => [
            "##    ##", "##    ##", "###  ###", " ###### ", "  ####  ", "   ##   ", "   ##   ",
            "   ##   ",
        ],
        _ => [" "; LINES],
    }
}

/// Os quadradinhos acesos (coluna, linha), e quantas colunas o nome ocupa.
fn dots(name: &str) -> (Vec<(usize, usize)>, usize) {
    let (mut dots, mut left) = (Vec::new(), 0);
    for c in name.chars() {
        let rows = letter(c);
        for (y, row) in rows.iter().enumerate() {
            let on = row.bytes().enumerate().filter(|(_, b)| *b == b'#');
            dots.extend(on.map(|(x, _)| (left + x, y)));
        }
        left += rows[0].len() + 1;
    }
    (dots, left.saturating_sub(1))
}

/// Uma cor entre duas: 0 é a primeira, 1 é a segunda.
fn mix(a: u32, b: u32, t: f32) -> u32 {
    [16, 8, 0].iter().fold(0, |all, shift| {
        let part = |c: u32| ((c >> shift) & 0xff) as f32;
        let one = part(a) + (part(b) - part(a)) * t.clamp(0.0, 1.0);
        all | (one.round() as u32) << shift
    })
}

/// Onde está um z, de 0 (nasce pequeno, perto do nome) a 1 (some, grande, lá em cima):
/// distância do nome, altura em relação ao topo dele, lado de cada quadradinho e opacidade.
fn sleeper(t: f32) -> (f32, f32, f32, f32) {
    let sway = (t * std::f32::consts::TAU).sin() * 4.0;
    let fade = (t / 0.15).min((1.0 - t) / 0.25).clamp(0.0, 1.0);
    (
        12.0 + 66.0 * t + sway,
        74.0 - 122.0 * t,
        3.0 + 4.0 * t,
        fade,
    )
}

fn paint_sleepers(from: Point<Pixels>, phase: f32, colors: (u32, u32), window: &mut Window) {
    // cada borda em pixel inteiro da tela: nem fresta, nem quadradinho por cima do outro
    let scale = window.scale_factor();
    let snap = |v: f32| px((v * scale).round() / scale);
    let (x0, y0) = (f32::from(from.x), f32::from(from.y));
    for i in 0..SLEEPERS {
        let t = (phase + i as f32 / SLEEPERS as f32).fract();
        let (x, y, dot, fade) = sleeper(t);
        let color = theme::c(mix(colors.1, colors.0, t)).opacity(fade);
        for (line, row) in Z.iter().enumerate() {
            let (Some(a), Some(b)) = (row.find('#'), row.rfind('#')) else {
                continue;
            };
            let at = |column: usize, line: usize| {
                let (dx, dy) = (column as f32 * dot, line as f32 * dot);
                point(snap(x0 + x + dx), snap(y0 + y + dy))
            };
            let bounds = Bounds::from_corners(at(a, line), at(b + 1, line + 1));
            window.paint_quad(fill(bounds, color));
        }
    }
}

/// O nome em letras grandes, de uma cor para a outra, com sombra. `sleep`: em que ponto da
/// subida estão os z, se houver.
fn logo(name: &'static str, colors: (u32, u32), sleep: Option<f32>) -> impl IntoElement {
    let shadow = theme::c(theme::palette().surface1);
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let (dots, columns) = dots(name);
            // em pixel inteiro, para não sobrar fresta entre os quadradinhos
            let dot = (f32::from(bounds.size.width) / (columns as f32 + 1.0))
                .min(DOT)
                .floor();
            let left = (f32::from(bounds.size.width) - dot * columns as f32) / 2.0;
            let origin = bounds.origin + point(px(left.floor()), px(0.0));
            let at = |x: usize, y: usize, off: f32| {
                let corner = point(px(x as f32 * dot + off), px(y as f32 * dot + off));
                Bounds::new(origin + corner, size(px(dot), px(dot)))
            };
            for &(x, y) in &dots {
                window.paint_quad(fill(at(x, y, (dot / 3.0).round()), shadow));
            }
            for &(x, y) in &dots {
                let t = (x + y) as f32 / (columns + LINES - 2) as f32;
                let color = theme::c(mix(colors.0, colors.1, t));
                window.paint_quad(fill(at(x, y, 0.0), color));
            }
            if let Some(phase) = sleep.filter(|_| left >= SLEEP_WIDTH) {
                paint_sleepers(at(columns, 0, 0.0).origin, phase, colors, window);
            }
        },
    )
    .w_full()
    .h(px(DOT * (LINES as f32 + 0.5)))
}

/// O que vai no alto da tela.
#[derive(Clone)]
pub struct Banner {
    /// Em maiúsculas. Letra nova: desenhe em `letter`.
    pub name: &'static str,
    pub colors: (u32, u32),
    pub about: SharedString,
    pub foot: SharedString,
}

pub struct Row {
    pub key: SharedString,
    pub icon: &'static str,
    pub label: &'static str,
    pub action: Box<dyn Action>,
    /// Começa um grupo: fica um espaço acima.
    apart: bool,
    /// Não aparece, mas a letra funciona. Ponha no fim da lista.
    hidden: bool,
}

impl Row {
    pub fn new(
        key: impl Into<SharedString>,
        icon: &'static str,
        label: &'static str,
        action: impl Action,
    ) -> Self {
        Self {
            key: key.into(),
            icon,
            label,
            action: Box::new(action),
            apart: false,
            hidden: false,
        }
    }

    pub fn apart(mut self) -> Self {
        self.apart = true;
        self
    }

    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }
}

/// A tela pronta. `click` recebe o número da linha.
pub fn card(
    banner: &Banner,
    rows: &[Row],
    selected: Option<usize>,
    scroll: &ScrollHandle,
    window: &Window,
    click: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Div {
    draw(banner, rows, selected, scroll, None, window, click)
}

fn draw(
    banner: &Banner,
    rows: &[Row],
    selected: Option<usize>,
    scroll: &ScrollHandle,
    sleep: Option<f32>,
    window: &Window,
    click: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Div {
    let p = theme::palette();
    let click = Rc::new(click);
    let small = |text: &SharedString| {
        div()
            .flex_none()
            .max_w_full()
            .text_center()
            .text_size(px(13.0))
            .text_color(theme::c(p.overlay0))
            .child(text.clone())
    };
    let shown = rows.iter().filter(|r| !r.hidden);
    let lines = shown.enumerate().map(|(i, row)| {
        let click = click.clone();
        div()
            .id(i)
            .h(px(32.0))
            .flex_none()
            .px_3()
            .flex()
            .items_center()
            .gap_3()
            .rounded(theme::small_radius())
            .when(row.apart, |d| d.mt_3())
            .hover(|d| d.bg(theme::c(p.surface0)))
            .when(selected == Some(i), |d| {
                d.bg(theme::c(p.surface1))
                    .debug_selector(|| "inicio-linha".into())
            })
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                click(i, window, cx)
            })
            .child(
                div()
                    .w(px(20.0))
                    .flex_none()
                    .text_color(theme::c(banner.colors.0))
                    .child(row.icon),
            )
            .child(div().flex_1().min_w_0().truncate().child(row.label))
            .child(
                div()
                    .flex_none()
                    .text_color(theme::c(p.peach))
                    .child(row.key.clone()),
            )
    });
    let tall = f32::from(window.viewport_size().height) >= LOW;
    div()
        .size_full()
        .p_3()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_4()
        .overflow_hidden()
        .text_size(px(14.0))
        .when(tall, |d| {
            d.child(
                div()
                    .w_full()
                    .flex_none()
                    .child(logo(banner.name, banner.colors, sleep)),
            )
        })
        .child(small(&banner.about))
        .child(
            div()
                .id("linhas")
                .w(px(WIDTH))
                .max_w_full()
                .min_h_0()
                .flex()
                .flex_col()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .children(lines),
        )
        .when(!banner.foot.is_empty(), |d| d.child(small(&banner.foot)))
}

pub enum WelcomeEvent {
    Run(Box<dyn Action>),
    Close,
}

/// A tela com teclado próprio: a letra da linha, ou as setas e o Enter.
pub struct Welcome {
    /// Montado a cada desenho, porque o tema pode mudar.
    banner: fn() -> Banner,
    rows: Vec<Row>,
    selected: usize,
    scroll: ScrollHandle,
    focus: FocusHandle,
    /// Em que ponto da subida estão os z ao lado do nome, de 0 a 1.
    sleep: Option<f32>,
    /// O próximo passo deles. Só existe com a janela em uso, para não gastar bateria à toa.
    tick: Option<Task<()>>,
}

impl EventEmitter<WelcomeEvent> for Welcome {}

impl Welcome {
    pub fn new(banner: fn() -> Banner, rows: Vec<Row>, cx: &mut Context<Self>) -> Self {
        Self {
            banner,
            rows,
            selected: 0,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            sleep: None,
            tick: None,
        }
    }

    /// Com os z subindo ao lado do nome, como na tela do LazyVim.
    pub fn sleepy(mut self) -> Self {
        self.sleep = Some(0.2);
        self
    }

    /// Em que ponto da subida estão os z.
    pub fn sleep(&self) -> Option<f32> {
        self.sleep
    }

    /// Marca o próximo passo dos z, um de cada vez.
    fn breathe(&mut self, window: &Window, cx: &mut Context<Self>) {
        let tall = f32::from(window.viewport_size().height) >= LOW;
        if self.sleep.is_none() || self.tick.is_some() || !tall || !window.is_window_active() {
            return;
        }
        self.tick = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TICK).await;
            this.update(cx, |this, cx| {
                this.sleep = this.sleep.map(|t| (t + STEP).fract());
                this.tick = None;
                cx.notify();
            })
            .ok();
        }));
    }

    fn run(&mut self, i: usize, cx: &mut Context<Self>) {
        if !self.rows[i].hidden {
            self.selected = i;
        }
        cx.emit(WelcomeEvent::Run(self.rows[i].action.boxed_clone()));
        cx.notify();
    }

    fn key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        if e.keystroke.modifiers.modified() {
            return;
        }
        let n = self.rows.iter().filter(|r| !r.hidden).count();
        match e.keystroke.key.as_str() {
            "up" => self.selected = (self.selected + n - 1) % n,
            "down" => self.selected = (self.selected + 1) % n,
            "enter" | "space" => self.run(self.selected, cx),
            "escape" => cx.emit(WelcomeEvent::Close),
            key => match self.rows.iter().position(|r| r.key == key) {
                Some(i) => self.run(i, cx),
                None => return,
            },
        }
        self.scroll.scroll_to_item(self.selected);
        cx.stop_propagation();
        cx.notify();
    }
}

impl Focusable for Welcome {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Welcome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.breathe(window, cx);
        let selected = self.focus.is_focused(window).then_some(self.selected);
        let this = cx.weak_entity();
        let click = move |i: usize, _: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| this.run(i, cx)).ok();
        };
        let banner = (self.banner)();
        div()
            .key_context("Welcome")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| this.key(e, cx)))
            .size_full()
            .child(draw(
                &banner,
                &self.rows,
                selected,
                &self.scroll,
                self.sleep,
                window,
                click,
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letras_dos_nomes() {
        for name in ["LATTY", "LACODE", "LAGIT", "LANOTES"] {
            for c in name.chars() {
                let rows = letter(c);
                assert!(rows.iter().any(|r| r.contains('#')), "falta desenhar {c}");
                assert!(rows.iter().all(|r| r.len() == rows[0].len()), "{c} torto");
            }
            let (dots, columns) = dots(name);
            assert_eq!(dots.iter().map(|d| d.0).max(), Some(columns - 1));
        }
    }

    #[test]
    fn os_z_sobem_crescem_e_cabem() {
        let all: Vec<_> = (0..=100).map(|i| sleeper(i as f32 / 100.0)).collect();
        assert!(all.windows(2).all(|w| w[1].1 < w[0].1 && w[1].2 > w[0].2));
        // some nas duas pontas, para a volta não dar um pulo
        assert_eq!((all[0].3, all[100].3), (0.0, 0.0));
        let wide = |z: &(f32, f32, f32, f32)| z.0 + z.2 * Z[0].len() as f32;
        assert!(all.iter().all(|z| z.0 > 0.0 && wide(z) < SLEEP_WIDTH));
    }

    #[test]
    fn mistura_de_cores() {
        assert_eq!(mix(0x102030, 0xffffff, 0.0), 0x102030);
        assert_eq!(mix(0x102030, 0xffeedd, 1.0), 0xffeedd);
        assert_eq!(mix(0x000000, 0x204060, 0.5), 0x102030);
    }
}
