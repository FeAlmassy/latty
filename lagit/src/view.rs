//! Tile de Git, em quatro abas: mudanças, branches, histórico e guardadas. A lista
//! fica de um lado e o detalhe do item escolhido do outro. Nas mudanças dá para
//! entrar no detalhe (`t`) e escolher trecho a trecho.

use std::{path::PathBuf, time::Duration};

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, MouseButton,
    PromptLevel, ScrollStrategy, SharedString, Stateful, UniformListScrollHandle, Window, div,
    prelude::*, px, relative, uniform_list,
};

use latty_base::{
    OpenFile, Tip,
    ask::{Answer, Ask},
    theme,
    trash::trash,
};

use crate::{
    conflict::{self, Choice},
    git::{self, Branch, Change, Kind, Line, Status},
    hunks,
    stash::{self, Saved},
};

gpui::actions!(
    git,
    [
        Up, Down, DiffUp, DiffDown, Toggle, ToggleAll, Commit, Push, Pull, Open, NextTab, PrevTab,
        Changes, Branches, History, NewBranch, Delete, Merge, Stashes, Save, Blocks, Leave,
        TakeMine, TakeOther, TakeBoth, Restart, GiveUp,
    ]
);

const PAGE: usize = 15;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Changes,
    Branches,
    History,
    Stashes,
}

fn tips(tab: Tab) -> Vec<Tip> {
    let mut tips = match tab {
        Tab::Changes => vec![
            Tip::run("espaço", "marcar arquivo", Toggle),
            Tip::run("a", "marcar tudo", ToggleAll),
            Tip::run("c", "commit", Commit),
            Tip::run("d", "descartar mudanças", Delete),
            Tip::run("t", "escolher trechos", Blocks),
            Tip::run("g", "guardar tudo para depois", Save),
            Tip::run("Enter", "abrir arquivo", Open),
            Tip::run("m", "juntar os do servidor", Merge),
            Tip::run("x", "desistir da junção", GiveUp),
        ],
        Tab::Branches => vec![
            Tip::run("Enter", "trocar para a branch", Open),
            Tip::run("n", "nova branch", NewBranch),
            Tip::run("m", "juntar na atual", Merge),
            Tip::run("d", "apagar branch", Delete),
        ],
        Tab::History => vec![Tip::show("↑ ↓", "escolher commit")],
        Tab::Stashes => vec![
            Tip::run("Enter", "trazer de volta", Open),
            Tip::run("d", "apagar guardada", Delete),
        ],
    };
    tips.extend([
        Tip::run("p", "enviar ao GitHub", Push),
        Tip::run("b", "baixar", Pull),
        Tip::run("1", "mudanças", Changes),
        Tip::run("2", "branches", Branches),
        Tip::run("3", "histórico", History),
        Tip::run("4", "guardadas", Stashes),
        Tip::show("← →", "mudar de aba"),
        Tip::show("Shift ↑ ↓", "rolar o detalhe"),
    ]);
    tips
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
    let tabs = TABS.iter().flat_map(|(tab, _)| tips(*tab));
    for tip in tabs.chain(block_tips()).chain(conflict_tips()) {
        if !all.iter().any(|t| (t.key, t.what) == (tip.key, tip.what)) {
            all.push(tip);
        }
    }
    all
}

const TABS: [(Tab, &str); 4] = [
    (Tab::Changes, "Mudanças"),
    (Tab::Branches, "Branches"),
    (Tab::History, "Histórico"),
    (Tab::Stashes, "Guardadas"),
];

/// O item escolhido, cujo detalhe aparece à direita.
#[derive(Clone, PartialEq)]
enum Target {
    Change(Change),
    Branch(Branch),
    Commit(git::Commit),
    Saved(Saved),
}

impl Target {
    /// O que identifica o item mesmo quando o resto dele muda.
    fn key(&self) -> &str {
        match self {
            Target::Change(c) => &c.path,
            Target::Branch(b) => &b.full,
            Target::Commit(c) => &c.hash,
            Target::Saved(s) => &s.hash,
        }
    }

    fn detail(&self, root: &std::path::Path) -> Vec<Line> {
        match self {
            Target::Change(c) => git::diff(root, c),
            Target::Branch(b) => git::branch_log(root, b),
            Target::Commit(c) => git::show(root, c),
            Target::Saved(s) => stash::show(root, s),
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
    branches: Vec<Branch>,
    commits: Vec<git::Commit>,
    saved: Vec<Saved>,
    /// Posição em cada aba.
    selected: [usize; 4],
    /// Dentro do arquivo, qual trecho está escolhido.
    inside: Option<usize>,
    /// O comando que acabou pode ter deixado conflitos: mostra o primeiro.
    show_conflict: bool,
    diff: Vec<Line>,
    diff_of: Option<String>,
    diff_top: usize,
    /// O que está rodando agora. Enquanto isso, outros comandos esperam.
    busy: Option<SharedString>,
    /// Resultado do último comando; `true` se foi erro.
    message: Option<(SharedString, bool)>,
    ask: Option<Entity<Ask>>,
    focus: FocusHandle,
    list_scroll: UniformListScrollHandle,
    diff_scroll: UniformListScrollHandle,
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
            branches: Vec::new(),
            commits: Vec::new(),
            saved: Vec::new(),
            selected: [0; 4],
            inside: None,
            show_conflict: false,
            diff: Vec::new(),
            diff_of: None,
            diff_top: 0,
            busy: None,
            message: None,
            ask: None,
            focus: cx.focus_handle(),
            list_scroll: UniformListScrollHandle::new(),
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
        let (dir, tab) = (self.dir.clone(), self.tab);
        let read = cx.background_executor().spawn(async move {
            let root = git::top(&dir)?;
            let status = git::status(&root)?;
            // branches e histórico só quando estão na tela
            let branches = match tab {
                Tab::Branches => git::branches(&root)?,
                _ => Vec::new(),
            };
            let commits = match tab {
                Tab::History => git::history(&root)?,
                _ => Vec::new(),
            };
            let saved = match tab {
                Tab::Stashes => stash::list(&root)?,
                _ => Vec::new(),
            };
            Ok::<_, String>((dir, root, status, (branches, commits, saved)))
        });
        cx.spawn(async move |this, cx| {
            let result = read.await;
            this.update(cx, |this, cx| {
                // mudou de aba enquanto líamos: outra leitura já vem aí
                if tab != this.tab {
                    return;
                }
                match result {
                    Ok((dir, ..)) if dir != this.dir => return,
                    Ok((_, root, status, (branches, commits, saved))) => {
                        let key = this.current().map(|t| t.key().to_string());
                        this.root = Some(root);
                        this.status = status;
                        this.problem = None;
                        match tab {
                            Tab::Branches => this.branches = branches,
                            Tab::History => this.commits = commits,
                            Tab::Stashes => this.saved = saved,
                            Tab::Changes => {}
                        }
                        // a lista pode ter mudado: continua no mesmo item
                        let same = (0..this.len()).find(|i| {
                            this.target(*i).map(|t| t.key().to_string()) == key && key.is_some()
                        });
                        let at = same.unwrap_or(this.selected[tab as usize]);
                        this.selected[tab as usize] = at.min(this.len().saturating_sub(1));
                        let conflict = this.status.changes.iter().position(|c| c.conflict);
                        if let (true, Some(i)) =
                            (this.busy.is_none() && this.show_conflict, conflict)
                        {
                            this.show_conflict = false;
                            this.tab = Tab::Changes;
                            this.inside = None;
                            this.select(i, cx);
                        }
                    }
                    Err(e) => {
                        this.root = None;
                        this.status = Status::default();
                        this.branches.clear();
                        this.commits.clear();
                        this.saved.clear();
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

    fn len(&self) -> usize {
        match self.tab {
            Tab::Changes => self.status.changes.len(),
            Tab::Branches => self.branches.len(),
            Tab::History => self.commits.len(),
            Tab::Stashes => self.saved.len(),
        }
    }

    fn target(&self, i: usize) -> Option<Target> {
        Some(match self.tab {
            Tab::Changes => Target::Change(self.status.changes.get(i)?.clone()),
            Tab::Branches => Target::Branch(self.branches.get(i)?.clone()),
            Tab::History => Target::Commit(self.commits.get(i)?.clone()),
            Tab::Stashes => Target::Saved(self.saved.get(i)?.clone()),
        })
    }

    fn at(&self) -> usize {
        self.selected[self.tab as usize]
    }

    fn current(&self) -> Option<Target> {
        self.target(self.at())
    }

    fn load_diff(&mut self, cx: &mut Context<Self>) {
        let (Some(root), Some(target)) = (self.root.clone(), self.current()) else {
            self.diff.clear();
            self.diff_of = None;
            self.inside = None;
            return;
        };
        // um commit nunca muda: não precisa reler a cada atualização
        if matches!(target, Target::Commit(_) | Target::Saved(_))
            && self.diff_of.as_deref() == Some(target.key())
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
                    this.diff = diff;
                    cx.notify();
                }
                if new {
                    this.diff_of = Some(wanted.key().to_string());
                    this.inside = None;
                    this.scroll_diff(0, cx);
                } else if let Some(n) = this.inside {
                    // um trecho resolvido some: fica no que tomou o lugar dele
                    let last = git::blocks(&this.diff).len().checked_sub(1);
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
        self.list_scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        self.load_diff(cx);
        cx.notify();
    }

    fn show_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab == self.tab {
            return;
        }
        self.tab = tab;
        self.inside = None;
        self.message = None;
        self.diff.clear();
        self.diff_of = None;
        self.select(self.at(), cx);
        self.refresh(cx);
    }

    fn turn_tab(&mut self, by: usize, cx: &mut Context<Self>) {
        let (tab, _) = TABS[(self.tab as usize + by) % TABS.len()];
        self.show_tab(tab, cx);
    }

    /// O que dá para fazer na aba atual.
    pub fn tips(&self) -> Vec<Tip> {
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
            all = tips(self.tab);
        }
        all
    }

    /// O arquivo e o trecho escolhidos, quando se está dentro de um.
    fn block(&self) -> Option<(Change, usize)> {
        match (self.current(), self.inside) {
            (Some(Target::Change(c)), Some(n)) => Some((c, n)),
            _ => None,
        }
    }

    /// `t`: entra nos trechos do arquivo, ou volta para a lista.
    fn blocks(&mut self, cx: &mut Context<Self>) {
        if self.inside.is_some() {
            return self.leave(cx);
        }
        let Some(Target::Change(c)) = self.current() else {
            return;
        };
        if git::blocks(&self.diff).is_empty() || self.diff_of.as_ref() != Some(&c.path) {
            return self.fail("Não há trechos para escolher neste arquivo.", cx);
        }
        self.message = None;
        self.select_block(0, cx);
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.inside = None;
        cx.notify();
    }

    fn select_block(&mut self, n: usize, cx: &mut Context<Self>) {
        let all = git::blocks(&self.diff);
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
        let Some((c, n)) = self.block().filter(|(c, _)| c.conflict) else {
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
            .spawn(async move { f(root, status) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |this, cx| {
                this.busy = None;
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
        if let Some((c, n)) = self.block() {
            if c.conflict {
                return self.fail(
                    "Escolha com e (esta branch), o (a outra) ou j (os dois).",
                    cx,
                );
            }
            let seen = self.diff.clone();
            return self.work("marcando…", "", cx, move |root, _| {
                hunks::toggle(&root, &c, n, &seen)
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
            cx.notify();
        })
        .detach();
        self.ask = Some(ask);
        cx.notify();
    }

    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        self.question(label, &text, window, cx, |this, text, cx| {
            if text.is_empty() {
                return Err("Escreva uma mensagem.".into());
            }
            let text = text.to_string();
            this.work("fazendo commit…", "Commit feito.", cx, move |root, _| {
                git::run(&root, &["commit", "-m", &text]).map(drop)
            });
            Ok(())
        });
    }

    fn new_branch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab != Tab::Branches || self.root.is_none() {
            return;
        }
        let label = format!("Nome da nova branch (sai de {})", self.status.branch);
        self.question(label, "", window, cx, |this, text, cx| {
            // nome de branch não aceita espaço
            let name = text.split_whitespace().collect::<Vec<_>>().join("-");
            if name.is_empty() {
                return Err("Escreva um nome.".into());
            }
            let done = format!("Você está em {name}.");
            this.selected[Tab::Branches as usize] = 0;
            this.work("criando…", &done, cx, move |root, _| {
                git::create_branch(&root, &name)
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
        if let Some((c, n)) = self.block() {
            return self.discard_block(c, n, window, cx);
        }
        match self.current() {
            Some(Target::Change(c)) => self.discard(c, window, cx),
            Some(Target::Branch(b)) => self.delete_branch(b, window, cx),
            Some(Target::Saved(s)) => self.delete_saved(s, window, cx),
            _ => {}
        }
    }

    fn discard_block(&mut self, c: Change, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        if c.conflict {
            return self.fail(
                "Escolha com e (esta branch), o (a outra) ou j (os dois).",
                cx,
            );
        }
        // o que estava na tela quando a pessoa pediu, e não quando respondeu
        let seen = self.diff.clone();
        let title = format!("Descartar este trecho de {}?", c.path);
        let detail = "Só ele volta ao que era. Uma cópia do arquivo de agora vai para a Lixeira.";
        self.confirm(title, detail, "Descartar", window, cx, move |this, cx| {
            this.work(
                "descartando…",
                "Trecho descartado.",
                cx,
                move |root, _| hunks::discard(&root, &c, n, &seen, trash),
            )
        });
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
        match self.current() {
            Some(Target::Change(c)) => self.open_change(&c, cx),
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

    fn render_list(&self, focused: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows = cx.processor(
            move |this: &mut Self, range: std::ops::Range<usize>, _, cx| {
                range
                    .filter_map(|i| Some((i, this.target(i)?)))
                    .map(|(i, target)| {
                        let row = div()
                            .id(i)
                            .h(px(24.0))
                            .w_full()
                            .px_2()
                            .flex()
                            .items_center()
                            .gap_1()
                            .rounded(theme::small_radius())
                            .when(i == this.at(), |d| {
                                d.bg(theme::c(if focused {
                                    theme::SURFACE1
                                } else {
                                    theme::SURFACE0
                                }))
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.inside = None;
                                    this.select(i, cx)
                                }),
                            );
                        match target {
                            Target::Change(c) => change_row(row, c),
                            Target::Branch(b) => branch_row(row, b),
                            Target::Commit(c) => commit_row(row, c),
                            Target::Saved(s) => saved_row(row, s),
                        }
                    })
                    .collect::<Vec<_>>()
            },
        );
        uniform_list("lista", self.len(), rows)
            .size_full()
            .track_scroll(&self.list_scroll)
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.status;
        let mut head = format!("\u{e0a0} {}", s.branch);
        if s.ahead > 0 {
            head += &format!("  \u{2191}{} para enviar", s.ahead);
        }
        if s.behind > 0 {
            head += &format!("  \u{2193}{} para baixar", s.behind);
        }
        if s.merging.is_some() {
            head = match s.conflicts() {
                0 => "junção pronta: c termina, x desiste".into(),
                1 => "juntando: 1 arquivo em conflito, t resolve, x desiste".into(),
                n => format!("juntando: {n} arquivos em conflito, t resolve, x desiste"),
            };
        } else if s.rebasing {
            head += "  rebase pela metade";
        }
        let tabs = TABS.map(|(tab, name)| {
            let on = tab == self.tab;
            div()
                .id(name)
                .flex_none()
                .px_2()
                .rounded(theme::small_radius())
                .text_color(theme::c(if on { theme::TEXT } else { theme::OVERLAY0 }))
                .when(on, |d| d.bg(theme::c(theme::SURFACE0)))
                .child(format!("{} {name}", tab as usize + 1))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| this.show_tab(tab, cx)),
                )
        });
        div()
            .flex_none()
            .flex()
            .gap_1()
            .pb_1()
            .children(tabs)
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .px_2()
                    .text_color(theme::c(theme::PEACH))
                    .child(head),
            )
            .into_any_element()
    }

    fn render_diff(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows = cx.processor(|this: &mut Self, range: std::ops::Range<usize>, _, cx| {
            let blocks = git::blocks(&this.diff);
            let changes = this.tab == Tab::Changes;
            // de qual trecho é cada linha; os títulos não são de nenhum
            let owner = |i: usize, l: &Line| {
                let n = blocks.partition_point(|b| *b <= i).checked_sub(1);
                n.filter(|_| changes && l.kind != Kind::Title)
            };
            range
                .filter_map(|i| Some((i, this.diff.get(i)?)))
                .map(|(i, l)| {
                    let block = owner(i, l);
                    let here = block.is_some() && block == this.inside;
                    let (fg, bg) = match l.kind {
                        Kind::Title => (theme::MAUVE, None),
                        Kind::Hunk => (theme::BLUE, None),
                        Kind::Added => (theme::GREEN, Some(theme::GREEN)),
                        Kind::Removed => (theme::RED, Some(theme::RED)),
                        Kind::Same => (theme::SUBTEXT, None),
                        Kind::Mine => (theme::GREEN, Some(theme::GREEN)),
                        Kind::Other => (theme::BLUE, Some(theme::BLUE)),
                    };
                    div()
                        .id(i)
                        .h(px(20.0))
                        .w_full()
                        .pr_2()
                        .pl(px(6.0))
                        .border_l_2()
                        .border_color(if here {
                            theme::c(theme::PEACH)
                        } else {
                            gpui::transparent_black()
                        })
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_color(theme::c(fg))
                        .when(here, |d| d.bg(theme::c(theme::SURFACE0).opacity(0.7)))
                        .when_some(bg, |d, bg| {
                            d.bg(theme::c(bg).opacity(if here { 0.2 } else { 0.08 }))
                        })
                        .when_some(block, |d, n| {
                            let choose = cx.listener(move |this, _, _, cx| {
                                this.inside = Some(n);
                                cx.notify()
                            });
                            d.on_mouse_down(MouseButton::Left, choose)
                        })
                        .child(SharedString::from(l.text.clone()))
                })
                .collect::<Vec<_>>()
        });
        uniform_list("diff", self.diff.len(), rows)
            .size_full()
            .text_size(px(13.0))
            .track_scroll(&self.diff_scroll)
    }
}

fn label(text: impl Into<SharedString>, color: u32) -> Div {
    div()
        .flex_none()
        .text_color(theme::c(color))
        .child(text.into())
}

fn change_row(row: Stateful<Div>, c: Change) -> Stateful<Div> {
    let letter =
        |l: char, color| label(if l == '.' { ' ' } else { l }.to_string(), color).w(px(12.0));
    let (a, b) = if c.conflict {
        (theme::YELLOW, theme::YELLOW)
    } else {
        (theme::GREEN, theme::RED)
    };
    let ready = c.staged != '.' && c.unstaged == '.';
    row.child(letter(c.staged, a))
        .child(letter(c.unstaged, b))
        .child(
            div()
                .flex_1()
                .truncate()
                .when(ready, |d| d.text_color(theme::c(theme::GREEN)))
                .child(c.path),
        )
}

fn branch_row(row: Stateful<Div>, b: Branch) -> Stateful<Div> {
    let color = match (b.current, b.remote) {
        (true, _) => theme::GREEN,
        (_, true) => theme::OVERLAY0,
        _ => theme::TEXT,
    };
    row.child(label(if b.current { "\u{25cf}" } else { "" }, theme::GREEN).w(px(16.0)))
        .child(
            div()
                .flex_1()
                .truncate()
                .text_color(theme::c(color))
                .child(b.name),
        )
        .child(label(b.track, theme::PEACH))
        .child(label(b.date, theme::OVERLAY0).text_size(px(12.0)).pl_2())
}

fn saved_row(row: Stateful<Div>, s: Saved) -> Stateful<Div> {
    row.gap_2()
        .child(div().flex_1().truncate().child(s.name))
        .child(label(s.branch, theme::MAUVE).text_size(px(12.0)))
        .child(label(s.date, theme::OVERLAY0).text_size(px(12.0)))
}

fn commit_row(row: Stateful<Div>, c: git::Commit) -> Stateful<Div> {
    // laranja = ainda não foi enviado
    let color = if c.local { theme::PEACH } else { theme::BLUE };
    row.gap_2()
        .child(label(c.short, color).text_size(px(12.0)))
        .child(div().flex_1().truncate().child(c.subject))
        .when(!c.refs.is_empty(), |d| {
            d.child(
                label(c.refs, theme::MAUVE)
                    .text_size(px(12.0))
                    .max_w(relative(0.25))
                    .truncate(),
            )
        })
        .child(
            // a hora aparece no detalhe
            label(
                c.date.split(' ').next().unwrap_or_default().to_string(),
                theme::OVERLAY0,
            )
            .text_size(px(12.0)),
        )
}

impl Focusable for GitView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.ask {
            Some(ask) => ask.focus_handle(cx),
            None => self.focus.clone(),
        }
    }
}

impl Render for GitView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        let (note, color) = match (&self.busy, &self.message) {
            (Some(b), _) => (b.clone(), theme::YELLOW),
            (_, Some((m, true))) => (m.clone(), theme::RED),
            (_, Some((m, false))) => (m.clone(), theme::GREEN),
            _ => ("".into(), theme::OVERLAY0),
        };
        let empty = |text: SharedString| {
            div()
                .p_2()
                .text_color(theme::c(theme::OVERLAY0))
                .child(text)
                .into_any_element()
        };
        let body = if let Some(prob) = &self.problem {
            empty(prob.clone())
        } else if self.len() == 0 {
            empty(match self.tab {
                Tab::Changes if self.status.merging.is_some() => {
                    "As duas branches ficaram iguais. c termina a junção.".into()
                }
                Tab::Changes => "Nada mudou desde o último commit.".into(),
                Tab::Stashes => "Nada guardado. Na aba 1, g guarda as mudanças para depois.".into(),
                _ if self.busy.is_some() || self.root.is_none() => "".into(),
                _ => "Nenhum commit ainda.".into(),
            })
        } else {
            div()
                .size_full()
                .flex()
                .gap_2()
                .child(
                    div()
                        .w(relative(match self.tab {
                            Tab::History => 0.5,
                            _ => 0.34,
                        }))
                        .flex_none()
                        .h_full()
                        .child(self.render_list(focused, cx)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .border_l_1()
                        .border_color(theme::c(theme::SURFACE0))
                        .child(self.render_diff(cx)),
                )
                .into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .when(self.problem.is_none(), |d| d.child(self.render_tabs(cx)))
            .children(Ask::view(&self.ask))
            .child(
                // contexto só na lista: na pergunta, as letras são texto
                div()
                    .key_context("Git")
                    .track_focus(&self.focus)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .on_action(cx.listener(|this, _: &Up, _, cx| this.step(false, cx)))
                    .on_action(cx.listener(|this, _: &Down, _, cx| this.step(true, cx)))
                    .on_action(cx.listener(|this, _: &Blocks, _, cx| this.blocks(cx)))
                    .on_action(cx.listener(|this, _: &Leave, _, cx| this.leave(cx)))
                    .on_action(cx.listener(|this, _: &TakeMine, _, cx| this.take(Choice::Mine, cx)))
                    .on_action(
                        cx.listener(|this, _: &TakeOther, _, cx| this.take(Choice::Other, cx)),
                    )
                    .on_action(cx.listener(|this, _: &TakeBoth, _, cx| this.take(Choice::Both, cx)))
                    .on_action(cx.listener(|this, _: &Restart, _, cx| this.restart(cx)))
                    .on_action(cx.listener(|this, _: &GiveUp, window, cx| this.give_up(window, cx)))
                    .on_action(cx.listener(|this, _: &Save, window, cx| this.save(window, cx)))
                    .on_action(
                        cx.listener(|this, _: &Stashes, _, cx| this.show_tab(Tab::Stashes, cx)),
                    )
                    .on_action(cx.listener(|this, _: &DiffUp, _, cx| {
                        this.scroll_diff(this.diff_top.saturating_sub(PAGE), cx)
                    }))
                    .on_action(cx.listener(|this, _: &DiffDown, _, cx| {
                        this.scroll_diff(this.diff_top + PAGE, cx)
                    }))
                    .on_action(cx.listener(|this, _: &Toggle, _, cx| this.toggle(cx)))
                    .on_action(cx.listener(|this, _: &ToggleAll, _, cx| {
                        if this.tab == Tab::Changes {
                            this.work("marcando…", "", cx, |root, s| git::toggle_all(&root, &s))
                        }
                    }))
                    .on_action(cx.listener(|this, _: &Commit, window, cx| this.commit(window, cx)))
                    .on_action(cx.listener(|this, _: &Push, _, cx| {
                        this.work("enviando…", "Enviado.", cx, |root, s| {
                            git::push(&root, &s)
                        })
                    }))
                    .on_action(cx.listener(|this, _: &Pull, _, cx| {
                        this.work("baixando…", "Atualizado.", cx, |root, _| git::pull(&root))
                    }))
                    .on_action(cx.listener(|this, _: &Open, _, cx| this.open(cx)))
                    .on_action(cx.listener(|this, _: &Merge, window, cx| this.merge(window, cx)))
                    .on_action(cx.listener(|this, _: &NextTab, _, cx| this.turn_tab(1, cx)))
                    .on_action(
                        cx.listener(|this, _: &PrevTab, _, cx| this.turn_tab(TABS.len() - 1, cx)),
                    )
                    .on_action(
                        cx.listener(|this, _: &Changes, _, cx| this.show_tab(Tab::Changes, cx)),
                    )
                    .on_action(
                        cx.listener(|this, _: &Branches, _, cx| this.show_tab(Tab::Branches, cx)),
                    )
                    .on_action(
                        cx.listener(|this, _: &History, _, cx| this.show_tab(Tab::History, cx)),
                    )
                    .on_action(
                        cx.listener(|this, _: &NewBranch, window, cx| this.new_branch(window, cx)),
                    )
                    .on_action(cx.listener(|this, _: &Delete, window, cx| this.delete(window, cx)))
                    .child(body),
            )
            .child(
                div()
                    .flex_none()
                    .px_2()
                    .pt_1()
                    .text_size(px(12.0))
                    .text_color(theme::c(color))
                    .line_clamp(3)
                    .child(note),
            )
    }
}
