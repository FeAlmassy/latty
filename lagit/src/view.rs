//! Tile de Git, em cinco abas: mudanças, branches, histórico, guardadas e o que o Claude
//! mudou. A lista da aba fica de um lado; do outro, o histórico, sempre à vista, e embaixo
//! dele o detalhe do item escolhido. Dá para entrar no detalhe (`t`)
//! e andar de trecho em trecho. Aqui fica o que as teclas fazem; o desenho é em `paint`.

mod paint;

use std::{path::PathBuf, time::Duration};

use gpui::{
    App, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, PromptLevel,
    ScrollStrategy, SharedString, UniformListScrollHandle, Window,
};

use latty_base::{
    OpenFile, Tip,
    ask::{Answer, Ask},
    trash::trash,
    welcome::Row,
};

use crate::{
    commits::{self, Tag},
    conflict::{self, Choice},
    git::{self, Branch, Change, Kind, Line, Status},
    graph::{self, Cell},
    hunks,
    review::{self, Review},
    stash::{self, Saved},
};

gpui::actions!(
    git,
    [
        Up, Down, DiffUp, DiffDown, Toggle, ToggleAll, Commit, Push, Pull, Open, NextTab, PrevTab,
        Changes, Branches, History, NewBranch, Delete, Merge, Stashes, Save, Blocks, Leave,
        TakeMine, TakeOther, TakeBoth, Restart, GiveUp, Claude, Earlier, NextPlace, NextPage,
        PrevPage, Filter, Fetch, CommitLong, Amend, Undo, Reword, Revert, Pick, NewTag, PushTag,
        Copy, Web,
    ]
);

const PAGE: usize = 15;
/// Quantos comandos do git lembrar.
const LOG: usize = 30;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Changes,
    Branches,
    History,
    Stashes,
    Claude,
}

/// Na aba do Claude, as mesmas teclas aceitam e desfazem.
fn review_tips(inside: bool) -> Vec<Tip> {
    if inside {
        return vec![
            Tip::show("↑ ↓", "escolher trecho"),
            Tip::run("espaço", "aceitar trecho", Toggle),
            Tip::run("d", "desfazer trecho", Delete),
            Tip::run("Enter", "abrir nesta linha", Open),
            Tip::run("Esc", "voltar à lista", Leave),
        ];
    }
    vec![
        Tip::run("espaço", "aceitar arquivo", Toggle),
        Tip::run("a", "aceitar tudo", ToggleAll),
        Tip::run("d", "desfazer arquivo", Delete),
        Tip::run("t", "escolher trechos", Blocks),
        Tip::run("Enter", "abrir arquivo", Open),
        Tip::run("v", "ver desde um pedido antes", Earlier),
        Tip::run("r", "outro repositório do pedido", NextPlace),
    ]
}

fn tips(tab: Tab, page: usize) -> Vec<Tip> {
    let mut tips = match tab {
        Tab::Changes => vec![
            Tip::run("espaço", "marcar arquivo", Toggle),
            Tip::run("a", "marcar tudo", ToggleAll),
            Tip::run("c", "commit", Commit),
            Tip::run("Shift C", "commit com descrição", CommitLong),
            Tip::run("Shift A", "pôr no último commit", Amend),
            Tip::run("u", "desfazer o último commit", Undo),
            Tip::run("d", "descartar mudanças", Delete),
            Tip::run("t", "escolher trechos", Blocks),
            Tip::run("g", "guardar tudo para depois", Save),
            Tip::run("Enter", "abrir arquivo", Open),
            Tip::run("m", "juntar os do servidor", Merge),
            Tip::run("x", "desistir da junção", GiveUp),
        ],
        Tab::Branches if page == 1 => vec![
            Tip::run("t", "ver arquivos", Blocks),
            Tip::run("n", "nova tag aqui", NewBranch),
            Tip::run("Shift P", "enviar a tag", PushTag),
            Tip::run("d", "apagar tag", Delete),
            Tip::run("y", "copiar o nome", Copy),
            Tip::run("[ ]", "branches ou tags", NextPage),
        ],
        Tab::Branches => vec![
            Tip::run("Enter", "trocar para a branch", Open),
            Tip::run("n", "nova branch", NewBranch),
            Tip::run("m", "juntar na atual", Merge),
            Tip::run("d", "apagar branch", Delete),
            Tip::run("y", "copiar o nome", Copy),
            Tip::run("l", "abrir no site", Web),
            Tip::run("[ ]", "branches ou tags", NextPage),
        ],
        Tab::History => vec![
            Tip::run("Enter", "ver arquivos", Open),
            Tip::run("u", "desfazer o último commit", Undo),
            Tip::run("w", "reescrever a mensagem", Reword),
            Tip::run("i", "inverter commit", Revert),
            Tip::run("k", "copiar para esta branch", Pick),
            Tip::run("n", "nova branch daqui", NewBranch),
            Tip::run("Shift T", "nova tag aqui", NewTag),
            Tip::run("y", "copiar o código", Copy),
            Tip::run("l", "abrir no site", Web),
            Tip::run("[ ]", "esta branch, todas, por onde passei", NextPage),
        ],
        Tab::Stashes => vec![
            Tip::run("Enter", "trazer de volta", Open),
            Tip::run("d", "apagar guardada", Delete),
        ],
        Tab::Claude => review_tips(false),
    };
    tips.extend([
        Tip::run("p", "enviar ao GitHub", Push),
        Tip::run("b", "baixar", Pull),
        Tip::run("f", "ver se há novidades", Fetch),
        Tip::run("/", "filtrar a lista", Filter),
        Tip::run("1", "mudanças", Changes),
        Tip::run("2", "branches", Branches),
        Tip::run("3", "histórico", History),
        Tip::run("4", "guardadas", Stashes),
        Tip::run("5", "o que o Claude mudou", Claude),
        Tip::show("← →", "mudar de painel"),
        Tip::show("Shift ↑ ↓", "rolar o detalhe"),
    ]);
    tips
}

/// Dentro de um commit ou de uma guardada, andando pelos arquivos.
fn file_tips() -> Vec<Tip> {
    vec![
        Tip::show("↑ ↓", "escolher arquivo"),
        Tip::run("Enter", "abrir como está agora", Open),
        Tip::run("Esc", "voltar à lista", Leave),
    ]
}

/// Dentro de um arquivo, escolhendo trechos.
fn block_tips() -> Vec<Tip> {
    vec![
        Tip::show("↑ ↓", "escolher trecho"),
        Tip::run("espaço", "marcar trecho", Toggle),
        Tip::run("d", "descartar trecho", Delete),
        Tip::run("Enter", "abrir nesta linha", Open),
        Tip::run("Esc", "voltar à lista", Leave),
    ]
}

fn conflict_tips() -> Vec<Tip> {
    vec![
        Tip::run("e", "ficar com o desta branch", TakeMine),
        Tip::run("o", "ficar com o da outra", TakeOther),
        Tip::run("j", "ficar com os dois", TakeBoth),
        Tip::run("z", "recomeçar o arquivo", Restart),
    ]
}

/// Os atalhos de todas as abas, sem repetir.
pub fn all_tips() -> Vec<Tip> {
    let mut all: Vec<Tip> = Vec::new();
    let tabs = TABS
        .iter()
        .flat_map(|(tab, _)| (0..pages(*tab).len().min(2)).flat_map(|page| tips(*tab, page)));
    let inside = block_tips()
        .into_iter()
        .chain(conflict_tips())
        .chain(file_tips());
    for tip in tabs.chain(inside).chain(review_tips(true)) {
        if !all.iter().any(|t| (t.key, t.what) == (tip.key, tip.what)) {
            all.push(tip);
        }
    }
    all
}

const TABS: [(Tab, &str); 5] = [
    (Tab::Changes, "Mudanças"),
    (Tab::Branches, "Branches"),
    (Tab::History, "Histórico"),
    (Tab::Stashes, "Guardadas"),
    (Tab::Claude, "Claude"),
];

/// As páginas de um painel, que `[` e `]` trocam.
fn pages(tab: Tab) -> &'static [&'static str] {
    match tab {
        Tab::Changes => &["Mudanças"],
        Tab::Branches => &["Branches", "Tags"],
        Tab::History => &["Histórico", "Todas", "Por onde passei"],
        Tab::Stashes => &["Guardadas"],
        Tab::Claude => &["Claude"],
    }
}

/// O que dá para fazer ao chegar. São as teclas de sempre do lagit.
fn first_steps() -> Vec<Row> {
    vec![
        Row::new("c", "\u{f00c}", "Fazer um commit", Commit),
        Row::new("p", "\u{f093}", "Enviar ao GitHub", Push),
        Row::new("b", "\u{f019}", "Baixar", Pull),
        Row::new("2", "\u{e0a0}", "Branches", Branches),
        Row::new("3", "\u{f1da}", "Histórico", History),
        Row::new("4", "\u{f187}", "Guardadas", Stashes),
        Row::new("5", "\u{f06a9}", "O que o Claude mudou", Claude),
    ]
}

/// O item escolhido, cujo detalhe aparece à direita.
#[derive(Clone, PartialEq)]
enum Target {
    Change(Change),
    Branch(Branch),
    Tag(Tag),
    Commit(git::Commit),
    Saved(Saved),
    /// Mudança do Claude, e com o que comparar.
    Review(Change, PathBuf),
}

impl Target {
    /// O que identifica o item mesmo quando o resto dele muda.
    fn key(&self) -> &str {
        match self {
            Target::Change(c) | Target::Review(c, _) => &c.path,
            Target::Branch(b) => &b.full,
            Target::Tag(t) => &t.name,
            Target::Commit(c) => &c.hash,
            Target::Saved(s) => &s.hash,
        }
    }

    /// O texto em que o filtro procura.
    fn words(&self) -> String {
        match self {
            Target::Change(c) | Target::Review(c, _) => c.path.clone(),
            Target::Branch(b) => b.name.clone(),
            Target::Tag(t) => format!("{} {}", t.name, t.commit.subject),
            Target::Commit(c) => format!("{} {} {} {}", c.subject, c.refs, c.author, c.hash),
            Target::Saved(s) => format!("{} {}", s.name, s.branch),
        }
    }

    fn detail(&self, root: &std::path::Path) -> Vec<Line> {
        match self {
            Target::Change(c) => git::diff(root, c),
            Target::Branch(b) => git::branch_log(root, b),
            Target::Commit(c) => git::show(root, c),
            Target::Tag(t) => git::show(root, &t.commit),
            Target::Saved(s) => stash::show(root, s),
            Target::Review(c, index) => review::detail(root, index, c),
        }
    }
}

pub struct GitView {
    dir: PathBuf,
    root: Option<PathBuf>,
    status: Status,
    /// Não é um repositório, ou o git falhou ao ler.
    problem: Option<SharedString>,
    tab: Tab,
    /// A última aba fora do histórico: continua à vista ao lado dele.
    side: Tab,
    branches: Vec<Branch>,
    tags: Vec<Tag>,
    commits: Vec<git::Commit>,
    /// O desenho das branches, um para cada commit; vazio em "por onde passei".
    graph: Vec<Vec<Cell>>,
    saved: Vec<Saved>,
    review: Option<Review>,
    /// Comparar com quantos pedidos atrás.
    back: usize,
    /// Posição em cada painel.
    selected: [usize; 5],
    /// A página de cada painel.
    page: [usize; 5],
    /// O que cada painel está filtrando; vazio = nada.
    filter: [String; 5],
    /// Quais itens de cada painel passam no filtro.
    shown: [Vec<usize>; 5],
    /// Dentro do arquivo, qual trecho está escolhido.
    inside: Option<usize>,
    /// O comando que acabou pode ter deixado conflitos: mostra o primeiro.
    show_conflict: bool,
    diff: Vec<Line>,
    diff_of: Option<String>,
    diff_top: usize,
    /// O número de cada linha do detalhe no arquivo dela.
    numbers: Vec<Option<u32>>,
    /// Os últimos comandos do git que mudaram algo, e se deram certo.
    log: Vec<(SharedString, bool)>,
    /// Largura e altura do tile, medidas no último desenho.
    size: (f32, f32),
    /// O que está rodando agora. Enquanto isso, outros comandos esperam.
    busy: Option<SharedString>,
    /// Resultado do último comando; `true` se foi erro.
    message: Option<(SharedString, bool)>,
    ask: Option<Entity<Ask>>,
    /// O título do commit, enquanto falta perguntar a descrição.
    next: Option<String>,
    /// Boas-vindas no lugar do detalhe, até a primeira tecla.
    welcome: bool,
    focus: FocusHandle,
    list_scroll: [UniformListScrollHandle; 5],
    diff_scroll: UniformListScrollHandle,
}

/// Tudo o que os painéis mostram, lido de uma vez.
#[derive(Default)]
struct Lists {
    status: Status,
    branches: Vec<Branch>,
    tags: Vec<Tag>,
    commits: Vec<git::Commit>,
    graph: Vec<Vec<Cell>>,
    saved: Vec<Saved>,
    review: Option<Review>,
}

/// Um comando do git terminou: branch, commits ou arquivos podem ter mudado.
pub struct Worked;

impl EventEmitter<OpenFile> for GitView {}
impl EventEmitter<Worked> for GitView {}

impl GitView {
    pub fn new(dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // acompanha sozinho o que o Claude (ou você) muda nos arquivos
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let alive = this.update_in(cx, |this, window, cx| {
                    if window.is_window_active() && this.busy.is_none() {
                        this.refresh(cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        let mut this = Self {
            dir,
            root: None,
            status: Status::default(),
            problem: None,
            tab: Tab::Changes,
            side: Tab::Changes,
            branches: Vec::new(),
            tags: Vec::new(),
            commits: Vec::new(),
            graph: Vec::new(),
            saved: Vec::new(),
            review: None,
            back: 0,
            selected: [0; 5],
            page: [0; 5],
            filter: Default::default(),
            shown: Default::default(),
            inside: None,
            show_conflict: false,
            diff: Vec::new(),
            diff_of: None,
            diff_top: 0,
            numbers: Vec::new(),
            log: Vec::new(),
            size: (900.0, 800.0),
            busy: None,
            message: None,
            ask: None,
            next: None,
            welcome: false,
            focus: cx.focus_handle(),
            list_scroll: Default::default(),
            diff_scroll: UniformListScrollHandle::new(),
        };
        this.refresh(cx);
        this
    }

    pub fn branch(&self) -> &str {
        &self.status.branch
    }

    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    pub fn set_dir(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        self.dir = dir;
        self.refresh(cx);
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let (dir, tab, back, page) = (self.dir.clone(), self.tab, self.back, self.page);
        let state = cx.try_global::<review::Folder>().map(|f| f.0.clone());
        let read = cx.background_executor().spawn(async move {
            let root = git::top(&dir)?;
            let mut all = Lists {
                status: git::status(&root)?,
                branches: git::branches(&root)?,
                tags: commits::tags(&root)?,
                commits: match page[Tab::History as usize] {
                    0 => git::history(&root, git::History::Here)?,
                    1 => git::history(&root, git::History::All)?,
                    _ => commits::moves(&root)?,
                },
                ..Default::default()
            };
            if page[Tab::History as usize] < 2 {
                all.graph = graph::draw(&all.commits);
            }
            // um problema num painel que não está em uso não esconde os outros
            let saved = stash::list(&root);
            // procurar em que outros repositórios o Claude mexeu demora: só com o painel em uso
            let state = state.filter(|_| tab == Tab::Claude);
            let review = review::load(&root, state.as_deref(), back);
            all.saved = match tab {
                Tab::Stashes => saved?,
                _ => saved.unwrap_or_default(),
            };
            all.review = match tab {
                Tab::Claude => review?,
                _ => review.unwrap_or_default(),
            };
            Ok::<_, String>((dir, root, all))
        });
        cx.spawn(async move |this, cx| {
            let result = read.await;
            this.update(cx, |this, cx| {
                // mudou de painel enquanto líamos: outra leitura já vem aí
                if tab != this.tab || back != this.back || page != this.page {
                    return;
                }
                match result {
                    Ok((dir, ..)) if dir != this.dir => return,
                    Ok((_, root, all)) => this.show_lists(root, all, cx),
                    Err(e) => {
                        this.root = None;
                        this.fill(Lists::default());
                        this.inside = None;
                        this.problem = Some(if e.contains("not a git repository") {
                            "Esta pasta não é um repositório git.".into()
                        } else {
                            e.into()
                        });
                    }
                }
                this.load_diff(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn fill(&mut self, all: Lists) {
        self.status = all.status;
        self.branches = all.branches;
        self.tags = all.tags;
        self.commits = all.commits;
        self.graph = all.graph;
        self.saved = all.saved;
        self.review = all.review;
        for (tab, _) in TABS {
            self.sift(tab);
        }
    }

    /// Põe na tela o que acabou de ser lido, sem tirar a pessoa de onde está.
    fn show_lists(&mut self, root: PathBuf, all: Lists, cx: &mut Context<Self>) {
        let keys = TABS.map(|(tab, _)| {
            let target = self.target_in(tab, self.selected[tab as usize]);
            target.map(|t| t.key().to_string())
        });
        // chegou um pedido novo: a tela é outra
        let id = |r: &Option<Review>| r.as_ref().map(|r| r.request.id.clone());
        if self.tab == Tab::Claude && id(&self.review) != id(&all.review) {
            self.diff_of = None;
            self.inside = None;
        }
        self.root = Some(root);
        self.problem = None;
        self.fill(all);
        // as listas podem ter mudado: continua no mesmo item de cada uma
        for ((tab, _), key) in TABS.into_iter().zip(keys) {
            let here = |i: usize| {
                let target = self.target_in(tab, i);
                key.is_some() && target.map(|t| t.key().to_string()) == key
            };
            let at = self.selected[tab as usize];
            // em "por onde passei" o mesmo commit se repete: se não saiu do lugar, fica
            // quem está no topo de um painel sem uso quer ver o mais novo, e não o que era
            let top = at == 0 && tab != self.tab;
            let same = (top || here(at)).then_some(at);
            let same = same.or_else(|| (0..self.len_in(tab)).find(|i| here(*i)));
            let last = self.len_in(tab).saturating_sub(1);
            self.selected[tab as usize] = same.unwrap_or(at).min(last);
        }
        let conflict = self.status.changes.iter().position(|c| c.conflict);
        if let (true, Some(i)) = (self.busy.is_none() && self.show_conflict, conflict) {
            self.show_conflict = false;
            self.tab = Tab::Changes;
            self.inside = None;
            self.filter[0].clear();
            self.sift(Tab::Changes);
            self.select(i, cx);
        }
    }

    /// Refaz a lista do que passa no filtro de um painel.
    fn sift(&mut self, tab: Tab) {
        let words: Vec<String> = self.filter[tab as usize]
            .to_lowercase()
            .split_whitespace()
            .map(String::from)
            .collect();
        let fits = |i: &usize| {
            words.is_empty()
                || self.item(tab, *i).is_some_and(|t| {
                    let text = t.words().to_lowercase();
                    words.iter().all(|w| text.contains(w))
                })
        };
        self.shown[tab as usize] = (0..self.total(tab)).filter(fits).collect();
    }

    /// Quantos itens o painel tem, com ou sem filtro.
    fn total(&self, tab: Tab) -> usize {
        match tab {
            Tab::Changes => self.status.changes.len(),
            Tab::Branches if self.page[1] == 1 => self.tags.len(),
            Tab::Branches => self.branches.len(),
            Tab::History => self.commits.len(),
            Tab::Stashes => self.saved.len(),
            Tab::Claude => self.review.as_ref().map_or(0, |r| r.changes.len()),
        }
    }

    fn item(&self, tab: Tab, i: usize) -> Option<Target> {
        Some(match tab {
            Tab::Changes => Target::Change(self.status.changes.get(i)?.clone()),
            Tab::Branches if self.page[1] == 1 => Target::Tag(self.tags.get(i)?.clone()),
            Tab::Branches => Target::Branch(self.branches.get(i)?.clone()),
            Tab::History => Target::Commit(self.commits.get(i)?.clone()),
            Tab::Stashes => Target::Saved(self.saved.get(i)?.clone()),
            Tab::Claude => {
                let r = self.review.as_ref()?;
                Target::Review(r.changes.get(i)?.clone(), r.index.clone())
            }
        })
    }

    fn len_in(&self, tab: Tab) -> usize {
        self.shown[tab as usize].len()
    }

    fn target_in(&self, tab: Tab, i: usize) -> Option<Target> {
        self.item(tab, *self.shown[tab as usize].get(i)?)
    }

    fn len(&self) -> usize {
        self.len_in(self.tab)
    }

    fn at(&self) -> usize {
        self.selected[self.tab as usize]
    }

    fn current(&self) -> Option<Target> {
        self.target_in(self.tab, self.at())
    }

    fn set_diff(&mut self, diff: Vec<Line>) {
        self.numbers = git::numbers(&diff);
        self.diff = diff;
    }

    /// Por onde as setas andam dentro do detalhe: os trechos de um arquivo, ou os
    /// arquivos de um commit.
    fn marks(&self) -> Vec<usize> {
        match self.current() {
            Some(Target::Change(_) | Target::Review(..)) => git::blocks(&self.diff),
            Some(Target::Commit(_) | Target::Tag(_) | Target::Saved(_)) => {
                // o primeiro título é o do próprio commit
                let lines = self.diff.iter().enumerate().skip(1);
                let files = lines.filter(|(_, l)| l.kind == Kind::Title);
                files.map(|(i, _)| i).collect()
            }
            _ => Vec::new(),
        }
    }

    fn load_diff(&mut self, cx: &mut Context<Self>) {
        let (Some(root), Some(target)) = (self.root.clone(), self.current()) else {
            self.set_diff(Vec::new());
            self.diff_of = None;
            self.inside = None;
            return;
        };
        // um commit nunca muda: não precisa reler a cada atualização
        if matches!(
            target,
            Target::Commit(_) | Target::Saved(_) | Target::Tag(_)
        ) && self.diff_of.as_deref() == Some(target.key())
        {
            return;
        }
        let wanted = target.clone();
        let read = cx
            .background_executor()
            .spawn(async move { target.detail(&root) });
        cx.spawn(async move |this, cx| {
            let diff = read.await;
            this.update(cx, |this, cx| {
                // a seleção andou enquanto o git trabalhava
                if this.current().as_ref() != Some(&wanted) {
                    return;
                }
                let new = this.diff_of.as_deref() != Some(wanted.key());
                if this.diff != diff {
                    this.set_diff(diff);
                    cx.notify();
                }
                if new {
                    this.diff_of = Some(wanted.key().to_string());
                    this.inside = None;
                    this.scroll_diff(0, cx);
                } else if let Some(n) = this.inside {
                    // um trecho resolvido some: fica no que tomou o lugar dele
                    let last = this.marks().len().checked_sub(1);
                    let n = last.map(|last| n.min(last));
                    if n != this.inside {
                        this.inside = n;
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn select(&mut self, i: usize, cx: &mut Context<Self>) {
        let i = i.min(self.len().saturating_sub(1));
        if i != self.at() {
            self.inside = None;
        }
        self.selected[self.tab as usize] = i;
        self.list_scroll[self.tab as usize].scroll_to_item(i, ScrollStrategy::Nearest);
        self.load_diff(cx);
        cx.notify();
    }

    fn show_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab == self.tab {
            return;
        }
        self.tab = tab;
        self.welcome = false;
        self.inside = None;
        self.message = None;
        self.set_diff(Vec::new());
        self.diff_of = None;
        self.select(self.at(), cx);
        self.refresh(cx);
    }

    /// `[` e `]`: outra página do mesmo painel.
    fn turn_page(&mut self, by: isize, cx: &mut Context<Self>) {
        let n = pages(self.tab).len() as isize;
        let page = (self.page[self.tab as usize] as isize + by).rem_euclid(n);
        self.show_page(self.tab, page as usize, cx);
    }

    fn show_page(&mut self, tab: Tab, page: usize, cx: &mut Context<Self>) {
        self.show_tab(tab, cx);
        let i = tab as usize;
        if self.page[i] == page {
            return;
        }
        self.page[i] = page;
        self.filter[i].clear();
        self.selected[i] = 0;
        if tab == Tab::History {
            // os commits da outra página ainda não foram lidos
            self.commits.clear();
            self.graph.clear();
        }
        self.sift(tab);
        self.set_diff(Vec::new());
        self.diff_of = None;
        self.select(0, cx);
        self.refresh(cx);
    }

    /// `/`: deixa na lista só o que tem estas palavras.
    fn ask_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.root.is_none() {
            return;
        }
        let tab = self.tab;
        let old = self.filter[tab as usize].clone();
        let label = "Mostrar só o que tem (em branco, mostra tudo)".to_string();
        self.question(label, &old, window, cx, move |this, text, cx| {
            this.set_filter(tab, text.to_string(), cx);
            match this.len_in(tab) {
                0 if !text.is_empty() => {
                    this.set_filter(tab, String::new(), cx);
                    Err("Nada com isso nesta lista.".into())
                }
                _ => Ok(()),
            }
        });
    }

    fn set_filter(&mut self, tab: Tab, text: String, cx: &mut Context<Self>) {
        let key = self.current().map(|t| t.key().to_string());
        self.filter[tab as usize] = text;
        self.sift(tab);
        let same = (0..self.len_in(tab))
            .find(|i| self.target_in(tab, *i).map(|t| t.key().to_string()) == key);
        self.select(same.unwrap_or(0), cx);
    }

    fn turn_tab(&mut self, by: usize, cx: &mut Context<Self>) {
        let (tab, _) = TABS[(self.tab as usize + by) % TABS.len()];
        self.show_tab(tab, cx);
    }

    /// O que dá para fazer na aba atual.
    pub fn tips(&self) -> Vec<Tip> {
        if self.tab == Tab::Claude && self.inside.is_some() {
            return review_tips(true);
        }
        if self.inside.is_some() && self.file().is_none() {
            return file_tips();
        }
        let conflict = matches!(self.current(), Some(Target::Change(c)) if c.conflict);
        let mut all = match (self.inside, conflict) {
            (Some(_), true) => conflict_tips(),
            _ => Vec::new(),
        };
        if self.inside.is_some() {
            // num conflito não há o que marcar nem descartar
            let fits = |t: &Tip| !(conflict && ["espaço", "d"].contains(&t.key));
            all.extend(block_tips().into_iter().filter(fits));
        } else {
            all = tips(self.tab, self.page[self.tab as usize]);
        }
        all
    }

    /// O arquivo escolhido e, na aba do Claude, com o que ele é comparado.
    fn file(&self) -> Option<(Change, Option<PathBuf>)> {
        match self.current()? {
            Target::Change(c) => Some((c, None)),
            Target::Review(c, index) => Some((c, Some(index))),
            _ => None,
        }
    }

    /// O arquivo e o trecho escolhidos, quando se está dentro de um.
    fn block(&self) -> Option<(Change, Option<PathBuf>, usize)> {
        let (c, index) = self.file()?;
        Some((c, index, self.inside?))
    }

    /// Mostra ou tira as boas-vindas.
    pub fn set_welcome(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.welcome != on {
            self.welcome = on;
            cx.notify();
        }
    }

    pub fn welcoming(&self) -> bool {
        self.welcome
    }

    pub fn on_claude(&self) -> bool {
        self.tab == Tab::Claude
    }

    /// Vai para a aba do que o Claude mudou, no último pedido.
    pub fn show_claude(&mut self, cx: &mut Context<Self>) {
        self.back = 0;
        self.diff_of = None;
        self.inside = None;
        self.welcome = false;
        match self.tab {
            Tab::Claude => self.refresh(cx),
            _ => self.show_tab(Tab::Claude, cx),
        }
    }

    /// `v`: compara com um pedido antes; depois do mais antigo, volta ao último.
    fn earlier(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.review.as_ref().filter(|_| self.tab == Tab::Claude) else {
            return;
        };
        if r.total < 2 {
            return self.fail("Este é o único pedido guardado aqui.", cx);
        }
        self.back = (r.back + 1) % r.total;
        self.message = None;
        self.refresh(cx);
    }

    /// `r`: o mesmo pedido, em outro repositório em que o Claude mexeu.
    fn next_place(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.review.as_ref().filter(|_| self.tab == Tab::Claude) else {
            return;
        };
        let at = r.places.iter().position(|p| Some(p) == self.root.as_ref());
        let next = at.map_or(0, |i| i + 1) % r.places.len().max(1);
        match r.places.get(next).cloned() {
            Some(place) if Some(&place) != self.root.as_ref() => {
                self.back = 0;
                self.message = None;
                self.diff_of = None;
                self.inside = None;
                self.set_dir(place, cx);
            }
            _ => self.fail("Este pedido não mudou nada em outro repositório.", cx),
        }
    }

    /// `t`: entra nos trechos do arquivo, ou volta para a lista.
    fn blocks(&mut self, cx: &mut Context<Self>) {
        if self.inside.is_some() {
            return self.leave(cx);
        }
        let Some(target) = self.current() else {
            return;
        };
        if self.marks().is_empty() || self.diff_of.as_deref() != Some(target.key()) {
            return match target {
                Target::Change(_) | Target::Review(..) => {
                    self.fail("Não há trechos para escolher neste arquivo.", cx)
                }
                Target::Branch(_) => {}
                _ => self.fail("Não há arquivos aqui.", cx),
            };
        }
        self.welcome = false;
        self.message = None;
        self.select_block(0, cx);
    }

    /// Esc: sai do detalhe; fora dele, tira o filtro.
    fn leave(&mut self, cx: &mut Context<Self>) {
        if self.inside.take().is_none() && !self.filter[self.tab as usize].is_empty() {
            self.set_filter(self.tab, String::new(), cx);
        }
        cx.notify();
    }

    fn select_block(&mut self, n: usize, cx: &mut Context<Self>) {
        let all = self.marks();
        let Some(last) = all.len().checked_sub(1) else {
            return;
        };
        let n = n.min(last);
        self.inside = Some(n);
        // uma linha acima, para aparecer o título da parte
        self.scroll_diff(all[n].saturating_sub(1), cx);
    }

    /// As setas andam nos trechos, se estiver dentro de um arquivo, ou na lista.
    fn step(&mut self, down: bool, cx: &mut Context<Self>) {
        let by = |i: usize| if down { i + 1 } else { i.saturating_sub(1) };
        match self.inside {
            Some(n) => self.select_block(by(n), cx),
            None => self.select(by(self.at()), cx),
        }
    }

    /// `e`, `o` e `j`: resolve o conflito escolhido.
    fn take(&mut self, choice: Choice, cx: &mut Context<Self>) {
        let Some((c, _, n)) = self.block().filter(|(c, ..)| c.conflict) else {
            return;
        };
        let seen = self.diff.clone();
        self.work_saying("resolvendo…", cx, move |root, _| {
            let done = conflict::resolve(&root, &c, n, choice, &seen)?;
            let s = git::status(&root)?;
            Ok(match (s.conflicts(), s.merging) {
                (0, Some(_)) => format!("{done} Não há mais conflitos: c termina a junção."),
                _ => done,
            })
        });
    }

    /// `z`: traz de volta os conflitos do arquivo.
    fn restart(&mut self, cx: &mut Context<Self>) {
        let Some(Target::Change(c)) = self.current() else {
            return;
        };
        if !c.conflict && self.status.merging.is_none() {
            return;
        }
        let done = "Os conflitos voltaram. A versão que estava aqui foi para a Lixeira.";
        self.work("recomeçando…", done, cx, move |root, _| {
            conflict::restart(&root, &c, trash)
        });
    }

    /// `x`: desiste da junção.
    fn give_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.status.merging.is_none() {
            return self.fail("Não há nenhuma junção pela metade.", cx);
        }
        let detail = "Tudo volta a ser como antes dela, e o que você já escolheu se perde.";
        let title = "Desistir da junção?".to_string();
        self.confirm(title, detail, "Desistir", window, cx, |this, cx| {
            this.inside = None;
            this.work(
                "desfazendo…",
                "Está tudo como antes da junção.",
                cx,
                |root, _| git::give_up(&root),
            )
        });
    }

    /// `g`: guarda todas as mudanças para depois.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab != Tab::Changes || self.root.is_none() {
            return;
        }
        if self.status.changes.is_empty() {
            return self.fail("Não há mudanças para guardar.", cx);
        }
        let label = "Guardar tudo com que nome? (pode deixar em branco)".to_string();
        self.question(label, "", window, cx, |this, text, cx| {
            let name = text.to_string();
            let done = "Guardado. Está na aba 4.";
            this.inside = None;
            this.work("guardando…", done, cx, move |root, _| {
                stash::save(&root, &name)
            });
            Ok(())
        });
    }

    fn fail(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.message = Some((text.into(), true));
        cx.notify();
    }

    fn scroll_diff(&mut self, top: usize, cx: &mut Context<Self>) {
        self.diff_top = top.min(self.diff.len().saturating_sub(1));
        self.diff_scroll
            .scroll_to_item(self.diff_top, ScrollStrategy::Top);
        cx.notify();
    }

    /// Roda um comando do git em segundo plano e depois atualiza a tela.
    fn work(
        &mut self,
        doing: &str,
        done: &str,
        cx: &mut Context<Self>,
        f: impl FnOnce(PathBuf, Status) -> Result<(), String> + Send + 'static,
    ) {
        let done = done.to_string();
        self.work_saying(doing, cx, move |root, status| f(root, status).map(|_| done));
    }

    /// Igual, mas quem faz o trabalho diz o que contar no final.
    fn work_saying(
        &mut self,
        doing: &str,
        cx: &mut Context<Self>,
        f: impl FnOnce(PathBuf, Status) -> Result<String, String> + Send + 'static,
    ) {
        let Some(root) = self.root.clone().filter(|_| self.busy.is_none()) else {
            return;
        };
        self.busy = Some(doing.to_string().into());
        self.message = None;
        let status = self.status.clone();
        let job = cx
            .background_executor()
            .spawn(async move { git::noting(|| f(root, status)) });
        cx.spawn(async move |this, cx| {
            let (result, notes) = job.await;
            this.update(cx, |this, cx| {
                this.busy = None;
                let last = notes.len().saturating_sub(1);
                for (i, text) in notes.into_iter().enumerate() {
                    this.log.push((text.into(), i < last || result.is_ok()));
                }
                let old = this.log.len().saturating_sub(LOG);
                this.log.drain(..old);
                this.message = match result {
                    Ok(done) if done.is_empty() => None,
                    Ok(done) => Some((done.into(), false)),
                    Err(e) => Some((e.into(), true)),
                };
                cx.emit(Worked);
                this.refresh(cx);
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        if let Some((c, index, n)) = self.block() {
            if c.conflict {
                return self.fail(
                    "Escolha com e (esta branch), o (a outra) ou j (os dois).",
                    cx,
                );
            }
            let seen = self.diff.clone();
            return self.work("marcando…", "", cx, move |root, _| {
                hunks::toggle(&root, index.as_deref(), &c, n, &seen)
            });
        }
        if let Some(Target::Review(c, index)) = self.current() {
            if self.diff_of.as_ref() != Some(&c.path) {
                return;
            }
            let seen = self.diff.clone();
            return self.work("aceitando…", "", cx, move |root, _| {
                review::accept(&root, &index, &c, &seen)
            });
        }
        if let Some(Target::Change(c)) = self.current() {
            self.work("marcando…", "", cx, move |root, _| git::toggle(&root, &c));
        }
    }

    /// Faz uma pergunta. `f` devolve `Err` para mostrar o erro e deixar corrigir.
    fn question(
        &mut self,
        label: String,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl Fn(&mut Self, &str, &mut Context<Self>) -> Result<(), String> + 'static,
    ) {
        let ask = Ask::open(label, value, window, cx);
        cx.subscribe_in(&ask, window, move |this, ask, answer, window, cx| {
            if let Answer::Done(text) = answer
                && let Err(e) = f(this, text, cx)
            {
                return ask.update(cx, |a, cx| a.fail(e, cx));
            }
            this.ask = None;
            this.focus.focus(window, cx);
            if let Some(title) = this.next.take() {
                this.ask_body(title, window, cx);
            }
            cx.notify();
        })
        .detach();
        self.ask = Some(ask);
        cx.notify();
    }

    /// `long`: pergunta também uma descrição.
    fn commit(&mut self, long: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab != Tab::Changes {
            return;
        }
        let changes = &self.status.changes;
        if changes.iter().any(|c| c.conflict) {
            return self.fail(
                "Resolva os conflitos antes do commit. t mostra cada um.",
                cx,
            );
        }
        if self.status.rebasing {
            let text =
                "Há um rebase pela metade, começado fora daqui. Peça para terminar quem começou.";
            return self.fail(text, cx);
        }
        let n = changes.iter().filter(|c| c.staged != '.').count();
        let merging = self.status.merging.clone();
        // uma junção pode terminar sem mudar nada, e mesmo assim precisa do commit
        if n == 0 && merging.is_none() {
            return self.fail("Marque algum arquivo com espaço antes do commit.", cx);
        }
        let files = if n == 1 {
            "1 arquivo".into()
        } else {
            format!("{n} arquivos")
        };
        let label = match &merging {
            Some(_) => format!("Terminar a junção ({files}). Mensagem do commit"),
            None => format!("Mensagem do commit ({files})"),
        };
        let text = merging.unwrap_or_default();
        self.question(label, &text, window, cx, move |this, text, cx| {
            if text.is_empty() {
                return Err("Escreva uma mensagem.".into());
            }
            let title = text.to_string();
            if long {
                // a pergunta seguinte só pode abrir depois que esta fechar
                this.next = Some(title);
            } else {
                this.save_commit(title, String::new(), cx);
            }
            Ok(())
        });
    }

    fn save_commit(&mut self, title: String, body: String, cx: &mut Context<Self>) {
        self.work("fazendo commit…", "Commit feito.", cx, move |root, _| {
            commits::commit(&root, &title, &body)
        });
    }

    fn ask_body(&mut self, title: String, window: &mut Window, cx: &mut Context<Self>) {
        let label = format!("Descrição de \"{title}\" (pode deixar em branco)");
        self.question(label, "", window, cx, move |this, body, cx| {
            this.save_commit(title.clone(), body.to_string(), cx);
            Ok(())
        });
    }

    /// `Shift A`: põe o que está marcado dentro do último commit.
    fn amend(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab != Tab::Changes || self.root.is_none() {
            return;
        }
        if self.status.changes.iter().all(|c| c.staged == '.') {
            return self.fail("Marque com espaço o que vai entrar no último commit.", cx);
        }
        let title = "Pôr o que está marcado no último commit?".to_string();
        let detail = "Ele é refeito, com a mesma mensagem. Só funciona se ainda não foi enviado.";
        self.confirm(title, detail, "Pôr", window, cx, |this, cx| {
            this.work("refazendo…", "Está no último commit.", cx, |root, _| {
                commits::amend(&root)
            })
        });
    }

    /// `u`: desfaz o último commit, sem mudar nenhum arquivo.
    fn undo_commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.tab, Tab::Changes | Tab::History) || self.root.is_none() {
            return;
        }
        let title = "Desfazer o último commit?".to_string();
        let detail = "Nenhum arquivo muda: o que havia nele volta a ficar marcado na aba 1. Só \
                      funciona se ainda não foi enviado.";
        self.confirm(title, detail, "Desfazer", window, cx, |this, cx| {
            let done = "Commit desfeito. O que havia nele está na aba 1.";
            this.work("desfazendo…", done, cx, |root, _| commits::undo(&root))
        });
    }

    /// O commit escolhido no histórico.
    fn commit_here(&self) -> Option<git::Commit> {
        match self.current()? {
            Target::Commit(c) if self.tab == Tab::History => Some(c),
            _ => None,
        }
    }

    /// `w`: troca a mensagem do último commit.
    fn reword(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.commit_here() else {
            return;
        };
        let last = self.commits.first().filter(|_| self.page[2] == 0);
        if last.map(|l| &l.hash) != Some(&c.hash) {
            let text = "Só dá para reescrever a mensagem do último commit desta branch.";
            return self.fail(text, cx);
        }
        let label = "Nova mensagem do último commit".to_string();
        self.question(label, &c.subject, window, cx, |this, text, cx| {
            if text.is_empty() {
                return Err("Escreva uma mensagem.".into());
            }
            let text = text.to_string();
            this.work(
                "reescrevendo…",
                "Mensagem trocada.",
                cx,
                move |root, _| commits::reword(&root, &text),
            );
            Ok(())
        });
    }

    /// `i`: um commit novo que faz o contrário do escolhido.
    fn revert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.commit_here() else {
            return;
        };
        let title = format!("Inverter \"{}\"?", c.subject);
        let detail = "Cria um commit novo que faz o contrário deste. O histórico não se perde.";
        self.confirm(title, detail, "Inverter", window, cx, move |this, cx| {
            this.work("invertendo…", "Commit invertido.", cx, move |root, _| {
                commits::revert(&root, &c.hash)
            })
        });
    }

    /// `k`: repete na branch atual o commit escolhido.
    fn pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.commit_here() else {
            return;
        };
        let title = format!("Copiar \"{}\" para {}?", c.subject, self.status.branch);
        let detail = "O commit se repete na branch em que você está. A outra não muda.";
        self.confirm(title, detail, "Copiar", window, cx, move |this, cx| {
            this.work(
                "copiando…",
                "Commit copiado para cá.",
                cx,
                move |root, _| commits::pick(&root, &c.hash),
            )
        });
    }

    fn new_tag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (hash, place) = match self.commit_here() {
            Some(c) => (c.hash, format!("em {}", c.short)),
            None if self.tab == Tab::Branches && self.root.is_some() => {
                ("HEAD".into(), "no último commit".into())
            }
            None => return,
        };
        let label = format!("Nome da nova tag, {place}");
        self.question(label, "", window, cx, move |this, text, cx| {
            let name = text.split_whitespace().collect::<Vec<_>>().join("-");
            if name.is_empty() {
                return Err("Escreva um nome.".into());
            }
            let hash = hash.clone();
            let done = format!("Tag {name} criada. Shift P, na lista de tags, envia ela.");
            this.work("criando…", &done, cx, move |root, _| {
                commits::create_tag(&root, &name, &hash)
            });
            Ok(())
        });
    }

    fn push_tag(&mut self, cx: &mut Context<Self>) {
        if let Some(Target::Tag(t)) = self.current() {
            self.work("enviando…", "Tag enviada.", cx, move |root, _| {
                commits::push_tag(&root, &t.name)
            });
        }
    }

    fn delete_tag(&mut self, t: Tag, window: &mut Window, cx: &mut Context<Self>) {
        let title = format!("Apagar a tag {}?", t.name);
        let detail = "Só a daqui. O commit continua, e a do servidor, se houver, também.";
        self.confirm(title, detail, "Apagar", window, cx, move |this, cx| {
            this.work("apagando…", "Tag apagada.", cx, move |root, _| {
                commits::delete_tag(&root, &t.name)
            })
        });
    }

    /// `y`: copia o caminho, o nome ou o código do item escolhido.
    fn copy(&mut self, cx: &mut Context<Self>) {
        let text = match self.current() {
            Some(Target::Change(c) | Target::Review(c, _)) => c.path,
            Some(Target::Branch(b)) => b.name,
            Some(Target::Tag(t)) => t.name,
            Some(Target::Commit(c)) => c.hash,
            Some(Target::Saved(s)) => s.name,
            None => return,
        };
        self.message = Some((format!("Copiado: {text}").into(), false));
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        cx.notify();
    }

    /// `l`: abre o commit, a branch ou o repositório no navegador.
    fn web(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let target = self.current();
        let find = cx.background_executor().spawn(async move {
            let site = commits::web(&root).ok_or("Este repositório não tem um site.")?;
            let sent = |c: &git::Commit| match commits::sent(&root, &c.hash) {
                true => Ok(format!("{site}/commit/{}", c.hash)),
                false => Err("Este commit ainda não foi enviado."),
            };
            match &target {
                Some(Target::Commit(c)) => sent(c),
                Some(Target::Tag(t)) => sent(&t.commit),
                Some(Target::Branch(b)) if b.remote => {
                    let name = b.name.split_once('/').map_or("", |(_, n)| n);
                    Ok(format!("{site}/tree/{name}"))
                }
                Some(Target::Branch(b)) => {
                    let there = format!("refs/remotes/origin/{}", b.name);
                    match git::run(&root, &["rev-parse", "-q", "--verify", &there]) {
                        Ok(_) => Ok(format!("{site}/tree/{}", b.name)),
                        Err(_) => Err("Esta branch ainda não foi enviada."),
                    }
                }
                _ => Ok(site.clone()),
            }
        });
        cx.spawn(async move |this, cx| {
            let found = find.await;
            this.update(cx, |this, cx| match found {
                Ok(url) => cx.open_url(&url),
                Err(e) => this.fail(e, cx),
            })
            .ok();
        })
        .detach();
    }

    fn new_branch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab == Tab::Branches && self.page[1] == 1 {
            return self.new_tag(window, cx);
        }
        let from = self.commit_here();
        if (self.tab != Tab::Branches && from.is_none()) || self.root.is_none() {
            return;
        }
        let place = from.as_ref().map_or(&self.status.branch, |c| &c.short);
        let label = format!("Nome da nova branch (sai de {place})");
        let from = from.map_or("HEAD".to_string(), |c| c.hash);
        self.question(label, "", window, cx, move |this, text, cx| {
            // nome de branch não aceita espaço
            let name = text.split_whitespace().collect::<Vec<_>>().join("-");
            if name.is_empty() {
                return Err("Escreva um nome.".into());
            }
            let done = format!("Você está em {name}.");
            this.selected[Tab::Branches as usize] = 0;
            let from = from.clone();
            this.work("criando…", &done, cx, move |root, _| {
                git::create_branch_at(&root, &name, &from)
            });
            Ok(())
        });
    }

    /// Pergunta antes; só faz se a pessoa escolher `yes`.
    fn confirm(
        &mut self,
        title: String,
        detail: &str,
        yes: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let answer = window.prompt(
            PromptLevel::Warning,
            &title,
            Some(detail),
            &["Cancelar", yes],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(1) {
                this.update(cx, f).ok();
            }
        })
        .detach();
    }

    /// `d`: descarta as mudanças (do trecho ou do arquivo), ou apaga o escolhido.
    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((c, index, n)) = self.block() {
            return self.discard_block(c, index, n, window, cx);
        }
        match self.current() {
            Some(Target::Change(c)) => self.discard(c, window, cx),
            Some(Target::Branch(b)) => self.delete_branch(b, window, cx),
            Some(Target::Tag(t)) => self.delete_tag(t, window, cx),
            Some(Target::Saved(s)) => self.delete_saved(s, window, cx),
            Some(Target::Review(c, index)) => self.undo(c, index, window, cx),
            _ => {}
        }
    }

    fn discard_block(
        &mut self,
        c: Change,
        index: Option<PathBuf>,
        n: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if c.conflict {
            return self.fail(
                "Escolha com e (esta branch), o (a outra) ou j (os dois).",
                cx,
            );
        }
        // o que estava na tela quando a pessoa pediu, e não quando respondeu
        let seen = self.diff.clone();
        let (verb, done) = match index {
            Some(_) => ("Desfazer", "Trecho desfeito."),
            None => ("Descartar", "Trecho descartado."),
        };
        let title = format!("{verb} este trecho de {}?", c.path);
        let detail = "Só ele volta ao que era. Uma cópia do arquivo de agora vai para a Lixeira.";
        self.confirm(title, detail, verb, window, cx, move |this, cx| {
            this.work("desfazendo…", done, cx, move |root, _| {
                hunks::discard(&root, index.as_deref(), &c, n, &seen, trash)
            })
        });
    }

    /// Desfaz tudo o que mudou num arquivo desde o pedido.
    fn undo(&mut self, c: Change, index: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.diff_of.as_ref() != Some(&c.path) {
            return;
        }
        let seen = self.diff.clone();
        let detail = match c.unstaged {
            '?' => "Ele foi criado depois do pedido: vai para a Lixeira.",
            'D' => "Ele foi apagado depois do pedido: volta como era.",
            _ => "O arquivo volta a ser como era no pedido. A versão de agora vai para a Lixeira.",
        };
        let title = format!("Desfazer o que mudou em {}?", c.path);
        self.confirm(title, detail, "Desfazer", window, cx, move |this, cx| {
            this.work("desfazendo…", "Desfeito.", cx, move |root, _| {
                review::undo(&root, &index, &c, &seen, trash)
            })
        });
    }

    /// `a`: marca tudo para o commit ou, na aba do Claude, aceita tudo.
    fn all(&mut self, cx: &mut Context<Self>) {
        // marcaria também o que não está à vista
        if matches!(self.tab, Tab::Changes | Tab::Claude)
            && !self.filter[self.tab as usize].is_empty()
        {
            return self.fail("A lista está filtrada. Esc mostra tudo; depois, a.", cx);
        }
        match (self.tab, self.review.clone()) {
            (Tab::Changes, _) => {
                self.work("marcando…", "", cx, |root, s| git::toggle_all(&root, &s))
            }
            (Tab::Claude, Some(r)) if !r.changes.is_empty() => {
                self.inside = None;
                self.work("aceitando…", "Tudo aceito.", cx, move |root, _| {
                    review::accept_all(&root, &r)
                })
            }
            _ => {}
        }
    }

    fn delete_saved(&mut self, s: Saved, window: &mut Window, cx: &mut Context<Self>) {
        let title = format!("Apagar \"{}\"?", s.name);
        let detail = "As mudanças guardadas aqui se perdem de vez; não vão para a Lixeira.";
        self.confirm(title, detail, "Apagar", window, cx, |this, cx| {
            this.work("apagando…", "Apagada.", cx, move |root, _| {
                stash::remove(&root, &s)
            })
        });
    }

    fn discard(&mut self, c: Change, window: &mut Window, cx: &mut Context<Self>) {
        let detail = if c.unstaged == '?' {
            "É um arquivo novo: ele vai para a Lixeira."
        } else {
            "O arquivo volta a ser como no último commit. A versão de agora vai para a Lixeira."
        };
        let title = format!("Descartar as mudanças de {}?", c.path);
        self.confirm(title, detail, "Descartar", window, cx, |this, cx| {
            this.work("descartando…", "Descartado.", cx, move |root, _| {
                git::discard(&root, &c, trash)
            })
        });
    }

    fn delete_branch(&mut self, b: Branch, window: &mut Window, cx: &mut Context<Self>) {
        if b.current {
            return self.fail("Você está nesta branch. Vá para outra antes de apagar.", cx);
        }
        if b.remote {
            return self.fail("Esta branch só existe no servidor; não apago de lá.", cx);
        }
        let title = format!("Apagar a branch {}?", b.name);
        let detail = "Só apaga se os commits dela também estiverem em outro lugar.";
        self.confirm(title, detail, "Apagar", window, cx, |this, cx| {
            this.work("apagando…", "Branch apagada.", cx, move |root, _| {
                git::delete_branch(&root, &b)
            })
        });
    }

    /// `m`: traz para a atual a branch escolhida ou, fora da aba de branches, os
    /// commits do servidor.
    fn merge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (from, name) = match (self.tab, self.current()) {
            (Tab::Branches, Some(Target::Branch(b))) if b.current => {
                return self.fail("Escolha a outra branch, a que vai entrar nesta.", cx);
            }
            (Tab::Branches, Some(Target::Branch(b))) => (b.full, b.name),
            (Tab::Branches, Some(Target::Tag(t))) => (format!("refs/tags/{}", t.name), t.name),
            (Tab::Changes | Tab::History, _) => match &self.status.upstream {
                Some(name) if self.status.behind > 0 => ("@{upstream}".into(), name.clone()),
                _ => return self.fail("Não há commits do servidor para juntar. b procura.", cx),
            },
            _ => return,
        };
        let title = format!("Juntar {name} em {}?", self.status.branch);
        let detail = "Os commits dela entram na branch em que você está. Se houver conflito, \
                      você escolhe o que fica, ou desiste e volta tudo.";
        self.confirm(title, detail, "Juntar", window, cx, move |this, cx| {
            this.show_conflict = true;
            this.work_saying("juntando…", cx, move |root, _| {
                git::merge(&root, &from, &name)
            })
        });
    }

    /// Enter: abre o arquivo, troca de branch ou traz de volta o que foi guardado.
    fn open(&mut self, cx: &mut Context<Self>) {
        if let (Some(n), None) = (self.inside, self.file()) {
            return self.open_listed(n, cx);
        }
        match self.current() {
            Some(Target::Commit(_) | Target::Tag(_)) => self.blocks(cx),
            Some(Target::Change(c) | Target::Review(c, _)) => self.open_change(&c, cx),
            Some(Target::Branch(b)) if b.current => {}
            Some(Target::Branch(b)) => {
                let done = format!("Trocou para {}.", b.name);
                self.work("trocando…", &done, cx, move |root, _| {
                    git::switch(&root, &b)
                });
            }
            Some(Target::Saved(s)) => {
                self.show_conflict = true;
                self.work_saying("trazendo…", cx, move |root, _| stash::restore(&root, &s));
            }
            _ => {}
        }
    }

    /// Abre, como está agora, o arquivo `n` de um commit ou de uma guardada.
    fn open_listed(&mut self, n: usize, cx: &mut Context<Self>) {
        let at = self.marks().get(n).copied();
        let name = at.and_then(|at| self.diff.get(at)).map(|l| l.text.clone());
        let (Some(root), Some(name)) = (&self.root, name) else {
            return;
        };
        let path = root.join(name);
        if !path.is_file() {
            return self.fail("Este arquivo não existe mais.", cx);
        }
        cx.emit(OpenFile(path, None));
    }

    fn open_change(&mut self, c: &Change, cx: &mut Context<Self>) {
        let Some(path) = self.root.as_ref().map(|r| r.join(&c.path)) else {
            return;
        };
        if !path.exists() {
            return self.fail("Este arquivo foi apagado.", cx);
        }
        let same = self.diff_of.as_ref() == Some(&c.path);
        let at = self
            .inside
            .and_then(|n| git::blocks(&self.diff).get(n).copied());
        let line = same.then(|| match at {
            Some(at) => git::line_of(&self.diff, at),
            None => git::first_line(&self.diff),
        });
        let line = line.flatten();
        cx.emit(OpenFile(path, line));
    }
}

impl Focusable for GitView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.ask {
            Some(ask) => ask.focus_handle(cx),
            None => self.focus.clone(),
        }
    }
}
