//! Tile de terminal: o motor do Alacritty por trás, desenhado pelo GPUI.

use std::{borrow::Cow, collections::HashMap, ops::Range, path::PathBuf, sync::Arc};

use alacritty_terminal::{
    event::{Event, EventListener, WindowSize},
    event_loop::{EventLoop, EventLoopSender, Msg},
    grid::{Dimensions, Scroll},
    index::{Column, Line, Point as GridPoint, Side},
    selection::{Selection, SelectionType},
    sync::FairMutex,
    term::{Config, Term, TermMode, cell::Flags, viewport_to_point},
    tty::{self, Shell},
    vte::ansi::CursorShape,
};
use futures::{StreamExt, channel::mpsc};
use gpui::{
    App, BorderStyle, Bounds, ClipboardItem, ContentMask, Context, CursorStyle, DispatchPhase,
    Element, ElementId, ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle,
    Focusable, FontStyle, FontWeight, GlobalElementId, Hitbox, HitboxBehavior, Hsla,
    InspectorElementId, KeyDownEvent, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, ShapedLine, SharedString,
    StrikethroughStyle, Style, TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, div,
    fill, point, prelude::*, px, quad, relative, size,
};

use gpui_component::{
    Sizable,
    input::{Input, InputEvent, InputState, Search},
};
use latty_base::{config, theme};

use crate::{
    alerts, ansi, dropped,
    find::{self, Hit},
    keys,
    links::{self, Link, Target},
    remote,
};

gpui::actions!(
    terminal,
    [Copy, Paste, PageUp, PageDown, FindUp, FindDown, FindClose]
);

/// De quanto em quanto tempo a busca conta de novo, com texto novo chegando.
const RECOUNT: std::time::Duration = std::time::Duration::from_millis(300);

pub enum TerminalEvent {
    /// Clicaram num arquivo, talvez numa linha (a partir de 1).
    Open(PathBuf, Option<u32>),
    TitleChanged,
    /// Um programa tocou o sino: quer atenção.
    Bell,
    Exited,
}

/// Repassa os avisos da thread do terminal para a interface.
#[derive(Clone)]
struct Listener(mpsc::UnboundedSender<Event>);

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        self.0.unbounded_send(event).ok();
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct GridSize {
    cols: usize,
    rows: usize,
    cell_w: Pixels,
}

impl GridSize {
    fn window_size(&self) -> WindowSize {
        WindowSize {
            num_lines: self.rows as u16,
            num_cols: self.cols as u16,
            cell_width: f32::from(self.cell_w).round() as u16,
            cell_height: f32::from(theme::line_height()) as u16,
        }
    }
}

impl Dimensions for GridSize {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

/// A busca aberta num terminal.
struct Find {
    input: Entity<InputState>,
    query: Vec<char>,
    hits: Vec<Hit>,
    /// O achado em que a pessoa está.
    at: Option<usize>,
    /// Quantas linhas já tinham subido quando `hits` foi feito: com texto novo, tudo sobe.
    history: usize,
    /// De onde a busca começou, para voltar a partir dali a cada letra.
    from: GridPoint,
    /// Já há uma recontagem marcada.
    waiting: bool,
}

impl Find {
    /// As linhas que subiram desde a última contagem mudam o lugar de tudo.
    fn follow(&mut self, history: usize) {
        let up = history as i32 - self.history as i32;
        self.history = history;
        self.from.line -= up;
        for hit in &mut self.hits {
            hit.start.line -= up;
            hit.end.line -= up;
        }
    }

    fn current(&self) -> Option<Hit> {
        Some(self.hits[self.at?])
    }
}

pub struct Terminal {
    find: Option<Find>,
    term: Arc<FairMutex<Term<Listener>>>,
    pty: EventLoopSender,
    focus: FocusHandle,
    size: GridSize,
    origin: Point<Pixels>,
    title: SharedString,
    /// Acento ou texto ainda sendo composto pelo sistema (ex.: ´ esperando o a).
    composing: String,
    /// O botão do mouse desceu aqui e ainda não subiu.
    selecting: bool,
    /// Onde o mouse está, se estiver em cima deste terminal.
    mouse: Option<Point<Pixels>>,
    /// O link em que o botão desceu. Abre se subir no mesmo.
    pressed: Option<Link>,
    /// O link embaixo do mouse no último movimento, para redesenhar só quando muda.
    hover: Option<Link>,
    /// Processo do shell, para saber em que pasta ele está.
    pid: u32,
    scroll_rest: f32,
    /// Num mapa com zoom (o overkill), como ele aparece agora. `None`: num tile, que dita o tamanho.
    map: Option<OnMap>,
    /// A pessoa já mandou alguma coisa para ele.
    used: bool,
    /// Há algo escrito e ainda não enviado, e quantas vezes o Enter foi apertado.
    draft: bool,
    enters: u64,
}

/// Um terminal num mapa. O zoom só muda o desenho: linhas e colunas ficam as mesmas, senão o
/// programa teria que arrumar a tela de novo a cada passo.
#[derive(Clone, Copy)]
struct OnMap {
    scale: f32,
    /// É o terminal em uso: a rolagem é dele. Nos outros, ela move o mapa.
    live: bool,
}

impl EventEmitter<TerminalEvent> for Terminal {}

/// Um shell já rodando, ainda sem tela.
pub struct Session {
    term: Arc<FairMutex<Term<Listener>>>,
    pty: EventLoopSender,
    events: mpsc::UnboundedReceiver<Event>,
    size: GridSize,
    pid: u32,
}

#[cfg(target_os = "macos")]
fn folder_of(pid: u32) -> Option<PathBuf> {
    use std::{ffi::CStr, mem, os::unix::ffi::OsStrExt};
    // SAFETY: a struct só tem números e texto, então zerada é válida; o sistema
    // escreve no máximo `size` bytes nela e o caminho sempre termina em zero.
    unsafe {
        let mut info: libc::proc_vnodepathinfo = mem::zeroed();
        let size = mem::size_of_val(&info) as libc::c_int;
        let wrote = libc::proc_pidinfo(
            pid as libc::c_int,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            (&raw mut info).cast(),
            size,
        );
        if wrote != size {
            return None;
        }
        let path = CStr::from_ptr((&raw const info.pvi_cdir.vip_path).cast());
        let path = std::ffi::OsStr::from_bytes(path.to_bytes());
        (!path.is_empty()).then(|| path.into())
    }
}

#[cfg(not(target_os = "macos"))]
fn folder_of(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

fn prompt_path() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join(".cache/latty/prompt.toml"))
}

/// Grava o prompt minimalista e diz onde ficou. `None` = usar o do usuário.
fn prompt_file() -> Option<PathBuf> {
    let path = prompt_path()?;
    let text = include_str!("prompt.toml");
    if std::fs::read_to_string(&path).ok().as_deref() != Some(text) {
        std::fs::create_dir_all(path.parent()?).ok()?;
        std::fs::write(&path, text).ok()?;
    }
    Some(path)
}

/// O latty aberto de dentro de um terminal do latty herda o prompt de lá, e aí
/// desligar a opção não teria efeito.
pub fn inherited_prompt() -> bool {
    std::env::var_os("STARSHIP_CONFIG").map(PathBuf::from) == prompt_path()
}

/// `command` roda dentro do shell do usuário; `None` abre o shell normal.
pub fn spawn(command: Option<&str>, cwd: PathBuf) -> std::io::Result<Session> {
    let size = GridSize {
        cols: 80,
        rows: 24,
        cell_w: px(9.0),
    };
    let (tx, events) = mpsc::unbounded();
    let listener = Listener(tx);
    let config = Config {
        kitty_keyboard: true,
        ..Default::default()
    };
    let term = Arc::new(FairMutex::new(Term::new(config, &size, listener.clone())));

    // -l -i: carrega o .zshrc, para o PATH existir mesmo abrindo pelo Finder
    let shell = std::env::var("SHELL")
        .ok()
        .or(command.map(|_| "/bin/sh".into()));
    let shell = shell.map(|program| {
        // chamar o shell direto também evita a linha "Last login"
        let mut args = vec!["-l".to_string(), "-i".into()];
        if let Some(cmd) = command {
            args.extend(["-c".into(), format!("exec {cmd}")]);
        }
        Shell::new(program, args)
    });
    let mut env = HashMap::from(
        [
            ("TERM", "xterm-256color"),
            ("COLORTERM", "truecolor"),
            ("TERM_PROGRAM", "latty"),
            ("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION")),
        ]
        .map(|(k, v)| (k.to_string(), v.to_string())),
    );
    // aberto pelo Dock não há idioma definido, e os acentos sairiam errados
    if ["LANG", "LC_ALL", "LC_CTYPE"]
        .iter()
        .all(|k| std::env::var_os(k).is_none_or(|v| v.is_empty()))
    {
        let lang = if cfg!(target_os = "macos") {
            "en_US.UTF-8"
        } else {
            "C.UTF-8"
        };
        env.insert("LANG".into(), lang.into());
    }
    if config::get().prompt_minimo
        && let Some(path) = prompt_file()
    {
        env.insert("STARSHIP_CONFIG".into(), path.to_string_lossy().into());
    }
    // sempre, mesmo vazio: o latty aberto de dentro de outro herdaria o de lá
    env.insert(
        remote::SOCKET.into(),
        remote::here().to_string_lossy().into(),
    );
    let options = tty::Options {
        shell,
        working_directory: Some(cwd),
        drain_on_exit: true,
        env,
    };
    let pty = tty::new(&options, size.window_size(), 0)?;
    let pid = pty.child().id();
    let event_loop = EventLoop::new(term.clone(), listener, pty, true, false)?;
    let pty = event_loop.channel();
    event_loop.spawn();
    Ok(Session {
        term,
        pty,
        events,
        size,
        pid,
    })
}

impl Terminal {
    pub fn new(title: impl Into<SharedString>, session: Session, cx: &mut Context<Self>) -> Self {
        let Session {
            term,
            pty,
            events: mut rx,
            size,
            pid,
        } = session;
        cx.spawn(async move |this, cx| {
            while let Some(first) = rx.next().await {
                let mut batch = vec![first];
                while let Ok(event) = rx.try_recv() {
                    batch.push(event);
                }
                let alive = this.update(cx, |this, cx| {
                    for event in batch {
                        this.on_event(event, cx);
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            find: None,
            term,
            pty,
            focus: cx.focus_handle(),
            size,
            origin: Point::default(),
            title: title.into(),
            composing: String::new(),
            selecting: false,
            mouse: None,
            hover: None,
            pressed: None,
            pid,
            scroll_rest: 0.0,
            map: None,
            used: false,
            draft: false,
            enters: 0,
        }
    }

    /// Pasta em que o shell está agora (muda com o `cd`).
    pub fn folder(&self) -> Option<PathBuf> {
        folder_of(self.pid)
    }

    /// O programa rodando agora, se o shell não estiver livre.
    pub fn program(&self) -> Option<String> {
        alerts::program(self.pid)
    }

    pub fn used(&self) -> bool {
        self.used
    }

    /// Pode haver algo escrito e não enviado. Na dúvida (apagaram letra por letra), diz que sim.
    pub fn draft(&self) -> bool {
        self.draft
    }

    pub fn enters(&self) -> u64 {
        self.enters
    }

    pub fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn on_event(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Title(t) if !t.trim().is_empty() => {
                self.title = t.trim().to_string().into();
                cx.emit(TerminalEvent::TitleChanged);
            }
            Event::Bell => cx.emit(TerminalEvent::Bell),
            Event::PtyWrite(text) => self.write(text.into_bytes()),
            Event::ClipboardStore(_, text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text))
            }
            Event::ColorRequest(i, format) => {
                let color = self.term.lock().colors()[i];
                let color = color.unwrap_or_else(|| ansi::unpack(ansi::indexed(i)));
                self.write(format(color).into_bytes());
            }
            Event::TextAreaSizeRequest(format) => {
                self.write(format(self.size.window_size()).into_bytes())
            }
            Event::Wakeup => self.recount_soon(cx),
            Event::Exit | Event::ChildExit(_) => cx.emit(TerminalEvent::Exited),
            // ClipboardLoad fica sem resposta de propósito: um programa não
            // deve ler o que você copiou sem você colar.
            _ => {}
        }
    }

    fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let bytes = bytes.into();
        if !bytes.is_empty() {
            self.pty.send(Msg::Input(bytes)).ok();
        }
    }

    /// Digitação do usuário: volta para o fim da rolagem e limpa a seleção.
    fn input(&mut self, bytes: impl Into<Cow<'static, [u8]>>, cx: &mut Context<Self>) {
        let bytes = bytes.into();
        match &*bytes {
            b"\r" => {
                self.draft = false;
                self.enters += 1;
            }
            // Ctrl+C limpa o que estava escrito
            [0x03] => self.draft = false,
            // setas e outras teclas que não escrevem
            [0x1b, rest @ ..] if !rest.starts_with(b"[200~") => {}
            _ => self.draft = true,
        }
        self.used = true;
        // voltou a escrever: a busca acabou
        self.find = None;
        let mut term = self.term.lock();
        term.scroll_display(Scroll::Bottom);
        term.selection = None;
        drop(term);
        self.write(bytes);
        cx.notify();
    }

    fn resize(&mut self, new: GridSize) {
        if new != self.size {
            self.size = new;
            self.term.lock().resize(new);
            self.pty.send(Msg::Resize(new.window_size())).ok();
        }
    }

    /// Passa a viver num mapa, com este tamanho até fechar.
    pub fn put_on_map(&mut self, cols: usize, rows: usize, cell_w: Pixels) {
        self.map = Some(OnMap {
            scale: 1.0,
            live: false,
        });
        self.resize(GridSize { cols, rows, cell_w });
    }

    /// Como o mapa o mostra agora.
    pub fn show_on_map(&mut self, scale: f32, live: bool) {
        self.map = Some(OnMap { scale, live });
    }

    fn scale(&self) -> f32 {
        self.map.map_or(1.0, |m| m.scale)
    }

    /// Largura e altura de uma célula na tela.
    fn cell(&self) -> (Pixels, Pixels) {
        let scale = self.scale();
        (self.size.cell_w * scale, theme::line_height() * scale)
    }

    /// O tamanho da letra na tela. Com zoom, anda de 1/4 em 1/4 de ponto: cada tamanho fica
    /// guardado na placa de vídeo, e um zoom suave criaria centenas.
    fn font_size(&self) -> Pixels {
        match self.scale() {
            1.0 => theme::font_size(),
            s => px(((f32::from(theme::font_size()) * s * 4.0).round() / 4.0).max(1.0)),
        }
    }

    fn key_down(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        // enquanto um acento está sendo composto, quem manda é o sistema
        if !self.composing.is_empty() {
            return;
        }
        let mode = *self.term.lock().mode();
        if let Some(bytes) = keys::to_bytes(&e.keystroke, mode) {
            self.input(bytes, cx);
            cx.stop_propagation();
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        self.copy_selection(cx);
    }

    /// A pessoa arrastou e selecionou. Uma ou duas letras são só a mão tremendo no clique.
    fn selected(&self) -> bool {
        let text = self.term.lock().selection_to_string();
        text.is_some_and(|t| t.chars().count() > 2)
    }

    fn copy_selection(&self, cx: &mut Context<Self>) {
        let text = self.term.lock().selection_to_string();
        if let Some(text) = text.filter(|t| !t.is_empty()) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        match item.text() {
            Some(text) => self.paste_text(&text, cx),
            // só imagem: o Claude Code busca ele mesmo quando recebe Ctrl+V
            None => self.input(vec![0x16], cx),
        }
    }

    /// O programa aceita texto colado de uma vez, sem tomar cada linha por um Enter.
    pub fn takes_paste(&self) -> bool {
        self.term.lock().mode().contains(TermMode::BRACKETED_PASTE)
    }

    pub fn press_enter(&mut self, cx: &mut Context<Self>) {
        self.input(b"\r".as_slice(), cx);
    }

    pub fn paste_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let bracketed = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
        let bytes = if bracketed {
            // sem ESC dentro do texto, senão ele poderia "sair" da colagem e
            // executar comandos
            format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', ""))
        } else {
            text.replace("\r\n", "\r").replace('\n', "\r")
        };
        self.input(bytes.into_bytes(), cx);
    }

    /// Arrastaram arquivos para cá: escreve onde eles estão. O Claude troca o caminho de
    /// uma imagem pela imagem.
    pub fn drop_files(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let folder = std::env::home_dir().map(|h| h.join(".cache/latty/arrastados"));
        let keep = |p: &PathBuf| match &folder {
            Some(folder) => dropped::keep(p, folder),
            None => p.clone(),
        };
        let paths: Vec<_> = paths.iter().map(keep).collect();
        let text = dropped::text(&paths);
        if !text.is_empty() {
            self.paste_text(&text, cx);
        }
    }

    /// Escreve na linha de comando, sem apertar Enter.
    pub fn type_text(&mut self, text: &'static str, cx: &mut Context<Self>) {
        self.input(text.as_bytes(), cx);
    }

    fn page_up(&mut self, _: &PageUp, _: &mut Window, cx: &mut Context<Self>) {
        self.term.lock().scroll_display(Scroll::PageUp);
        cx.notify();
    }

    fn page_down(&mut self, _: &PageDown, _: &mut Window, cx: &mut Context<Self>) {
        self.term.lock().scroll_display(Scroll::PageDown);
        cx.notify();
    }

    /// Abre a busca, ou volta para ela.
    fn open_find(&mut self, _: &Search, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(find) = &self.find {
            find.input.update(cx, |input, cx| {
                input.select_all(window, cx);
                input.focus(window, cx);
            });
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Buscar no terminal"));
        input.update(cx, |input, cx| input.focus(window, cx));
        cx.subscribe(&input, |this, input, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                let query = find::query(&input.read(cx).value());
                if let Some(find) = &mut this.find {
                    find.query = query;
                    find.at = None;
                }
                this.recount();
                this.step(true, cx);
            }
        })
        .detach();
        let term = self.term.lock();
        let bottom = term.bottommost_line() - term.grid().display_offset();
        let from = GridPoint::new(bottom, Column(term.columns() - 1));
        let history = term.history_size();
        drop(term);
        self.find = Some(Find {
            input,
            query: Vec::new(),
            hits: Vec::new(),
            at: None,
            history,
            from,
            waiting: false,
        });
        cx.notify();
    }

    fn close_find(&mut self, _: &FindClose, window: &mut Window, cx: &mut Context<Self>) {
        // a tela fica onde está: a pessoa achou o que queria ler
        self.find = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Procura de novo em tudo, sem sair do achado em que a pessoa está.
    fn recount(&mut self) {
        let Some(find) = &mut self.find else {
            return;
        };
        let term = self.term.lock();
        find.follow(term.history_size());
        let was = find.current();
        find.hits = find::hits(
            &term,
            &find.query,
            term.topmost_line(),
            term.bottommost_line(),
        );
        find.at = was.and_then(|was| find.hits.iter().position(|h| *h == was));
        // perdeu o lugar (o terminal encheu e apagou linhas antigas): continua dali perto
        if let (Some(was), None) = (was, find.at) {
            find.from = was.start;
        }
    }

    /// Chegou texto: conta de novo daqui a pouco, e uma vez só se vier muito.
    fn recount_soon(&mut self, cx: &mut Context<Self>) {
        let Some(find) = &mut self.find else {
            return;
        };
        if find.query.is_empty() || std::mem::replace(&mut find.waiting, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RECOUNT).await;
            this.update(cx, |this, cx| {
                if let Some(find) = &mut this.find {
                    find.waiting = false;
                }
                this.recount();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Vai para o achado de cima (o mais antigo) ou de baixo, dando a volta no fim.
    fn step(&mut self, up: bool, cx: &mut Context<Self>) {
        let rows = self.size.rows as i32;
        let Some(find) = &mut self.find else {
            return;
        };
        cx.notify();
        let n = find.hits.len();
        if n == 0 {
            find.at = None;
            return;
        }
        // os achados estão em ordem, de cima para baixo
        let before = find.hits.partition_point(|h| h.start <= find.from);
        let at = match (find.at, up) {
            (Some(at), true) => (at + n - 1) % n,
            (Some(at), false) => (at + 1) % n,
            (None, true) => (before + n - 1) % n,
            (None, false) => before % n,
        };
        find.at = Some(at);
        let line = find.hits[at].start.line.0;
        let mut term = self.term.lock();
        let offset = term.grid().display_offset() as i32;
        // as duas linhas de cima ficam atrás da barra da busca
        if !(2..rows).contains(&(line + offset)) {
            let middle = (rows / 2 - line).clamp(0, term.history_size() as i32);
            term.scroll_display(Scroll::Delta(middle - offset));
        }
    }

    fn find_up(&mut self, _: &FindUp, _: &mut Window, cx: &mut Context<Self>) {
        self.recount();
        self.step(true, cx);
    }

    fn find_down(&mut self, _: &FindDown, _: &mut Window, cx: &mut Context<Self>) {
        self.recount();
        self.step(false, cx);
    }

    /// Os achados que estão na tela, e qual é o atual.
    fn marks(&self) -> Marks {
        let Some(find) = self.find.as_ref().filter(|f| !f.query.is_empty()) else {
            return Marks::default();
        };
        let term = self.term.lock();
        let top = Line(-(term.grid().display_offset() as i32));
        let bottom = top + (term.screen_lines() - 1);
        // o texto pode ter andado desde a última contagem
        let up = term.history_size() as i32 - find.history as i32;
        let now = find.current().map(|mut h| {
            h.start.line -= up;
            h.end.line -= up;
            h
        });
        Marks {
            all: find::hits(&term, &find.query, top, bottom),
            now,
        }
    }

    /// Quantos achou, e em qual está. De baixo para cima, como a busca anda.
    fn count(&self) -> String {
        match &self.find {
            Some(f) if f.query.is_empty() => String::new(),
            Some(f) if f.hits.is_empty() => "nada".into(),
            Some(f) => match f.at {
                Some(at) => format!("{} de {}", f.hits.len() - at, f.hits.len()),
                None => f.hits.len().to_string(),
            },
            None => String::new(),
        }
    }

    fn render_find(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let find = self.find.as_ref()?;
        let p = theme::palette();
        let count = self.count();
        let color = if count == "nada" { p.red } else { p.subtext };
        let bar = div()
            .key_context("Find")
            .debug_selector(|| "busca-terminal".into())
            .on_action(cx.listener(Self::find_up))
            .on_action(cx.listener(Self::find_down))
            .on_action(cx.listener(Self::close_find))
            .occlude()
            .absolute()
            .top_0()
            .right_0()
            .w(px(340.0))
            .max_w_full()
            .p_1()
            .pr_3()
            .flex()
            .items_center()
            .gap_2()
            .rounded(theme::small_radius())
            .border_1()
            .border_color(theme::c(p.surface1))
            .bg(theme::c(p.mantle))
            .text_size(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&find.input).appearance(false).small()),
            )
            .child(div().flex_none().text_color(theme::c(color)).child(count))
            .child(
                div()
                    .flex_none()
                    .text_color(theme::c(p.overlay0))
                    .child("↑↓"),
            );
        Some(bar)
    }

    #[cfg(test)]
    pub fn finding(&self) -> Option<String> {
        self.find.as_ref().map(|_| self.count())
    }

    /// O texto do achado atual, do jeito que aparece na tela. Vazio se estiver fora dela.
    #[cfg(test)]
    pub fn found(&self) -> String {
        let marks = self.marks();
        let Some(now) = marks.now.filter(|n| marks.all.contains(n)) else {
            return String::new();
        };
        let term = self.term.lock();
        term.bounds_to_string(now.start, GridPoint::new(now.end.line, term.last_column()))
    }

    /// Célula embaixo do mouse: coluna, linha da tela e lado da célula.
    fn cell_at(&self, p: Point<Pixels>) -> (usize, usize, Side) {
        let (cw, lh) = self.cell();
        let x = ((p.x - self.origin.x) / cw).max(0.0);
        let y = ((p.y - self.origin.y) / lh).max(0.0);
        let side = if x.fract() < 0.5 && x < self.size.cols as f32 {
            Side::Left
        } else {
            Side::Right
        };
        (
            (x as usize).min(self.size.cols - 1),
            (y as usize).min(self.size.rows - 1),
            side,
        )
    }

    /// O link embaixo do mouse, se houver. Arquivos, só com `files`.
    fn link_at(&self, p: Point<Pixels>, files: bool) -> Option<Link> {
        let (cw, lh) = self.cell();
        let grid = size(cw * self.size.cols as f32, lh * self.size.rows as f32);
        if !Bounds::new(self.origin, grid).contains(&p) {
            return None;
        }
        let (col, row, _) = self.cell_at(p);
        let folder = files.then(|| self.folder()).flatten();
        let term = self.term.lock();
        let at = viewport_to_point(
            term.grid().display_offset(),
            GridPoint::new(row, Column(col)),
        );
        links::link_at(&term, at, files, folder.as_deref())
    }

    fn mouse_down(&mut self, e: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.pressed = None;
        if latty_base::links::key_held(&e.modifiers) {
            self.pressed = self.link_at(e.position, true);
            if self.pressed.is_some() {
                return;
            }
        } else if e.click_count == 1 {
            // um clique abre a página; se arrastar, é seleção
            self.pressed = self.link_at(e.position, false);
        }
        self.selecting = true;
        let (col, row, side) = self.cell_at(e.position);
        let kind = match e.click_count {
            2 => SelectionType::Semantic,
            3 => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        let mut term = self.term.lock();
        let at = viewport_to_point(
            term.grid().display_offset(),
            GridPoint::new(row, Column(col)),
        );
        term.selection = Some(Selection::new(kind, at, side));
        cx.notify();
    }

    /// Soltou o botão, dentro ou fora do tile: o que ficou selecionado é copiado.
    fn mouse_up(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let dragged = self.selecting && self.selected();
        if let Some(link) = self.pressed.take().filter(|_| !dragged) {
            if std::mem::take(&mut self.selecting) {
                self.term.lock().selection = None;
                cx.notify();
            }
            let files = matches!(link.target, Target::File(..));
            let same = self.link_at(e.position, files);
            if same.is_some_and(|l| l.target == link.target) {
                match link.target {
                    Target::Url(url) => cx.open_url(&url),
                    Target::File(path, line) => cx.emit(TerminalEvent::Open(path, line)),
                }
            }
            return;
        }
        if std::mem::take(&mut self.selecting) && config::get().copiar_ao_selecionar != "nao" {
            self.copy_selection(cx);
        }
    }

    fn mouse_move(&mut self, e: &MouseMoveEvent, over: bool, cx: &mut Context<Self>) {
        let was = self.mouse;
        self.mouse = over.then_some(e.position);
        // o sublinhado do link acompanha o mouse; sem a tecla, só redesenha se o link mudou
        if was != self.mouse {
            let hover = self.mouse.filter(|_| !self.selecting);
            let hover = hover.and_then(|p| self.link_at(p, false));
            if latty_base::links::key_held(&e.modifiers) || hover != self.hover {
                cx.notify();
            }
            self.hover = hover;
        }
        if !self.selecting || e.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let (col, row, side) = self.cell_at(e.position);
        let mut term = self.term.lock();
        let at = viewport_to_point(
            term.grid().display_offset(),
            GridPoint::new(row, Column(col)),
        );
        if let Some(s) = term.selection.as_mut() {
            s.update(at, side);
            cx.notify();
        }
    }

    fn scroll(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        // no mapa, a rolagem pode ser para andar por ele ou dar zoom
        if let Some(map) = self.map
            && (!map.live || latty_base::links::key_held(&e.modifiers))
        {
            return;
        }
        self.scroll_rest += match e.delta {
            ScrollDelta::Lines(l) => l.y * 3.0,
            ScrollDelta::Pixels(p) => p.y / theme::line_height(),
        };
        let lines = self.scroll_rest.trunc() as i32;
        if lines == 0 {
            return;
        }
        self.scroll_rest -= lines as f32;
        let mode = *self.term.lock().mode();
        let times = lines.unsigned_abs() as usize;
        if mode.intersects(TermMode::MOUSE_MODE) && mode.contains(TermMode::SGR_MOUSE) {
            let (col, row, _) = self.cell_at(e.position);
            let button = if lines > 0 { 64 } else { 65 };
            self.write(
                format!("\x1b[<{button};{};{}M", col + 1, row + 1)
                    .repeat(times)
                    .into_bytes(),
            );
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            self.write(
                (if lines > 0 { "\x1bOA" } else { "\x1bOB" })
                    .repeat(times)
                    .into_bytes(),
            );
        } else {
            self.term.lock().scroll_display(Scroll::Delta(lines));
            cx.notify();
        }
    }

    /// Texto que está na tela, linha por linha (usado nos testes).
    #[cfg(test)]
    pub fn screen(&self) -> String {
        let term = self.term.lock();
        let mut out = String::new();
        let mut line = None;
        for cell in term.renderable_content().display_iter {
            if line
                .replace(cell.point.line)
                .is_some_and(|l| l != cell.point.line)
            {
                out.push('\n');
            }
            if !cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                out.push(cell.c);
            }
        }
        out
    }

    #[cfg(test)]
    pub fn grid(&self) -> (usize, usize) {
        let term = self.term.lock();
        (term.columns(), term.screen_lines())
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.pty.send(Msg::Shutdown).ok();
    }
}

impl Focusable for Terminal {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Terminal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let find = self.render_find(cx);
        let screen = div()
            .size_full()
            .key_context("Terminal")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::page_up))
            .on_action(cx.listener(Self::page_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::scroll))
            .child(Screen(cx.entity()));
        // a barra fica ao lado, e não dentro: o que se digita nela não vai para o shell
        div()
            .relative()
            .size_full()
            .on_action(cx.listener(Self::open_find))
            .child(screen)
            .children(find)
    }
}

/// Entrada de texto pelo sistema: letras comuns, acentos, emojis, ditado.
impl EntityInputHandler for Terminal {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self.composing.encode_utf16().count();
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.composing.is_empty()).then(|| 0..self.composing.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.composing.clear();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composing.clear();
        self.input(text.to_string().into_bytes(), cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composing = text.to_string();
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let p = self.term.lock().grid().cursor.point;
        let (cw, lh) = self.cell();
        let at = point(cw * p.column.0 as f32, lh * p.line.0.max(0) as f32);
        Some(Bounds::new(bounds.origin + at, size(cw, lh)))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

// ------------------------------------------------------------------ desenho

/// Pedaço de texto com o mesmo estilo, começando numa célula.
struct Run {
    row: usize,
    col: usize,
    cells: usize,
    text: String,
    fg: u32,
    flags: Flags,
}

/// O que a busca pinta na tela.
#[derive(Default)]
struct Marks {
    all: Vec<Hit>,
    now: Option<Hit>,
}

struct Frame {
    backgrounds: Vec<(usize, usize, usize, Hsla)>, // linha, coluna, células, cor
    lines: Vec<(usize, usize, ShapedLine)>,
    boxes: Vec<(usize, usize, char, Hsla)>,
    cursor: Option<(usize, usize, usize, CursorShape)>,
    cell_w: Pixels,
    /// Células do link embaixo do mouse, com a tecla de abrir apertada.
    link: Vec<(usize, usize)>,
    hitbox: Option<Hitbox>,
}

struct Screen(Entity<Terminal>);

impl Element for Screen {
    type RequestLayoutState = ();
    type PrepaintState = Frame;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Frame {
        let text_system = window.text_system().clone();
        let font_id = text_system.resolve_font(&theme::mono());
        let cell_w = text_system
            .ch_advance(font_id, theme::font_size())
            .unwrap_or(px(9.0));
        let grid = self.0.update(cx, |t, _| {
            t.origin = bounds.origin;
            if t.map.is_none() {
                t.resize(GridSize {
                    cols: ((bounds.size.width / cell_w) as usize).max(2),
                    rows: ((bounds.size.height / theme::line_height()) as usize).max(1),
                    cell_w,
                });
            }
            t.size
        });

        let terminal = self.0.read(cx);
        let (cell_w, _) = terminal.cell();
        let font_size = terminal.font_size();
        let (runs, mut frame) = {
            let marks = terminal.marks();
            snapshot(&terminal.term.lock(), &marks, cell_w)
        };
        for run in runs {
            let mut font = theme::mono();
            if run.flags.contains(Flags::BOLD) {
                font.weight = FontWeight::BOLD;
            }
            if run.flags.contains(Flags::ITALIC) {
                font.style = FontStyle::Italic;
            }
            let mut color = theme::c(run.fg);
            if run.flags.contains(Flags::DIM) {
                color.a = 0.6;
            }
            let style =
                TextRun {
                    len: run.text.len(),
                    font,
                    color,
                    background_color: None,
                    underline: run.flags.intersects(Flags::ALL_UNDERLINES).then(|| {
                        UnderlineStyle {
                            thickness: px(1.0),
                            color: Some(color),
                            wavy: run.flags.contains(Flags::UNDERCURL),
                        }
                    }),
                    strikethrough: run.flags.contains(Flags::STRIKEOUT).then(|| {
                        StrikethroughStyle {
                            thickness: px(1.0),
                            color: Some(color),
                        }
                    }),
                };
            // largura fixa por célula, menos em caracteres largos e compostos
            let force = (run.cells == run.text.chars().count()).then_some(cell_w);
            let line = text_system.shape_line(run.text.into(), font_size, &[style], force);
            frame.lines.push((run.row, run.col, line));
        }
        // arquivos, só com a tecla; páginas, sempre que o mouse passa
        let files = latty_base::links::key_held(&window.modifiers());
        if !terminal.selecting
            && let Some(link) = terminal.mouse.and_then(|p| terminal.link_at(p, files))
        {
            let offset = terminal.term.lock().grid().display_offset() as i32;
            let rows = 0..grid.rows as i32;
            let cells = link.cells.iter().map(|p| (p.line.0 + offset, p.column.0));
            frame.link = cells
                .filter(|(row, _)| rows.contains(row))
                .map(|(row, col)| (row as usize, col))
                .collect();
        }
        frame.hitbox = Some(window.insert_hitbox(bounds, HitboxBehavior::Normal));
        frame
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        frame: &mut Frame,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (focus, composing, (_, lh), font_size, scale) = {
            let t = self.0.read(cx);
            let (focus, composing) = (t.focus.clone(), t.composing.clone());
            (focus, composing, t.cell(), t.font_size(), t.scale())
        };
        // na janela toda, para a seleção seguir o mouse mesmo fora do tile
        let terminal = self.0.clone();
        let hitbox = frame.hitbox.clone();
        if let Some(hitbox) = hitbox.as_ref().filter(|_| !frame.link.is_empty()) {
            window.set_cursor_style(CursorStyle::PointingHand, hitbox);
        }
        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble {
                let over = hitbox.as_ref().is_some_and(|h| h.is_hovered(window));
                terminal.update(cx, |t, cx| t.mouse_move(e, over, cx));
            }
        });
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.0.clone()), cx);

        let cw = frame.cell_w;
        let dots = window.scale_factor();
        // com zoom, a borda de uma célula cai no meio de um ponto da tela, e sobrariam frestas
        let snap = |v: Pixels| match scale {
            1.0 => v,
            _ => px((f32::from(v) * dots).round() / dots),
        };
        let cell = |row: usize, col: usize, cells: usize| {
            let at = |row: usize, col: usize| {
                let p = bounds.origin + point(cw * col as f32, lh * row as f32);
                point(snap(p.x), snap(p.y))
            };
            Bounds::from_corners(at(row, col), at(row + 1, col + cells))
        };
        let p = theme::palette();
        let focused = focus.is_focused(window);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for (row, col, cells, color) in &frame.backgrounds {
                window.paint_quad(fill(cell(*row, *col, *cells), *color));
            }
            let cursor_color = theme::c(p.cursor);
            if let Some((row, col, cells, shape)) = frame.cursor {
                let b = cell(row, col, cells);
                match shape {
                    _ if !focused => window.paint_quad(quad(
                        b,
                        px(2.0),
                        gpui::transparent_black(),
                        px(1.0),
                        cursor_color.opacity(0.5),
                        BorderStyle::Solid,
                    )),
                    CursorShape::Beam => window
                        .paint_quad(fill(Bounds::new(b.origin, size(px(2.0), lh)), cursor_color)),
                    CursorShape::Underline => window.paint_quad(fill(
                        Bounds::new(
                            b.origin + point(px(0.0), lh - px(2.0)),
                            size(b.size.width, px(2.0)),
                        ),
                        cursor_color,
                    )),
                    // meio transparente, para a letra embaixo continuar legível
                    _ => window.paint_quad(fill(b, cursor_color.opacity(0.55))),
                }
            }
            for (row, col, ch, color) in &frame.boxes {
                paint_box(cell(*row, *col, 1), *ch, *color, window);
            }
            for (row, col, line) in &frame.lines {
                let at = cell(*row, *col, 1).origin;
                line.paint(at, lh, TextAlign::Left, None, window, cx).ok();
            }
            for (row, col) in &frame.link {
                let b = cell(*row, *col, 1);
                let at = b.origin + point(px(0.0), lh - px(2.0));
                let line = Bounds::new(at, size(b.size.width, px(1.0)));
                window.paint_quad(fill(line, theme::c(p.blue)));
            }
            if let (false, Some((row, col, ..))) = (composing.is_empty(), frame.cursor) {
                let color = theme::c(p.yellow);
                let run = TextRun {
                    len: composing.len(),
                    font: theme::mono(),
                    color,
                    background_color: Some(theme::c(p.surface0)),
                    underline: Some(UnderlineStyle {
                        thickness: px(1.0),
                        color: Some(color),
                        wavy: false,
                    }),
                    strikethrough: None,
                };
                let line =
                    window
                        .text_system()
                        .shape_line(composing.into(), font_size, &[run], None);
                line.paint(
                    cell(row, col, 1).origin,
                    lh,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
            }
        });
    }
}

/// Copia o que está na tela, juntando células vizinhas de mesmo estilo.
fn snapshot<T: EventListener>(term: &Term<T>, marks: &Marks, cell_w: Pixels) -> (Vec<Run>, Frame) {
    let p = theme::palette();
    let content = term.renderable_content();
    let offset = content.display_offset as i32;
    let rows = term.screen_lines();
    let mut runs: Vec<Run> = Vec::new();
    let mut backgrounds: Vec<(usize, usize, usize, Hsla)> = Vec::new();
    let mut boxes = Vec::new();
    let mut hits = marks.all.iter().peekable();

    for cell in content.display_iter {
        let row = (cell.point.line.0 + offset) as usize;
        let col = cell.point.column.0;
        let flags = cell.flags;
        let mut fg = ansi::resolve(cell.fg, flags.contains(Flags::BOLD), content.colors);
        let mut bg = ansi::resolve(cell.bg, false, content.colors);
        if flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        let selected = content.selection.is_some_and(|s| s.contains(cell.point));
        if selected {
            bg = p.surface1;
        }
        // os dois vêm na mesma ordem, então basta olhar o próximo
        while hits.next_if(|h| h.end < cell.point).is_some() {}
        let hit = hits.peek().filter(|h| h.contains(cell.point));
        let now = hit.is_some() && hit.copied() == marks.now.as_ref();
        if now {
            (fg, bg) = (p.on_accent, p.peach);
        }
        if bg != p.base || hit.is_some() {
            let color = match hit {
                Some(_) if !now => theme::c(p.yellow).opacity(0.3),
                _ => theme::c(bg),
            };
            match backgrounds.last_mut() {
                Some((r, c, n, k)) if *r == row && *c + *n == col && *k == color => *n += 1,
                _ => backgrounds.push((row, col, 1, color)),
            }
        }

        let hidden = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER | Flags::HIDDEN;
        if flags.intersects(hidden) {
            continue;
        }
        if is_box(cell.c) {
            let mut color = theme::c(fg);
            if flags.contains(Flags::DIM) {
                color.a = 0.6;
            }
            boxes.push((row, col, cell.c, color));
            continue;
        }
        let visible = Flags::ALL_UNDERLINES | Flags::STRIKEOUT;
        if matches!(cell.c, ' ' | '\t' | '\0') && !flags.intersects(visible) {
            continue;
        }
        let c = if cell.c.is_control() { ' ' } else { cell.c };
        let style =
            flags & (Flags::BOLD_ITALIC | Flags::DIM | Flags::STRIKEOUT | Flags::ALL_UNDERLINES);
        let extra = cell.zerowidth();
        // só texto simples é agrupado: o resto precisa cair exatamente na célula
        let simple = |c: char| c.is_ascii() || ('\u{a0}'..='\u{24f}').contains(&c);
        if let Some(r) = runs.last_mut()
            && r.row == row
            && r.col + r.cells == col
            && r.fg == fg
            && r.flags == style
            && extra.is_none()
            && simple(c)
            && r.text.chars().next_back().is_some_and(simple)
        {
            r.text.push(c);
            r.cells += 1;
            continue;
        }
        let mut text = String::from(c);
        text.extend(extra.into_iter().flatten());
        let cells = if flags.contains(Flags::WIDE_CHAR) {
            2
        } else {
            1
        };
        runs.push(Run {
            row,
            col,
            cells,
            text,
            fg,
            flags: style,
        });
    }

    let cursor = &content.cursor;
    let row = cursor.point.line.0 + offset;
    let cursor =
        (cursor.shape != CursorShape::Hidden && (0..rows as i32).contains(&row)).then(|| {
            let wide = term.grid()[cursor.point].flags.contains(Flags::WIDE_CHAR);
            (
                row as usize,
                cursor.point.column.0,
                1 + wide as usize,
                cursor.shape,
            )
        });
    (
        runs,
        Frame {
            backgrounds,
            lines: Vec::new(),
            boxes,
            cursor,
            cell_w,
            link: Vec::new(),
            hitbox: None,
        },
    )
}

// Linhas e blocos são desenhados à mão: com a fonte, sobrariam frestas entre
// uma linha e outra do terminal.

/// Braços da linha: (esquerda, direita, cima, baixo).
fn arms(c: char) -> Option<(bool, bool, bool, bool)> {
    Some(match c {
        '─' | '━' => (true, true, false, false),
        '│' | '┃' => (false, false, true, true),
        '┌' | '┏' => (false, true, false, true),
        '┐' | '┓' => (true, false, false, true),
        '└' | '┗' => (false, true, true, false),
        '┘' | '┛' => (true, false, true, false),
        '├' | '┣' => (false, true, true, true),
        '┤' | '┫' => (true, false, true, true),
        '┬' | '┳' => (true, true, false, true),
        '┴' | '┻' => (true, true, true, false),
        '┼' | '╋' => (true, true, true, true),
        _ => return None,
    })
}

/// Bloco: começo e tamanho em fração da célula (x, y, largura, altura).
fn block(c: char) -> Option<(f32, f32, f32, f32)> {
    Some(match c {
        '█' => (0.0, 0.0, 1.0, 1.0),
        '▀' => (0.0, 0.0, 1.0, 0.5),
        '▔' => (0.0, 0.0, 1.0, 0.125),
        '▐' => (0.5, 0.0, 0.5, 1.0),
        '▕' => (0.875, 0.0, 0.125, 1.0),
        '▁'..='▇' => {
            let h = (c as u32 - 0x2580) as f32 / 8.0;
            (0.0, 1.0 - h, 1.0, h)
        }
        '▉'..='▏' => (0.0, 0.0, (0x2590 - c as u32) as f32 / 8.0, 1.0),
        _ => return None,
    })
}

/// Blocos formados por quartos: (cima-esq, cima-dir, baixo-esq, baixo-dir).
fn quadrants(c: char) -> Option<[bool; 4]> {
    let bits = match c {
        '▖' => 0b0010,
        '▗' => 0b0001,
        '▘' => 0b1000,
        '▙' => 0b1011,
        '▚' => 0b1001,
        '▛' => 0b1110,
        '▜' => 0b1101,
        '▝' => 0b0100,
        '▞' => 0b0110,
        '▟' => 0b0111,
        _ => return None,
    };
    Some([8, 4, 2, 1].map(|b| bits & b != 0))
}

fn is_box(c: char) -> bool {
    matches!(c, '\u{2500}'..='\u{259f}')
        && (arms(c).is_some()
            || block(c).is_some()
            || quadrants(c).is_some()
            || matches!(c, '╭' | '╮' | '╰' | '╯'))
}

fn paint_box(b: Bounds<Pixels>, c: char, color: Hsla, window: &mut Window) {
    let (w, h) = (b.size.width, b.size.height);
    let part = |x: f32, y: f32, pw: f32, ph: f32| {
        Bounds::new(b.origin + point(w * x, h * y), size(w * pw, h * ph))
    };
    if let Some((x, y, pw, ph)) = block(c) {
        window.paint_quad(fill(part(x, y, pw, ph), color));
        return;
    }
    if let Some(q) = quadrants(c) {
        for (i, _) in q.iter().enumerate().filter(|(_, on)| **on) {
            let (x, y) = ((i % 2) as f32 * 0.5, (i / 2) as f32 * 0.5);
            window.paint_quad(fill(part(x, y, 0.5, 0.5), color));
        }
        return;
    }
    let heavy = matches!(
        c,
        '━' | '┃' | '┏' | '┓' | '┗' | '┛' | '┣' | '┫' | '┳' | '┻' | '╋'
    );
    let t = px(if heavy { 2.0 } else { 1.0 });
    // canto superior esquerdo do cruzamento central, em pixel inteiro
    let mid = point(((w - t) / 2.0).floor(), ((h - t) / 2.0).floor());
    if let Some((left, right, up, down)) = arms(c) {
        if left || right {
            let x0 = if left { px(0.0) } else { mid.x };
            let x1 = if right { w } else { mid.x + t };
            window.paint_quad(fill(
                Bounds::new(b.origin + point(x0, mid.y), size(x1 - x0, t)),
                color,
            ));
        }
        if up || down {
            let y0 = if up { px(0.0) } else { mid.y };
            let y1 = if down { h } else { mid.y + t };
            window.paint_quad(fill(
                Bounds::new(b.origin + point(mid.x, y0), size(t, y1 - y0)),
                color,
            ));
        }
        return;
    }
    // Cantos redondos: um retângulo arredondado bem maior que a célula, com só
    // o canto certo aparecendo dentro dela.
    let big = size(w * 3.0, h * 3.0);
    let (right, down) = (matches!(c, '╭' | '╰'), matches!(c, '╭' | '╮'));
    let x = if right { mid.x } else { mid.x + t - big.width };
    let y = if down { mid.y } else { mid.y + t - big.height };
    window.with_content_mask(Some(ContentMask { bounds: b }), |window| {
        window.paint_quad(quad(
            Bounds::new(b.origin + point(x, y), big),
            w / 2.0,
            gpui::transparent_black(),
            t,
            color,
            BorderStyle::Solid,
        ));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_sempre_tem_idioma() {
        // para valer pelo Dock, rode também com `env -u LANG`
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("lang");
        let cmd = format!("sh -c 'printenv LANG LC_ALL LC_CTYPE > {}'", out.display());
        let _session = spawn(Some(&cmd), dir.path().into()).unwrap();
        for _ in 0..200 {
            if std::fs::read_to_string(&out).is_ok_and(|s| s.contains("UTF-8")) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("sem idioma: {:?}", std::fs::read_to_string(&out));
    }
}
