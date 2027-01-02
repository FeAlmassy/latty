//! O overkill: uma janela só de agentes. Os terminais ficam soltos num mapa, e a pessoa anda por
//! ele com as setas, aproxima e afasta. As contas do mapa estão em `board.rs`.

use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, DispatchPhase, Entity, ExternalPaths,
    FocusHandle, Focusable, FontWeight, KeyBinding, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PathBuilder, PinchEvent, Pixels, Point, ScrollEvent,
    SharedString, SystemNotification, Window, canvas, div, fill, point, prelude::*, px, size,
};
use lagit::review;
use latty_base::{Tip, config, config::MOST_AGENTS, theme, welcome};

mod bring;
mod links;

use bring::Work;
use links::Link;

use crate::{
    alerts,
    board::{self, Camera},
    copies::{self, Twin},
    helpers::{Kind, Seen, Turn, Watcher},
    remote,
    shortcuts::{Keys, Page},
    strip::{Dir, Rect},
    terminal::{self, Terminal, TerminalEvent},
    tips,
    workspace::{self, ToggleHelp},
};

gpui::actions!(
    overkill,
    [
        GoLeft,
        GoRight,
        GoUp,
        GoDown,
        PushLeft,
        PushRight,
        PushUp,
        PushDown,
        ZoomIn,
        ZoomOut,
        ShowAll,
        ComeNear,
        AddClaude,
        AddGemini,
        AddGpt,
        AddTerminal,
        CloseNode,
        CloseDone,
        Connect,
        SendNow,
        Bring,
        Quit
    ]
);

const BAR: f32 = 40.0;
/// Medidas de um terminal, com zoom de 100%.
const COLS: usize = 100;
const ROWS: usize = 30;
const TITLE: f32 = 30.0;
const PAD: f32 = 10.0;
/// Quanto sobra em volta ao mostrar tudo, e ao chegar perto de um.
const MARGIN: f32 = 40.0;
/// Quanto `Cmd +` aproxima, e quanto `Cmd Shift setas` empurra.
const ZOOM_STEP: f32 = 1.2;
const PUSH: f32 = 60.0;
/// Com zoom menor que isto não dá para ler: o nome aparece grande por cima.
const FAR: f32 = 0.45;
/// De quanto em quanto ficam os pontinhos do fundo.
const DOTS: f32 = 40.0;
/// Um subagente embaixo do agente: são duas colunas, com a linha descendo entre elas.
const AISLE: f32 = 60.0;
const BELOW: f32 = 70.0;
const STACK: f32 = 24.0;
/// A altura dele trabalhando, e encolhido depois de terminar.
const OPEN_H: f32 = 330.0;
const DONE_H: f32 = 92.0;
/// Só o fim do trabalho é desenhado, e de cada fala, até tantas letras.
const SHOWN: usize = 120;
const LETTERS: usize = 4000;
/// De quanto em quanto tempo procura novidades dos subagentes.
const LOOK: Duration = Duration::from_millis(500);
/// Um programa que fecha antes disto nem chegou a abrir: o erro fica na tela.
const TOO_SOON: Duration = Duration::from_secs(4);
/// A rolagem que começou no mapa continua nele por este tempo, mesmo passando por um terminal.
const SAME_SCROLL: Duration = Duration::from_millis(200);

pub fn bind_keys(cx: &mut App) {
    let mut keys = Vec::new();
    macro_rules! bind {
        ($($key:literal => $action:expr),* $(,)?) => {$(
            let key = workspace::with_mod($key);
            keys.push(KeyBinding::new(key, $action, Some("Overkill")));
            // o campo da busca no terminal tem atalhos próprios, e ganharia
            keys.push(KeyBinding::new(key, $action, Some("Overkill > Input")));
        )*};
    }
    bind! {
        "left" => GoLeft, "right" => GoRight, "up" => GoUp, "down" => GoDown,
        "shift-left" => PushLeft, "shift-right" => PushRight,
        "shift-up" => PushUp, "shift-down" => PushDown,
        "=" => ZoomIn, "+" => ZoomIn, "-" => ZoomOut, "0" => ShowAll, "f" => ComeNear,
        "shift-c" => AddClaude, "shift-g" => AddGemini, "shift-o" => AddGpt,
        "enter" => AddTerminal, "w" => CloseNode, "shift-w" => CloseDone,
        "l" => Connect, "shift-l" => SendNow, "j" => Bring, "k" => ToggleHelp, "q" => Quit,
    }
    cx.bind_keys(keys);
}

fn tips() -> Vec<Tip> {
    let key = config::key_name();
    // as dicas pedem texto que dure o programa todo; é montado uma vez por abertura do menu
    let tip = |keys: &str, what| Tip::show(format!("{key} {keys}").leak(), what);
    vec![
        tip("setas", "andar pelos terminais"),
        tip("+ e -", "aproximar e afastar"),
        tip("0", "ver tudo"),
        tip("F", "chegar perto, ou ver tudo"),
        tip("Shift setas", "empurrar o terminal"),
        tip("W", "fechar o terminal"),
        tip("Shift W", "tirar subagentes prontos"),
        Tip::show("Enter", "abrir ou encolher subagente"),
        tip("L", "ligar a outro agente"),
        tip("Shift L", "mandar a resposta agora"),
        tip("J", "trazer o trabalho da cópia"),
        tip("Shift C", "mais um Claude"),
        tip("Shift G", "mais um Gemini"),
        tip("Enter", "terminal comum"),
        tip("Q", "fechar o overkill"),
        Tip::show("Arrastar o fundo", "andar pelo mapa"),
        Tip::show("Arrastar o título", "mudar o terminal de lugar"),
        Tip::show("Arrastar o elo", "ligar a outro agente"),
        tip("rolagem", "zoom onde está o mouse"),
        Tip::show("Dois cliques", "chegar perto, no título"),
    ]
}

/// O que roda num terminal do mapa.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Agent {
    Claude,
    Gemini,
    Gpt,
    Shell,
}

/// Os que aparecem no menu, na ordem.
const AGENTS: [Agent; 3] = [Agent::Claude, Agent::Gemini, Agent::Gpt];

impl Agent {
    fn name(self) -> &'static str {
        match self {
            Agent::Claude => "Claude",
            Agent::Gemini => "Gemini",
            Agent::Gpt => "GPT",
            Agent::Shell => "Terminal",
        }
    }

    /// Nos nomes das pastas e das branches.
    fn slug(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Gemini => "gemini",
            Agent::Gpt => "gpt",
            Agent::Shell => "terminal",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Agent::Claude => "\u{f06a9}",
            Agent::Gemini => "\u{f0674}",
            Agent::Gpt => "\u{f0b79}",
            Agent::Shell => "\u{f120}",
        }
    }

    fn color(self) -> u32 {
        let p = theme::palette();
        match self {
            Agent::Claude => p.mauve,
            Agent::Gemini => p.blue,
            Agent::Gpt => p.green,
            Agent::Shell => p.teal,
        }
    }

    fn has_helpers(self) -> bool {
        matches!(self, Agent::Claude | Agent::Gemini)
    }

    fn watcher(self, notes: PathBuf) -> Option<Watcher> {
        match self {
            Agent::Claude => Some(Watcher::claude(notes)),
            Agent::Gemini => {
                let home = std::env::home_dir()?;
                let brain = home.join(".gemini/antigravity-cli/brain");
                Some(Watcher::gemini(notes, brain))
            }
            Agent::Gpt | Agent::Shell => None,
        }
    }

    fn command(self) -> Option<String> {
        let c = config::get();
        match self {
            Agent::Claude => Some(c.claude.clone()),
            Agent::Gemini => Some(c.gemini.clone()),
            Agent::Gpt => Some(c.gpt.clone()),
            Agent::Shell => None,
        }
    }
}

enum Body {
    Terminal(Entity<Terminal>),
    Helper(Helper),
}

/// O painel de um subagente: dá para ler, não para escrever.
struct Helper {
    /// O terminal de onde ele veio.
    owner: u64,
    seen: Seen,
    focus: FocusHandle,
    column: usize,
    /// A pessoa o mudou de lugar: não acompanha mais a coluna.
    moved: bool,
    /// A pessoa abriu ou encolheu. `None`: aberto enquanto trabalha.
    open: Option<bool>,
    /// Quanto subiu a partir do fim, e a altura do texto todo, nas medidas do mapa.
    scroll: f32,
    tall: Rc<Cell<f32>>,
}

impl Helper {
    fn open(&self) -> bool {
        self.open.unwrap_or(!self.seen.done)
    }

    fn height(&self) -> f32 {
        if self.open() { OPEN_H } else { DONE_H }
    }

    fn scroll(&mut self, by: f32) {
        let most = (self.tall.get() - (OPEN_H - TITLE - PAD)).max(0.0);
        self.scroll = (self.scroll + by).clamp(0.0, most);
    }
}

/// Quem acompanha os subagentes de um terminal.
struct Watch {
    /// Lê em segundo plano.
    watcher: Arc<Mutex<Watcher>>,
    notes: PathBuf,
    /// Os que a pessoa tirou da tela.
    hidden: HashSet<String>,
    turn: Turn,
}

impl Drop for Watch {
    fn drop(&mut self) {
        std::fs::remove_file(&self.notes).ok();
    }
}

struct Node {
    id: u64,
    agent: Agent,
    /// "Claude 2": o segundo aberto nesta janela.
    number: usize,
    body: Body,
    place: Rect,
    born: Instant,
    /// O programa nem abriu; fica na tela para a pessoa ler o erro.
    failed: bool,
    /// Chamou a pessoa, e ela ainda não foi ver.
    calling: bool,
    /// A cópia do projeto em que trabalha. `None`: no próprio projeto.
    twin: Option<Twin>,
    /// A resposta de quem está escrita aqui, e quantos Enters havia quando chegou.
    got: Option<(String, u64)>,
    /// Quando uma ligação apertou o Enter sozinha aqui.
    alone_at: Option<Instant>,
}

impl Node {
    fn name(&self) -> String {
        match &self.body {
            Body::Terminal(_) => format!("{} {}", self.agent.name(), self.number),
            Body::Helper(h) => h.seen.name.clone(),
        }
    }

    fn terminal(&self) -> Option<&Entity<Terminal>> {
        match &self.body {
            Body::Terminal(t) => Some(t),
            Body::Helper(_) => None,
        }
    }

    fn helper(&self) -> Option<&Helper> {
        match &self.body {
            Body::Helper(h) => Some(h),
            Body::Terminal(_) => None,
        }
    }

    fn helper_mut(&mut self) -> Option<&mut Helper> {
        match &mut self.body {
            Body::Helper(h) => Some(h),
            Body::Terminal(_) => None,
        }
    }

    /// Mudado de lugar pela pessoa.
    fn shift(&mut self, x: f32, y: f32) {
        self.place.x += x;
        self.place.y += y;
        if let Some(h) = self.helper_mut() {
            h.moved = true;
        }
    }
}

/// Prepara a pasta das anotações, sem os restos de overkills que já fecharam (o nome começa com o
/// número do processo).
fn clean(notes: &Path) {
    std::fs::create_dir_all(notes).ok();
    for file in std::fs::read_dir(notes).into_iter().flatten().flatten() {
        let name = file.file_name();
        let pid = name
            .to_str()
            .and_then(|n| n.split_once('-')?.0.parse().ok());
        if pid.is_some_and(|pid| !copies::alive(pid)) {
            std::fs::remove_file(file.path()).ok();
        }
    }
}

/// A câmera indo de um lugar a outro.
struct Glide {
    from: Camera,
    to: Camera,
    start: Instant,
}

impl Glide {
    fn still(at: Camera) -> Self {
        Self {
            from: at,
            to: at,
            start: Instant::now(),
        }
    }

    fn now(&self) -> Camera {
        let time = workspace::slide_time().as_secs_f32().max(0.001);
        let t = (self.start.elapsed().as_secs_f32() / time).min(1.0);
        self.from.toward(&self.to, 1.0 - (1.0 - t).powi(3))
    }

    fn moving(&self) -> bool {
        self.from != self.to && self.start.elapsed() < workspace::slide_time()
    }
}

/// O que o mouse está arrastando, e onde ele estava.
#[derive(Clone, Copy)]
enum Drag {
    Map(Point<Pixels>),
    Node(u64, Point<Pixels>),
    /// Puxando uma ligação deste.
    Link(u64, Point<Pixels>),
}

/// O que está aberto por cima do mapa, além da ajuda.
enum Panel {
    /// `touched`: a pessoa já mudou alguma coisa.
    Links {
        from: u64,
        row: usize,
        touched: bool,
    },
    Bring {
        id: u64,
        work: Work,
    },
}

pub struct Overkill {
    root: PathBuf,
    /// O que cada agente roda. Nos testes, um programa qualquer.
    commands: [Option<String>; 3],
    /// Ainda no menu: a linha escolhida e quantos de cada.
    menu: bool,
    row: usize,
    counts: [u8; 3],
    /// Uma cópia do projeto para cada um, e se dá: `Ok(true)` é com mudanças sem commit.
    copies: bool,
    can_copy: Option<Result<bool, String>>,
    copying: bool,
    links: Vec<Link>,
    panel: Option<Panel>,
    panel_focus: FocusHandle,
    nodes: Vec<Node>,
    /// Onde anotar as conversas. `None`: não procura subagentes.
    notes: Option<PathBuf>,
    watches: HashMap<u64, Watch>,
    focused: Option<u64>,
    next_id: u64,
    camera: Glide,
    /// Mostrar tudo no próximo desenho, quando o tamanho da janela é conhecido.
    fit: bool,
    /// A pessoa está vendo tudo: a câmera abre espaço para quem chegar.
    overview: bool,
    view: (f32, f32),
    drag: Option<Drag>,
    /// A última rolagem que moveu o mapa.
    panned: Option<Instant>,
    help: Option<Entity<Keys>>,
    notice: Option<SharedString>,
    focus: FocusHandle,
}

impl Overkill {
    /// `notes`: a pasta para as anotações dos subagentes.
    pub fn new(
        root: PathBuf,
        notes: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        if let Some(notes) = &notes {
            clean(notes);
        }
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                let Ok(all) = this.update(cx, |this, _| this.watchers()) else {
                    return;
                };
                if all.is_empty() {
                    continue;
                }
                let look = async move {
                    let look = |(id, w): (u64, Arc<Mutex<Watcher>>)| {
                        let mut w = w.lock().ok()?;
                        Some((id, w.look(), w.turn()))
                    };
                    all.into_iter().filter_map(look).collect::<Vec<_>>()
                };
                let seen = cx.background_executor().spawn(look).await;
                let took = this.update_in(cx, |this, window, cx| this.take(seen, window, cx));
                if took.is_err() {
                    return;
                }
            }
        })
        .detach();
        let folder = root.clone();
        let can = cx
            .background_executor()
            .spawn(async move { copies::possible(&folder) });
        cx.spawn(async move |this, cx| {
            let can = can.await;
            this.update(cx, |this, cx| {
                this.can_copy = Some(can);
                cx.notify();
            })
            .ok();
        })
        .detach();
        // ao sair pelo menu do sistema a janela não é desmontada, e as cópias vazias ficariam
        cx.on_app_quit(|this, _| {
            this.nodes.iter_mut().for_each(|n| n.twin = None);
            async {}
        })
        .detach();
        let c = config::get();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        // ao voltar para a janela, o chamado do terminal em uso acaba
        cx.observe_window_activation(window, |_, window, cx| {
            if window.is_window_active() {
                crate::dock::calm(cx);
            }
            cx.notify();
        })
        .detach();
        let handle = window.window_handle();
        let weak = cx.weak_entity();
        cx.on_system_notification_response(move |answer, cx| {
            handle
                .update(cx, |_, window, cx| {
                    weak.update(cx, |this, cx| this.answer(&answer.tag, window, cx))
                })
                .ok();
        });
        Self {
            root,
            commands: AGENTS.map(Agent::command),
            menu: true,
            row: 0,
            counts: [c.overkill_claude, c.overkill_gemini, c.overkill_gpt],
            copies: c.overkill_copias,
            can_copy: None,
            copying: false,
            links: Vec::new(),
            panel: None,
            panel_focus: cx.focus_handle(),
            nodes: Vec::new(),
            notes,
            watches: HashMap::new(),
            focused: None,
            next_id: 1,
            camera: Glide::still(Camera {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            }),
            fit: false,
            overview: false,
            view: (1.0, 1.0),
            drag: None,
            panned: None,
            help: None,
            notice: config::problem().map(Into::into),
            focus,
        }
    }

    // ------------------------------------------------------------- menu

    fn menu_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.menu || e.keystroke.modifiers.modified() {
            return;
        }
        // a última linha é a das cópias
        let n = AGENTS.len() + 1;
        match e.keystroke.key.as_str() {
            "up" => self.row = (self.row + n - 1) % n,
            "down" | "tab" => self.row = (self.row + 1) % n,
            "left" => self.count(self.row, false),
            "right" => self.count(self.row, true),
            "space" => self.mark(self.row),
            "enter" => self.start(window, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn count(&mut self, row: usize, more: bool) {
        if row == AGENTS.len() {
            return self.mark(row);
        }
        let n = &mut self.counts[row];
        *n = if more {
            (*n + 1).min(MOST_AGENTS)
        } else {
            n.saturating_sub(1)
        };
        self.notice = None;
    }

    /// Marca ou desmarca o agente.
    fn mark(&mut self, row: usize) {
        self.notice = None;
        if row == AGENTS.len() {
            match &self.can_copy {
                Some(Err(why)) => self.notice = Some(format!("Não dá para copiar: {why}").into()),
                _ => self.copies = !self.copies,
            }
            return;
        }
        self.counts[row] = u8::from(self.counts[row] == 0);
    }

    /// Abre o que foi escolhido, e lembra para a próxima vez.
    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.copying {
            return;
        }
        if self.counts.iter().all(|n| *n == 0) {
            self.notice = Some("Marque pelo menos um agente".into());
            return cx.notify();
        }
        self.notice = None;
        self.remember();
        let all = AGENTS.into_iter().zip(self.counts);
        let all = all.flat_map(|(agent, n)| std::iter::repeat_n(agent, n.into()));
        if self.copies_on() {
            return self.add_with_copies(all.collect(), true, window, cx);
        }
        for agent in all {
            self.add(agent, None, window, cx);
        }
        self.started(window, cx);
    }

    fn copies_on(&self) -> bool {
        self.copies && !matches!(self.can_copy, Some(Err(_)))
    }

    /// Os do menu já abriram.
    fn started(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // nenhum abriu: o aviso diz por quê, e dá para tentar de novo
        self.menu = self.nodes.is_empty();
        self.focused = self.nodes.first().map(|n| n.id);
        self.fit = true;
        self.sync(window, cx);
    }

    fn remember(&mut self) {
        // as preferências valem para o programa todo, e os testes rodam juntos
        if cfg!(test) {
            return;
        }
        let mut c = (*config::get()).clone();
        let before = [c.overkill_claude, c.overkill_gemini, c.overkill_gpt];
        if before == self.counts && c.overkill_copias == self.copies {
            return;
        }
        c.overkill_copias = self.copies;
        [c.overkill_claude, c.overkill_gemini, c.overkill_gpt] = self.counts;
        config::set(c);
        if let Err(e) = config::save() {
            self.notice = Some(format!("Não consegui guardar a escolha: {e}").into());
        }
    }

    // -------------------------------------------------------- terminais

    fn cell_w(window: &Window) -> Pixels {
        let text = window.text_system();
        let font = text.resolve_font(&theme::mono());
        text.ch_advance(font, theme::font_size()).unwrap_or(px(9.0))
    }

    /// O tamanho de um terminal no mapa, com a borda e o título.
    fn node_size(window: &Window) -> (f32, f32) {
        let w = f32::from(Self::cell_w(window)) * COLS as f32;
        let h = f32::from(theme::line_height()) * ROWS as f32;
        // um ponto a mais, para arredondar nunca cortar a última coluna
        (w + 2.0 * PAD + 3.0, h + TITLE + PAD + 3.0)
    }

    fn places(&self) -> Vec<Rect> {
        self.nodes.iter().map(|n| n.place).collect()
    }

    fn node(&self, id: u64) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    fn current(&self) -> Option<&Node> {
        self.node(self.focused?)
    }

    /// O terminal em uso, ou o do subagente em uso.
    fn main_node(&self) -> Option<&Node> {
        let node = self.current()?;
        match node.helper() {
            Some(h) => self.node(h.owner),
            None => Some(node),
        }
    }

    // ------------------------------------------------------ subagentes

    fn watchers(&self) -> Vec<(u64, Arc<Mutex<Watcher>>)> {
        let all = self.watches.iter();
        all.map(|(id, w)| (*id, w.watcher.clone())).collect()
    }

    /// Novidades dos subagentes: abre o painel de quem chegou e atualiza os outros.
    fn take(
        &mut self,
        news: Vec<(u64, Vec<Seen>, Turn)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (mut changed, mut resized) = (false, false);
        // respostas finais que acabaram de chegar
        let mut said: Vec<(u64, Arc<str>)> = Vec::new();
        for (owner, all, turn) in news {
            if let Some(watch) = self.watches.get_mut(&owner) {
                if turn.count > watch.turn.count {
                    said.extend(turn.answer.clone().map(|a| (owner, a)));
                }
                watch.turn = turn;
            }
            for seen in all {
                let hidden = self
                    .watches
                    .get(&owner)
                    .map(|w| w.hidden.contains(&seen.id));
                // o terminal fechou enquanto lia, ou a pessoa tirou este da tela
                if hidden != Some(false) {
                    continue;
                }
                let mine = |n: &&mut Node| {
                    let h = n.helper();
                    h.is_some_and(|h| h.owner == owner && h.seen.id == seen.id)
                };
                let known = self.nodes.iter_mut().find(mine);
                let known = known.and_then(|n| Some((n.id, n.helper_mut()?)));
                match known {
                    Some((_, h)) if h.seen.same(&seen) => {}
                    Some((id, h)) => {
                        let before = h.open();
                        // terminou agora, ou a resposta só chegou depois
                        if seen.done && (!h.seen.done || h.seen.answer() != seen.answer()) {
                            said.extend(seen.answer().map(|a| (id, Arc::from(a))));
                        }
                        h.seen = seen;
                        resized |= before != h.open();
                        changed = true;
                    }
                    None => {
                        self.add_helper(owner, seen, cx);
                        (changed, resized) = (true, true);
                    }
                }
            }
        }
        if resized {
            self.arrange();
        }
        for (from, text) in said {
            self.answered(from, text);
            changed = true;
        }
        self.deliver(false, window, cx);
        if changed {
            cx.notify();
        }
    }

    fn add_helper(&mut self, owner: u64, seen: Seen, cx: &mut Context<Self>) {
        let Some(agent) = self.node(owner).map(|n| n.agent) else {
            return;
        };
        // na coluna mais vazia, e lá fica: ninguém troca de lado sozinho
        let mut tall = [0.0; 2];
        let mine = self.nodes.iter().filter_map(Node::helper);
        for h in mine.filter(|h| h.owner == owner && !h.moved) {
            tall[h.column] += h.height() + STACK;
        }
        let helper = Helper {
            owner,
            seen,
            focus: cx.focus_handle(),
            column: usize::from(tall[1] < tall[0]),
            moved: false,
            open: None,
            scroll: 0.0,
            tall: Rc::default(),
        };
        let id = self.next_id;
        self.next_id += 1;
        self.nodes.push(Node {
            id,
            agent,
            number: 0,
            body: Body::Helper(helper),
            place: Rect {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            },
            born: Instant::now(),
            failed: false,
            calling: false,
            twin: None,
            got: None,
            alone_at: None,
        });
    }

    /// Põe cada subagente embaixo do agente dele. Se a pessoa estava vendo tudo, continua vendo,
    /// desde que dê para ler.
    fn arrange(&mut self) {
        self.settle();
        // ainda no primeiro desenho, `fit` cuida disso
        let fit = Camera::fit(&self.places(), self.view, MARGIN, 1.0);
        if let Some(to) = fit.filter(|to| self.overview && to.zoom >= FAR && *to != self.camera.to)
        {
            self.glide(to);
            self.overview = true;
        }
    }

    fn settle(&mut self) {
        let owners: Vec<_> = self
            .nodes
            .iter()
            .filter(|n| n.terminal().is_some())
            .map(|n| (n.id, n.place))
            .collect();
        for (owner, main) in owners {
            let w = (main.w - AISLE) / 2.0;
            let mut y = [main.y + main.h + BELOW; 2];
            for node in &mut self.nodes {
                let Some(h) = node.helper_mut().filter(|h| h.owner == owner) else {
                    continue;
                };
                let (column, tall, moved) = (h.column, h.height(), h.moved);
                (node.place.w, node.place.h) = (w, tall);
                if !moved {
                    node.place.x = main.x + column as f32 * (w + AISLE);
                    node.place.y = y[column];
                    y[column] += tall + STACK;
                }
            }
        }
    }

    /// Tira um painel da tela. O trabalho do subagente não muda em nada.
    fn hide(&mut self, id: u64) -> Option<u64> {
        let at = self.nodes.iter().position(|n| n.id == id)?;
        let h = self.nodes[at].helper()?;
        let (owner, key) = (h.owner, h.seen.id.clone());
        if let Some(watch) = self.watches.get_mut(&owner) {
            watch.hidden.insert(key);
        }
        self.nodes.remove(at);
        Some(owner)
    }

    fn close_done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let done = |n: &&Node| n.helper().is_some_and(|h| h.seen.done);
        let done: Vec<_> = self.nodes.iter().filter(done).map(|n| n.id).collect();
        for id in done {
            let owner = self.hide(id);
            if self.focused == Some(id) {
                self.focused = owner;
            }
        }
        self.cut_loose();
        self.arrange();
        self.sync(window, cx);
    }

    fn toggle_helper(&mut self, id: u64, cx: &mut Context<Self>) {
        let node = self.nodes.iter_mut().find(|n| n.id == id);
        if let Some(h) = node.and_then(Node::helper_mut) {
            h.open = Some(!h.open());
            h.scroll = 0.0;
            self.arrange();
            cx.notify();
        }
    }

    fn helper_key(&mut self, id: u64, e: &KeyDownEvent, cx: &mut Context<Self>) {
        if e.keystroke.modifiers.modified() {
            return;
        }
        let key = e.keystroke.key.as_str();
        if matches!(key, "enter" | "space") {
            cx.stop_propagation();
            return self.toggle_helper(id, cx);
        }
        let by = match key {
            "up" => 40.0,
            "down" => -40.0,
            "pageup" => OPEN_H * 0.7,
            "pagedown" => -OPEN_H * 0.7,
            "home" => f32::MAX,
            "end" => f32::MIN,
            _ => return,
        };
        let node = self.nodes.iter_mut().find(|n| n.id == id);
        if let Some(h) = node.and_then(Node::helper_mut) {
            h.scroll(by);
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn add(
        &mut self,
        agent: Agent,
        twin: Option<Twin>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        let command = AGENTS.iter().position(|a| *a == agent);
        let command = command.and_then(|i| self.commands[i].clone());
        // só o programa de verdade guarda os pedidos, e só ele sabe responder
        let latty = cx.try_global::<review::Folder>();
        let latty = latty.and_then(|_| remote::program().ok());
        let bell = config::get().avisos;
        let id = self.next_id;
        let notes = self.notes.as_ref().filter(|_| agent.has_helpers());
        let notes = notes.map(|n| n.join(format!("{}-{id}", std::process::id())));
        // antes de abrir: só interessa o que vier depois
        let watcher = notes.clone().and_then(|n| agent.watcher(n));
        let command =
            command.map(|c| alerts::with_hooks(&c, bell, latty.as_deref(), notes.as_deref()));
        let folder = twin.as_ref().map_or(&self.root, |t| &t.0.inside).clone();
        let session = match terminal::spawn(command.as_deref(), folder) {
            Ok(session) => session,
            Err(e) => {
                self.notice = Some(format!("Não consegui abrir o {}: {e}", agent.name()).into());
                cx.notify();
                return None;
            }
        };
        let cell_w = Self::cell_w(window);
        let terminal = cx.new(|cx| {
            let mut t = Terminal::new("", session, cx);
            t.put_on_map(COLS, ROWS, cell_w);
            t
        });
        self.next_id += 1;
        if let (Some(watcher), Some(notes)) = (watcher, notes) {
            let watch = Watch {
                watcher: Arc::new(Mutex::new(watcher)),
                notes,
                hidden: HashSet::new(),
                turn: Turn::default(),
            };
            self.watches.insert(id, watch);
        }
        cx.subscribe_in(&terminal, window, move |this, _, e, window, cx| match e {
            TerminalEvent::TitleChanged => cx.notify(),
            TerminalEvent::Bell => this.bell(id, window, cx),
            TerminalEvent::Exited => this.exited(id, window, cx),
            TerminalEvent::Open(path, _) => this.open_in_latty(path.clone(), cx),
        })
        .detach();
        let (w, h) = Self::node_size(window);
        let last = self.nodes.iter().rfind(|n| n.terminal().is_some());
        let near = self.main_node().or(last).map(|n| n.place);
        let used = self.nodes.iter().filter(|n| n.agent == agent);
        let number = used.map(|n| n.number).max().unwrap_or(0) + 1;
        self.nodes.push(Node {
            id,
            agent,
            number,
            body: Body::Terminal(terminal),
            place: board::free_spot(&self.places(), near, w, h),
            born: Instant::now(),
            failed: false,
            calling: false,
            twin,
            got: None,
            alone_at: None,
        });
        Some(id)
    }

    /// Mais um, já em uso.
    fn add_one(&mut self, agent: Agent, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu {
            return;
        }
        if agent != Agent::Shell && self.copies_on() {
            return self.add_with_copies(vec![agent], false, window, cx);
        }
        if let Some(id) = self.add(agent, None, window, cx) {
            self.focused = Some(id);
            self.follow();
            self.sync(window, cx);
        }
    }

    fn exited(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(node) = self.nodes.iter_mut().find(|n| n.id == id) else {
            return;
        };
        if node.born.elapsed() < TOO_SOON && node.agent != Agent::Shell {
            node.failed = true;
            return cx.notify();
        }
        self.close(id, window, cx);
    }

    fn close(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.nodes.iter().position(|n| n.id == id) else {
            return;
        };
        if self.nodes[at].helper().is_some() {
            let owner = self.hide(id);
            if self.focused == Some(id) {
                self.focused = owner;
                self.follow();
            }
            self.cut_loose();
            self.arrange();
            return self.sync(window, cx);
        }
        let mut gone = self.nodes.remove(at);
        // soltar a cópia chama o git: em segundo plano, depois de o programa fechar
        if let Some(twin) = gone.twin.take() {
            let drop = async move { drop(twin) };
            cx.background_executor().spawn(drop).detach();
        }
        self.watches.remove(&id);
        // os subagentes vão junto
        let was = self.focused;
        let mut inside = was == Some(id);
        self.nodes.retain(|n| {
            let mine = n.helper().is_some_and(|h| h.owner == id);
            inside |= mine && was == Some(n.id);
            !mine
        });
        if gone.calling {
            cx.dismiss_system_notification(&Self::tag(id)).detach();
        }
        if inside {
            // vai para o mais perto de onde a pessoa estava
            let (x, y) = gone.place.center();
            let far = |n: &&Node| {
                let (nx, ny) = n.place.center();
                (nx - x).hypot(ny - y)
            };
            // um terminal, e não o painel de um subagente de outro
            let all = self.nodes.iter().filter(|n| n.terminal().is_some());
            let next = all.min_by(|a, b| far(a).total_cmp(&far(b)));
            self.focused = next.map(|n| n.id);
            self.follow();
        }
        self.menu = self.nodes.is_empty();
        self.cut_loose();
        self.arrange();
        self.sync(window, cx);
    }

    /// Clicaram num arquivo: aqui não há editor, então abre num latty.
    fn open_in_latty(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let Err(e) = remote::launch(&[path.into_os_string()], &self.root) {
            self.notice = Some(format!("Não consegui abrir o latty: {e}").into());
            cx.notify();
        }
    }

    /// Fecha o que estiver por cima e devolve o teclado ao terminal em uso.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.help = None;
        self.panel = None;
        let focus = self.current().map(|n| match &n.body {
            Body::Terminal(t) => t.focus_handle(cx),
            Body::Helper(h) => h.focus.clone(),
        });
        focus
            .unwrap_or_else(|| self.focus.clone())
            .focus(window, cx);
        cx.notify();
    }

    // ----------------------------------------------------------- avisos

    fn tag(id: u64) -> String {
        format!("overkill-{}-{id}", std::process::id())
    }

    /// Um agente terminou ou quer uma resposta. Nada no que a pessoa já está olhando.
    fn bell(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let here = window.is_window_active();
        if !config::get().avisos || (here && self.focused == Some(id)) {
            return;
        }
        let Some(node) = self.nodes.iter_mut().find(|n| n.id == id) else {
            return;
        };
        // já chamou, e ninguém foi ver: não insiste
        if std::mem::replace(&mut node.calling, true) {
            return;
        }
        if !here {
            crate::dock::wake(cx);
            cx.show_system_notification(SystemNotification {
                tag: Self::tag(id).into(),
                title: format!("O {} espera você", node.name()).into(),
                body: node
                    .terminal()
                    .map(|t| t.read(cx).title())
                    .unwrap_or_default(),
                actions: Vec::new(),
            });
        }
        cx.notify();
    }

    /// A pessoa clicou no aviso do sistema.
    fn answer(&mut self, tag: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self
            .nodes
            .iter()
            .map(|n| n.id)
            .find(|i| Self::tag(*i) == tag)
        else {
            return;
        };
        cx.activate(true);
        window.activate_window();
        self.focused = Some(id);
        self.follow();
        self.sync(window, cx);
    }

    fn seen(&mut self, window: &Window, cx: &mut Context<Self>) {
        let focused = self.focused.filter(|_| window.is_window_active());
        if let Some(node) = self.nodes.iter_mut().find(|n| Some(n.id) == focused)
            && std::mem::take(&mut node.calling)
        {
            cx.dismiss_system_notification(&Self::tag(node.id)).detach();
        }
    }

    // ----------------------------------------------------- andar e zoom

    fn glide(&mut self, to: Camera) {
        self.overview = false;
        self.camera = Glide {
            from: self.camera.now(),
            to,
            start: Instant::now(),
        };
    }

    /// Leva a câmera ao terminal em uso. Se já dá para ver todos, ela fica parada.
    fn follow(&mut self) {
        let to = self.camera.to;
        let Some(place) = self.current().map(|n| n.place) else {
            return;
        };
        if self.nodes.iter().all(|n| to.sees(&n.place, self.view)) {
            return;
        }
        self.glide(self.centered(&place, to.zoom));
    }

    /// O terminal no meio da tela. Se não couber na altura, aparece a parte de baixo, onde se
    /// escreve.
    fn centered(&self, place: &Rect, zoom: f32) -> Camera {
        let (x, y) = place.center();
        let over = (place.h + 2.0 * PAD - self.view.1 / zoom).max(0.0);
        Camera {
            x,
            y: y + over / 2.0,
            zoom,
        }
    }

    fn go(&mut self, dir: Dir, window: &mut Window, cx: &mut Context<Self>) {
        let all: Vec<_> = self.nodes.iter().map(|n| (n.id, n.place)).collect();
        self.notice = None;
        let next = self.focused.and_then(|id| board::neighbor(&all, id, dir));
        if let Some(id) = next {
            self.focused = Some(id);
        }
        // sem vizinho também: quem andou com o mouse volta ao terminal em uso
        self.follow();
        self.sync(window, cx);
    }

    fn push(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let focused = self.focused;
        if let Some(node) = self.nodes.iter_mut().find(|n| Some(n.id) == focused) {
            node.shift(x * PUSH, y * PUSH);
            self.settle();
            self.follow();
            cx.notify();
        }
    }

    /// Pelo teclado, aproxima do terminal em uso.
    fn zoom(&mut self, by: f32, cx: &mut Context<Self>) {
        let to = self.camera.to;
        let zoom = (to.zoom * by).clamp(board::MIN_ZOOM, board::MAX_ZOOM);
        let place = self.current().map(|n| n.place).filter(|_| by > 1.0);
        self.glide(match place {
            Some(place) => self.centered(&place, zoom),
            None => Camera { zoom, ..to },
        });
        cx.notify();
    }

    fn show_all(&mut self, cx: &mut Context<Self>) {
        if let Some(to) = Camera::fit(&self.places(), self.view, MARGIN, 1.0) {
            self.glide(to);
            self.overview = true;
            cx.notify();
        }
    }

    /// O terminal em uso ocupa a janela; de novo, volta a mostrar tudo.
    fn come_near(&mut self, cx: &mut Context<Self>) {
        let place = self.current().map(|n| n.place);
        let to = place.and_then(|p| Camera::fit(&[p], self.view, PAD, 1.5));
        match to {
            Some(to) if to != self.camera.to => {
                self.glide(to);
                cx.notify();
            }
            _ => self.show_all(cx),
        }
    }

    /// Um ponto da janela, contado a partir do canto do mapa.
    fn on_map(p: Point<Pixels>) -> (f32, f32) {
        (f32::from(p.x), f32::from(p.y) - BAR)
    }

    fn zoom_mouse(&mut self, at: Point<Pixels>, by: f32, cx: &mut Context<Self>) {
        let now = self.camera.now();
        self.overview = false;
        self.camera = Glide::still(now.zoom_at(Self::on_map(at), by, self.view));
        cx.notify();
    }

    fn pan(&mut self, by: Point<Pixels>, cx: &mut Context<Self>) {
        let mut at = self.camera.now();
        at.x -= f32::from(by.x) / at.zoom;
        at.y -= f32::from(by.y) / at.zoom;
        self.overview = false;
        self.camera = Glide::still(at);
        cx.notify();
    }

    fn panning(&self) -> bool {
        self.panned.is_some_and(|t| t.elapsed() < SAME_SCROLL)
    }

    fn scroll(&mut self, e: &ScrollEvent, cx: &mut Context<Self>) {
        let delta = e.delta.pixel_delta(px(20.0));
        if latty_base::links::key_held(&e.modifiers) {
            return self.zoom_mouse(e.position, (f32::from(delta.y) / 200.0).exp(), cx);
        }
        // em cima do terminal em uso, quem rola é ele
        if !self.panning()
            && let Some(node) = self.current()
        {
            let r = self.camera.now().show(&node.place, self.view);
            let (x, y) = Self::on_map(e.position);
            if x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h {
                // o mapa parou de andar: o terminal precisa saber que a rolagem voltou a ser dele
                if self.panned.take().is_some() {
                    cx.notify();
                }
                let (focused, zoom) = (self.focused, self.camera.now().zoom);
                let node = self.nodes.iter_mut().find(|n| Some(n.id) == focused);
                if let Some(h) = node.and_then(Node::helper_mut) {
                    h.scroll(f32::from(delta.y) / zoom);
                    cx.notify();
                }
                return;
            }
        }
        self.panned = Some(Instant::now());
        self.pan(delta, cx);
    }

    fn mouse_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.drag else {
            return;
        };
        if e.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
            return cx.notify();
        }
        let (Drag::Map(last) | Drag::Node(_, last) | Drag::Link(_, last)) = drag;
        let by = e.position - std::mem::replace(last, e.position);
        match *drag {
            Drag::Map(_) => self.pan(by, cx),
            Drag::Link(..) => cx.notify(),
            Drag::Node(id, _) => {
                let zoom = self.camera.now().zoom;
                if let Some(node) = self.nodes.iter_mut().find(|n| n.id == id) {
                    node.shift(f32::from(by.x) / zoom, f32::from(by.y) / zoom);
                }
                self.settle();
                cx.notify();
            }
        }
    }

    fn toggle_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.help.is_some() {
            return self.sync(window, cx);
        }
        let page = |name, tips: Vec<Tip>| Page {
            name,
            keys: tips
                .into_iter()
                .map(|t| (t.key.into(), t.what.into()))
                .collect(),
            guide: Vec::new(),
        };
        let pages = vec![
            page("Overkill", tips()),
            page("Claude", tips::claude()),
            page("Gemini", tips::gemini()),
        ];
        let keys = cx.new(|cx| Keys::new(pages, 0, cx));
        keys.focus_handle(cx).focus(window, cx);
        self.help = Some(keys);
        cx.notify();
    }

    // ---------------------------------------------------------- desenho

    /// A pasta, com `~` no lugar da pessoal.
    fn folder_name(&self) -> String {
        let home = std::env::home_dir();
        match home.and_then(|h| self.root.strip_prefix(h).ok().map(PathBuf::from)) {
            Some(rest) if rest.as_os_str().is_empty() => "~".into(),
            Some(rest) => format!("~/{}", rest.display()),
            None => self.root.display().to_string(),
        }
    }

    fn render_bar(&self) -> impl IntoElement + use<> {
        let p = theme::palette();
        let calls = self.nodes.iter().filter(|n| n.calling).count();
        let helpers = self.nodes.iter().filter_map(Node::helper);
        let working = helpers.filter(|h| !h.seen.done).count();
        let key = config::key_name();
        let right = match &self.notice {
            Some(text) => div().text_color(theme::c(p.peach)).child(text.clone()),
            None if self.menu => div(),
            None => div().text_color(theme::c(p.overlay0)).child(format!(
                "{:.0}%   {key}+K atalhos",
                self.camera.to.zoom * 100.0
            )),
        };
        div()
            .h(px(BAR))
            .flex_none()
            .flex()
            .items_center()
            .gap_3()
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
                    .px_3()
                    .h(px(24.0))
                    .flex()
                    .items_center()
                    .rounded(theme::pill_radius())
                    .bg(theme::c(p.peach))
                    .text_color(theme::c(p.on_accent))
                    .font_weight(FontWeight::BOLD)
                    .child("OVERKILL"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(theme::c(p.subtext))
                    .child(self.folder_name()),
            )
            .when(working > 0, |d| {
                let text = match working {
                    1 => "1 subagente trabalhando".to_string(),
                    n => format!("{n} subagentes trabalhando"),
                };
                d.child(div().flex_none().text_color(theme::c(p.green)).child(text))
            })
            .when(calls > 0, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_color(theme::c(p.peach))
                        .child(format!("\u{f0f3} {calls}")),
                )
            })
            .child(right.flex_none().max_w(gpui::relative(0.5)).truncate())
    }

    fn render_row(&self, i: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = theme::palette();
        let (agent, n) = (AGENTS[i], self.counts[i]);
        let arrow = |more: bool, cx: &mut Context<Self>| {
            div()
                .id(("seta", i * 2 + more as usize))
                .px_2()
                .cursor_pointer()
                .text_color(theme::c(p.overlay0))
                .child(if more { "\u{203a}" } else { "\u{2039}" })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.row = i;
                        this.count(i, more);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        };
        let on = n > 0;
        div()
            .id(("agente", i))
            .h(px(40.0))
            .px_3()
            .flex()
            .items_center()
            .gap_3()
            .cursor_pointer()
            .rounded(theme::small_radius())
            .when(i == self.row, |d| d.bg(theme::c(p.surface1)))
            .when(!on, |d| d.text_color(theme::c(p.overlay0)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.row = i;
                    this.mark(i);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .text_color(theme::c(if on { p.green } else { p.overlay0 }))
                    .child(if on { "\u{f14a}" } else { "\u{f096}" }),
            )
            .child(
                div()
                    .w(px(20.0))
                    .when(on, |d| d.text_color(theme::c(agent.color())))
                    .child(agent.icon()),
            )
            .child(div().flex_1().child(agent.name()))
            .child(arrow(false, cx))
            .child(
                div()
                    .w(px(70.0))
                    .text_center()
                    .when(on, |d| d.text_color(theme::c(p.green)))
                    .child(if on {
                        n.to_string()
                    } else {
                        "não usar".into()
                    }),
            )
            .child(arrow(true, cx))
    }

    /// A linha das cópias do projeto.
    fn render_copies_row(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = theme::palette();
        let (i, on) = (AGENTS.len(), self.copies_on());
        let note = match &self.can_copy {
            Some(Err(why)) => Some((why.clone(), p.overlay0)),
            Some(Ok(true)) if on => {
                let text = "as mudanças ainda sem commit não vão junto";
                Some((text.to_string(), p.peach))
            }
            _ if on => Some(("ficam ao lado da pasta do projeto".into(), p.overlay0)),
            _ => None,
        };
        div()
            .id("copias")
            .mt_2()
            .px_3()
            .py_2()
            .flex()
            .gap_3()
            .cursor_pointer()
            .rounded(theme::small_radius())
            .when(i == self.row, |d| d.bg(theme::c(p.surface1)))
            .when(!on, |d| d.text_color(theme::c(p.overlay0)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.row = i;
                    this.mark(i);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .text_color(theme::c(if on { p.green } else { p.overlay0 }))
                    .child(if on { "\u{f14a}" } else { "\u{f096}" }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child("Uma cópia do projeto para cada um")
                    .children(note.map(|(text, color)| {
                        div()
                            .text_size(px(12.0))
                            .text_color(theme::c(color))
                            .child(text)
                    })),
            )
    }

    fn render_menu(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette();
        let rows: Vec<_> = (0..AGENTS.len()).map(|i| self.render_row(i, cx)).collect();
        let small = |text: &'static str| {
            div()
                .flex_none()
                .text_center()
                .text_size(px(13.0))
                .text_color(theme::c(p.overlay0))
                .child(text)
        };
        let tall = f32::from(window.viewport_size().height) >= 580.0;
        div()
            .size_full()
            .p_3()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .overflow_hidden()
            .when(tall, |d| {
                let logo = welcome::logo("OVERKILL", (p.peach, p.red), false);
                d.child(div().w_full().flex_none().child(logo))
            })
            .child(small("Quantos terminais de cada agente?"))
            .child(
                div()
                    .w(px(400.0))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(rows)
                    .child(self.render_copies_row(cx)),
            )
            .child(
                div()
                    .id("comecar")
                    .px_6()
                    .h(px(34.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .rounded(theme::pill_radius())
                    .bg(theme::c(p.peach))
                    .text_color(theme::c(p.on_accent))
                    .font_weight(FontWeight::BOLD)
                    .on_click(cx.listener(|this, _, window, cx| this.start(window, cx)))
                    .child("Começar"),
            )
            .child(small(
                "↑↓ escolhe · ←→ muda quantos · espaço marca e desmarca · Enter começa",
            ))
            .into_any_element()
    }

    /// Os pontinhos do fundo, que mostram o mapa andando, e o mouse arrastando, que vale até fora
    /// da janela.
    fn render_ground(&self, camera: Camera, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity();
        let color = theme::c(theme::palette().surface1);
        canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, _, window, _| {
                let view = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                // de longe, menos pontos: eles nunca ficam grudados
                let mut step = DOTS * camera.zoom;
                while step < 24.0 {
                    step *= 2.0;
                }
                let first =
                    |center: f32, view: f32| (view / 2.0 - center * camera.zoom).rem_euclid(step);
                let dot = size(px(2.0), px(2.0));
                let mut y = first(camera.y, view.1);
                while y < view.1 {
                    let mut x = first(camera.x, view.0);
                    while x < view.0 {
                        let at = bounds.origin + point(px(x), px(y));
                        window.paint_quad(fill(Bounds::new(at, dot), color));
                        x += step;
                    }
                    y += step;
                }
                let moving = this.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        moving.update(cx, |this, cx| this.mouse_move(e, cx));
                    }
                });
                window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        this.update(cx, |this, cx| {
                            match this.drag.take() {
                                Some(Drag::Link(from, _)) => {
                                    this.drop_link(from, e.position, window, cx)
                                }
                                Some(_) => {}
                                None => return,
                            }
                            cx.notify();
                        });
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    /// As linhas entre cada agente e os subagentes dele, por baixo de todos.
    fn render_links(&self, camera: Camera) -> impl IntoElement + use<> {
        let p = theme::palette();
        let by_key = |owner: u64, key: &str| {
            let mut all = self.nodes.iter();
            all.find(|n| {
                n.helper()
                    .is_some_and(|h| h.owner == owner && h.seen.id == key)
            })
        };
        let mut links: Vec<_> = self
            .nodes
            .iter()
            .filter_map(|n| {
                let h = n.helper()?;
                // se o painel de quem o chamou foi fechado, liga direto ao terminal
                let parent = h.seen.parent.as_ref().and_then(|k| by_key(h.owner, k));
                let from = parent.or_else(|| self.node(h.owner))?;
                let show = |n: &Node| camera.show(&n.place, self.view);
                let (from, to) = (show(from), show(n));
                let color = match h.seen.done {
                    true => theme::c(p.surface2),
                    false => theme::c(n.agent.color()),
                };
                Some((!h.seen.done, board::link(&from, &to), color))
            })
            .collect();
        // quem ainda trabalha fica por cima
        links.sort_by_key(|(working, ..)| *working);
        let wide = (2.5 * camera.zoom).max(1.0);
        canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, _, window, _| {
                for (_, curve, color) in links {
                    let [a, b, c, d] = curve.map(|(x, y)| bounds.origin + point(px(x), px(y)));
                    let mut path = PathBuilder::stroke(px(wide));
                    path.move_to(a);
                    path.cubic_bezier_to(d, b, c);
                    if let Ok(path) = path.build() {
                        window.paint_path(path, color);
                    }
                    // uma bolinha em cada ponta
                    let r = px(wide * 2.0);
                    for at in [a, d] {
                        let dot = Bounds::new(at - point(r, r), size(r * 2.0, r * 2.0));
                        window.paint_quad(fill(dot, color).corner_radii(r));
                    }
                }
            },
        )
        .absolute()
        .inset_0()
    }

    /// O que o subagente fez, com o fim à vista; encolhido, só o começo da resposta.
    fn render_work(&self, id: u64, h: &Helper, zoom: f32, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette();
        let body = div()
            .id(("trabalho", id as usize))
            .key_context("Helper")
            .track_focus(&h.focus)
            .on_key_down(
                cx.listener(move |this, e: &KeyDownEvent, _, cx| this.helper_key(id, e, cx)),
            )
            .relative()
            .size_full()
            .overflow_hidden()
            .text_size(px(12.5 * zoom))
            .line_height(px(18.0 * zoom));
        // de longe só se vê o nome
        if zoom < FAR {
            return body.into_any_element();
        }
        if !h.open() {
            let text = h
                .seen
                .answer()
                .unwrap_or("Terminou sem dizer nada")
                .to_string();
            let text = div()
                .text_color(theme::c(p.subtext))
                .line_clamp(2)
                .child(text);
            return body.child(text).into_any_element();
        }
        let lines = &h.seen.lines;
        let lines = lines[lines.len().saturating_sub(SHOWN)..].iter().map(|l| {
            let color = match l.kind {
                Kind::Asked => p.yellow,
                Kind::Said | Kind::Report => p.text,
                Kind::Tool => p.blue,
                Kind::Result => p.overlay0,
                Kind::Failed => p.red,
            };
            let mark = match l.kind {
                Kind::Asked => "❯ ",
                Kind::Tool => "• ",
                _ => "",
            };
            let aside = matches!(l.kind, Kind::Result | Kind::Failed);
            div()
                .w_full()
                .pb(px(6.0 * zoom))
                .when(aside, |d| d.pl(px(16.0 * zoom)))
                .text_color(theme::c(color))
                .child(match l.text.char_indices().nth(LETTERS) {
                    Some((end, _)) => format!("{mark}{}…", &l.text[..end]),
                    None => format!("{mark}{}", l.text),
                })
        });
        let (tall, this) = (h.tall.clone(), cx.entity());
        let measure = canvas(
            move |bounds: Bounds<Pixels>, window, cx| {
                let now = f32::from(bounds.size.height) / zoom;
                // mudou de tamanho: o lugar do texto depende disso, então desenha de novo
                if (tall.replace(now) - now).abs() > 3.0 {
                    window.defer(cx, move |_, cx| this.update(cx, |_, cx| cx.notify()));
                }
            },
            |_, _, _, _| (),
        )
        .absolute()
        .inset_0();
        let fits = h.tall.get() <= OPEN_H - TITLE - PAD;
        let text = div()
            .absolute()
            .left_0()
            .right_0()
            .map(|d| match fits {
                true => d.top_0(),
                false => d.bottom(px(-h.scroll * zoom)),
            })
            .children(lines)
            .child(measure);
        body.child(text).into_any_element()
    }

    fn render_node(&self, node: &Node, camera: Camera, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette();
        let (id, zoom) = (node.id, camera.zoom);
        let r = camera.show(&node.place, self.view);
        let focused = self.focused == Some(id);
        let color = theme::c(node.agent.color());
        let pulled = matches!(self.drag, Some(Drag::Link(from, _)) if from != id)
            && node.terminal().is_some()
            && node.agent != Agent::Shell;
        let border = if node.calling || pulled {
            theme::c(p.peach)
        } else if focused {
            color
        } else {
            theme::c(p.surface1)
        };
        let live = focused && !self.panning();
        let title = match &node.body {
            Body::Terminal(t) => t.update(cx, |t, _| {
                t.show_on_map(zoom, live);
                t.title()
            }),
            Body::Helper(h) if h.seen.done => "pronto".into(),
            Body::Helper(_) => "trabalhando…".into(),
        };
        let content = match &node.body {
            Body::Terminal(t) => t.clone().into_any_element(),
            Body::Helper(h) => self.render_work(id, h, zoom, cx),
        };
        let toggle = node.helper().map(|h| {
            div()
                .id(("abrir", id as usize))
                .flex_none()
                .px(px(6.0 * zoom))
                .cursor_pointer()
                .child(if h.open() { "\u{f077}" } else { "\u{f078}" })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_helper(id, cx);
                    }),
                )
        });
        let got = self.got(node, cx);
        let arrived = got.is_some();
        let title = match (node.failed, title.is_empty()) {
            _ if got.is_some() => format!(
                "{} · chegou a resposta do {}: aperte Enter",
                node.name(),
                got.unwrap_or_default()
            ),
            (true, _) => format!(
                "{} · não abriu ({}+W fecha)",
                node.name(),
                config::key_name()
            ),
            (false, true) => node.name(),
            (false, false) => format!("{} · {title}", node.name()),
        };
        let bar = div()
            .id(("titulo", id as usize))
            .h(px(TITLE * zoom))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0 * zoom))
            .px(px(12.0 * zoom))
            .text_size(px(13.0 * zoom))
            .cursor(CursorStyle::OpenHand)
            .text_color(match (arrived, focused) {
                (true, _) => theme::c(p.peach),
                (_, true) => color,
                _ => theme::c(p.overlay0),
            })
            .when(focused, |d| d.font_weight(FontWeight::BOLD))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    if e.click_count == 2 {
                        this.come_near(cx);
                    } else {
                        this.drag = Some(Drag::Node(id, e.position));
                    }
                }),
            )
            .child(div().flex_none().child(node.agent.icon()))
            .when(node.twin.is_some(), |d| {
                d.child(div().flex_none().child("\u{f0c5}"))
            })
            .child(div().flex_1().min_w_0().truncate().child(title))
            .children(self.render_port(node, zoom, cx))
            .children(toggle)
            .when(node.calling, |d| {
                let bell = div().flex_none().text_color(theme::c(p.peach));
                d.child(bell.child("\u{f0f3}"))
            });
        let far = (zoom < FAR).then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .gap_2()
                .bg(theme::c(p.base).opacity(0.7))
                .text_size(px(18.0))
                .font_weight(FontWeight::BOLD)
                .text_color(if node.calling {
                    theme::c(p.peach)
                } else {
                    color
                })
                .child(node.agent.icon())
                .child(div().truncate().child(node.name()))
                .when(node.calling, |d| d.child("\u{f0f3}"))
        });
        div()
            .id(("no", id as usize))
            .debug_selector(move || format!("no-{id}"))
            .absolute()
            .left(px(r.x))
            .top(px(r.y))
            .w(px(r.w))
            .h(px(r.h))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(theme::radius() * zoom)
            .border_1()
            .border_color(border)
            .bg(theme::c(p.base).opacity(if focused { 0.9 } else { 0.75 }))
            .capture_any_mouse_down(cx.listener(move |this, _, window, cx| {
                if this.focused != Some(id) {
                    // a câmera não anda: o que está embaixo do mouse fugiria dele
                    this.focused = Some(id);
                    this.sync(window, cx);
                }
            }))
            // o clique é do terminal, e não do fundo
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.border_color(theme::c(p.mauve)))
            .on_drop(cx.listener(move |this, files: &ExternalPaths, window, cx| {
                cx.activate(true);
                window.activate_window();
                this.focused = Some(id);
                this.sync(window, cx);
                if let Some(terminal) = this.node(id).and_then(Node::terminal).cloned() {
                    let paths = files.paths();
                    terminal.update(cx, |t, cx| t.drop_files(paths, cx));
                }
            }))
            .child(bar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .px(px(PAD * zoom))
                    .pb(px(PAD * zoom))
                    .child(content),
            )
            .children(far)
            .into_any_element()
    }

    /// De quem é a resposta escrita aqui, se ninguém apertou Enter desde então.
    fn got(&self, node: &Node, cx: &App) -> Option<String> {
        let (name, enters) = node.got.as_ref()?;
        let now = node.terminal()?.read(cx).enters();
        (now == *enters).then(|| name.clone())
    }

    // ---------------------------------------------------------- painéis

    fn open_panel(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        self.help = None;
        self.notice = None;
        self.panel = Some(panel);
        self.panel_focus.focus(window, cx);
        cx.notify();
    }

    fn panel_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.modifiers.modified() {
            return;
        }
        cx.stop_propagation();
        match (e.keystroke.key.as_str(), &self.panel) {
            ("escape", _) | (_, None) => self.sync(window, cx),
            (key, Some(Panel::Links { .. })) => self.links_key(key, window, cx),
            (key, Some(Panel::Bring { .. })) => self.bring_key(key, window, cx),
        }
    }

    fn panel_box(&self, title: String) -> gpui::Div {
        let p = theme::palette();
        div()
            .w(px(520.0))
            .max_w_full()
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .rounded(theme::radius())
            .border_1()
            .border_color(theme::c(p.surface1))
            .bg(theme::c(p.mantle))
            .child(div().font_weight(FontWeight::BOLD).child(title))
    }

    fn small(text: SharedString) -> gpui::Div {
        div()
            .flex_none()
            .text_center()
            .text_size(px(13.0))
            .text_color(theme::c(theme::palette().overlay0))
            .child(text)
    }

    fn render_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let content = match self.panel.as_ref()? {
            Panel::Links { from, row, .. } => self.render_links_panel(*from, *row, cx),
            Panel::Bring { id, work } => self.render_bring_panel(*id, work),
        };
        let panel = div()
            .track_focus(&self.panel_focus)
            .on_key_down(
                cx.listener(|this, e: &KeyDownEvent, window, cx| this.panel_key(e, window, cx)),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(content);
        Some(panel.into_any_element())
    }

    fn render_map(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if std::mem::take(&mut self.fit)
            && let Some(to) = Camera::fit(&self.places(), self.view, MARGIN, 1.0)
        {
            self.camera = Glide::still(to);
            self.overview = true;
        }
        if self.camera.moving() {
            window.request_animation_frame();
        }
        let camera = self.camera.now();
        let on_screen = |n: &&Node| {
            let r = camera.show(&n.place, self.view);
            let seen = r.x < self.view.0 && r.x + r.w > 0.0 && r.y < self.view.1 && r.y + r.h > 0.0;
            // sem ser desenhado, o terminal em uso não recebe as teclas
            seen || self.focused == Some(n.id)
        };
        // o que está em uso fica por cima dos outros
        let (top, rest): (Vec<_>, Vec<_>) = self
            .nodes
            .iter()
            .filter(on_screen)
            .partition(|n| self.focused == Some(n.id));
        let nodes: Vec<_> = rest
            .into_iter()
            .chain(top)
            .map(|n| self.render_node(n, camera, cx))
            .collect();
        div()
            .id("mapa")
            .size_full()
            .when(matches!(self.drag, Some(Drag::Map(_))), |d| {
                d.cursor(CursorStyle::ClosedHand)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, _, _| {
                    this.drag = Some(Drag::Map(e.position));
                }),
            )
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| this.scroll(e, cx)))
            .on_pinch(cx.listener(|this, e: &PinchEvent, _, cx| {
                this.zoom_mouse(e.position, (1.0 + e.delta).max(0.1), cx)
            }))
            .child(self.render_ground(camera, cx))
            .child(self.render_links(camera))
            .child(self.render_wires(camera))
            .children(self.render_tags(camera, cx))
            .children(nodes)
            .children(self.render_pulled(camera))
            .into_any_element()
    }
}

impl Focusable for Overkill {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Overkill {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette();
        let view = window.viewport_size();
        self.view = (
            f32::from(view.width).max(1.0),
            (f32::from(view.height) - BAR).max(1.0),
        );
        self.seen(window, cx);
        let content = if self.menu {
            self.render_menu(window, cx)
        } else {
            self.render_map(window, cx)
        };
        let over = self.help.clone().map(IntoElement::into_any_element);
        let over = over.or_else(|| self.render_panel(cx));
        let help = over.map(|over| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::c(p.backdrop).opacity(0.35))
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.sync(window, cx)),
                )
                .child(over)
        });
        macro_rules! on {
            ($d:expr, $($action:ident => |$this:ident, $window:ident, $cx:ident| $body:expr),* $(,)?) => {
                $d$(.on_action(cx.listener(|$this, _: &$action, $window, $cx| { $body; })))*
            };
        }
        let root = div()
            .size_full()
            .key_context("Overkill")
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|this, e: &KeyDownEvent, window, cx| this.menu_key(e, window, cx)),
            )
            .flex()
            .flex_col()
            .bg(theme::c(p.base).opacity(config::get().opacidade))
            .font(theme::mono())
            .text_size(px(14.0))
            .text_color(theme::c(p.text));
        on!(root,
            GoLeft => |this, window, cx| this.go(Dir::Left, window, cx),
            GoRight => |this, window, cx| this.go(Dir::Right, window, cx),
            GoUp => |this, window, cx| this.go(Dir::Up, window, cx),
            GoDown => |this, window, cx| this.go(Dir::Down, window, cx),
            PushLeft => |this, _w, cx| this.push(-1.0, 0.0, cx),
            PushRight => |this, _w, cx| this.push(1.0, 0.0, cx),
            PushUp => |this, _w, cx| this.push(0.0, -1.0, cx),
            PushDown => |this, _w, cx| this.push(0.0, 1.0, cx),
            ZoomIn => |this, _w, cx| this.zoom(ZOOM_STEP, cx),
            ZoomOut => |this, _w, cx| this.zoom(1.0 / ZOOM_STEP, cx),
            ShowAll => |this, _w, cx| this.show_all(cx),
            ComeNear => |this, _w, cx| this.come_near(cx),
            AddClaude => |this, window, cx| this.add_one(Agent::Claude, window, cx),
            AddGemini => |this, window, cx| this.add_one(Agent::Gemini, window, cx),
            AddGpt => |this, window, cx| this.add_one(Agent::Gpt, window, cx),
            AddTerminal => |this, window, cx| this.add_one(Agent::Shell, window, cx),
            CloseNode => |this, window, cx| match this.focused {
                Some(id) => this.close(id, window, cx),
                None => window.remove_window(),
            },
            CloseDone => |this, window, cx| this.close_done(window, cx),
            Connect => |this, window, cx| if let Some(id) = this.focused {
                this.open_links(id, window, cx)
            },
            SendNow => |this, window, cx| this.send_now(window, cx),
            Bring => |this, window, cx| this.ask_bring(window, cx),
            ToggleHelp => |this, window, cx| this.toggle_help(window, cx),
            Quit => |_this, window, _cx| window.remove_window(),
        )
        .child(self.render_bar())
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(content),
        )
        .children(help)
    }
}

#[cfg(test)]
impl Overkill {
    /// As ligações: de quem, para quem, quantos Enters sozinha e se há resposta esperando.
    pub fn wired(&self) -> Vec<String> {
        let name = |id| self.node(id).map(Node::name).unwrap_or_default();
        let show = |l: &Link| {
            let wait = if l.waiting.is_some() { " espera" } else { "" };
            format!("{} > {} {}{wait}", name(l.from), name(l.to), l.alone)
        };
        self.links.iter().map(show).collect()
    }

    /// Quantos Enters havia quando a última resposta foi escrita neste. `None`: nenhuma.
    pub fn held(&self, i: usize) -> Option<u64> {
        self.nodes[i].got.as_ref().map(|g| g.1)
    }

    /// O subagente deste lugar: se terminou, e a resposta.
    pub fn helper_state(&self, i: usize) -> Option<(bool, String)> {
        let h = self.nodes.get(i)?.helper()?;
        Some((h.seen.done, h.seen.answer().unwrap_or_default().into()))
    }

    /// A lista do que vem da cópia está na tela, esperando o Enter.
    pub fn can_bring(&self) -> bool {
        let found = |p: &Panel| {
            matches!(
                p,
                Panel::Bring {
                    work: Work::Found(_),
                    ..
                }
            )
        };
        self.panel.as_ref().is_some_and(found)
    }

    /// Volta aos agentes de verdade.
    pub fn real(&mut self) {
        self.commands = AGENTS.map(Agent::command);
    }

    pub fn notice(&self) -> String {
        self.notice.clone().unwrap_or_default().into()
    }

    pub fn has_panel(&self) -> bool {
        self.panel.is_some()
    }

    /// Troca o que os agentes rodam: os testes nunca abrem os de verdade.
    pub fn pretend(&mut self, command: &str) {
        self.commands = AGENTS.map(|a| Some(command.replace("NOME", a.name())));
    }

    pub fn names(&self) -> Vec<String> {
        let mark = |n: &Node| match self.focused == Some(n.id) {
            true => format!("[{}]", n.name()),
            false => n.name(),
        };
        self.nodes.iter().map(mark).collect()
    }

    pub fn in_menu(&self) -> bool {
        self.menu
    }

    pub fn terminal(&self, i: usize) -> Entity<Terminal> {
        self.nodes[i].terminal().unwrap().clone()
    }

    /// O arquivo de anotações do terminal.
    pub fn notes_of(&self, i: usize) -> PathBuf {
        self.watches[&self.nodes[i].id].notes.clone()
    }

    pub fn place(&self, i: usize) -> Rect {
        self.nodes[i].place
    }

    /// Todos ficam inteiros na tela?
    pub fn sees_all(&self) -> bool {
        let mut all = self.nodes.iter();
        all.all(|n| self.camera.to.sees(&n.place, self.view))
    }

    pub fn camera(&self) -> Camera {
        self.camera.to
    }
}
