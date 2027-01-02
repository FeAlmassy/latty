//! A tela de início: o nome em letras grandes e o que dá para fazer dali.

use std::time::Duration;

use gpui::{
    Action, App, Bounds, Context, Div, EntityId, EventEmitter, FocusHandle, Focusable, Global,
    KeyDownEvent, MouseButton, Pixels, Point, ScrollHandle, SharedString, Window, canvas, div,
    fill, point, prelude::*, px, size,
};

use crate::{
    mascot::{self, Mood},
    theme,
};

/// Lado de cada quadradinho das letras, se houver espaço.
const DOT: f32 = 12.0;
const LINES: usize = 8;
/// Numa janela mais baixa que isto, só a lista.
const LOW: f32 = 600.0;
const WIDTH: f32 = 480.0;
/// Lado do quadradinho de cada linha.
const SQUARE: f32 = 12.0;

/// Os z que sobem do latty, ao lado do nome: de quanto em quanto tempo andam, quanto andam e quantos são.
const TICK: Duration = Duration::from_millis(33);
const STEP: f32 = 0.033 / 6.0;
const SLEEPERS: usize = 3;
/// O espaço dele e dos z à direita, em quadradinhos do nome. Com eles menores que `TINY`, não aparecem.
const SLEEP_COLUMNS: usize = 16;
/// Lado de cada quadradinho do latty, e a distância do nome, com o nome no tamanho máximo.
const PET: f32 = 5.0;
const PET_LEFT: f32 = 14.0;
/// O tamanho dos z, em relação às medidas de `sleeper`.
const Z_SIZE: f32 = 0.6;
/// Por quantos passos fica acordado depois de uma tecla, e quantos deles são o susto.
const AWAKE: u32 = 90;
const STARTLED: u32 = 14;
/// Quantas teclas aguenta depois de acordar, mais que as linhas da lista, e por quantos passos fica bravo.
const PATIENCE: u32 = 12;
const ANGRY: u32 = 90;
const TINY: f32 = 5.0;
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
        'K' => [
            "##   ##", "##  ## ", "## ##  ", "####   ", "#####  ", "##  ## ", "##   ##", "##   ##",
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
        'R' => [
            "###### ", "#######", "##   ##", "#######", "###### ", "## ##  ", "##  ## ", "##   ##",
        ],
        'S' => [
            " ######", "#######", "##     ", "###### ", " ######", "     ##", "#######", "###### ",
        ],
        'T' => [
            "########", "########", "   ##   ", "   ##   ", "   ##   ", "   ##   ", "   ##   ",
            "   ##   ",
        ],
        'V' => [
            "##    ##", "##    ##", "##    ##", "##    ##", "###  ###", " ###### ", "  ####  ",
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

/// O relógio dos z, um só para todas as janelas.
struct Sleep {
    /// Em que ponto da subida estão, de 0 a 1.
    phase: f32,
    /// Quem está mostrando os z e precisa ser redesenhado no próximo passo.
    views: Vec<EntityId>,
    /// Quantos passos faltam para o latty dormir de novo.
    awake: u32,
    /// Quantas teclas já o incomodaram desde que acordou, e quantos passos faltam para a raiva passar.
    pokes: u32,
    angry: u32,
}

impl Default for Sleep {
    fn default() -> Self {
        Self {
            phase: 0.2,
            views: Vec::new(),
            awake: 0,
            pokes: 0,
            angry: 0,
        }
    }
}

impl Global for Sleep {}

/// Em que ponto da subida estão os z.
pub fn sleep_phase(cx: &App) -> f32 {
    cx.try_global::<Sleep>()
        .map_or(Sleep::default().phase, |s| s.phase)
}

/// Uma tecla acorda o latty. Ele volta a dormir sozinho. Se insistirem, perde a paciência.
fn wake(cx: &mut App) {
    let sleep = cx.default_global::<Sleep>();
    // bravo, não quer conversa
    if sleep.angry > 0 {
        return;
    }
    if sleep.awake == 0 {
        sleep.awake = AWAKE;
        sleep.pokes = 0;
        return;
    }
    sleep.pokes += 1;
    if sleep.pokes >= PATIENCE {
        sleep.awake = 0;
        sleep.angry = ANGRY;
    } else {
        // já acordado, não leva outro susto
        sleep.awake = sleep.awake.max(AWAKE - STARTLED);
    }
}

/// O que o latty está fazendo, e a altura do pulo, em quadradinhos dele.
pub fn mood(cx: &App) -> (Mood, f32) {
    if cx.try_global::<Sleep>().is_some_and(|s| s.angry > 0) {
        return (Mood::Angry, 0.0);
    }
    let left = cx.try_global::<Sleep>().map_or(0, |s| s.awake);
    let since = AWAKE - left;
    match left {
        0 => (Mood::Asleep, 0.0),
        _ if since < STARTLED => {
            let t = since as f32 / STARTLED as f32;
            (Mood::Startled, (t * std::f32::consts::PI).sin() * 3.0)
        }
        // pisca uma vez no meio, e de novo antes de pegar no sono
        40..=44 | 1..=6 => (Mood::Blinking, 0.0),
        _ => (Mood::Awake, 0.0),
    }
}

/// Chamado por quem acabou de desenhar os z: marca o próximo passo. Fora da tela ou com a janela
/// parada ninguém chama, e o relógio para sozinho.
fn breathe(view: EntityId, cx: &mut App) {
    let sleep = cx.default_global::<Sleep>();
    let first = sleep.views.is_empty();
    if !sleep.views.contains(&view) {
        sleep.views.push(view);
    }
    if !first {
        return;
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(TICK).await;
        cx.update(|cx| {
            let sleep = cx.default_global::<Sleep>();
            sleep.phase = (sleep.phase + STEP).fract();
            sleep.awake = sleep.awake.saturating_sub(1);
            sleep.angry = sleep.angry.saturating_sub(1);
            for view in std::mem::take(&mut sleep.views) {
                cx.notify(view);
            }
        });
    })
    .detach();
}

/// Onde está um z, de 0 (nasce pequeno, perto da cabeça) a 1 (some, grande, lá em cima):
/// distância da cabeça, altura em relação ao topo dela, lado de cada quadradinho e opacidade.
/// As medidas são para o nome no tamanho máximo.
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

/// `size`: o tamanho do nome, em relação ao máximo.
fn paint_sleepers(
    from: Point<Pixels>,
    size: f32,
    phase: f32,
    colors: (u32, u32),
    window: &mut Window,
) {
    // cada borda em pixel inteiro da tela: nem fresta, nem quadradinho por cima do outro
    let scale = window.scale_factor();
    let snap = |v: f32| px((v * scale).round() / scale);
    let (x0, y0) = (f32::from(from.x), f32::from(from.y));
    for i in 0..SLEEPERS {
        let t = (phase + i as f32 / SLEEPERS as f32).fract();
        let (x, y, dot, fade) = sleeper(t);
        let (x, y, dot) = (x * size, y * size, dot * size);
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

/// O latty, com o canto de cima à esquerda em `from`. `size`: como em `paint_sleepers`.
fn paint_pet(from: Point<Pixels>, size: f32, (mood, jump): (Mood, f32), window: &mut Window) {
    let scale = window.scale_factor();
    let snap = |v: f32| px((v * scale).round() / scale);
    let (x0, y0) = (f32::from(from.x), f32::from(from.y));
    let at = |x: f32, y: f32| {
        let (x, y) = (x * PET * size, (y - jump) * PET * size);
        point(snap(x0 + x), snap(y0 + y))
    };
    for (x, y, w, h, color) in mascot::blocks(mood) {
        let bounds = Bounds::from_corners(at(x, y), at(x + w, y + h));
        window.paint_quad(fill(bounds, theme::c(color)));
    }
}

/// O nome em letras grandes, de uma cor para a outra, com sombra. `sleepy`: com o latty dormindo ao lado.
pub fn logo(name: &'static str, colors: (u32, u32), sleepy: bool) -> impl IntoElement {
    let shadow = theme::c(theme::palette().surface1);
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, cx| {
            let (dots, columns) = dots(name);
            // em pixel inteiro, para não sobrar fresta entre os quadradinhos
            let width = f32::from(bounds.size.width);
            let fit = |columns: usize| (width / (columns as f32 + 1.0)).min(DOT).floor();
            let with_sleep = fit(columns + SLEEP_COLUMNS);
            let sleeps = sleepy && with_sleep >= TINY;
            let dot = if sleeps { with_sleep } else { fit(columns) };
            let mut left = (width - dot * columns as f32) / 2.0;
            if sleeps {
                // no meio, a não ser que os z não caibam à direita
                left = left.min(width - dot * (columns + SLEEP_COLUMNS) as f32);
            }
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
            if sleeps {
                let size = dot / DOT;
                // de pé na mesma linha em que o nome termina
                let top = (LINES as f32 * DOT - mascot::LINES * PET) * size;
                let pet = at(columns, 0, 0.0).origin + point(px(PET_LEFT * size), px(top));
                let mood = mood(cx);
                paint_pet(pet, size, mood, window);
                if mood.0 == Mood::Asleep {
                    let head =
                        pet + point(px((mascot::COLUMNS - 3.0) * PET * size), px(-12.0 * size));
                    paint_sleepers(head, size * Z_SIZE, sleep_phase(cx), colors, window);
                }
                let seen = window.content_mask().bounds.intersects(&bounds);
                if seen && window.is_window_active() {
                    breathe(window.current_view(), cx);
                }
            }
        },
    )
    .w_full()
    .h(px(DOT * (LINES as f32 + 0.5)))
}

/// O que vai no alto da tela.
pub struct Banner {
    /// Em maiúsculas. Letra nova: desenhe em `letter`.
    pub name: &'static str,
    pub colors: (u32, u32),
    /// A frase logo abaixo do nome. Some junto com ele.
    pub motto: &'static str,
    pub about: SharedString,
    pub foot: SharedString,
}

pub struct Row {
    key: SharedString,
    label: &'static str,
    /// O que abre, em poucas palavras.
    hint: &'static str,
    action: Box<dyn Action>,
    /// Começa um grupo: fica um espaço acima.
    apart: bool,
    /// Começa a parte de baixo: fica um risco acima.
    divided: bool,
    /// Quadradinho só com o contorno: não é algo para abrir.
    quiet: bool,
    /// Aparece apagada, e não faz nada.
    off: bool,
    /// Não aparece, mas a letra funciona. Ponha no fim da lista.
    hidden: bool,
}

impl Row {
    pub fn new(
        key: impl Into<SharedString>,
        label: &'static str,
        hint: &'static str,
        action: impl Action,
    ) -> Self {
        Self {
            key: key.into(),
            label,
            hint,
            action: Box::new(action),
            apart: false,
            divided: false,
            quiet: false,
            off: false,
            hidden: false,
        }
    }

    pub fn apart(mut self) -> Self {
        self.apart = true;
        self
    }

    pub fn divided(mut self) -> Self {
        self.divided = true;
        self
    }

    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    pub fn off(mut self, off: bool) -> Self {
        self.off = off;
        self
    }

    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    fn square(&self) -> Div {
        let p = theme::palette();
        let d = div().size(px(SQUARE)).flex_none();
        match (self.quiet, self.off) {
            (true, _) => d.border_1().border_color(theme::c(p.overlay0)),
            (_, true) => d.bg(theme::c(p.surface1)),
            _ => d.bg(theme::c(p.peach)),
        }
    }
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
        }
    }

    fn run(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.rows[i].off {
            return;
        }
        if !self.rows[i].hidden {
            self.selected = i;
        }
        cx.emit(WelcomeEvent::Run(self.rows[i].action.boxed_clone()));
        cx.notify();
    }

    /// A linha seguinte, ou a anterior, pulando as apagadas.
    fn step(&self, down: bool) -> usize {
        let n = self.rows.iter().filter(|r| !r.hidden).count();
        let by = if down { 1 } else { n - 1 };
        let mut next = (1..=n).map(|i| (self.selected + i * by) % n);
        next.find(|i| !self.rows[*i].off).unwrap_or(self.selected)
    }

    fn key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        if e.keystroke.modifiers.modified() {
            return;
        }
        wake(cx);
        match e.keystroke.key.as_str() {
            "up" => self.selected = self.step(false),
            "down" => self.selected = self.step(true),
            "enter" | "space" => self.run(self.selected, cx),
            "escape" => cx.emit(WelcomeEvent::Close),
            key => match self.rows.iter().position(|r| r.key == key) {
                Some(i) => self.run(i, cx),
                None => return cx.notify(),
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

impl Welcome {
    fn render_row(
        &self,
        i: usize,
        row: &Row,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme::palette();
        let text = if row.off { p.overlay0 } else { p.text };
        let chosen = focused && self.selected == i;
        let line = div()
            .id(i)
            .h(px(32.0))
            .w_full()
            .px_3()
            .flex()
            .items_center()
            .gap_3()
            .rounded(theme::small_radius())
            .text_color(theme::c(text))
            .when(!row.off, |d| d.hover(|d| d.bg(theme::c(p.surface0))))
            .when(chosen, |d| {
                d.bg(theme::c(p.surface1))
                    .debug_selector(|| "inicio-linha".into())
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.run(i, cx)
                }),
            )
            .child(row.square())
            .child(
                div()
                    .w(px(12.0))
                    .flex_none()
                    .text_color(theme::c(if row.off { p.overlay0 } else { p.peach }))
                    .child(row.key.clone()),
            )
            .child(div().flex_none().child(row.label))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_right()
                    .text_size(px(13.0))
                    .text_color(theme::c(if chosen { p.subtext } else { p.overlay0 }))
                    .child(row.hint),
            );
        // o espaço e o risco vão junto da linha: a rolagem conta os filhos da lista
        div()
            .flex_none()
            .w_full()
            .when(row.apart, |d| d.pt_4())
            .when(row.divided, |d| {
                let rule = div().h(px(1.0)).w_full().bg(theme::c(p.surface1));
                d.child(div().py_4().px_3().child(rule))
            })
            .child(line)
    }
}

impl Render for Welcome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette();
        let focused = self.focus.is_focused(window);
        let banner = (self.banner)();
        let small = |text: SharedString| {
            div()
                .flex_none()
                .max_w_full()
                .text_center()
                .text_size(px(13.0))
                .text_color(theme::c(p.overlay0))
                .child(text)
        };
        let shown = self.rows.iter().enumerate().filter(|(_, r)| !r.hidden);
        let lines: Vec<_> = shown
            .map(|(i, row)| self.render_row(i, row, focused, cx).into_any_element())
            .collect();
        let tall = f32::from(window.viewport_size().height) >= LOW;
        div()
            .key_context("Welcome")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| this.key(e, cx)))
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
                let logo = logo(banner.name, banner.colors, true);
                let motto = small(banner.motto.into())
                    .text_size(px(15.0))
                    .text_color(theme::c(p.subtext));
                d.child(div().w_full().flex_none().child(logo)).child(motto)
            })
            .child(small(banner.about))
            .child(
                div()
                    .id("linhas")
                    .w(px(WIDTH))
                    .max_w_full()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(lines),
            )
            .child(small(banner.foot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letras_dos_nomes() {
        for name in ["LATTY", "OVERKILL"] {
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
        let head = PET_LEFT + (mascot::COLUMNS - 3.0) * PET;
        let room = SLEEP_COLUMNS as f32 * DOT;
        assert!(
            all.iter()
                .all(|z| z.0 > 0.0 && head + wide(z) * Z_SIZE <= room)
        );
    }

    #[test]
    fn mistura_de_cores() {
        assert_eq!(mix(0x102030, 0xffffff, 0.0), 0x102030);
        assert_eq!(mix(0x102030, 0xffeedd, 1.0), 0xffeedd);
        assert_eq!(mix(0x000000, 0x204060, 0.5), 0x102030);
    }
}
