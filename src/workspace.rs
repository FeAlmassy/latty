//! A janela do latty: junta a fita de tiles, a barra do topo e os atalhos.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use gpui::{
    Action, AnyElement, App, Context, DispatchPhase, Div, Entity, ExternalPaths, FocusHandle,
    Focusable, FontWeight, KeyBinding, Keystroke, ModifiersChangedEvent, MouseButton,
    MouseMoveEvent, NoAction, PlatformInput, PromptLevel, SharedString, SystemNotification, Window,
    canvas, div, prelude::*, px,
};

use futures::{StreamExt, channel::mpsc::UnboundedReceiver};
use gpui_component::input;
use lacode::{
    editor::{Changed, FileEditor, Follow, Found, Jump, Say, language},
    explorer::{Explorer, ExplorerEvent},
    files,
    notebook::{self, Notebook},
    reading, run,
    search::{self, Hit},
};
use ladata::{DataView, SqlView};
use lagit::{GitView, git::Status, review, view::Worked};
use lanotes::NotesView;
use lapdf::{PdfView, PictureView, picture};
use latty_base::{
    Act, OpenFile, Tip,
    config::{self, Config},
    picker::{Item, Picker, PickerEvent},
    theme,
    welcome::{Banner, Row, Welcome, WelcomeEvent},
};

use crate::{
    alerts,
    menu::{Menu, MenuEvent},
    remote::{self, Asked},
    session::{self, Saved, Session, SessionFile},
    shortcuts::{self, Keys, Page},
    strip::{Dir, Rect, Strip, TileId},
    terminal::{self, Terminal, TerminalEvent},
    tips,
    tutorial::{self, Above, Seen, Tutorial},
    walk,
};

gpui::actions!(
    latty,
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
        RestoreSession,
        StackTerminal,
        OpenClaude,
        OpenGemini,
        OpenGpt,
        OpenOverkill,
        ToggleExplorer,
        ToggleGit,
        ToggleNotes,
        NewNote,
        ReviewClaude,
        ShowExplorer,
        ShowGit,
        ShowNotes,
        FocusTerminal,
        FindFile,
        FindText,
        Palette,
        ToggleMenu,
        Preferences,
        TileMenu,
        Save,
        Run,
        GoBack,
        NextProblem,
        NextChange,
        PreviousChange,
        ShowBefore,
        PreviousProblem,
        References,
        ToggleHelp,
        Learn,
        LearnNext,
        LearnStop,
        Quit
    ]
);

const BAR: f32 = 40.0;
const PAD: f32 = 8.0;
const TITLE: f32 = 28.0;
const FOOT: f32 = 36.0;

/// Junta a tecla principal das preferências. O GPUI só aceita texto que dure o
/// programa todo; são poucos, e montados uma vez só.
pub(crate) fn with_mod(key: &str) -> &'static str {
    format!("{}-{key}", config::get().tecla).leak()
}

pub fn bind_keys(cx: &mut App) {
    let mut keys = Vec::new();
    macro_rules! bind {
        ($($key:literal => $action:expr),* $(,)?) => {$(
            let key = with_mod($key);
            keys.push(KeyBinding::new(key, $action, Some("Latty")));
            // O editor tem atalhos próprios (Cmd+setas, Cmd+F...) e o contexto
            // mais de dentro ganha. Repetir aqui faz os do latty valerem lá também.
            keys.push(KeyBinding::new(key, $action, Some("Latty > Input")));
        )*};
    }
    bind! {
        "left" => FocusLeft, "right" => FocusRight, "up" => FocusUp, "down" => FocusDown,
        "shift-left" => MoveLeft, "shift-right" => MoveRight,
        "shift-up" => MoveUp, "shift-down" => MoveDown,
        "=" => Grow, "+" => Grow, "-" => Shrink, "0" => ResetSizes,
        "f" => ToggleZoom, "w" => CloseTile,
        "enter" => NewTerminal, "shift-enter" => StackTerminal,
        "shift-c" => OpenClaude, "shift-g" => OpenGemini, "shift-o" => OpenGpt,
        "e" => ToggleExplorer, "g" => ToggleGit, "r" => ReviewClaude,
        "n" => ToggleNotes, "shift-n" => NewNote,
        "b" => GoBack, "p" => FindFile, "t" => FindText, "shift-p" => Palette, "," => ToggleMenu, "j" => TileMenu,
        "s" => Save, "k" => ToggleHelp, "q" => Quit,
        "l" => LearnNext, "shift-l" => LearnStop,
    }
    // só no editor de código, para não valer num campo de busca
    let code = Some("Latty > Input && mode == editor");
    keys.extend([
        KeyBinding::new("f2", input::Rename, code),
        KeyBinding::new("f5", Run, code),
        KeyBinding::new("shift-enter", Run, code),
        KeyBinding::new("f8", NextProblem, code),
        KeyBinding::new("f6", ShowBefore, code),
        KeyBinding::new("f7", NextChange, code),
        KeyBinding::new("shift-f7", PreviousChange, code),
        KeyBinding::new("shift-f8", PreviousProblem, code),
        KeyBinding::new("f12", input::GoToDefinition, code),
        KeyBinding::new("shift-f12", References, code),
        KeyBinding::new("ctrl-space", input::ShowCompletions, code),
        KeyBinding::new("f1", input::ShowHover, code),
        KeyBinding::new(with_mod("/"), input::ToggleComments, code),
        KeyBinding::new(with_mod("."), input::ToggleCodeActions, code),
    ]);
    for context in ["Latty > Input", "Terminal"] {
        keys.push(KeyBinding::new(
            with_mod("shift-f"),
            input::Search,
            Some(context),
        ));
    }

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
        KeyBinding::new("enter", terminal::FindUp, Some("Find > Input")),
        KeyBinding::new("up", terminal::FindUp, Some("Find > Input")),
        KeyBinding::new("shift-enter", terminal::FindDown, Some("Find > Input")),
        KeyBinding::new("down", terminal::FindDown, Some("Find > Input")),
        KeyBinding::new("escape", terminal::FindClose, Some("Find > Input")),
        KeyBinding::new("escape", ToggleHelp, Some("Help")),
        KeyBinding::new("right", shortcuts::Next, Some("Help")),
        KeyBinding::new("left", shortcuts::Previous, Some("Help")),
        KeyBinding::new("tab", shortcuts::Next, Some("Help")),
        KeyBinding::new("shift-tab", shortcuts::Previous, Some("Help")),
    ]);
    // O gpui-component registra estes para a janela toda (trocar de campo,
    // copiar...). No terminal eles são do shell: o Tab é o autocompletar.
    for key in ["tab", "shift-tab", "ctrl-c", "ctrl-shift-i", "shift-f10"] {
        keys.push(KeyBinding::new(key, NoAction, Some("Terminal")));
    }
    // no menu iniciar, o Tab troca de aba
    for key in ["tab", "shift-tab"] {
        keys.push(KeyBinding::new(key, NoAction, Some("Menu")));
    }
    cx.bind_keys(keys);
    // por último: nas células, Shift+Enter não é o "rodar" do editor
    notebook::bind_keys(cx);
    ladata::bind_sql_keys(cx);
}

#[derive(Clone)]
enum Tile {
    Explorer(Entity<Explorer>),
    Editor(Entity<FileEditor>),
    Notebook(Entity<Notebook>),
    Terminal(Entity<Terminal>),
    Git(Entity<GitView>),
    Pdf(Entity<PdfView>),
    Picture(Entity<PictureView>),
    Table(Entity<DataView>),
    Sql(Entity<SqlView>),
    Notes(Entity<NotesView>),
    /// Boas-vindas da lacode, no lugar do primeiro arquivo.
    Welcome(Entity<Welcome>),
}

impl Tile {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self {
            Tile::Explorer(e) => e.focus_handle(cx),
            Tile::Editor(e) => e.focus_handle(cx),
            Tile::Notebook(n) => n.focus_handle(cx),
            Tile::Terminal(t) => t.focus_handle(cx),
            Tile::Git(g) => g.focus_handle(cx),
            Tile::Pdf(v) => v.focus_handle(cx),
            Tile::Picture(v) => v.focus_handle(cx),
            Tile::Table(t) => t.focus_handle(cx),
            Tile::Sql(v) => v.focus_handle(cx),
            Tile::Notes(n) => n.focus_handle(cx),
            Tile::Welcome(w) => w.focus_handle(cx),
        }
    }

    fn view(&self) -> AnyElement {
        match self {
            Tile::Explorer(e) => e.clone().into_any_element(),
            Tile::Editor(e) => e.clone().into_any_element(),
            Tile::Notebook(n) => n.clone().into_any_element(),
            Tile::Terminal(t) => t.clone().into_any_element(),
            Tile::Git(g) => g.clone().into_any_element(),
            Tile::Pdf(v) => v.clone().into_any_element(),
            Tile::Picture(v) => v.clone().into_any_element(),
            Tile::Table(t) => t.clone().into_any_element(),
            Tile::Sql(v) => v.clone().into_any_element(),
            Tile::Notes(n) => n.clone().into_any_element(),
            Tile::Welcome(w) => w.clone().into_any_element(),
        }
    }

    /// O arquivo aberto neste tile, se ele for de um arquivo.
    fn file(&self, cx: &App) -> Option<OpenedFile> {
        macro_rules! file {
            ($view:expr) => {{
                let v = $view.read(cx);
                OpenedFile {
                    path: v.path().to_path_buf(),
                    name: v.name(),
                    dirty: v.dirty(),
                    conflict: v.conflict(),
                }
            }};
        }
        match self {
            Tile::Editor(e) => Some(file!(e)),
            Tile::Notebook(n) => Some(file!(n)),
            Tile::Sql(v) => Some(file!(v)),
            // só mostra: nunca há o que salvar
            Tile::Pdf(v) => Some(OpenedFile {
                path: v.read(cx).path().to_path_buf(),
                name: v.read(cx).name(),
                dirty: false,
                conflict: false,
            }),
            Tile::Table(t) => Some(OpenedFile {
                path: t.read(cx).path().to_path_buf(),
                name: t.read(cx).name(),
                dirty: false,
                conflict: false,
            }),
            Tile::Picture(v) => Some(OpenedFile {
                path: v.read(cx).path().to_path_buf(),
                name: v.read(cx).name(),
                dirty: false,
                conflict: false,
            }),
            _ => None,
        }
    }

    fn changed_on_disk(&self, cx: &App) -> bool {
        match self {
            Tile::Editor(e) => e.read(cx).changed_on_disk(),
            Tile::Notebook(n) => n.read(cx).changed_on_disk(),
            Tile::Sql(v) => v.read(cx).changed_on_disk(),
            _ => false,
        }
    }
}

struct OpenedFile {
    path: PathBuf,
    name: String,
    dirty: bool,
    conflict: bool,
}

/// O que abrir junto com a janela.
#[derive(Clone, Debug, PartialEq)]
pub enum Start {
    Terminal,
    Folder,
    File(PathBuf),
    /// O Git da pasta do projeto.
    Git,
    Notes,
}

pub(crate) fn slide_time() -> Duration {
    Duration::from_millis(config::get().animacao_ms)
}

/// As IAs que o latty conhece.
#[derive(Clone, Copy, PartialEq)]
enum Ai {
    Claude,
    Gemini,
    Gpt,
}

/// O programa que está rodando num terminal.
struct Running {
    name: String,
    since: Instant,
    /// Já estava lá na olhada anterior: um `ls` não pisca na barra de baixo.
    steady: bool,
}

struct Slide {
    from: (f32, f32),
    to: (f32, f32),
    start: Instant,
}

impl Slide {
    /// Posição agora: começa rápido e freia no final.
    fn at(&self) -> (f32, f32) {
        let p =
            (self.start.elapsed().as_secs_f32() / slide_time().as_secs_f32().max(0.001)).min(1.0);
        let e = 1.0 - (1.0 - p).powi(3);
        let mix = |a: f32, b: f32| a + (b - a) * e;
        (mix(self.from.0, self.to.0), mix(self.from.1, self.to.1))
    }

    fn moving(&self) -> bool {
        self.start.elapsed() < slide_time() && self.from != self.to
    }
}

/// O que está aberto por cima dos tiles.
enum Overlay {
    None,
    Help(Entity<Keys>),
    /// A tela de início, no lugar dos tiles.
    Home(Entity<Welcome>),
    Menu(Entity<Menu>),
    Picker(Entity<Picker>),
    /// Busca de arquivos; o segundo campo para a leitura ao fechar.
    Files(Entity<Picker>, #[allow(dead_code)] Stop),
    /// Busca de texto; idem.
    Text(Entity<Picker>, #[allow(dead_code)] Stop),
}

struct Stop(Arc<AtomicBool>);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

fn latty_banner() -> Banner {
    let p = theme::palette();
    Banner {
        name: "LATTY",
        colors: (p.mauve, p.blue),
        about: concat!("terminal, IDE, Git e notas · v", env!("CARGO_PKG_VERSION")).into(),
        foot: "↑↓ e Enter escolhem · Esc vai para o terminal".into(),
    }
}

fn lacode_banner() -> Banner {
    let p = theme::palette();
    Banner {
        name: "LACODE",
        colors: (p.blue, p.teal),
        about: "Escolha um arquivo no explorador e aperte Enter".into(),
        foot: "".into(),
    }
}

/// As linhas da tela de início. `session`: há uma guardada para continuar.
fn home_rows(session: bool) -> Vec<Row> {
    let first =
        session.then(|| Row::new("r", "\u{f1da}", "Continuar de onde parei", RestoreSession));
    let rest = [
        Row::new("t", "\u{f120}", "Terminal", FocusTerminal),
        Row::new("e", "\u{f07b}", "lacode", ShowExplorer),
        Row::new("g", "\u{e702}", "lagit", ShowGit),
        Row::new("n", "\u{f249}", "lanotes", ShowNotes),
        Row::new("c", "\u{f06a9}", "Claude Code", OpenClaude),
        Row::new("k", "\u{f135}", "overkill", OpenOverkill),
        Row::new("u", "\u{f19d}", "Tutorial", Learn).apart(),
        Row::new("p", "\u{f0e7}", "Todos os comandos", Palette),
        Row::new(",", "\u{f013}", "Preferências", Preferences),
        // fora da lista, para ela ficar curta, mas quem já usava a letra não a perde
        Row::new("b", "", "Buscar arquivo", FindFile).hidden(),
        Row::new("m", "", "Gemini", OpenGemini).hidden(),
        Row::new("o", "", "GPT", OpenGpt).hidden(),
    ];
    first.into_iter().chain(rest).collect()
}

/// Na lacode o teclado começa no explorador: só atalhos que valem de qualquer tile.
fn lacode_rows() -> Vec<Row> {
    let key = |k: &str| full_key(k);
    vec![
        Row::new(key("P"), "\u{f002}", "Buscar arquivo", FindFile),
        Row::new(key("T"), "\u{f0f6}", "Buscar texto no projeto", FindText),
        Row::new(key("Enter"), "\u{f120}", "Terminal", NewTerminal),
        Row::new(key("G"), "\u{e702}", "lagit", ShowGit),
        Row::new(key("Shift C"), "\u{f06a9}", "Claude Code", OpenClaude),
        Row::new(key("K"), "\u{f11c}", "Menu de atalhos", ToggleHelp),
    ]
}

/// Tudo que dá para fazer, com o atalho. É a paleta de comandos e o menu de atalhos.
fn commands() -> Vec<(&'static str, &'static str, Box<dyn Action>)> {
    vec![
        ("Menu iniciar e aparência", ",", Box::new(ToggleMenu)),
        ("Buscar arquivo pelo nome", "P", Box::new(FindFile)),
        ("Buscar texto no projeto", "T", Box::new(FindText)),
        ("Todos os comandos", "Shift P", Box::new(Palette)),
        ("Atalhos do tile em uso", "J", Box::new(TileMenu)),
        ("Terminal ao lado", "Enter", Box::new(NewTerminal)),
        ("Terminal embaixo", "Shift Enter", Box::new(StackTerminal)),
        ("Claude Code", "Shift C", Box::new(OpenClaude)),
        ("Gemini", "Shift G", Box::new(OpenGemini)),
        ("GPT", "Shift O", Box::new(OpenGpt)),
        ("Overkill: janela só de agentes", "", Box::new(OpenOverkill)),
        ("Explorador de arquivos", "E", Box::new(ToggleExplorer)),
        ("Git", "G", Box::new(ToggleGit)),
        ("Notas", "N", Box::new(ToggleNotes)),
        ("Nota nova", "Shift N", Box::new(NewNote)),
        ("O que o Claude mudou", "R", Box::new(ReviewClaude)),
        ("Salvar", "S", Box::new(Save)),
        (
            "Buscar no arquivo ou terminal",
            "Shift F",
            Box::new(input::Search),
        ),
        ("Rodar o código", "F5", Box::new(Run)),
        ("Ler o Markdown formatado", "F5", Box::new(Run)),
        ("Sugestões", "Ctrl espaço", Box::new(input::ShowCompletions)),
        (
            "Explicar o nome no cursor",
            "F1",
            Box::new(input::ShowHover),
        ),
        (
            "Ir para a definição",
            "F12",
            Box::new(input::GoToDefinition),
        ),
        ("Onde isto é usado", "Shift F12", Box::new(References)),
        ("Voltar para onde estava", "B", Box::new(GoBack)),
        ("Renomear em todo o projeto", "F2", Box::new(input::Rename)),
        ("Como era antes", "F6", Box::new(ShowBefore)),
        ("Próxima mudança", "F7", Box::new(NextChange)),
        ("Mudança anterior", "Shift F7", Box::new(PreviousChange)),
        ("Próximo erro", "F8", Box::new(NextProblem)),
        ("Erro anterior", "Shift F8", Box::new(PreviousProblem)),
        (
            "Consertos sugeridos",
            ".",
            Box::new(input::ToggleCodeActions),
        ),
        ("Comentar a linha", "/", Box::new(input::ToggleComments)),
        ("Ir para o tile da esquerda", "←", Box::new(FocusLeft)),
        ("Ir para o tile da direita", "→", Box::new(FocusRight)),
        ("Ir para o tile de cima", "↑", Box::new(FocusUp)),
        ("Ir para o tile de baixo", "↓", Box::new(FocusDown)),
        (
            "Mover o tile para a esquerda",
            "Shift ←",
            Box::new(MoveLeft),
        ),
        (
            "Mover o tile para a direita",
            "Shift →",
            Box::new(MoveRight),
        ),
        ("Mover o tile para cima", "Shift ↑", Box::new(MoveUp)),
        ("Mover o tile para baixo", "Shift ↓", Box::new(MoveDown)),
        ("Aumentar o tile", "=", Box::new(Grow)),
        ("Diminuir o tile", "-", Box::new(Shrink)),
        ("Larguras padrão", "0", Box::new(ResetSizes)),
        ("Tela cheia", "F", Box::new(ToggleZoom)),
        ("Fechar tile", "W", Box::new(CloseTile)),
        ("Menu de atalhos", "K", Box::new(ToggleHelp)),
        ("Tutorial", "", Box::new(Learn)),
        ("Sair do latty", "Q", Box::new(Quit)),
    ]
}

/// Quase tudo é com a tecla principal; os F1..F12 e o Ctrl são sozinhos.
fn full_key(key: &str) -> String {
    if key.is_empty() {
        return String::new();
    }
    let last = key.rsplit(' ').next().unwrap_or(key);
    let alone = key.starts_with("Ctrl")
        || last
            .strip_prefix('F')
            .is_some_and(|n| n.parse::<u8>().is_ok());
    if alone {
        key.into()
    } else {
        format!("{} {key}", config::key_name())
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
    gemini: Option<TileId>,
    gpt: Option<TileId>,
    git: Option<TileId>,
    /// O lagit já deu as boas-vindas nesta janela.
    git_seen: bool,
    notes: Option<TileId>,
    /// As notas, mesmo com o tile fechado: ao voltar, é a mesma nota, no mesmo lugar.
    notes_view: Option<Entity<NotesView>>,
    /// O tile que mostra o programa rodando, e de onde ele foi chamado.
    runner: Option<(TileId, TileId)>,
    /// Lugares de onde se pulou para uma definição.
    trail: Vec<Jump>,
    /// O Shift está segurado: no editor, as letras andam.
    shift: bool,
    /// A tecla de abrir links está segurada.
    links: bool,
    overlay: Overlay,
    tutorial: Option<Tutorial>,
    /// O que roda em cada terminal, e desde quando.
    running: HashMap<TileId, Running>,
    /// Tiles que chamaram a pessoa, e ela ainda não foi ver.
    calls: HashSet<TileId>,
    notice: Option<SharedString>,
    notice_n: usize,
    /// Pasta em uso e o que o git diz dela (`None` = não é um repositório).
    git_info: Option<(PathBuf, Option<Status>)>,
    git_reading: bool,
    /// A sessão de antes de abrir, para continuar dela.
    last: Option<Session>,
    /// O que já está guardado desta.
    remembered: Session,
}

/// Põe na janela a transparência e o desfoque das preferências.
pub fn set_background(window: &mut Window) {
    let how = theme::background();
    #[cfg(target_os = "macos")]
    let how = {
        use gpui::WindowBackgroundAppearance::{Blurred, Transparent};
        let amount = if how == Blurred {
            config::get().desfoque
        } else {
            0.0
        };
        // o desfoque do gpui tem uma força só; fica de reserva, se o do Mac falhar
        match crate::mac::blur(window, amount) {
            true if how == Blurred => Transparent,
            _ => how,
        }
    };
    window.set_background_appearance(how);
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
            gemini: None,
            gpt: None,
            git: None,
            notes: None,
            notes_view: None,
            git_seen: false,
            runner: None,
            trail: Vec::new(),
            shift: false,
            links: false,
            overlay: Overlay::None,
            tutorial: None,
            running: HashMap::new(),
            calls: HashSet::new(),
            notice: None,
            notice_n: 0,
            git_info: None,
            git_reading: false,
            last: cx
                .try_global::<SessionFile>()
                .and_then(|f| Session::read(&f.0)),
            remembered: Session::default(),
        };
        // o tutorial avança quando a pessoa faz o que ele pede, seja como for
        cx.observe_self(|this, cx| {
            let now = this.seen_now();
            if this.tutorial.as_mut().is_some_and(|t| t.look(&now)) {
                cx.notify();
            }
        })
        .detach();
        let weak = cx.weak_entity();
        cx.intercept_keystrokes(move |e, window, cx| {
            let ours = weak.update(cx, |this, cx| this.intercept(&e.keystroke, window, cx));
            if ours.unwrap_or(false) {
                cx.stop_propagation();
            }
        })
        .detach();
        // quem solta a tecla em outro programa não avisa aqui
        cx.observe_window_activation(window, |this, window, cx| {
            this.shift = false;
            this.seen(window, cx);
            cx.notify();
        })
        .detach();
        // clicar no aviso traz a janela e vai ao tile que chamou
        let (weak, handle) = (cx.weak_entity(), window.window_handle());
        cx.on_system_notification_response(move |answer, cx| {
            handle
                .update(cx, |_, window, cx| {
                    weak.update(cx, |this, cx| this.answer(&answer.tag, window, cx))
                })
                .ok();
        });
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this.update_in(cx, |this, w, cx| this.watch(w, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        // acompanha o `cd` do terminal e o que o Claude muda nos arquivos
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let alive = this.update_in(cx, |this, window, cx| {
                    this.remember(cx);
                    if window.is_window_active() {
                        this.read_git(cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        match start {
            Start::Terminal => {
                this.new_terminal(None, false, window, cx);
                if config::get().menu_ao_abrir && !this.strip.is_empty() {
                    this.open_home(window, cx);
                }
            }
            Start::Folder => {
                this.toggle_explorer(window, cx);
                this.welcome_code(window, cx);
            }
            Start::Git => this.open_git(this.root.clone(), window, cx),
            Start::Notes => this.toggle_notes(window, cx),
            Start::File(path) => {
                this.toggle_explorer(window, cx);
                this.open_file(path, None, window, cx);
            }
        }
        if let Some(problem) = config::problem() {
            this.say(problem, cx);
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

    /// Leva o teclado para o tile focado, fechando o que estiver por cima.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay = Overlay::None;
        // as boas-vindas da lacode saem quando algo mais novo abre (os números só crescem)
        if let Some(welcome) = self.welcome_tile()
            && self
                .tiles
                .keys()
                .any(|id| *id > welcome && self.explorer != Some(*id))
        {
            return self.remove(welcome, window, cx);
        }
        if let Some(tile) = self.strip.focused().and_then(|id| self.tiles.get(&id)) {
            tile.focus_handle(cx).focus(window, cx);
        }
        self.seen(window, cx);
        self.read_git(cx);
        cx.notify();
    }

    /// Nome do aviso no sistema. Com o processo, porque pode haver dois lattys abertos.
    fn tag(id: TileId) -> String {
        format!("latty-{}-{id}", std::process::id())
    }

    /// Vê se algum comando demorado terminou.
    fn watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let terminals: Vec<_> = self
            .tiles
            .iter()
            .filter_map(|(id, tile)| match tile {
                Tile::Terminal(t) => Some((*id, t.read(cx).program())),
                _ => None,
            })
            .collect();
        let mut changed = false;
        for (id, program) in terminals {
            match program {
                // o nome pode mudar no meio (`make` chama outros): o tempo continua
                Some(name) => {
                    let old = self.running.get(&id);
                    let since = old.map_or(now, |r| r.since);
                    let steady = old.is_some_and(|r| r.name == name);
                    let new = Running {
                        name,
                        since,
                        steady,
                    };
                    changed |= old.is_none_or(|r| r.name != new.name || r.steady != steady);
                    self.running.insert(id, new);
                }
                None => {
                    let Some(Running { name, since, .. }) = self.running.remove(&id) else {
                        continue;
                    };
                    changed = true;
                    let time = now - since;
                    if time >= alerts::LONG {
                        let text = format!("{name} terminou em {}", alerts::took(time));
                        self.call(id, text, window, cx);
                    }
                }
            }
        }
        // a barra de baixo diz o que está rodando
        if changed {
            cx.notify();
        }
    }

    /// A IA de um terminal: a que o latty abriu nele, ou a que a pessoa chamou à mão.
    fn ai(&self, id: TileId) -> Option<Ai> {
        for (slot, ai) in [
            (self.claude, Ai::Claude),
            (self.gemini, Ai::Gemini),
            (self.gpt, Ai::Gpt),
        ] {
            if slot == Some(id) {
                return Some(ai);
            }
        }
        match self.running.get(&id)?.name.as_str() {
            "claude" => Some(Ai::Claude),
            "agy" | "gemini" => Some(Ai::Gemini),
            "codex" => Some(Ai::Gpt),
            _ => None,
        }
    }

    /// Um programa tocou o sino.
    fn bell(&mut self, id: TileId, window: &mut Window, cx: &mut Context<Self>) {
        let text = if let Some(ai) = self.ai(id) {
            match ai {
                Ai::Claude => "O Claude espera você".into(),
                Ai::Gemini => "O Gemini espera você".into(),
                Ai::Gpt => "O GPT espera você".into(),
            }
        } else if self.runner.is_some_and(|(run, _)| run == id) {
            "O programa terminou".into()
        } else {
            format!("{} chamou você", self.title(id, cx).1)
        };
        self.call(id, text, window, cx);
    }

    /// Chama a pessoa, a não ser que ela já esteja olhando. Com o latty na frente,
    /// basta a marca na barra; fora dele, vai um aviso do sistema.
    fn call(&mut self, id: TileId, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let here = window.is_window_active();
        if !config::get().avisos || (here && self.strip.focused() == Some(id)) {
            return;
        }
        // já chamou, e ninguém foi ver: não insiste
        if !self.calls.insert(id) {
            return;
        }
        if here {
            return self.say(text, cx);
        }
        cx.show_system_notification(SystemNotification {
            tag: Self::tag(id).into(),
            title: text.into(),
            body: self.title(id, cx).1,
            actions: Vec::new(),
        });
        cx.notify();
    }

    /// A pessoa está vendo o tile em uso: o chamado dele acabou.
    fn seen(&mut self, window: &Window, cx: &mut Context<Self>) {
        if window.is_window_active()
            && let Some(id) = self.strip.focused()
        {
            self.forget_call(id, cx);
        }
    }

    fn forget_call(&mut self, id: TileId, cx: &mut Context<Self>) {
        if self.calls.remove(&id) {
            cx.dismiss_system_notification(&Self::tag(id)).detach();
        }
    }

    fn answer(&mut self, tag: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.tiles.keys().copied().find(|id| Self::tag(*id) == tag) else {
            return;
        };
        cx.activate(true);
        window.activate_window();
        self.forget_call(id, cx);
        self.strip.focus_id(id);
        self.sync(window, cx);
    }

    /// Atende os pedidos dos comandos `lacode`, `lagit` e `lanotes`.
    pub fn listen(
        &mut self,
        mut asked: UnboundedReceiver<Asked>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            while let Some(what) = asked.next().await {
                let alive = this.update_in(cx, |this, window, cx| match what {
                    Asked::Git(folder) => this.open_git(folder, window, cx),
                    Asked::Notes => this.show_notes(true, window, cx),
                    Asked::Open(path) if path.is_dir() => this.open_folder(&path, window, cx),
                    Asked::Open(path) => this.open_file(path, None, window, cx),
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Mostra a pasta no explorador e leva o teclado para ele.
    fn open_folder(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let open = self
            .explorer
            .and_then(|id| Some((id, self.tiles.get(&id)?)));
        if let Some((id, Tile::Explorer(e))) = open {
            e.update(cx, |e, cx| e.set_project(folder.to_path_buf(), cx));
            self.strip.focus_id(id);
            return self.welcome_code(window, cx);
        }
        self.on_explorer(&ExplorerEvent::Root(folder.to_path_buf()), cx);
        self.toggle_explorer(window, cx);
        self.welcome_code(window, cx);
    }

    fn welcome_tile(&self) -> Option<TileId> {
        let mut all = self.tiles.iter();
        all.find_map(|(id, t)| matches!(t, Tile::Welcome(_)).then_some(*id))
    }

    /// Sem nenhum arquivo aberto, a lacode se apresenta no lugar dele. O teclado
    /// fica no explorador.
    fn welcome_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let busy = |t: &Tile| matches!(t, Tile::Editor(_) | Tile::Notebook(_) | Tile::Welcome(_));
        if config::get().menu_ao_abrir && !self.tiles.values().any(busy) {
            let view = cx.new(|cx| Welcome::new(lacode_banner, lacode_rows(), cx));
            cx.subscribe_in(&view, window, |_, _, e: &WelcomeEvent, window, cx| {
                if let WelcomeEvent::Run(action) = e {
                    window.dispatch_action(action.boxed_clone(), cx);
                }
            })
            .detach();
            let id = self.add(Tile::Welcome(view));
            self.strip
                .insert(id, self.explorer, config::get().largura_editor, true);
            if let Some(explorer) = self.explorer {
                self.strip.focus_id(explorer);
            }
        }
        self.sync(window, cx);
    }

    fn toggle_explorer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.explorer {
            Some(id) if self.strip.focused() == Some(id) => return self.remove(id, window, cx),
            Some(id) => self.strip.focus_id(id),
            None => {
                let root = self.root.clone();
                let view = cx.new(|cx| Explorer::new(root, cx));
                cx.subscribe_in(&view, window, |this, _, e: &OpenFile, window, cx| {
                    this.open_file(e.0.clone(), e.1, window, cx)
                })
                .detach();
                cx.subscribe(&view, |this, _, e: &ExplorerEvent, cx| {
                    this.on_explorer(e, cx)
                })
                .detach();
                let id = self.add(Tile::Explorer(view));
                self.explorer = Some(id);
                self.strip
                    .insert(id, None, config::get().largura_explorador, false);
            }
        }
        self.sync(window, cx);
    }

    fn on_explorer(&mut self, e: &ExplorerEvent, cx: &mut Context<Self>) {
        match e {
            ExplorerEvent::Error(text) => self.say(text.clone(), cx),
            ExplorerEvent::Root(root) => {
                self.root = root.clone();
                if let Some(Tile::Git(g)) = self.git.and_then(|id| self.tiles.get(&id)) {
                    g.update(cx, |g, cx| g.set_dir(root.clone(), cx));
                }
            }
            // arquivos abertos (ou dentro da pasta renomeada) seguem o nome novo
            ExplorerEvent::Renamed(old, new) => {
                for tile in self.tiles.values() {
                    let Some(path) = tile.file(cx).map(|f| f.path) else {
                        continue;
                    };
                    if let Ok(rest) = path.strip_prefix(old) {
                        let path = if rest.as_os_str().is_empty() {
                            new.clone()
                        } else {
                            new.join(rest)
                        };
                        match tile {
                            Tile::Editor(e) => e.update(cx, |e, cx| e.set_path(path, cx)),
                            Tile::Notebook(n) => n.update(cx, |n, cx| n.set_path(path, cx)),
                            _ => {}
                        }
                    }
                }
            }
        }
        cx.notify();
    }

    /// Pasta do que está em uso: a do shell, a do arquivo ou a do projeto.
    fn folder(&self, cx: &App) -> PathBuf {
        let found = match self.strip.focused().and_then(|id| self.tiles.get(&id)) {
            Some(Tile::Terminal(t)) => t.read(cx).folder(),
            Some(
                tile @ (Tile::Editor(_)
                | Tile::Notebook(_)
                | Tile::Pdf(_)
                | Tile::Picture(_)
                | Tile::Table(_)
                | Tile::Sql(_)),
            ) => tile
                .file(cx)
                .and_then(|f| f.path.parent().map(PathBuf::from)),
            Some(Tile::Git(g)) => Some(g.read(cx).dir().to_path_buf()),
            _ => None,
        };
        found.unwrap_or_else(|| self.root.clone())
    }

    /// Atualiza as informações do git na barra de baixo, em segundo plano.
    fn read_git(&mut self, cx: &mut Context<Self>) {
        if self.git_reading {
            return;
        }
        self.git_reading = true;
        let folder = self.folder(cx);
        let dir = folder.clone();
        let read = cx
            .background_executor()
            .spawn(async move { lagit::git::status(&dir).ok() });
        cx.spawn(async move |this, cx| {
            let status = read.await;
            this.update(cx, |this, cx| {
                this.git_reading = false;
                let moved = this.folder(cx) != folder;
                let new = Some((folder, status));
                if this.git_info != new {
                    this.git_info = new;
                    cx.notify();
                }
                // mudou de lugar enquanto líamos
                if moved {
                    this.read_git(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Repositório que o tile de Git deve mostrar: o da pasta em uso, ou o do
    /// projeto se ela não for um.
    fn git_folder(&self, cx: &App) -> PathBuf {
        let folder = self.folder(cx);
        match &self.git_info {
            Some((dir, Some(_))) if *dir == folder => folder,
            _ => self.root.clone(),
        }
    }

    fn toggle_git(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.git {
            Some(id) if self.strip.focused() == Some(id) => self.remove(id, window, cx),
            _ => self.open_git(self.git_folder(cx), window, cx),
        }
    }

    /// O que o Claude mudou desde o último pedido, no repositório em que ele mexeu.
    fn review_claude(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let (Some(id), Some(Tile::Git(g))) =
            (self.git, self.git.and_then(|g| self.tiles.get(&g)))
            && self.strip.focused() == Some(id)
            && g.read(cx).on_claude()
        {
            return self.remove(id, window, cx);
        }
        let here = self.git_folder(cx);
        let state = cx.try_global::<review::Folder>().map(|f| f.0.clone());
        let found = cx.background_spawn({
            let here = here.clone();
            async move { review::latest(&state?, &here) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let folder = found.await.unwrap_or(here);
            this.update_in(cx, |this, window, cx| {
                this.open_git(folder, window, cx);
                if let Some(Tile::Git(g)) = this.git.and_then(|id| this.tiles.get(&id)) {
                    g.update(cx, |g, cx| g.show_claude(cx));
                }
            })
            .ok();
        })
        .detach();
    }

    fn open_git(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        match self.git {
            Some(id) => {
                if let Some(Tile::Git(g)) = self.tiles.get(&id) {
                    g.update(cx, |g, cx| g.set_dir(folder, cx));
                }
                self.strip.focus_id(id);
            }
            None => {
                let view = cx.new(|cx| GitView::new(folder, window, cx));
                cx.subscribe_in(&view, window, |this, _, e: &OpenFile, window, cx| {
                    this.open_file(e.0.clone(), e.1, window, cx)
                })
                .detach();
                cx.subscribe(&view, |this, _, _: &Worked, cx| this.read_git(cx))
                    .detach();
                if config::get().menu_ao_abrir && !std::mem::replace(&mut self.git_seen, true) {
                    view.update(cx, |g, cx| g.set_welcome(true, cx));
                }
                let id = self.add(Tile::Git(view));
                self.git = Some(id);
                self.strip
                    .insert(id, self.strip.focused(), config::get().largura_git, false);
            }
        }
        self.sync(window, cx);
    }

    /// Mostra as notas, leva o teclado até elas ou, se já estiver lá, esconde.
    fn toggle_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.notes {
            Some(id) if self.strip.focused() == Some(id) => self.remove(id, window, cx),
            _ => self.show_notes(true, window, cx),
        }
    }

    /// `welcome`: pode dar as boas-vindas, se for a primeira vez.
    fn show_notes(&mut self, welcome: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.notes {
            self.strip.focus_id(id);
            return self.sync(window, cx);
        }
        let view = match &self.notes_view {
            Some(view) => view.clone(),
            None => {
                let view = cx.new(|cx| NotesView::new(window, cx));
                cx.subscribe(&view, |_, _, _: &lanotes::view::Changed, cx| cx.notify())
                    .detach();
                cx.subscribe(&view, |this, _, say: &lanotes::view::Say, cx| {
                    this.say(say.0.clone(), cx)
                })
                .detach();
                if welcome && config::get().menu_ao_abrir {
                    view.update(cx, |n, cx| n.set_welcome(true, cx));
                }
                self.notes_view = Some(view.clone());
                view
            }
        };
        let id = self.add(Tile::Notes(view));
        self.notes = Some(id);
        self.strip
            .insert(id, self.strip.focused(), config::get().largura_notas, false);
        self.sync(window, cx);
    }

    /// Uma nota nova, pronta para escrever, de qualquer lugar.
    fn new_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_notes(false, window, cx);
        if let Some(view) = self.notes_view.clone() {
            view.update(cx, |n, cx| n.new_note(window, cx));
        }
    }

    /// Cada arquivo tem o seu tile. Se já estiver aberto, só leva o foco.
    fn open_file(
        &mut self,
        path: PathBuf,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = path.canonicalize().unwrap_or(path);
        // com a linha certa pedida, é o texto que interessa
        if picture::is(&path) && path.is_file() && (line.is_none() || !picture::is_text(&path)) {
            return self.open_picture(path, window, cx);
        }
        if ladata::is(&path) && path.is_file() && (line.is_none() || !ladata::is_text(&path)) {
            return self.open_table(path, window, cx);
        }
        if ladata::console::is(&path) && line.is_none() {
            return self.open_sql(path, None, window, cx);
        }
        self.open_text(path, line, window, cx);
    }

    /// Mostra uma imagem.
    fn open_picture(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let already = self.tiles.iter().find_map(|(id, t)| match t {
            Tile::Picture(v) => (v.read(cx).path() == path).then_some(*id),
            _ => None,
        });
        if let Some(id) = already {
            self.strip.focus_id(id);
            return self.sync(window, cx);
        }
        let view = PictureView::open(path, cx);
        // o nome e a barra de baixo mudam ao passar para outra
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&view, |this, _, say: &lapdf::view::Say, cx| {
            this.say(say.0.clone(), cx)
        })
        .detach();
        cx.subscribe_in(
            &view,
            window,
            |this, _, e: &lapdf::picture_view::OpenText, window, cx| {
                this.open_text(e.0.clone(), None, window, cx)
            },
        )
        .detach();
        self.show_file(Tile::Picture(view), window, cx);
    }

    pub fn focused_sql(&self) -> Option<Entity<SqlView>> {
        match self.tiles.get(&self.strip.focused()?)? {
            Tile::Sql(v) => Some(v.clone()),
            _ => None,
        }
    }

    /// Mostra um CSV, Excel, Parquet ou banco como tabela.
    fn open_table(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let already = self.tiles.iter().find_map(|(id, t)| match t {
            Tile::Table(t) => (t.read(cx).path() == path).then_some(*id),
            _ => None,
        });
        if let Some(id) = already {
            self.strip.focus_id(id);
            return self.sync(window, cx);
        }
        let view = DataView::open(path, cx);
        // a barra de baixo diz em que linha está
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(
            &view,
            window,
            |this, _, e: &ladata::view::OpenText, window, cx| {
                this.open_text(e.0.clone(), None, window, cx)
            },
        )
        .detach();
        cx.subscribe_in(
            &view,
            window,
            |this, view, e: &ladata::view::OpenSql, window, cx| {
                let path = view.read(cx).path().to_path_buf();
                let sql = ladata::console::beside(&path);
                let from = ladata::console::From {
                    path,
                    sheet: e.sheet,
                    table: e.table.clone(),
                };
                this.open_sql(sql, Some(from), window, cx);
            },
        )
        .detach();
        self.show_file(Tile::Table(view), window, cx);
    }

    /// Abre um arquivo de comandos SQL. `from`: a tabela de onde a pessoa veio.
    fn open_sql(
        &mut self,
        path: PathBuf,
        from: Option<ladata::console::From>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let already = self.tiles.iter().find_map(|(id, t)| match t {
            Tile::Sql(v) => (v.read(cx).path() == path).then_some(*id),
            _ => None,
        });
        if let Some(id) = already {
            self.strip.focus_id(id);
            return self.sync(window, cx);
        }
        match SqlView::open(path.clone(), from, window, cx) {
            Ok(view) => {
                cx.observe(&view, |_, _, cx| cx.notify()).detach();
                self.show_file(Tile::Sql(view), window, cx);
            }
            Err(e) => {
                let name = path.file_name().unwrap_or_default().display();
                self.say(format!("Não abri {name}: {e}"), cx);
            }
        }
    }

    /// Abre no tile de cada tipo de arquivo; o que não tem um vai para o editor.
    fn open_text(
        &mut self,
        path: PathBuf,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let already = self.tiles.iter().find_map(|(id, t)| {
            let shown = matches!(t, Tile::Picture(_) | Tile::Table(_) | Tile::Sql(_));
            let same = !shown && t.file(cx).is_some_and(|f| f.path == path);
            same.then_some(*id)
        });
        if let Some(id) = already {
            self.strip.focus_id(id);
            if let (Some(line), Some(Tile::Editor(e))) = (line, self.tiles.get(&id)) {
                e.update(cx, |e, cx| e.go_to(line, window, cx));
            }
            return self.sync(window, cx);
        }
        if lapdf::is(&path) && path.is_file() {
            let view = PdfView::open(path, cx);
            // a barra de baixo diz em que página está
            cx.observe(&view, |_, _, cx| cx.notify()).detach();
            cx.subscribe(&view, |this, _, say: &lapdf::view::Say, cx| {
                this.say(say.0.clone(), cx)
            })
            .detach();
            return self.show_file(Tile::Pdf(view), window, cx);
        }
        if Notebook::is(&path) {
            match Notebook::open(path.clone(), window, cx) {
                Ok(view) => {
                    cx.subscribe(&view, |_, _, _: &Changed, cx| cx.notify())
                        .detach();
                    cx.subscribe(&view, |this, _, say: &Say, cx| this.say(say.0.clone(), cx))
                        .detach();
                    return self.show_file(Tile::Notebook(view), window, cx);
                }
                // com defeito: abre como texto, para dar para consertar
                Err(e) => self.say(format!("Abri como texto: {e}"), cx),
            }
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
        cx.subscribe(&view, |this, _, say: &Say, cx| this.say(say.0.clone(), cx))
            .detach();
        cx.subscribe_in(&view, window, |this, view, to: &Jump, window, cx| {
            let from = view.read(cx).here(cx);
            this.jump(from, to, window, cx);
        })
        .detach();
        cx.subscribe_in(&view, window, |this, view, to: &Follow, window, cx| {
            this.trail.push(view.read(cx).here(cx));
            this.open_file(to.0.clone(), None, window, cx);
            // quem estava lendo continua lendo
            if let Some((_, e)) = this.editor()
                && e.read(cx).can_read(cx)
                && !e.read(cx).reading()
            {
                e.update(cx, |e, cx| e.toggle_reading(window, cx));
            }
        })
        .detach();
        cx.subscribe_in(&view, window, |this, view, found: &Found, window, cx| {
            let from = view.read(cx).here(cx);
            this.show_found(from, &found.0, window, cx);
        })
        .detach();
        if let Some(line) = line {
            view.update(cx, |e, cx| e.go_to(line, window, cx));
        }
        self.show_file(Tile::Editor(view), window, cx);
    }

    /// Põe um arquivo recém-aberto na fita.
    fn show_file(&mut self, tile: Tile, window: &mut Window, cx: &mut Context<Self>) {
        // à direita do último editor, ou do explorador se for o primeiro
        let last_editor = self
            .strip
            .ids()
            .filter(|id| {
                matches!(
                    self.tiles.get(id),
                    Some(
                        Tile::Editor(_)
                            | Tile::Notebook(_)
                            | Tile::Pdf(_)
                            | Tile::Picture(_)
                            | Tile::Table(_)
                            | Tile::Sql(_)
                    )
                )
            })
            .last();
        let after = last_editor.or(self.explorer).or(self.strip.focused());
        let id = self.add(tile);
        self.strip
            .insert(id, after, config::get().largura_editor, true);
        self.sync(window, cx);
    }

    /// Vai para um lugar, guardando de onde saiu.
    fn jump(&mut self, from: Jump, to: &Jump, window: &mut Window, cx: &mut Context<Self>) {
        self.trail.push(from);
        if self.trail.len() > 100 {
            self.trail.remove(0);
        }
        self.show_place(to, window, cx);
    }

    fn show_place(&mut self, to: &Jump, window: &mut Window, cx: &mut Context<Self>) {
        let path = to.path.canonicalize().unwrap_or(to.path.clone());
        self.open_file(path.clone(), None, window, cx);
        if let Some(Tile::Editor(e)) = self.strip.focused().and_then(|id| self.tiles.get(&id)) {
            let e = e.clone();
            if e.read(cx).path() == path {
                e.update(cx, |e, cx| e.go_to_column(to.line, to.column, window, cx));
            }
        }
    }

    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.trail.pop() {
            Some(place) => self.show_place(&place, window, cx),
            None => self.say("Não há para onde voltar.", cx),
        }
    }

    /// Lista dos lugares em que um nome é usado.
    fn show_found(
        &mut self,
        from: Jump,
        found: &[(Jump, String)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = found
            .iter()
            .map(|(at, text)| {
                let path = at.path.strip_prefix(&self.root).unwrap_or(&at.path);
                Item::new(text.clone(), format!("{}:{}", path.display(), at.line + 1))
            })
            .collect();
        let title = match found.len() {
            1 => "1 uso".to_string(),
            n => format!("{n} usos"),
        };
        let picker = Picker::open(title, items, "Nada assim.", window, cx);
        let places: Vec<Jump> = found.iter().map(|(at, _)| at.clone()).collect();
        cx.subscribe_in(
            &picker,
            window,
            move |this, _, e: &PickerEvent, window, cx| {
                let to = match e {
                    PickerEvent::Moved(_) | PickerEvent::Query(_) => return,
                    PickerEvent::Picked(i) => places.get(*i).cloned(),
                    PickerEvent::Canceled => None,
                };
                this.sync(window, cx);
                if let Some(to) = to {
                    this.jump(from.clone(), &to, window, cx);
                }
            },
        )
        .detach();
        self.overlay = Overlay::Picker(picker);
        cx.notify();
    }

    fn editor(&self) -> Option<(TileId, Entity<FileEditor>)> {
        let id = self.strip.focused()?;
        match self.tiles.get(&id)? {
            Tile::Editor(e) => Some((id, e.clone())),
            _ => None,
        }
    }

    fn notebook(&self) -> Option<Entity<Notebook>> {
        match self.tiles.get(&self.strip.focused()?)? {
            Tile::Notebook(n) => Some(n.clone()),
            _ => None,
        }
    }

    /// Salva e roda o arquivo aberto, num terminal ao lado.
    fn run(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.notebook().is_some() {
            return window.dispatch_action(Box::new(notebook::RunAll), cx);
        }
        if self.focused_sql().is_some() {
            return window.dispatch_action(Box::new(ladata::console::Run), cx);
        }
        let Some((id, editor)) = self.editor() else {
            return self.say("Abra um arquivo de código para rodar.", cx);
        };
        if editor.read(cx).can_read(cx) {
            return editor.update(cx, |e, cx| e.toggle_reading(window, cx));
        }
        let e = editor.read(cx);
        let (path, dirty) = (e.path().to_path_buf(), e.dirty());
        let Some(run) = run::command(&path, language(&path)) else {
            return self.say(format!("Não sei rodar {}.", e.name()), cx);
        };
        if dirty {
            if e.changed_on_disk() {
                return self.say("O arquivo mudou no disco. Salve antes de rodar.", cx);
            }
            self.write(id, false, window, cx);
            if editor.read(cx).dirty() {
                return;
            }
        }
        if let Some((old, _)) = self.runner.take() {
            self.remove(old, window, cx);
        }
        // `trap`: o Ctrl+C para o programa, mas a tela continua para ler
        let script = format!(
            "trap : INT\nprintf '\\033[2m%s\\033[0m\\n\\n' {}\n{}\ncode=$?\n\
             if [ $code = 0 ]; then printf '\\n\\033[32mterminou\\033[0m'\n\
             else printf '\\n\\033[31mterminou com erro (%s)\\033[0m' $code; fi\n\
             printf ' · Enter fecha \\a'\nread -r _\n",
            run::quote(&run.command),
            run.command
        );
        let command = format!("/bin/sh -c {}", run::quote(&script));
        let session = match terminal::spawn(Some(&command), run.folder) {
            Ok(session) => session,
            Err(e) => return self.say(format!("Não consegui rodar: {e}"), cx),
        };
        let new = self.add_terminal("rodar".into(), session, false, window, cx);
        self.runner = Some((new, id));
        cx.notify();
    }

    /// Põe um terminal na fita e leva o teclado até ele.
    fn add_terminal(
        &mut self,
        title: String,
        session: terminal::Session,
        stack: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> TileId {
        let view = cx.new(|cx| Terminal::new(title, session, cx));
        let id = self.add(Tile::Terminal(view.clone()));
        cx.subscribe_in(&view, window, move |this, _, e, window, cx| match e {
            TerminalEvent::TitleChanged => cx.notify(),
            TerminalEvent::Open(path, line) => this.open_file(path.clone(), *line, window, cx),
            TerminalEvent::Bell => this.bell(id, window, cx),
            TerminalEvent::Exited => this.remove(id, window, cx),
        })
        .detach();
        let width = config::get().largura_terminal;
        if stack {
            self.strip.stack(id, width);
        } else {
            self.strip.insert(id, self.strip.focused(), width, false);
        }
        self.sync(window, cx);
        id
    }

    pub(crate) fn new_terminal(
        &mut self,
        command: Option<&str>,
        stack: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TileId> {
        // abre onde a pessoa está
        let folder = self.folder(cx);
        self.terminal_in(folder, command, stack, window, cx)
    }

    /// Se a pasta não existir mais, abre na do projeto.
    fn terminal_in(
        &mut self,
        folder: PathBuf,
        command: Option<&str>,
        stack: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TileId> {
        let title = command.map_or_else(
            || {
                self.terminals += 1;
                format!("terminal {}", self.terminals)
            },
            str::to_string,
        );
        let folder = Some(folder).filter(|f| f.is_dir());
        let folder = folder.unwrap_or_else(|| self.root.clone());
        // só o programa de verdade guarda os pedidos, e só ele sabe responder
        let latty = cx.try_global::<review::Folder>();
        let latty = latty.and_then(|_| std::env::current_exe().ok());
        let bell = config::get().avisos;
        let command = command.map(|c| alerts::with_hooks(c, bell, latty.as_deref(), None));
        // liga o shell antes de mexer na fita: se ele falhar, nada muda na tela
        let session = match terminal::spawn(command.as_deref(), folder) {
            Ok(session) => session,
            Err(e) => {
                self.say(format!("Não consegui abrir o terminal: {e}"), cx);
                return None;
            }
        };
        Some(self.add_terminal(title, session, stack, window, cx))
    }

    /// O que está aberto agora, para guardar.
    fn session(&self, cx: &App) -> Session {
        let saved = |id: &TileId| {
            let folder = |t: &Entity<Terminal>| t.read(cx).folder().unwrap_or(self.root.clone());
            Some(match self.tiles.get(id)? {
                // o programa que estava rodando não volta
                _ if self.runner.is_some_and(|(run, _)| run == *id) => return None,
                Tile::Explorer(_) => Saved::Explorer,
                Tile::Git(g) => Saved::Git(g.read(cx).dir().into()),
                Tile::Notes(_) => Saved::Notes,
                Tile::Terminal(t) if self.claude == Some(*id) => Saved::Claude(folder(t)),
                Tile::Terminal(t) if self.gemini == Some(*id) => Saved::Gemini(folder(t)),
                Tile::Terminal(t) if self.gpt == Some(*id) => Saved::Gpt(folder(t)),
                Tile::Terminal(t) => Saved::Terminal(folder(t)),
                tile => Saved::File(tile.file(cx)?.path),
            })
        };
        let mut session = Session {
            root: self.root.clone(),
            ..Default::default()
        };
        for (ids, (width, sized)) in self.strip.columns().zip(self.strip.widths()) {
            let mut tiles = Vec::new();
            for id in ids {
                let Some(tile) = saved(id) else { continue };
                if self.strip.focused() == Some(*id) {
                    session.focus = (session.columns.len(), tiles.len());
                }
                tiles.push(tile);
            }
            if !tiles.is_empty() {
                session.columns.push(session::Column {
                    tiles,
                    width,
                    sized,
                });
            }
        }
        session
    }

    /// Guarda o que está aberto, se mudou. Se não der, tenta de novo na próxima vez.
    fn remember(&mut self, cx: &App) {
        let Some(SessionFile(file)) = cx.try_global::<SessionFile>() else {
            return;
        };
        let now = self.session(cx);
        if !now.trivial() && now != self.remembered && now.write(file).is_ok() {
            self.remembered = now;
        }
    }

    /// Abre um tile guardado. `None`: não deu (o motivo já foi dito).
    fn reopen(
        &mut self,
        tile: Saved,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TileId> {
        match tile {
            Saved::Explorer => {
                self.toggle_explorer(window, cx);
                self.explorer
            }
            Saved::Git(dir) => {
                self.toggle_git(window, cx);
                let id = self.git?;
                if let Some(Tile::Git(g)) = self.tiles.get(&id)
                    && dir.is_dir()
                {
                    g.update(cx, |g, cx| g.set_dir(dir, cx));
                }
                Some(id)
            }
            Saved::Notes => {
                self.show_notes(false, window, cx);
                self.notes
            }
            Saved::Terminal(dir) => self.terminal_in(dir, None, false, window, cx),
            Saved::Claude(dir) => {
                let mut command = config::get().claude.clone();
                let home = std::env::home_dir().unwrap_or_default();
                if command.starts_with("claude") && session::has_conversation(&home, &dir) {
                    command += " --continue";
                }
                self.claude = self.terminal_in(dir, Some(&command), false, window, cx);
                self.claude
            }
            Saved::Gemini(dir) => {
                let command = config::get().gemini.clone();
                self.gemini = self.terminal_in(dir, Some(&command), false, window, cx);
                self.gemini
            }
            Saved::Gpt(dir) => {
                let command = config::get().gpt.clone();
                self.gpt = self.terminal_in(dir, Some(&command), false, window, cx);
                self.gpt
            }
            Saved::File(path) => {
                let next = self.next_id;
                self.open_file(path, None, window, cx);
                (self.next_id > next).then_some(next)
            }
        }
    }

    /// Abre de novo o que estava aberto da última vez.
    fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(last) = self.last.take() else {
            return self.say("Não há sessão guardada.", cx);
        };
        // o que o latty abriu sozinho sai no final, a menos que já tenha sido usado
        let fresh = |id: &TileId| match self.tiles.get(id) {
            Some(Tile::Terminal(t)) => !t.read(cx).used(),
            Some(Tile::Explorer(_) | Tile::Welcome(_)) => true,
            _ => false,
        };
        let old: Vec<_> = self.strip.ids().filter(fresh).collect();
        self.explorer = None;
        self.terminals = 0;
        if last.root.is_dir() {
            self.root = last.root.clone();
        }
        let mut missing = 0;
        let mut columns = Vec::new();
        let mut focus = None;
        for (c, column) in last.columns.into_iter().enumerate() {
            let mut ids = Vec::new();
            for (i, tile) in column.tiles.into_iter().enumerate() {
                if matches!(&tile, Saved::File(path) if !path.is_file()) {
                    missing += 1;
                    continue;
                }
                let Some(id) = self.reopen(tile, window, cx) else {
                    continue;
                };
                if last.focus == (c, i) {
                    focus = Some(id);
                }
                ids.push(id);
            }
            columns.push((ids, column.width, column.sized));
        }
        // nada voltou: fica o que já estava aberto
        if columns.iter().any(|(ids, ..)| !ids.is_empty()) {
            for id in old {
                self.remove(id, window, cx);
            }
        }
        self.strip.arrange(columns);
        if let Some(id) = focus {
            self.strip.focus_id(id);
        }
        self.snap = true;
        self.sync(window, cx);
        match missing {
            0 => {}
            1 => self.say("Um arquivo da sessão não existe mais.", cx),
            n => self.say(format!("{n} arquivos da sessão não existem mais."), cx),
        }
    }

    /// Vai para o Claude Code, ou abre se ainda não estiver aberto.
    fn open_claude(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.claude {
            self.strip.focus_id(id);
            return self.sync(window, cx);
        }
        self.claude = self.new_terminal(Some(&config::get().claude), false, window, cx);
    }

    /// O mesmo, para o Gemini.
    fn open_gemini(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.gemini {
            self.strip.focus_id(id);
            return self.sync(window, cx);
        }
        self.gemini = self.new_terminal(Some(&config::get().gemini), false, window, cx);
    }

    /// Outra janela, na pasta em uso. Esta fica como está.
    fn open_overkill(&mut self, cx: &mut Context<Self>) {
        // nos testes, abriria o programa dos testes
        if cfg!(test) {
            return;
        }
        let folder = self.folder(cx);
        let args = [remote::NEW_OVERKILL.into(), folder.clone().into()];
        if let Err(e) = remote::launch(&args, &folder) {
            self.say(format!("Não consegui abrir o overkill: {e}"), cx);
        }
    }

    /// O mesmo, para o GPT.
    fn open_gpt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.gpt {
            self.strip.focus_id(id);
            return self.sync(window, cx);
        }
        self.gpt = self.new_terminal(Some(&config::get().gpt), false, window, cx);
    }

    fn remove(&mut self, id: TileId, window: &mut Window, cx: &mut Context<Self>) {
        // sem conseguir salvar a nota, o tile fica: o motivo já foi dito
        if let Some(Tile::Notes(n)) = self.tiles.get(&id).cloned()
            && !n.update(cx, |n, cx| n.settle(cx))
        {
            return;
        }
        if self.tiles.remove(&id).is_none() {
            return;
        }
        let had_focus = self.strip.focused() == Some(id);
        self.strip.remove(id);
        // acabou de rodar: volta para o código
        if let Some((_, from)) = self.runner.take_if(|(run, _)| *run == id)
            && had_focus
            && self.tiles.contains_key(&from)
        {
            self.strip.focus_id(from);
        }
        self.slides.remove(&id);
        self.running.remove(&id);
        self.forget_call(id, cx);
        for slot in [
            &mut self.explorer,
            &mut self.claude,
            &mut self.gemini,
            &mut self.gpt,
            &mut self.git,
            &mut self.notes,
        ] {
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
        let file = self.tiles.get(&id).and_then(|t| t.file(cx));
        let Some(file) = file.filter(|f| f.dirty) else {
            return self.remove(id, window, cx);
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Salvar {} antes de fechar?", file.name),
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
        let Some(tile) = self.tiles.get(&id).cloned() else {
            return;
        };
        if tile.changed_on_disk(cx) {
            return self.ask_overwrite(id, close, window, cx);
        }
        let Tile::Editor(editor) = tile else {
            return self.write(id, close, window, cx);
        };
        let Some(format) = editor.update(cx, |e, cx| e.format(cx)) else {
            return self.write(id, close, window, cx);
        };
        cx.spawn_in(window, async move |this, cx| {
            format.await;
            this.update_in(cx, |this, window, cx| {
                // alguém pode ter mexido no arquivo enquanto formatava
                if editor.read(cx).changed_on_disk() {
                    this.ask_overwrite(id, close, window, cx);
                } else {
                    this.write(id, close, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn ask_overwrite(
        &mut self,
        id: TileId,
        close: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(file) = self.tiles.get(&id).and_then(|t| t.file(cx)) else {
            return;
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("{} mudou no disco", file.name),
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
        let Some(tile) = self.tiles.get(&id).cloned() else {
            return;
        };
        let saved = match &tile {
            Tile::Editor(e) => e.update(cx, |e, cx| e.save(cx)),
            Tile::Notebook(n) => n.update(cx, |n, cx| n.save(cx)),
            Tile::Sql(v) => v.update(cx, |v, cx| v.save(cx)),
            _ => return,
        };
        let name = || tile.file(cx).map(|f| f.name).unwrap_or_default();
        match saved {
            Ok(()) if close => self.remove(id, window, cx),
            Ok(()) => {}
            Err(e) => self.say(format!("Não salvei {}: {e}", name()), cx),
        }
    }

    /// Pode fechar a janela? Se houver algo não salvo, pergunta antes.
    pub fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.remember(cx);
        let notes = self.notes_view.clone();
        let unsaved = notes.filter(|n| !n.update(cx, |n, cx| n.settle(cx)));
        let unsaved = unsaved.map(|n| format!("a nota {}", n.read(cx).title(cx)));
        let names: Vec<String> = self
            .strip
            .ids()
            .filter_map(|id| self.tiles.get(&id)?.file(cx))
            .filter(|f| f.dirty)
            .map(|f| f.name)
            .chain(unsaved)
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

    /// Vê cada tecla antes de todos. Devolve se ela para por aqui.
    fn intercept(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // vazia: um acento que ainda espera a letra
        if key.key.is_empty() {
            return false;
        }
        // a primeira tecla no lagit tira as boas-vindas, e faz o que sempre faz
        if let Some(Tile::Git(g)) = self.strip.focused().and_then(|id| self.tiles.get(&id))
            && !key.modifiers.platform
            && g.focus_handle(cx).is_focused(window)
        {
            g.update(cx, |g, cx| g.set_welcome(false, cx));
        }
        // na lanotes também
        if let Some(Tile::Notes(n)) = self.strip.focused().and_then(|id| self.tiles.get(&id))
            && !key.modifiers.platform
            && n.focus_handle(cx).is_focused(window)
        {
            n.update(cx, |n, cx| n.set_welcome(false, cx));
        }
        if let Some(n) = self.notebook() {
            let n = n.read(cx);
            let inside = n.editing() && n.focus_handle(cx).is_focused(window);
            return inside && self.walk_in_cell(key, window, cx);
        }
        let editor = self.editor().map(|(_, e)| e.clone());
        let Some(editor) = editor.filter(|e| e.focus_handle(cx).is_focused(window)) else {
            return false;
        };
        let m = key.modifiers;
        let plain = !m.platform && !m.control && !m.alt;
        if editor.read(cx).reading() {
            if m.platform || m.control || m.alt {
                return false;
            }
            editor.update(cx, |e, cx| e.reading_key(&key.key, m.shift, window, cx));
            return true;
        }
        if editor.read(cx).seeing_before() {
            cx.notify();
            match key.key.as_str() {
                "escape" => return editor.update(cx, |e, cx| e.close_before(cx)),
                "enter" if plain && !m.shift => {
                    editor.update(cx, |e, cx| e.undo_change(window, cx));
                    return true;
                }
                "f6" | "f7" => return false,
                // qualquer outra fecha e faz o de sempre
                _ => editor.update(cx, |e, cx| e.close_before(cx)),
            };
        }
        if key.key == "escape" && plain {
            cx.notify();
            return editor.update(cx, |e, cx| {
                e.set_writing(false);
                e.stop_hop(cx)
            });
        }
        if editor.read(cx).hopping().is_some() {
            cx.notify();
            if !plain {
                editor.update(cx, |e, cx| e.stop_hop(cx));
                return false;
            }
            let text = match key.key.as_str() {
                "space" => Some(" "),
                k if k.chars().count() == 1 => Some(key.key_char.as_deref().unwrap_or(k)),
                _ => None,
            };
            return editor.update(cx, |e, cx| e.hop_key(&key.key, text, cx));
        }
        if let Some(select) = walk::on(&m) {
            let action = walk::find(&key.key, select);
            // letra sem função não escreve nada; símbolos, setas e Enter seguem normais
            let mut chars = key.key.chars();
            let letter =
                matches!((chars.next(), chars.next()), (Some(c), None) if c.is_alphabetic());
            if action.is_some() || letter {
                self.shift = true;
                cx.notify();
                match action {
                    Some(walk::Do::Act(action)) => {
                        editor.update(cx, |e, _| e.set_writing(false));
                        window.dispatch_action(action, cx);
                    }
                    Some(walk::Do::Hop) => editor.update(cx, |e, cx| {
                        e.set_writing(false);
                        e.start_hop(cx)
                    }),
                    None => {}
                }
                return true;
            }
        }
        let writes = key.key.chars().count() == 1
            || matches!(
                key.key.as_str(),
                "space" | "enter" | "tab" | "backspace" | "delete"
            );
        if plain && writes && editor.update(cx, |e, _| e.set_writing(true)) {
            cx.notify();
        }
        false
    }

    /// O Shift segurado anda nas células como no editor, menos o pulo por letras.
    fn walk_in_cell(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(select) = walk::on(&key.modifiers) else {
            return false;
        };
        let mut chars = key.key.chars();
        let letter = matches!((chars.next(), chars.next()), (Some(c), None) if c.is_alphabetic());
        match walk::find(&key.key, select) {
            Some(walk::Do::Act(action)) => window.dispatch_action(action, cx),
            Some(walk::Do::Hop) => self.say("O pulo por letras só funciona no editor.", cx),
            None if !letter => return false,
            None => {}
        }
        self.shift = true;
        cx.notify();
        true
    }

    /// O menu de atalhos, na aba do tile em uso.
    fn toggle_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.overlay, Overlay::Help(_)) {
            return self.sync(window, cx);
        }
        let id = self.strip.focused();
        let at = match id.and_then(|id| self.tiles.get(&id)) {
            Some(Tile::Editor(e)) if e.read(cx).reading() => 12,
            Some(Tile::Editor(_)) => 0,
            Some(Tile::Explorer(_)) => 3,
            Some(Tile::Git(_)) => 4,
            Some(Tile::Terminal(_)) => match id.and_then(|id| self.ai(id)) {
                Some(Ai::Claude) => 6,
                Some(Ai::Gemini) => 7,
                Some(Ai::Gpt) => 8,
                None => 5,
            },
            Some(Tile::Notebook(_)) => 9,
            Some(Tile::Pdf(_)) => 11,
            Some(Tile::Picture(_)) => 13,
            Some(Tile::Table(_)) => 14,
            Some(Tile::Sql(_)) => 15,
            Some(Tile::Notes(_)) => 10,
            Some(Tile::Welcome(_)) | None => 2,
        };
        let page = |name, tips: Vec<Tip>| Page {
            name,
            keys: tips
                .into_iter()
                .map(|t| (t.key.into(), t.what.into()))
                .collect(),
        };
        let code = tips::editor(false);
        let in_code = |action: &dyn Action| {
            code.iter()
                .any(|t| matches!(&t.act, Act::Run(a) if a.name() == action.name()))
        };
        let general = commands()
            .into_iter()
            .filter(|(_, key, action)| !key.is_empty() && !in_code(action.as_ref()))
            .map(|(what, key, _)| (full_key(key), what.to_string()))
            .collect();
        let pages = vec![
            page("Código", tips::editor(false)),
            Page {
                name: "Andar",
                keys: walk::list(),
            },
            Page {
                name: "Geral",
                keys: general,
            },
            page("Explorador", lacode::explorer_tips()),
            page("Git", lagit::view::all_tips()),
            page("Terminal", tips::terminal()),
            page("Claude", tips::claude()),
            page("Gemini", tips::gemini()),
            page("GPT", tips::gpt()),
            page("Notebook", notebook::tips()),
            page("Notas", tips::notes()),
            page("PDF", lapdf::view::tips()),
            page("Leitura", reading::tips()),
            page("Imagens", lapdf::picture_view::tips()),
            page("Tabelas", ladata::view::tips()),
            page("SQL", ladata::console::tips()),
        ];
        let keys = cx.new(|cx| Keys::new(pages, at, cx));
        keys.focus_handle(cx).focus(window, cx);
        self.overlay = Overlay::Help(keys);
        cx.notify();
    }

    /// A janela agora, para o tutorial.
    fn seen_now(&self) -> Seen {
        Seen {
            columns: self.strip.columns().map(<[TileId]>::to_vec).collect(),
            widths: self.strip.widths().map(|w| w.0).collect(),
            focus: self.strip.focused(),
            zoomed: self.strip.zoomed(),
            explorer: self.explorer,
            git: self.git,
            above: match self.overlay {
                Overlay::None => Above::Nothing,
                Overlay::Files(..) => Above::Files,
                Overlay::Help(_) => Above::Help,
                _ => Above::Other,
            },
        }
    }

    /// Começa o tutorial, do primeiro passo.
    fn learn(&mut self, cx: &mut Context<Self>) {
        self.tutorial = Some(Tutorial::new(self.seen_now()));
        self.snap = true;
        cx.notify();
    }

    fn learn_next(&mut self, cx: &mut Context<Self>) {
        let now = self.seen_now();
        let Some(t) = &mut self.tutorial else {
            return cx.propagate();
        };
        if !t.next(now) {
            return self.learn_stop(cx);
        }
        cx.notify();
    }

    fn learn_stop(&mut self, cx: &mut Context<Self>) {
        if self.tutorial.take().is_none() {
            return cx.propagate();
        }
        self.snap = true;
        cx.notify();
    }

    fn render_tutorial(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = self.tutorial.as_ref()?;
        let p = theme::palette();
        let button = |id: &'static str, key: &str, what: &str| {
            div()
                .id(id)
                .flex_none()
                .cursor_pointer()
                .text_color(theme::c(p.overlay0))
                .hover(|d| d.text_color(theme::c(p.text)))
                .child(format!("{} {what}", full_key(key)))
        };
        let next = button("pular", "L", if t.last() { "termina" } else { "pula" })
            .on_click(cx.listener(|this, _, _, cx| this.learn_next(cx)));
        let mut buttons = vec![next.into_any_element()];
        if !t.last() {
            let stop = button("sair", "Shift L", "sai")
                .on_click(cx.listener(|this, _, _, cx| this.learn_stop(cx)));
            buttons.push(stop.into_any_element());
        }
        Some(t.render(full_key, buttons))
    }

    fn toggle_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.overlay, Overlay::Menu(_)) {
            self.sync(window, cx);
        } else {
            self.open_menu(false, false, window, cx);
        }
    }

    /// A tela de início: o teclado fica nela até a pessoa escolher, ou apertar Esc.
    fn open_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rows = home_rows(self.last.is_some());
        let home = cx.new(|cx| Welcome::new(latty_banner, rows, cx));
        cx.subscribe_in(&home, window, |this, _, e: &WelcomeEvent, window, cx| {
            this.sync(window, cx);
            if let WelcomeEvent::Run(action) = e {
                window.dispatch_action(action.boxed_clone(), cx);
            }
        })
        .detach();
        home.focus_handle(cx).focus(window, cx);
        self.overlay = Overlay::Home(home);
        cx.notify();
    }

    fn open_menu(&mut self, look: bool, font: bool, window: &mut Window, cx: &mut Context<Self>) {
        // com trabalho aberto, continuar misturaria as duas sessões
        let session = self.last.is_some() && self.session(cx).trivial();
        let menu = cx.new(|cx| Menu::new(session, look, font, cx));
        cx.subscribe_in(
            &menu,
            window,
            |this, _, e: &MenuEvent, window, cx| match e {
                MenuEvent::Close => this.sync(window, cx),
                MenuEvent::PickFont => this.pick_font(window, cx),
                MenuEvent::Changed(c) => {
                    this.apply((**c).clone(), window, cx);
                    this.save_config(cx);
                }
                MenuEvent::Run(action) => {
                    this.sync(window, cx);
                    window.dispatch_action(action.boxed_clone(), cx);
                }
            },
        )
        .detach();
        menu.focus_handle(cx).focus(window, cx);
        self.overlay = Overlay::Menu(menu);
        cx.notify();
    }

    /// Passa a usar estas preferências, na hora.
    fn apply(&mut self, c: Config, window: &mut Window, cx: &mut Context<Self>) {
        let smart = c.inteligencia != config::get().inteligencia;
        config::set(c);
        if smart {
            for tile in self.tiles.values() {
                if let Tile::Editor(e) = tile {
                    e.update(cx, |e, cx| e.connect(cx));
                }
            }
        }
        theme::init(cx);
        set_background(window);
        cx.refresh_windows();
    }

    fn save_config(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = config::save() {
            self.say(format!("Mudou, mas não consegui guardar: {e}"), cx);
        }
    }

    /// Lista de fontes. A janela mostra cada uma conforme a seleção anda.
    fn pick_font(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = (*config::get()).clone();
        let fonts = theme::mono_fonts(cx);
        let items = fonts.iter().map(|f| Item::new(f.clone(), "")).collect();
        let picker = Picker::open("Fonte", items, "Nenhuma fonte assim.", window, cx);
        if let Some(i) = fonts.iter().position(|f| *f == before.fonte) {
            picker.update(cx, |p, cx| p.start_at(i, cx));
        }
        cx.subscribe_in(
            &picker,
            window,
            move |this, _, e: &PickerEvent, window, cx| {
                let with = |i: &usize| Config {
                    fonte: fonts[*i].clone(),
                    ..before.clone()
                };
                match e {
                    PickerEvent::Query(_) => return,
                    PickerEvent::Moved(i) => return this.apply(with(i), window, cx),
                    PickerEvent::Picked(i) => {
                        this.apply(with(i), window, cx);
                        this.save_config(cx);
                    }
                    PickerEvent::Canceled => this.apply(before.clone(), window, cx),
                }
                this.open_menu(true, true, window, cx);
            },
        )
        .detach();
        self.overlay = Overlay::Picker(picker);
        cx.notify();
    }

    fn palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.overlay, Overlay::Picker(_)) {
            return self.sync(window, cx);
        }
        let items = commands()
            .iter()
            .map(|(label, keys, _)| Item::new(*label, full_key(keys)))
            .collect();
        let picker = Picker::open(
            "O que você quer fazer?",
            items,
            "Nenhum comando assim.",
            window,
            cx,
        );
        cx.subscribe_in(&picker, window, |this, _, e: &PickerEvent, window, cx| {
            let action = match e {
                PickerEvent::Moved(_) | PickerEvent::Query(_) => return,
                PickerEvent::Picked(i) => Some(commands().swap_remove(*i).2),
                PickerEvent::Canceled => None,
            };
            // primeiro devolve o teclado ao tile, porque é nele que o comando age
            this.sync(window, cx);
            if let Some(action) = action {
                window.dispatch_action(action, cx);
            }
        })
        .detach();
        self.overlay = Overlay::Picker(picker);
        cx.notify();
    }

    /// Os principais atalhos do tile em uso.
    fn tips(&self, cx: &App) -> Vec<Tip> {
        let id = self.strip.focused();
        match id.and_then(|id| self.tiles.get(&id)) {
            Some(Tile::Explorer(_)) => lacode::explorer_tips(),
            Some(Tile::Editor(e)) if e.read(cx).reading() => reading::tips(),
            Some(Tile::Editor(e)) => tips::editor(e.read(cx).can_read(cx)),
            Some(Tile::Notebook(_)) => notebook::tips(),
            Some(Tile::Git(g)) => g.read(cx).tips(),
            Some(Tile::Pdf(_)) => lapdf::view::tips(),
            Some(Tile::Picture(v)) => v.read(cx).tips(),
            Some(Tile::Table(t)) => t.read(cx).tips(),
            Some(Tile::Sql(v)) => v.read(cx).tips(cx),
            Some(Tile::Notes(n)) if n.read(cx).writing() => lanotes::view::writing_tips(),
            Some(Tile::Notes(_)) => lanotes::view::tips(),
            Some(Tile::Terminal(_)) => match id.and_then(|id| self.ai(id)) {
                Some(Ai::Claude) => tips::claude(),
                Some(Ai::Gemini) => tips::gemini(),
                Some(Ai::Gpt) => tips::gpt(),
                None => tips::terminal(),
            },
            Some(Tile::Welcome(_)) | None => Vec::new(),
        }
    }

    fn use_tip(&mut self, tip: Tip, window: &mut Window, cx: &mut Context<Self>) {
        // primeiro devolve o teclado ao tile, porque é nele que a dica age
        self.sync(window, cx);
        match tip.act {
            Act::Show => {}
            Act::Run(action) => window.dispatch_action(action, cx),
            Act::Type(text) => {
                let id = self.strip.focused();
                if let Some(Tile::Terminal(t)) = id.and_then(|id| self.tiles.get(&id)) {
                    t.update(cx, |t, cx| t.type_text(text, cx));
                }
            }
        }
    }

    /// Menu do tile em uso: para escolher e já usar.
    fn tile_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.overlay, Overlay::Picker(_)) {
            return self.sync(window, cx);
        }
        let items = self
            .tips(cx)
            .iter()
            .map(|t| Item::new(t.key, t.what))
            .collect();
        let (mode, _) = self.mode();
        let title = format!("Atalhos: {}", mode.to_lowercase());
        let picker = Picker::open(title, items, "Nenhum atalho assim.", window, cx);
        cx.subscribe_in(
            &picker,
            window,
            |this, _, e: &PickerEvent, window, cx| match e {
                PickerEvent::Moved(_) | PickerEvent::Query(_) => {}
                PickerEvent::Canceled => this.sync(window, cx),
                PickerEvent::Picked(i) => {
                    let tip = this.tips(cx).into_iter().nth(*i);
                    if let Some(tip) = tip {
                        this.use_tip(tip, window, cx);
                    }
                }
            },
        )
        .detach();
        self.overlay = Overlay::Picker(picker);
        cx.notify();
    }

    /// Onde buscar: o repositório da pasta em uso (que muda com o `cd` do
    /// terminal), ou a pasta que foi aberta se ela estiver dentro dele.
    fn project(&self, cx: &App) -> PathBuf {
        let folder = self.folder(cx);
        let repo = folder.ancestors().find(|p| p.join(".git").exists());
        let home = std::env::home_dir();
        match repo {
            Some(repo) if self.root.starts_with(repo) => self.root.clone(),
            Some(repo) => repo.to_path_buf(),
            None if folder.starts_with(&self.root) && Some(&self.root) != home.as_ref() => {
                self.root.clone()
            }
            None => folder,
        }
    }

    fn find_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.overlay, Overlay::Text(..)) {
            return self.sync(window, cx);
        }
        let root = self.project(cx);
        // ler a pasta do usuário inteira demoraria e baixaria arquivos do iCloud
        if root.parent().is_none() || Some(&root) == std::env::home_dir().as_ref() {
            self.sync(window, cx);
            return self.say("Entre na pasta de um projeto para buscar texto.", cx);
        }
        let name = root.file_name().unwrap_or_default().to_string_lossy();
        let title = format!("Buscar texto em {name}");
        let hint = "Escreva pelo menos 2 letras.";
        let picker = Picker::open(title, Vec::new(), hint, window, cx);
        picker.update(cx, |p, _| p.searching());
        // achados na tela: é por aqui que se sabe o arquivo e a linha
        let shown: Rc<RefCell<Vec<Hit>>> = Rc::default();
        cx.subscribe_in(
            &picker,
            window,
            move |this, picker, e: &PickerEvent, window, cx| {
                match e {
                    PickerEvent::Moved(_) => {}
                    PickerEvent::Canceled => this.sync(window, cx),
                    PickerEvent::Picked(i) => {
                        let hit = shown.borrow().get(*i).cloned();
                        this.sync(window, cx);
                        if let Some(hit) = hit {
                            this.open_file(root.join(hit.path), Some(hit.line), window, cx);
                        }
                    }
                    PickerEvent::Query(query) => {
                        let stop = Arc::new(AtomicBool::new(false));
                        // trocar o `Stop` para a busca anterior
                        this.overlay = Overlay::Text(picker.clone(), Stop(stop.clone()));
                        let short = query.trim().chars().count() < 2;
                        let (root, query, shown) = (root.clone(), query.clone(), shown.clone());
                        let picker = picker.downgrade();
                        cx.spawn(async move |_, cx| {
                            // espera a pessoa parar de digitar
                            let pause = Duration::from_millis(120);
                            cx.background_executor().timer(pause).await;
                            let (hits, cut) = if short || stop.load(Ordering::Relaxed) {
                                Default::default()
                            } else {
                                let stop = stop.clone();
                                cx.background_executor()
                                    .spawn(async move { search::search(&root, &query, &stop) })
                                    .await
                            };
                            if stop.load(Ordering::Relaxed) {
                                return;
                            }
                            let note = match hits.len() {
                                0 => String::new(),
                                1 => "1 resultado".into(),
                                n if cut => {
                                    format!("mostrando só {n} resultados; escreva mais para afinar")
                                }
                                n => format!("{n} resultados"),
                            };
                            let items = hits.iter().map(|h| {
                                Item::new(h.text.clone(), format!("{}:{}", h.path, h.line))
                                    .marked(h.mark.clone())
                            });
                            let items = items.collect();
                            *shown.borrow_mut() = hits;
                            let empty = if short { hint } else { "Nada encontrado." };
                            picker
                                .update(cx, |p, cx| p.set_results(items, empty, note, cx))
                                .ok();
                        })
                        .detach();
                    }
                }
            },
        )
        .detach();
        self.overlay = Overlay::Text(picker, Stop(Arc::default()));
        cx.notify();
    }

    fn find_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.overlay, Overlay::Files(..)) {
            return self.sync(window, cx);
        }
        let picker = Picker::open("Nome do arquivo", Vec::new(), "Procurando…", window, cx);
        let root = self.project(cx);
        let stop = Arc::new(AtomicBool::new(false));
        let read = cx.background_executor().spawn({
            let (root, stop) = (root.clone(), stop.clone());
            async move {
                let (files, cut) = files::list(&root, std::env::home_dir().as_deref(), &stop);
                let items: Vec<_> = files.iter().map(|f| Item::new(f.clone(), "")).collect();
                (items, cut)
            }
        });
        let weak = picker.downgrade();
        cx.spawn(async move |this, cx| {
            let (items, cut) = read.await;
            let shown = weak.update(cx, |p, cx| p.set_items(items, "Nenhum arquivo assim.", cx));
            if cut && shown.is_ok() {
                this.update(cx, |this, cx| {
                    this.say("Pasta enorme: a busca olhou só uma parte dos arquivos.", cx)
                })
                .ok();
            }
        })
        .detach();
        cx.subscribe_in(
            &picker,
            window,
            move |this, picker, e: &PickerEvent, window, cx| {
                let path = match e {
                    PickerEvent::Moved(_) | PickerEvent::Query(_) => return,
                    PickerEvent::Picked(i) => picker.read(cx).text(*i).map(|t| root.join(&*t)),
                    PickerEvent::Canceled => None,
                };
                this.sync(window, cx);
                if let Some(path) = path {
                    this.open_file(path, None, window, cx);
                }
            },
        )
        .detach();
        self.overlay = Overlay::Files(picker, Stop(stop));
        cx.notify();
    }

    /// Vai para um terminal comum, ou abre um se não houver.
    fn focus_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is = |id: &TileId| {
            matches!(self.tiles.get(id), Some(Tile::Terminal(_)))
                && self.claude != Some(*id)
                && self.gemini != Some(*id)
                && self.gpt != Some(*id)
        };
        let found = self
            .strip
            .focused()
            .filter(is)
            .or(self.strip.ids().find(is));
        match found {
            Some(id) => {
                self.strip.focus_id(id);
                self.sync(window, cx);
            }
            None => {
                self.new_terminal(None, false, window, cx);
            }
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
            tile @ (Tile::Editor(_)
            | Tile::Notebook(_)
            | Tile::Pdf(_)
            | Tile::Picture(_)
            | Tile::Table(_)
            | Tile::Sql(_)) => {
                let Some(f) = tile.file(cx) else {
                    return ("", "".into());
                };
                let mark = match (f.conflict, f.dirty) {
                    (true, _) => " (mudou no disco)",
                    (_, true) => " \u{25cf}",
                    _ => "",
                };
                let icon = match tile {
                    Tile::Notebook(_) => "\u{f02d}",
                    Tile::Pdf(_) => "\u{f1c1}",
                    Tile::Picture(_) => "\u{f03e}",
                    Tile::Table(_) => "\u{f0ce}",
                    Tile::Sql(_) => "\u{f1c0}",
                    _ => "\u{f044}",
                };
                (icon, format!("{}{mark}", f.name).into())
            }
            Tile::Git(g) => {
                let branch = g.read(cx).branch();
                let sep = if branch.is_empty() { "" } else { ": " };
                ("\u{e702}", format!("git{sep}{branch}").into())
            }
            Tile::Notes(n) => {
                let n = n.read(cx);
                let name = match n.writing() {
                    true => n.title(cx),
                    false => "notas".into(),
                };
                ("\u{f249}", name.into())
            }
            Tile::Welcome(_) => ("\u{f121}", "lacode".into()),
            Tile::Terminal(t) => {
                let icon = match self.ai(id) {
                    Some(Ai::Claude) => "\u{f06a9}",
                    Some(Ai::Gemini) => "\u{f0674}",
                    Some(Ai::Gpt) => "\u{f0b79}",
                    None => "\u{f120}",
                };
                (icon, t.read(cx).title())
            }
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

    /// Depois de digitar, o GPUI deixa de ver onde o mouse está até ele se mexer, e arrastar
    /// um arquivo não conta: o que fosse solto se perderia. Conta a ele que o mouse se mexeu.
    fn wake_mouse() -> impl IntoElement {
        canvas(
            |_, _, _| (),
            |_, _, window, _| {
                window.on_mouse_event(|e: &MouseMoveEvent, phase, window, cx| {
                    let lost = cx.has_active_drag() && window.last_input_was_keyboard();
                    if phase == DispatchPhase::Capture && lost {
                        let again = PlatformInput::MouseMove(e.clone());
                        window.defer(cx, |window, cx| {
                            window.dispatch_event(again, cx);
                        });
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    /// Soltaram arquivos num tile: no terminal, escreve o caminho; nos outros, abre.
    fn drop_files(
        &mut self,
        id: TileId,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // quem arrasta vem de outro programa, e vai querer continuar escrevendo aqui
        cx.activate(true);
        window.activate_window();
        self.strip.focus_id(id);
        self.sync(window, cx);
        if let Some(Tile::Terminal(t)) = self.tiles.get(&id) {
            return t.update(cx, |t, cx| t.drop_files(paths, cx));
        }
        for path in paths {
            if path.is_dir() {
                self.open_folder(path, window, cx);
            } else {
                self.open_file(path.clone(), None, window, cx);
            }
        }
    }

    fn render_tile(&self, id: TileId, r: Rect, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette();
        let tile = &self.tiles[&id];
        let focused = self.strip.focused() == Some(id);
        let (icon, title) = self.title(id, cx);
        let accent = theme::c(if focused { p.blue } else { p.surface1 });
        let pad = if matches!(tile, Tile::Terminal(_)) {
            px(8.0)
        } else {
            px(4.0)
        }
        .max(theme::corner_pad());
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
            .rounded(theme::radius())
            .border_1()
            .border_color(accent)
            .bg(theme::c(p.base).opacity(if focused { 0.35 } else { 0.0 }))
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.border_color(theme::c(p.mauve)))
            .on_drop(cx.listener(move |this, files: &ExternalPaths, window, cx| {
                this.drop_files(id, files.paths(), window, cx)
            }))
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
                    .text_color(theme::c(if focused { p.blue } else { p.overlay0 }))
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

    fn render_pill(&self, id: TileId, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette();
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
            .rounded(theme::pill_radius())
            .overflow_hidden()
            .when(self.strip.focused() == Some(id), |d| {
                d.bg(theme::c(p.blue)).text_color(theme::c(p.on_accent))
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.strip.focus_id(id);
                this.sync(window, cx);
            }))
            .child(div().flex_none().child(icon))
            .child(div().truncate().child(title))
            .when(self.calls.contains(&id), |d| {
                let bell = div().flex_none().text_color(theme::c(p.peach));
                d.text_color(theme::c(p.peach))
                    .child(bell.child("\u{f0f3}"))
            })
            .into_any_element()
    }

    /// Em que parte do latty o teclado está, e a cor dela.
    fn mode(&self) -> (SharedString, u32) {
        let p = theme::palette();
        match &self.overlay {
            Overlay::Home(_) => return ("INÍCIO".into(), p.mauve),
            Overlay::Menu(_) => return ("MENU".into(), p.peach),
            Overlay::Help(_) => return ("ATALHOS".into(), p.mauve),
            Overlay::Files(..) | Overlay::Text(..) => return ("BUSCA".into(), p.yellow),
            Overlay::Picker(_) => return ("LISTA".into(), p.yellow),
            Overlay::None => {}
        }
        let id = self.strip.focused();
        match id.and_then(|id| self.tiles.get(&id)) {
            Some(Tile::Explorer(_)) => ("EXPLORADOR".into(), p.yellow),
            Some(Tile::Editor(_) | Tile::Welcome(_)) => ("IDE".into(), p.blue),
            Some(Tile::Notebook(_)) => ("NOTEBOOK".into(), p.blue),
            Some(Tile::Pdf(_)) => ("PDF".into(), p.red),
            Some(Tile::Picture(_)) => ("IMAGEM".into(), p.pink),
            Some(Tile::Table(_)) => ("TABELA".into(), p.teal),
            Some(Tile::Sql(_)) => ("SQL".into(), p.teal),
            Some(Tile::Git(_)) => ("GIT".into(), p.peach),
            Some(Tile::Notes(_)) => ("NOTAS".into(), p.yellow),
            Some(Tile::Terminal(_)) => self.program_mode(id.unwrap_or_default()),
            None => ("".into(), p.overlay0),
        }
    }

    /// Num terminal, o que está rodando nele: a IA, o programa, ou só TERMINAL.
    fn program_mode(&self, id: TileId) -> (SharedString, u32) {
        let p = theme::palette();
        match self.ai(id) {
            Some(Ai::Claude) => return ("CLAUDE".into(), p.mauve),
            Some(Ai::Gemini) => return ("GEMINI".into(), p.blue),
            Some(Ai::Gpt) => return ("GPT".into(), p.green),
            None => {}
        }
        match self.running.get(&id).filter(|r| r.steady) {
            Some(r) if r.name == "git" => ("GIT".into(), p.peach),
            Some(r) => {
                let name: String = r.name.chars().take(16).collect();
                (name.to_uppercase().into(), p.green)
            }
            None => ("TERMINAL".into(), p.green),
        }
    }

    /// No editor, o que as teclas estão fazendo. Só informa: escrever funciona sempre.
    fn edit_mode(&self, cx: &App) -> Option<(&'static str, u32)> {
        if !matches!(self.overlay, Overlay::None) {
            return None;
        }
        let p = theme::palette();
        if let Some(n) = self.notebook() {
            return Some(match n.read(cx).editing() {
                true if self.shift => ("ANDAR", p.mauve),
                true => ("ESCREVENDO", p.green),
                false => ("CÉLULAS", p.subtext),
            });
        }
        if let Some(Tile::Notes(n)) = self.strip.focused().and_then(|id| self.tiles.get(&id)) {
            return Some(match n.read(cx).writing() {
                true => ("ESCREVENDO", p.green),
                false => ("LISTA", p.subtext),
            });
        }
        if let Some(Tile::Pdf(v)) = self.strip.focused().and_then(|id| self.tiles.get(&id)) {
            let only = v.read(cx).only_marked();
            return only.then_some(("MARCADAS", p.mauve));
        }
        let (_, e) = self.editor()?;
        let e = e.read(cx);
        Some(if e.reading() {
            ("LENDO", p.teal)
        } else if e.seeing_before() {
            ("ANTES", p.red)
        } else if e.hopping().is_some() {
            ("PULAR", p.peach)
        } else if self.shift {
            ("ANDAR", p.mauve)
        } else if e.writing() {
            ("INSERÇÃO", p.green)
        } else {
            ("NORMAL", p.subtext)
        })
    }

    /// Branch, quantos arquivos mudaram e a distância do servidor.
    fn render_git_info(&self, pill: Div) -> Div {
        let p = theme::palette();
        let part = |text: String, color| div().text_color(theme::c(color)).child(text);
        let pill = pill.gap_3();
        match &self.git_info {
            None => pill.child(part("git\u{2026}".into(), p.overlay0)),
            Some((_, None)) => pill.child(part("fora de um repositório git".into(), p.overlay0)),
            Some((_, Some(s))) => {
                let (changes, color) = match s.changes.len() {
                    0 => ("sem mudanças".into(), p.green),
                    1 => ("1 mudança".into(), p.yellow),
                    n => (format!("{n} mudanças"), p.yellow),
                };
                let conflicts = s.changes.iter().filter(|c| c.conflict).count();
                pill.child(part(format!("\u{e0a0} {}", s.branch), p.mauve))
                    .child(part(changes, color))
                    .when(conflicts > 0, |d| {
                        d.child(part(format!("{conflicts} em conflito"), p.red))
                    })
                    .when(s.ahead > 0, |d| {
                        d.child(part(format!("\u{2191}{} para enviar", s.ahead), p.peach))
                    })
                    .when(s.behind > 0, |d| {
                        d.child(part(format!("\u{2193}{} para baixar", s.behind), p.peach))
                    })
                    .when(s.upstream.is_none(), |d| {
                        d.child(part("só neste computador".into(), p.overlay0))
                    })
            }
        }
    }

    /// Barra de baixo: o modo e onde você está.
    fn render_foot(&self, cx: &App) -> AnyElement {
        let p = theme::palette();
        let home = std::env::home_dir().unwrap_or_default();
        let short = |path: &std::path::Path| match path.strip_prefix(&home) {
            Ok(rest) => format!("~/{}", rest.display()),
            _ => path.display().to_string(),
        };
        let (mode, color) = self.mode();
        let health = self.editor().and_then(|(_, e)| e.read(cx).health());
        let mut note = p.subtext;
        let (left, right) = match self.strip.focused().and_then(|id| self.tiles.get(&id)) {
            Some(Tile::Editor(e)) => {
                let e = e.read(cx);
                let path = e.path();
                let left = if let Some(typed) = e.hopping() {
                    note = p.peach;
                    match typed {
                        "" => "digite as primeiras letras de onde quer ir".into(),
                        t => format!("{t}\u{2026}  aperte a letra laranja"),
                    }
                } else if let Some(prob) = e.problem_here(cx) {
                    // o erro da linha do cursor: dá para ler sem o mouse
                    note = if prob.error { p.red } else { p.yellow };
                    prob.message
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                } else {
                    path.strip_prefix(&self.root)
                        .map_or_else(|_| short(path), |path| path.display().to_string())
                };
                (left, e.place(cx))
            }
            Some(Tile::Notebook(n)) => {
                let n = n.read(cx);
                let path = n.path();
                let left = path
                    .strip_prefix(&self.root)
                    .map_or_else(|_| short(path), |path| path.display().to_string());
                (left, n.place())
            }
            Some(Tile::Notes(n)) => (short(n.read(cx).path()), String::new()),
            Some(Tile::Pdf(v)) => {
                let v = v.read(cx);
                let path = v.path().strip_prefix(&self.root);
                let left = path.map_or_else(|_| short(v.path()), |p| p.display().to_string());
                (left, v.status())
            }
            Some(Tile::Table(t)) => {
                let t = t.read(cx);
                let path = t.path().strip_prefix(&self.root);
                let left = path.map_or_else(|_| short(t.path()), |p| p.display().to_string());
                (left, t.place())
            }
            Some(Tile::Sql(v)) => {
                let v = v.read(cx);
                let path = v.path().strip_prefix(&self.root);
                let left = path.map_or_else(|_| short(v.path()), |p| p.display().to_string());
                (left, v.place(cx))
            }
            Some(Tile::Picture(v)) => {
                let v = v.read(cx);
                let path = v.path().strip_prefix(&self.root);
                let left = path.map_or_else(|_| short(v.path()), |p| p.display().to_string());
                (left, v.status())
            }
            _ => (short(&self.folder(cx)), String::new()),
        };
        let pill = |bg, fg| {
            div()
                .flex_none()
                .px_3()
                .h(px(26.0))
                .flex()
                .items_center()
                .rounded(theme::pill_radius())
                .bg(theme::c(bg))
                .text_color(theme::c(fg))
        };
        let label = |text: SharedString, color| {
            pill(color, p.on_accent)
                .child(text)
                .text_size(px(14.0))
                .font_weight(FontWeight::BOLD)
        };
        div()
            .h(px(FOOT))
            .flex_none()
            .px_2()
            .flex()
            .items_center()
            .gap_3()
            .text_size(px(13.0))
            .text_color(theme::c(p.subtext))
            .child(label(mode, color))
            .children(self.edit_mode(cx).map(|(mode, color)| {
                // largura fixa: o resto da barra não pula quando o modo muda
                label(mode.into(), color).min_w(px(100.0)).justify_center()
            }))
            .child(self.render_git_info(pill(p.surface0, p.text)))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_color(theme::c(note))
                    .child(left),
            )
            .children(health.map(|(text, bad)| {
                div()
                    .flex_none()
                    .text_color(theme::c(if bad { p.red } else { p.yellow }))
                    .child(text)
            }))
            .child(div().flex_none().child(right))
            .into_any_element()
    }

    fn render_bar(&self, layout: &[(TileId, Rect)], w: f32, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette();
        let on_screen = |id: TileId| {
            let r = layout.iter().find(|(i, _)| *i == id).map(|(_, r)| *r);
            r.is_some_and(|r| r.x + r.w > 1.0 && r.x < w - 1.0) && !self.strip.zoomed()
        };
        // tiles empilhados dividem a mesma pílula
        let columns: Vec<_> = self
            .strip
            .columns()
            .map(|ids| {
                let pills = ids
                    .iter()
                    .map(|id| self.render_pill(*id, cx))
                    .collect::<Vec<_>>();
                div()
                    .flex()
                    .flex_shrink(1.0)
                    .min_w(px(36.0))
                    .rounded(theme::pill_radius())
                    .overflow_hidden()
                    .text_color(theme::c(p.overlay0))
                    .when(on_screen(ids[0]), |d| {
                        d.bg(theme::c(p.surface0)).text_color(theme::c(p.text))
                    })
                    .children(pills)
            })
            .collect();
        let status = match &self.notice {
            Some(text) => div().text_color(theme::c(p.peach)).child(text.clone()),
            None if self.strip.zoomed() => div().text_color(theme::c(p.peach)).child("tela cheia"),
            None => {
                let key = config::key_name();
                div()
                    .text_color(theme::c(p.overlay0))
                    .child(format!("{key}+, menu   {key}+K atalhos"))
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
                    .children(columns),
            )
            .child(status.flex_none().max_w(gpui::relative(0.5)).truncate())
            .into_any_element()
    }

    fn render_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (content, top) = match &self.overlay {
            // a tela de início fica no lugar dos tiles, não por cima
            Overlay::None | Overlay::Home(_) => return None,
            Overlay::Help(keys) => (keys.clone().into_any_element(), false),
            Overlay::Menu(menu) => (menu.clone().into_any_element(), false),
            // no alto, para a lista não pular de lugar quando encolhe
            Overlay::Picker(p) | Overlay::Files(p, _) | Overlay::Text(p, _) => {
                (p.clone().into_any_element(), true)
            }
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .map(|d| {
                    if top {
                        d.items_start().pt(px(110.0))
                    } else {
                        d.items_center()
                    }
                })
                .bg(theme::c(theme::palette().backdrop).opacity(0.35))
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.dismiss(window, cx)),
                )
                .child(content)
                .into_any_element(),
        )
    }

    /// Clique fora da janelinha: igual a apertar Esc nela.
    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.overlay {
            Overlay::Picker(p) | Overlay::Files(p, _) | Overlay::Text(p, _) => {
                p.update(cx, |_, cx| cx.emit(PickerEvent::Canceled))
            }
            _ => self.sync(window, cx),
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = window.viewport_size();
        let w = (f32::from(view.width) - 2.0 * PAD).max(1.0);
        // o cartão do tutorial fica embaixo dos tiles, sem cobrir nenhum
        let card = self.tutorial.as_ref().map_or(0.0, |_| tutorial::HEIGHT);
        let h = (f32::from(view.height) - BAR - FOOT - card).max(1.0);
        let (layout, moving) = self.animate(w, h);
        if moving {
            window.request_animation_frame();
        }
        let zoomed = self.strip.zoomed();
        let tiles: Vec<AnyElement> = layout
            .iter()
            .filter(|(id, r)| {
                // o tile em uso entra mesmo fora da tela (ainda deslizando): sem ser
                // desenhado, ele não recebe as teclas
                self.strip.focused() == Some(*id) || (!zoomed && r.x + r.w > 0.0 && r.x < w)
            })
            .map(|(id, r)| self.render_tile(*id, *r, cx))
            .collect();
        // com a tela de início, os tiles continuam lá (o terminal já se ajusta ao
        // tamanho certo), mas não aparecem nem recebem o mouse
        let home = match &self.overlay {
            Overlay::Home(home) => Some(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .child(home.clone())
                    .into_any_element(),
            ),
            _ => None,
        };
        let bar = self.render_bar(&layout, w, cx);
        let foot = self.render_foot(cx);
        let lesson = self.render_tutorial(cx);
        let overlay = self.render_overlay(cx);

        macro_rules! on {
            ($d:expr, $($action:ident => |$this:ident, $window:ident, $cx:ident| $body:expr),* $(,)?) => {
                $d$(.on_action(cx.listener(|$this, _: &$action, $window, $cx| { $body; })))*
            };
        }
        let root = div()
            .size_full()
            .key_context("Latty")
            .on_modifiers_changed(cx.listener(|this, e: &ModifiersChangedEvent, _, cx| {
                // o link embaixo do mouse aparece e some com a tecla, em qualquer terminal
                let links = latty_base::links::key_held(&e.modifiers);
                if this.links != links {
                    this.links = links;
                    cx.notify();
                }
                let on = walk::on(&e.modifiers).is_some();
                if this.shift != on {
                    this.shift = on;
                    cx.notify();
                }
            }))
            .child(Self::wake_mouse())
            .flex()
            .flex_col()
            .bg(theme::c(theme::palette().base).opacity(config::get().opacidade))
            .font(theme::mono())
            .text_size(px(14.0))
            .text_color(theme::c(theme::palette().text));
        on!(root,
            FocusLeft => |this, window, cx| { this.strip.move_focus(Dir::Left); this.sync(window, cx) },
            FocusRight => |this, window, cx| { this.strip.move_focus(Dir::Right); this.sync(window, cx) },
            FocusUp => |this, window, cx| { this.strip.move_focus(Dir::Up); this.sync(window, cx) },
            FocusDown => |this, window, cx| { this.strip.move_focus(Dir::Down); this.sync(window, cx) },
            MoveLeft => |this, window, cx| { this.strip.move_tile(Dir::Left); this.sync(window, cx) },
            MoveRight => |this, window, cx| { this.strip.move_tile(Dir::Right); this.sync(window, cx) },
            MoveUp => |this, window, cx| { this.strip.move_tile(Dir::Up); this.sync(window, cx) },
            MoveDown => |this, window, cx| { this.strip.move_tile(Dir::Down); this.sync(window, cx) },
            Grow => |this, _w, cx| { this.strip.resize(config::get().passo); this.snap = true; cx.notify() },
            Shrink => |this, _w, cx| { this.strip.resize(-config::get().passo); this.snap = true; cx.notify() },
            ResetSizes => |this, _w, cx| { this.strip.reset_sizes(); this.snap = true; cx.notify() },
            ToggleZoom => |this, _w, cx| { this.strip.toggle_zoom(); this.snap = true; cx.notify() },
            CloseTile => |this, window, cx| this.close_focused(window, cx),
            RestoreSession => |this, window, cx| this.restore(window, cx),
            NewTerminal => |this, window, cx| { this.new_terminal(None, false, window, cx); },
            StackTerminal => |this, window, cx| { this.new_terminal(None, true, window, cx); },
            OpenClaude => |this, window, cx| this.open_claude(window, cx),
            OpenGemini => |this, window, cx| this.open_gemini(window, cx),
            OpenGpt => |this, window, cx| this.open_gpt(window, cx),
            OpenOverkill => |this, _w, cx| this.open_overkill(cx),
            ToggleExplorer => |this, window, cx| this.toggle_explorer(window, cx),
            ToggleGit => |this, window, cx| this.toggle_git(window, cx),
            ToggleNotes => |this, window, cx| this.toggle_notes(window, cx),
            ShowNotes => |this, window, cx| this.show_notes(true, window, cx),
            NewNote => |this, window, cx| this.new_note(window, cx),
            ReviewClaude => |this, window, cx| this.review_claude(window, cx),
            ShowExplorer => |this, window, cx| if this.explorer.is_none() || this.strip.focused() != this.explorer { this.toggle_explorer(window, cx) },
            ShowGit => |this, window, cx| if this.git.is_none() || this.strip.focused() != this.git { this.toggle_git(window, cx) },
            FocusTerminal => |this, window, cx| this.focus_terminal(window, cx),
            FindFile => |this, window, cx| this.find_file(window, cx),
            FindText => |this, window, cx| this.find_text(window, cx),
            Palette => |this, window, cx| this.palette(window, cx),
            TileMenu => |this, window, cx| this.tile_menu(window, cx),
            ToggleMenu => |this, window, cx| this.toggle_menu(window, cx),
            Preferences => |this, window, cx| this.open_menu(true, false, window, cx),
            Save => |this, window, cx| if let Some(id) = this.strip.focused() { this.save(id, false, window, cx) },
            ToggleHelp => |this, window, cx| this.toggle_help(window, cx),
            Learn => |this, _w, cx| this.learn(cx),
            LearnNext => |this, _w, cx| this.learn_next(cx),
            LearnStop => |this, _w, cx| this.learn_stop(cx),
            Run => |this, window, cx| this.run(window, cx),
            GoBack => |this, window, cx| this.go_back(window, cx),
            ShowBefore => |this, window, cx| if let Some((_, e)) = this.editor() { e.update(cx, |e, cx| e.toggle_before(window, cx)) },
            NextChange => |this, window, cx| if let Some((_, e)) = this.editor() { e.update(cx, |e, cx| e.next_change(false, window, cx)) },
            PreviousChange => |this, window, cx| if let Some((_, e)) = this.editor() { e.update(cx, |e, cx| e.next_change(true, window, cx)) },
            NextProblem => |this, window, cx| if let Some((_, e)) = this.editor() { e.update(cx, |e, cx| e.next_problem(false, window, cx)) },
            PreviousProblem => |this, window, cx| if let Some((_, e)) = this.editor() { e.update(cx, |e, cx| e.next_problem(true, window, cx)) },
            References => |this, _w, cx| if let Some((_, e)) = this.editor() { e.update(cx, |e, cx| e.find_references(cx)) },
            Quit => |this, window, cx| if this.should_close(window, cx) { window.remove_window() },
        )
        .child(bar)
        .child(
            div()
                .relative()
                .flex_1()
                .mx(px(PAD))
                .overflow_hidden()
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .when(home.is_some(), |d| d.opacity(0.0))
                        .children(tiles),
                )
                .children(home),
        )
        .children(lesson)
        .child(foot)
        .children(overlay)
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

    pub fn git_welcoming(&self, cx: &App) -> bool {
        let git = self.git.and_then(|id| self.tiles.get(&id));
        matches!(git, Some(Tile::Git(g)) if g.read(cx).welcoming())
    }

    pub fn notes_view(&self) -> Option<Entity<NotesView>> {
        self.notes_view.clone()
    }

    pub fn has_git(&self) -> bool {
        self.git.is_some()
    }

    pub fn focused_editor(&self) -> Option<Entity<FileEditor>> {
        match &self.tiles[&self.strip.focused()?] {
            Tile::Editor(e) => Some(e.clone()),
            _ => None,
        }
    }

    pub fn session_now(&self, cx: &App) -> Session {
        self.session(cx)
    }

    pub fn focused_pdf(&self) -> Option<Entity<PdfView>> {
        match &self.tiles[&self.strip.focused()?] {
            Tile::Pdf(v) => Some(v.clone()),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn focused_table(&self) -> Option<Entity<DataView>> {
        match &self.tiles[&self.strip.focused()?] {
            Tile::Table(t) => Some(t.clone()),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn focused_picture(&self) -> Option<Entity<PictureView>> {
        match &self.tiles[&self.strip.focused()?] {
            Tile::Picture(v) => Some(v.clone()),
            _ => None,
        }
    }

    pub fn focused_notebook(&self) -> Option<Entity<Notebook>> {
        self.notebook()
    }

    pub fn focus_editor(
        &mut self,
        editor: &Entity<FileEditor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = editor.read(cx).path().to_path_buf();
        self.open_file(path, None, window, cx);
    }

    pub fn open_path(
        &mut self,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_file(path.into(), None, window, cx);
    }

    pub fn close(&mut self, id: TileId, window: &mut Window, cx: &mut Context<Self>) {
        self.remove(id, window, cx);
    }

    /// Títulos dos tiles que chamaram a pessoa.
    pub fn calling(&self, cx: &App) -> Vec<String> {
        let calls = self.calls.iter();
        calls.map(|id| self.title(*id, cx).1.to_string()).collect()
    }

    pub fn git_branch(&self) -> Option<String> {
        Some(self.git_info.as_ref()?.1.as_ref()?.branch.clone())
    }

    pub fn mode_name(&self) -> SharedString {
        self.mode().0
    }

    pub fn edit_mode_name(&self, cx: &App) -> &'static str {
        self.edit_mode(cx).map_or("", |m| m.0)
    }

    pub fn help_page(&self, cx: &App) -> Option<&'static str> {
        match &self.overlay {
            Overlay::Help(keys) => Some(keys.read(cx).page()),
            _ => None,
        }
    }

    /// A pasta que o tile de Git mostra, se ele estiver aberto.
    pub fn git_shown(&self, cx: &App) -> Option<PathBuf> {
        match self.tiles.get(&self.git?)? {
            Tile::Git(g) => Some(g.read(cx).dir().to_path_buf()),
            _ => None,
        }
    }

    pub fn menu_tab(&self, cx: &App) -> Option<usize> {
        match &self.overlay {
            Overlay::Menu(menu) => Some(menu.read(cx).tab()),
            _ => None,
        }
    }

    /// O passo do tutorial, se ele estiver aberto.
    pub fn lesson(&self) -> Option<usize> {
        self.tutorial.as_ref().map(Tutorial::at)
    }

    pub fn git_focused(&self) -> bool {
        self.git.is_some() && self.strip.focused() == self.git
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
