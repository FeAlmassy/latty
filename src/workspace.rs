//! A janela da Lide: junta a fita de tiles, a barra do topo e os atalhos.

use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, FontWeight, KeyBinding, NoAction,
    PromptLevel, SharedString, Window, div, prelude::*, px,
};

use crate::{
    editor::{Changed, FileEditor},
    explorer::{self, Explorer, OpenFile},
    strip::{Dir, Rect, STEP, Strip, TileId},
    terminal::{self, Terminal, TerminalEvent},
    theme,
};

gpui::actions!(
    lide,
    [
        FocusLeft,
        FocusRight,
        FocusUp,
        FocusDown,
        MoveLeft,
        MoveRight,
        MoveUp,
        MoveDown,
        Grow,
        Shrink,
        ResetSizes,
        ToggleZoom,
        CloseTile,
        NewTerminal,
        StackTerminal,
        OpenClaude,
        ToggleExplorer,
        Save,
        ToggleHelp,
        Quit
    ]
);

const BAR: f32 = 40.0;
const PAD: f32 = 8.0;
const TITLE: f32 = 28.0;
const SLIDE: Duration = Duration::from_millis(180);

const EXPLORER_W: f32 = 0.18;
const EDITOR_W: f32 = 0.50;
const TERMINAL_W: f32 = 0.32;

/// Junta a tecla principal: Cmd no Mac, Alt no Linux (onde a Super costuma ser
/// do gerenciador de janelas).
macro_rules! with_mod {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("alt-", $key)
        }
    };
}

pub fn bind_keys(cx: &mut App) {
    let mut keys = Vec::new();
    macro_rules! bind {
        ($($key:literal => $action:expr),* $(,)?) => {$(
            let key = with_mod!($key);
            keys.push(KeyBinding::new(key, $action, Some("Lide")));
            // O editor tem atalhos próprios (Cmd+setas, Cmd+F...) e o contexto
            // mais de dentro ganha. Repetir aqui faz os da Lide valerem lá também.
            keys.push(KeyBinding::new(key, $action, Some("Lide > Input")));
        )*};
    }
    bind! {
        "left" => FocusLeft, "right" => FocusRight, "up" => FocusUp, "down" => FocusDown,
        "shift-left" => MoveLeft, "shift-right" => MoveRight,
        "shift-up" => MoveUp, "shift-down" => MoveDown,
        "=" => Grow, "+" => Grow, "-" => Shrink, "0" => ResetSizes,
        "f" => ToggleZoom, "w" => CloseTile,
        "enter" => NewTerminal, "shift-enter" => StackTerminal,
        "shift-c" => OpenClaude, "e" => ToggleExplorer,
        "s" => Save, "k" => ToggleHelp, "q" => Quit,
    }
    keys.push(KeyBinding::new(
        with_mod!("shift-f"),
        gpui_component::input::Search,
        Some("Lide > Input"),
    ));

    let (copy, paste) = if cfg!(target_os = "macos") {
        ("cmd-c", "cmd-v")
    } else {
        ("ctrl-shift-c", "ctrl-shift-v")
    };
    keys.extend([
        KeyBinding::new(copy, terminal::Copy, Some("Terminal")),
        KeyBinding::new(paste, terminal::Paste, Some("Terminal")),
        KeyBinding::new("shift-pageup", terminal::PageUp, Some("Terminal")),
        KeyBinding::new("shift-pagedown", terminal::PageDown, Some("Terminal")),
        KeyBinding::new("up", explorer::Up, Some("Explorer")),
        KeyBinding::new("down", explorer::Down, Some("Explorer")),
        KeyBinding::new("enter", explorer::Open, Some("Explorer")),
        KeyBinding::new("right", explorer::Open, Some("Explorer")),
        KeyBinding::new("left", explorer::Collapse, Some("Explorer")),
        KeyBinding::new("home", explorer::First, Some("Explorer")),
        KeyBinding::new("end", explorer::Last, Some("Explorer")),
        KeyBinding::new(".", explorer::ToggleHidden, Some("Explorer")),
        KeyBinding::new("r", explorer::Reload, Some("Explorer")),
        KeyBinding::new("escape", ToggleHelp, Some("Help")),
    ]);
    // O gpui-component registra estes para a janela toda (trocar de campo,
    // copiar...). No terminal eles são do shell: o Tab é o autocompletar.
    for key in ["tab", "shift-tab", "ctrl-c", "ctrl-shift-i", "shift-f10"] {
        keys.push(KeyBinding::new(key, NoAction, Some("Terminal")));
    }
    cx.bind_keys(keys);
}

#[derive(Clone)]
enum Tile {
    Explorer(Entity<Explorer>),
    Editor(Entity<FileEditor>),
    Terminal(Entity<Terminal>),
}

impl Tile {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self {
            Tile::Explorer(e) => e.focus_handle(cx),
            Tile::Editor(e) => e.focus_handle(cx),
            Tile::Terminal(t) => t.focus_handle(cx),
        }
    }

    fn view(&self) -> AnyElement {
        match self {
            Tile::Explorer(e) => e.clone().into_any_element(),
            Tile::Editor(e) => e.clone().into_any_element(),
            Tile::Terminal(t) => t.clone().into_any_element(),
        }
    }
}

/// O que abrir junto com a janela.
#[derive(Clone, Debug, PartialEq)]
pub enum Start {
    Terminal,
    Folder,
    File(PathBuf),
}

struct Slide {
    from: (f32, f32),
    to: (f32, f32),
    start: Instant,
}

impl Slide {
    /// Posição agora: começa rápido e freia no final.
    fn at(&self) -> (f32, f32) {
        let p = (self.start.elapsed().as_secs_f32() / SLIDE.as_secs_f32()).min(1.0);
        let e = 1.0 - (1.0 - p).powi(3);
        let mix = |a: f32, b: f32| a + (b - a) * e;
        (mix(self.from.0, self.to.0), mix(self.from.1, self.to.1))
    }

    fn moving(&self) -> bool {
        self.start.elapsed() < SLIDE && self.from != self.to
    }
}

pub struct Workspace {
    root: PathBuf,
    strip: Strip,
    tiles: HashMap<TileId, Tile>,
    slides: HashMap<TileId, Slide>,
    /// Próxima mudança acontece de uma vez, sem deslizar.
    snap: bool,
    viewport: (f32, f32),
    next_id: TileId,
    terminals: usize,
    explorer: Option<TileId>,
    claude: Option<TileId>,
    help: bool,
    help_focus: FocusHandle,
    notice: Option<SharedString>,
    notice_n: usize,
}

impl Workspace {
    pub fn new(root: PathBuf, start: Start, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            root,
            strip: Strip::default(),
            tiles: HashMap::new(),
            slides: HashMap::new(),
            snap: true,
            viewport: (0.0, 0.0),
            next_id: 1,
            terminals: 0,
            explorer: None,
            claude: None,
            help: false,
            help_focus: cx.focus_handle(),
            notice: None,
            notice_n: 0,
        };
        match start {
            Start::Terminal => this.new_terminal(None, false, window, cx),
            Start::Folder => this.toggle_explorer(window, cx),
            Start::File(path) => {
                this.toggle_explorer(window, cx);
                this.open_file(path, window, cx);
            }
        }
        this
    }

    fn add(&mut self, tile: Tile) -> TileId {
        let id = self.next_id;
        self.next_id += 1;
        self.tiles.insert(id, tile);
        id
    }

    fn say(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.notice = Some(text.into());
        self.notice_n += 1;
        let n = self.notice_n;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(5)).await;
            this.update(cx, |this, cx| {
                if this.notice_n == n {
                    this.notice = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Leva o teclado para o tile focado e redesenha.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tile) = self.strip.focused().and_then(|id| self.tiles.get(&id)) {
            tile.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    fn toggle_explorer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.explorer {
            Some(id) if self.strip.focused() == Some(id) => return self.remove(id, window, cx),
            Some(id) => self.strip.focus_id(id),
            None => {
                let root = self.root.clone();
                let view = cx.new(|cx| Explorer::new(root, cx));
                cx.subscribe_in(&view, window, |this, _, e: &OpenFile, window, cx| {
                    this.open_file(e.0.clone(), window, cx)
                })
                .detach();
                let id = self.add(Tile::Explorer(view));
                self.explorer = Some(id);
                self.strip.insert(id, None, EXPLORER_W, false);
            }
        }
        self.sync(window, cx);
    }

    /// Cada arquivo tem o seu tile. Se já estiver aberto, só leva o foco.
    fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let path = path.canonicalize().unwrap_or(path);
        let already = self.tiles.iter().find_map(|(id, t)| match t {
            Tile::Editor(e) if e.read(cx).path() == path => Some(*id),
            _ => None,
        });
        if let Some(id) = already {
            self.strip.focus_id(id);
            return self.sync(window, cx);
        }
        let view = match FileEditor::open(path.clone(), window, cx) {
            Ok(view) => view,
            Err(e) => {
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                return self.say(format!("Não abri {name}: {e}"), cx);
            }
        };
        cx.subscribe(&view, |_, _, _: &Changed, cx| cx.notify())
            .detach();
        // à direita do último editor, ou do explorador se for o primeiro
        let last_editor = self
            .strip
            .ids()
            .filter(|id| matches!(self.tiles.get(id), Some(Tile::Editor(_))))
            .last();
        let after = last_editor.or(self.explorer).or(self.strip.focused());
        let id = self.add(Tile::Editor(view));
        self.strip.insert(id, after, EDITOR_W, true);
        self.sync(window, cx);
    }

    fn new_terminal(
        &mut self,
        command: Option<&str>,
        stack: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = command.map_or_else(
            || {
                self.terminals += 1;
                format!("terminal {}", self.terminals)
            },
            str::to_string,
        );
        // liga o shell antes de mexer na fita: se ele falhar, nada muda na tela
        let session = match terminal::spawn(command, self.root.clone()) {
            Ok(session) => session,
            Err(e) => return self.say(format!("Não consegui abrir o terminal: {e}"), cx),
        };
        let view = cx.new(|cx| Terminal::new(title, session, cx));
        let id = self.add(Tile::Terminal(view.clone()));
        cx.subscribe_in(&view, window, move |this, _, e, window, cx| match e {
            TerminalEvent::TitleChanged => cx.notify(),
            TerminalEvent::Exited => this.remove(id, window, cx),
        })
        .detach();
        if command.is_some() {
            self.claude = Some(id);
        }
        if stack {
            self.strip.stack(id, TERMINAL_W);
        } else {
            self.strip
                .insert(id, self.strip.focused(), TERMINAL_W, false);
        }
        self.sync(window, cx);
    }

    fn remove(&mut self, id: TileId, window: &mut Window, cx: &mut Context<Self>) {
        if self.tiles.remove(&id).is_none() {
            return;
        }
        self.strip.remove(id);
        self.slides.remove(&id);
        for slot in [&mut self.explorer, &mut self.claude] {
            if *slot == Some(id) {
                *slot = None;
            }
        }
        if self.strip.is_empty() {
            window.remove_window();
        } else {
            self.sync(window, cx);
        }
    }

    fn close_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.strip.focused() else {
            return;
        };
        let Some(Tile::Editor(editor)) = self.tiles.get(&id).cloned() else {
            return self.remove(id, window, cx);
        };
        if !editor.read(cx).dirty() {
            return self.remove(id, window, cx);
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Salvar {} antes de fechar?", editor.read(cx).name()),
            Some("Se não salvar, o que você mudou será perdido."),
            &["Salvar", "Cancelar", "Não salvar"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            this.update_in(cx, |this, window, cx| match answer {
                Ok(0) => this.save(id, true, window, cx),
                Ok(2) => this.remove(id, window, cx),
                _ => {}
            })
            .ok();
        })
        .detach();
    }

    fn save(&mut self, id: TileId, close: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Tile::Editor(editor)) = self.tiles.get(&id).cloned() else {
            return;
        };
        if !editor.read(cx).changed_on_disk() {
            return self.write(id, close, window, cx);
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("{} mudou no disco", editor.read(cx).name()),
            Some(
                "Outro programa (talvez o Claude) mexeu neste arquivo depois que você abriu. \
                  Salvar agora apaga o que ele fez.",
            ),
            &["Cancelar", "Salvar por cima"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await == Ok(1) {
                this.update_in(cx, |this, window, cx| this.write(id, close, window, cx))
                    .ok();
            }
        })
        .detach();
    }

    fn write(&mut self, id: TileId, close: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Tile::Editor(editor)) = self.tiles.get(&id).cloned() else {
            return;
        };
        match editor.update(cx, |e, cx| e.save(cx)) {
            Ok(()) if close => self.remove(id, window, cx),
            Ok(()) => {}
            Err(e) => self.say(format!("Não salvei {}: {e}", editor.read(cx).name()), cx),
        }
    }

    /// Pode fechar a janela? Se houver algo não salvo, pergunta antes.
    pub fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let names: Vec<String> = self
            .strip
            .ids()
            .filter_map(|id| match self.tiles.get(&id) {
                Some(Tile::Editor(e)) if e.read(cx).dirty() => Some(e.read(cx).name()),
                _ => None,
            })
            .collect();
        if names.is_empty() {
            return true;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            "Sair sem salvar?",
            Some(&format!(
                "Mudanças que serão perdidas: {}",
                names.join(", ")
            )),
            &["Cancelar", "Sair sem salvar"],
            cx,
        );
        cx.spawn_in(window, async move |_, cx| {
            if answer.await == Ok(1) {
                cx.update(|window, _| window.remove_window()).ok();
            }
        })
        .detach();
        false
    }

    fn toggle_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.help = !self.help;
        if self.help {
            self.help_focus.focus(window, cx);
            cx.notify();
        } else {
            self.sync(window, cx);
        }
    }

    fn title(&self, id: TileId, cx: &App) -> (&'static str, SharedString) {
        match &self.tiles[&id] {
            Tile::Explorer(_) => {
                let name = self
                    .root
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned());
                ("\u{f07b}", name.unwrap_or_else(|| "/".into()).into())
            }
            Tile::Editor(e) => {
                let e = e.read(cx);
                let mark = match (e.conflict(), e.dirty()) {
                    (true, _) => " (mudou no disco)",
                    (_, true) => " \u{25cf}",
                    _ => "",
                };
                ("\u{f044}", format!("{}{mark}", e.name()).into())
            }
            Tile::Terminal(t) if self.claude == Some(id) => ("\u{f06a9}", t.read(cx).title()),
            Tile::Terminal(t) => ("\u{f120}", t.read(cx).title()),
        }
    }

    /// Onde desenhar cada tile neste quadro. `true` se algo ainda se move.
    fn animate(&mut self, w: f32, h: f32) -> (Vec<(TileId, Rect)>, bool) {
        let snap = std::mem::take(&mut self.snap) || self.viewport != (w, h);
        self.viewport = (w, h);
        let mut layout = self.strip.layout(w, h);
        let mut moving = false;
        for (id, r) in &mut layout {
            let to = (r.x, r.y);
            let slide = self.slides.entry(*id).or_insert(Slide {
                from: to,
                to,
                start: Instant::now(),
            });
            if snap {
                *slide = Slide {
                    from: to,
                    to,
                    start: Instant::now(),
                };
            } else if slide.to != to {
                *slide = Slide {
                    from: slide.at(),
                    to,
                    start: Instant::now(),
                };
            }
            moving |= slide.moving();
            (r.x, r.y) = slide.at();
        }
        (layout, moving)
    }

    fn render_tile(&self, id: TileId, r: Rect, cx: &mut Context<Self>) -> AnyElement {
        let tile = &self.tiles[&id];
        let focused = self.strip.focused() == Some(id);
        let (icon, title) = self.title(id, cx);
        let accent = theme::c(if focused {
            theme::BLUE
        } else {
            theme::SURFACE1
        });
        let pad = if matches!(tile, Tile::Terminal(_)) {
            px(8.0)
        } else {
            px(4.0)
        };
        div()
            .id(("tile", id as usize))
            .absolute()
            .left(px(r.x))
            .top(px(r.y))
            .w(px(r.w))
            .h(px(r.h))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded_lg()
            .border_1()
            .border_color(accent)
            .bg(theme::c(theme::BASE).opacity(if focused { 0.35 } else { 0.0 }))
            .capture_any_mouse_down(cx.listener(move |this, _, window, cx| {
                if this.strip.focused() != Some(id) {
                    this.strip.focus_id(id);
                    this.sync(window, cx);
                }
            }))
            .child(
                div()
                    .h(px(TITLE))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .text_size(px(13.0))
                    .text_color(theme::c(if focused {
                        theme::BLUE
                    } else {
                        theme::OVERLAY0
                    }))
                    .when(focused, |d| d.font_weight(FontWeight::BOLD))
                    .child(div().flex_none().child(icon))
                    .child(div().flex_1().truncate().child(title)),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .p(pad)
                    .pt_0()
                    .child(tile.view()),
            )
            .into_any_element()
    }

    fn render_bar(&self, layout: &[(TileId, Rect)], w: f32, cx: &mut Context<Self>) -> AnyElement {
        let pills = layout.iter().map(|(id, r)| {
            let id = *id;
            let focused = self.strip.focused() == Some(id);
            let on_screen = r.x + r.w > 1.0 && r.x < w - 1.0 && (focused || !self.strip.zoomed());
            let (icon, title) = self.title(id, cx);
            div()
                .id(("pill", id as usize))
                .flex()
                .flex_shrink(1.0)
                .min_w(px(36.0))
                .max_w(px(200.0))
                .items_center()
                .gap_2()
                .px_3()
                .h(px(24.0))
                .rounded_full()
                .overflow_hidden()
                .map(|d| match (focused, on_screen) {
                    (true, _) => d
                        .bg(theme::c(theme::BLUE))
                        .text_color(theme::c(theme::CRUST)),
                    (_, true) => d
                        .bg(theme::c(theme::SURFACE0))
                        .text_color(theme::c(theme::TEXT)),
                    _ => d.text_color(theme::c(theme::OVERLAY0)),
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.strip.focus_id(id);
                    this.sync(window, cx);
                }))
                .child(div().flex_none().child(icon))
                .child(div().truncate().child(title))
        });
        let status = match &self.notice {
            Some(text) => div().text_color(theme::c(theme::PEACH)).child(text.clone()),
            None if self.strip.zoomed() => {
                div().text_color(theme::c(theme::PEACH)).child("tela cheia")
            }
            None => {
                let key = if cfg!(target_os = "macos") {
                    "⌘K"
                } else {
                    "Alt+K"
                };
                div()
                    .text_color(theme::c(theme::OVERLAY0))
                    .child(format!("{key} atalhos"))
            }
        };
        div()
            .h(px(BAR))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            // espaço dos botões vermelho, amarelo e verde do macOS
            .pl(px(if cfg!(target_os = "macos") {
                84.0
            } else {
                12.0
            }))
            .pr_4()
            .text_size(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .overflow_hidden()
                    .children(pills),
            )
            .child(status.flex_none().max_w(gpui::relative(0.5)).truncate())
            .into_any_element()
    }

    fn render_help(&self) -> AnyElement {
        let m = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Alt"
        };
        let rows = [
            ("setas", "mudar de tile"),
            ("Shift setas", "mover o tile"),
            ("= / -", "aumentar / diminuir"),
            ("0", "larguras padrão"),
            ("F", "tela cheia"),
            ("W", "fechar tile"),
            ("Enter", "terminal ao lado"),
            ("Shift Enter", "terminal embaixo"),
            ("Shift C", "Claude Code"),
            ("E", "explorador de arquivos"),
            ("S", "salvar"),
            ("Shift F", "buscar no arquivo"),
            ("Q", "sair"),
        ];
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme::c(theme::CRUST).opacity(0.6))
            .child(
                div()
                    .key_context("Help")
                    .track_focus(&self.help_focus)
                    .w(px(440.0))
                    .p_5()
                    .rounded_lg()
                    .border_1()
                    .border_color(theme::c(theme::MAUVE))
                    .bg(theme::c(theme::MANTLE))
                    .child(
                        div()
                            .pb_3()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::c(theme::MAUVE))
                            .child("Atalhos"),
                    )
                    .children(rows.map(|(key, what)| {
                        div()
                            .flex()
                            .h(px(26.0))
                            .child(
                                div()
                                    .w(px(180.0))
                                    .text_color(theme::c(theme::BLUE))
                                    .child(format!("{m} {key}")),
                            )
                            .child(what)
                    }))
                    .child(
                        div()
                            .pt_3()
                            .text_size(px(12.0))
                            .text_color(theme::c(theme::SUBTEXT))
                            .child("No explorador: setas, Enter abre, . mostra ocultos. Esc fecha esta janela."),
                    ),
            )
            .into_any_element()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = window.viewport_size();
        let w = (f32::from(view.width) - 2.0 * PAD).max(1.0);
        let h = (f32::from(view.height) - BAR - PAD).max(1.0);
        let (layout, moving) = self.animate(w, h);
        if moving {
            window.request_animation_frame();
        }
        let zoomed = self.strip.zoomed();
        let tiles: Vec<AnyElement> = layout
            .iter()
            .filter(|(id, r)| {
                r.x + r.w > 0.0 && r.x < w && (!zoomed || self.strip.focused() == Some(*id))
            })
            .map(|(id, r)| self.render_tile(*id, *r, cx))
            .collect();
        let bar = self.render_bar(&layout, w, cx);

        macro_rules! on {
            ($d:expr, $($action:ident => |$this:ident, $window:ident, $cx:ident| $body:expr),* $(,)?) => {
                $d$(.on_action(cx.listener(|$this, _: &$action, $window, $cx| { $body; })))*
            };
        }
        let root = div()
            .size_full()
            .key_context("Lide")
            .flex()
            .flex_col()
            .bg(theme::c(theme::BASE).opacity(theme::OPACITY))
            .font(theme::mono())
            .text_size(px(14.0))
            .text_color(theme::c(theme::TEXT));
        on!(root,
            FocusLeft => |this, window, cx| { this.strip.move_focus(Dir::Left); this.sync(window, cx) },
            FocusRight => |this, window, cx| { this.strip.move_focus(Dir::Right); this.sync(window, cx) },
            FocusUp => |this, window, cx| { this.strip.move_focus(Dir::Up); this.sync(window, cx) },
            FocusDown => |this, window, cx| { this.strip.move_focus(Dir::Down); this.sync(window, cx) },
            MoveLeft => |this, window, cx| { this.strip.move_tile(Dir::Left); this.sync(window, cx) },
            MoveRight => |this, window, cx| { this.strip.move_tile(Dir::Right); this.sync(window, cx) },
            MoveUp => |this, window, cx| { this.strip.move_tile(Dir::Up); this.sync(window, cx) },
            MoveDown => |this, window, cx| { this.strip.move_tile(Dir::Down); this.sync(window, cx) },
            Grow => |this, _w, cx| { this.strip.resize(STEP); this.snap = true; cx.notify() },
            Shrink => |this, _w, cx| { this.strip.resize(-STEP); this.snap = true; cx.notify() },
            ResetSizes => |this, _w, cx| { this.strip.reset_sizes(); this.snap = true; cx.notify() },
            ToggleZoom => |this, _w, cx| { this.strip.toggle_zoom(); this.snap = true; cx.notify() },
            CloseTile => |this, window, cx| this.close_focused(window, cx),
            NewTerminal => |this, window, cx| this.new_terminal(None, false, window, cx),
            StackTerminal => |this, window, cx| this.new_terminal(None, true, window, cx),
            OpenClaude => |this, window, cx| match this.claude {
                Some(id) => { this.strip.focus_id(id); this.sync(window, cx) }
                None => this.new_terminal(Some("claude"), false, window, cx),
            },
            ToggleExplorer => |this, window, cx| this.toggle_explorer(window, cx),
            Save => |this, window, cx| if let Some(id) = this.strip.focused() { this.save(id, false, window, cx) },
            ToggleHelp => |this, window, cx| this.toggle_help(window, cx),
            Quit => |this, window, cx| if this.should_close(window, cx) { window.remove_window() },
        )
        .child(bar)
        .child(
            div().relative().flex_1().mx(px(PAD)).mb(px(PAD)).overflow_hidden().children(tiles),
        )
        .when(self.help, |d| d.child(self.render_help()))
    }
}

#[cfg(test)]
impl Workspace {
    pub fn focused_terminal(&self) -> Option<Entity<Terminal>> {
        match &self.tiles[&self.strip.focused()?] {
            Tile::Terminal(t) => Some(t.clone()),
            _ => None,
        }
    }

    pub fn focused_editor(&self) -> Option<Entity<FileEditor>> {
        match &self.tiles[&self.strip.focused()?] {
            Tile::Editor(e) => Some(e.clone()),
            _ => None,
        }
    }

    /// Títulos dos tiles, com o focado entre colchetes.
    pub fn summary(&self, cx: &App) -> String {
        let focused = self.strip.focused();
        let name = |id| {
            let t = self.title(id, cx).1;
            if focused == Some(id) {
                format!("[{t}]")
            } else {
                t.to_string()
            }
        };
        self.strip.ids().map(name).collect::<Vec<_>>().join(" ")
    }
}
