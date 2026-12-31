//! Tile de Git, em três abas: mudanças, branches e histórico. A lista fica de um
//! lado e o detalhe do item escolhido do outro.

use std::{path::PathBuf, time::Duration};

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, MouseButton,
    PromptLevel, ScrollStrategy, SharedString, Stateful, UniformListScrollHandle, Window, div,
    prelude::*, px, relative, uniform_list,
};

use tpp_base::{
    Act, OpenFile, Tip,
    ask::{Answer, Ask},
    config, theme,
    trash::trash,
};

use crate::git::{self, Branch, Change, Kind, Line, Status};

gpui::actions!(
    git,
    [
        Up, Down, DiffUp, DiffDown, Toggle, ToggleAll, Commit, Push, Pull, Open, NextTab, PrevTab,
        Changes, Branches, History, NewBranch, Delete, Merge,
    ]
);

const PAGE: usize = 15;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Changes,
    Branches,
    History,
}

const TABS: [(Tab, &str); 3] = [
    (Tab::Changes, "Mudanças"),
    (Tab::Branches, "Branches"),
    (Tab::History, "Histórico"),
];

/// O item escolhido, cujo detalhe aparece à direita.
#[derive(Clone, PartialEq)]
enum Target {
    Change(Change),
    Branch(Branch),
    Commit(git::Commit),
}

impl Target {
    /// O que identifica o item mesmo quando o resto dele muda.
    fn key(&self) -> &str {
        match self {
            Target::Change(c) => &c.path,
            Target::Branch(b) => &b.full,
            Target::Commit(c) => &c.hash,
        }
    }

    fn detail(&self, root: &std::path::Path) -> Vec<Line> {
        match self {
            Target::Change(c) => git::diff(root, c),
            Target::Branch(b) => git::branch_log(root, b),
            Target::Commit(c) => git::show(root, c),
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
    /// Posição em cada aba.
    selected: [usize; 3],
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
            selected: [0; 3],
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
            Ok::<_, String>((dir, root, status, branches, commits))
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
                    Ok((_, root, status, branches, commits)) => {
                        let key = this.current().map(|t| t.key().to_string());
                        this.root = Some(root);
                        this.status = status;
                        this.problem = None;
                        match tab {
                            Tab::Branches => this.branches = branches,
                            Tab::History => this.commits = commits,
                            Tab::Changes => {}
                        }
                        // a lista pode ter mudado: continua no mesmo item
                        let same = (0..this.len()).find(|i| {
                            this.target(*i).map(|t| t.key().to_string()) == key && key.is_some()
                        });
                        let at = same.unwrap_or(this.selected[tab as usize]);
                        this.selected[tab as usize] = at.min(this.len().saturating_sub(1));
                    }
                    Err(e) => {
                        this.root = None;
                        this.status = Status::default();
                        this.branches.clear();
                        this.commits.clear();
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
        }
    }

    fn target(&self, i: usize) -> Option<Target> {
        Some(match self.tab {
            Tab::Changes => Target::Change(self.status.changes.get(i)?.clone()),
            Tab::Branches => Target::Branch(self.branches.get(i)?.clone()),
            Tab::History => Target::Commit(self.commits.get(i)?.clone()),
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
            return;
        };
        // um commit nunca muda: não precisa reler a cada atualização
        if matches!(target, Target::Commit(_)) && self.diff_of.as_deref() == Some(target.key()) {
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
                    this.scroll_diff(0, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn select(&mut self, i: usize, cx: &mut Context<Self>) {
        let i = i.min(self.len().saturating_sub(1));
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
        let mut tips = match self.tab {
            Tab::Changes => vec![
                Tip::run("espaço", "marcar arquivo", Toggle),
                Tip::run("a", "marcar tudo", ToggleAll),
                Tip::run("c", "commit", Commit),
                Tip::run("d", "descartar mudanças", Delete),
                Tip::run("Enter", "abrir arquivo", Open),
            ],
            Tab::Branches => vec![
                Tip::run("Enter", "trocar para a branch", Open),
                Tip::run("n", "nova branch", NewBranch),
                Tip::run("m", "juntar na atual", Merge),
                Tip::run("d", "apagar branch", Delete),
            ],
            Tab::History => vec![Tip::show("↑ ↓", "escolher commit")],
        };
        tips.extend([
            Tip::run("p", "enviar ao GitHub", Push),
            Tip::run("b", "baixar", Pull),
            Tip::run("1", "mudanças", Changes),
            Tip::run("2", "branches", Branches),
            Tip::run("3", "histórico", History),
            Tip::show("← →", "mudar de aba"),
            Tip::show("Shift ↑ ↓", "rolar o detalhe"),
        ]);
        tips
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
        if let Some(Target::Change(c)) = self.current() {
            self.work("marcando…", "", cx, move |root, _| git::toggle(&root, &c));
        }
    }

    /// Faz uma pergunta. `f` devolve `Err` para mostrar o erro e deixar corrigir.
    fn question(
        &mut self,
        label: String,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl Fn(&mut Self, &str, &mut Context<Self>) -> Result<(), String> + 'static,
    ) {
        let ask = Ask::open(label, "", window, cx);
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
            return self.fail("Resolva os conflitos antes do commit.", cx);
        }
        let n = changes.iter().filter(|c| c.staged != '.').count();
        if n == 0 {
            return self.fail("Marque algum arquivo com espaço antes do commit.", cx);
        }
        let files = if n == 1 {
            "1 arquivo".into()
        } else {
            format!("{n} arquivos")
        };
        let label = format!("Mensagem do commit ({files})");
        self.question(label, window, cx, |this, text, cx| {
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
        self.question(label, window, cx, |this, text, cx| {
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

    /// `d`: descarta as mudanças do arquivo ou apaga a branch.
    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.current() {
            Some(Target::Change(c)) => self.discard(c, window, cx),
            Some(Target::Branch(b)) => self.delete_branch(b, window, cx),
            _ => {}
        }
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

    /// `m`: traz a branch escolhida para dentro da atual.
    fn merge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Target::Branch(b)) = self.current() else {
            return;
        };
        if b.current {
            return self.fail("Escolha a outra branch, a que vai entrar nesta.", cx);
        }
        let title = format!("Juntar {} em {}?", b.name, self.status.branch);
        let detail = "Os commits dela entram na branch em que você está. Se houver conflito, \
                      eu desfaço e aviso.";
        self.confirm(title, detail, "Juntar", window, cx, |this, cx| {
            this.work_saying("juntando…", cx, move |root, _| git::merge(&root, &b))
        });
    }

    /// Enter: abre o arquivo ou troca de branch.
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
        let line = same.then(|| git::first_line(&self.diff)).flatten();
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
                                cx.listener(move |this, _, _, cx| this.select(i, cx)),
                            );
                        match target {
                            Target::Change(c) => change_row(row, c),
                            Target::Branch(b) => branch_row(row, b),
                            Target::Commit(c) => commit_row(row, c),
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
        let rows = cx.processor(|this: &mut Self, range: std::ops::Range<usize>, _, _| {
            range
                .filter_map(|i| this.diff.get(i))
                .map(|l| {
                    let (fg, bg) = match l.kind {
                        Kind::Title => (theme::MAUVE, None),
                        Kind::Hunk => (theme::BLUE, None),
                        Kind::Added => (theme::GREEN, Some(theme::GREEN)),
                        Kind::Removed => (theme::RED, Some(theme::RED)),
                        Kind::Same => (theme::SUBTEXT, None),
                    };
                    div()
                        .h(px(20.0))
                        .w_full()
                        .px_2()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_color(theme::c(fg))
                        .when_some(bg, |d, bg| d.bg(theme::c(bg).opacity(0.08)))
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
            // com a barra de atalhos ligada, isto seria repetido
            _ if config::get().dicas => ("".into(), theme::OVERLAY0),
            _ => {
                let tips = self.tips().into_iter();
                let tips = tips.filter(|t| matches!(t.act, Act::Run(_)));
                let all: Vec<_> = tips.map(|t| format!("{} {}", t.key, t.what)).collect();
                (all.join(" · ").into(), theme::OVERLAY0)
            }
        };
        let empty = |text: SharedString| {
            div()
                .p_2()
                .text_color(theme::c(theme::OVERLAY0))
                .child(text)
                .into_any_element()
        };
        let body = if let Some(p) = &self.problem {
            empty(p.clone())
        } else if self.len() == 0 {
            empty(match self.tab {
                Tab::Changes => "Nada mudou desde o último commit.".into(),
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
                    .on_action(cx.listener(|this, _: &Up, _, cx| {
                        this.select(this.at().saturating_sub(1), cx)
                    }))
                    .on_action(cx.listener(|this, _: &Down, _, cx| this.select(this.at() + 1, cx)))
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
                    .on_action(cx.listener(|this, _: &PrevTab, _, cx| this.turn_tab(2, cx)))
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
