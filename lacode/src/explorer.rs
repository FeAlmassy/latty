//! Explorador de arquivos em árvore.

use std::{
    collections::HashSet,
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Global, MouseButton,
    PromptLevel, ScrollStrategy, UniformListScrollHandle, Window, div, prelude::*, px,
    uniform_list,
};

use crate::editor::starter;
use latty_base::{
    OpenFile,
    ask::{Answer, Ask},
    theme,
    trash::trash,
};

gpui::actions!(
    explorer,
    [
        Up,
        Down,
        Open,
        Collapse,
        First,
        Last,
        ToggleHidden,
        Reload,
        Create,
        Rename,
        Delete,
        GoUp,
        Enter,
        Terminal
    ]
);

/// Troca a pasta pessoal, onde a árvore começa. Sem ele, vale a de verdade.
pub struct Home(pub PathBuf);
impl Global for Home {}

/// Mudanças que interessam ao resto do latty.
pub enum ExplorerEvent {
    Root(PathBuf),
    Renamed(PathBuf, PathBuf),
    Error(String),
    /// Pediram um terminal nesta pasta.
    Terminal(PathBuf),
}

/// Nome digitado pelo usuário, dentro de `dir`. Não deixa escapar da pasta.
fn inside(dir: &Path, name: &str) -> Result<PathBuf, String> {
    use std::path::Component;
    if name.trim_matches('/').is_empty() {
        return Err("Escreva um nome.".into());
    }
    let ok = |c| matches!(c, Component::Normal(_));
    if !Path::new(name).components().all(ok) {
        return Err("Use só o nome, sem / no começo nem ..".into());
    }
    Ok(dir.join(name))
}

/// Cria um arquivo (vazio, a não ser o `main.rs`), ou uma pasta se o nome terminar com "/".
fn create(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let path = inside(dir, name)?;
    if path.symlink_metadata().is_ok() {
        return Err("Já existe algo com esse nome.".into());
    }
    let made = if name.ends_with('/') {
        std::fs::create_dir_all(&path)
    } else {
        std::fs::create_dir_all(path.parent().unwrap_or(dir))
            .and_then(|_| std::fs::File::create_new(&path))
            .and_then(|mut file| file.write_all(starter(&path).as_bytes()))
    };
    made.map_err(|e| e.to_string())?;
    // sem a barra do final, para bater com o que a lista mostra
    Ok(path.components().collect())
}

fn rename(old: &Path, name: &str) -> Result<PathBuf, String> {
    let new = inside(old.parent().ok_or("Não dá para renomear isto.")?, name)?;
    // no Mac, "a.txt" e "A.txt" são o mesmo arquivo: isso pode
    let same = new
        .canonicalize()
        .ok()
        .is_some_and(|n| old.canonicalize().ok() == Some(n));
    if !same && new.symlink_metadata().is_ok() {
        return Err("Já existe algo com esse nome.".into());
    }
    std::fs::rename(old, &new).map_err(|e| e.to_string())?;
    Ok(new)
}

#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub depth: usize,
    pub dir: bool,
    /// Raiz de um repositório git.
    pub repo: bool,
}

/// Em worktrees e submódulos, o .git é um arquivo.
fn is_repo(dir: &Path) -> bool {
    dir.join(".git").exists()
}

impl Entry {
    fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
}

/// O que mostrar da árvore.
struct Tree {
    /// Onde ela começa.
    top: PathBuf,
    /// A pasta em que a pessoa trabalha.
    project: PathBuf,
    /// Pastas abertas.
    open: HashSet<PathBuf>,
    /// Mostra os ocultos. O caminho até o projeto aparece sempre.
    hidden: bool,
    /// Pastas que o macOS protege: olhar dentro delas faz ele pedir permissão,
    /// então só depois que a pessoa as abre.
    guarded: Vec<PathBuf>,
}

impl Tree {
    /// Começa na pasta pessoal, ou na raiz do disco se o projeto estiver fora dela.
    fn new(home: &Path, project: PathBuf) -> Self {
        let mut tree = Self {
            top: PathBuf::new(),
            project: PathBuf::new(),
            open: HashSet::new(),
            hidden: false,
            guarded: ["Desktop", "Documents", "Downloads"]
                .map(|d| home.join(d))
                .into(),
        };
        tree.go(home, project);
        tree
    }

    /// Troca o projeto e abre o caminho até ele.
    fn go(&mut self, home: &Path, project: PathBuf) {
        self.top = if project.starts_with(home) {
            home.to_path_buf()
        } else {
            project.ancestors().last().unwrap_or(&project).to_path_buf()
        };
        self.open_to(&project);
        self.open.insert(project.clone());
        self.project = project;
    }

    /// Abre as pastas que levam a um caminho.
    fn open_to(&mut self, path: &Path) {
        for dir in path.ancestors().skip(1).take_while(|d| *d != self.top) {
            self.open.insert(dir.to_path_buf());
        }
    }

    /// Uma pasta mudou de nome: o que estava aberto dentro dela continua aberto.
    fn renamed(&mut self, old: &Path, new: &Path) {
        let moved = |p: &PathBuf| match p.strip_prefix(old) {
            Ok(rest) => new.join(rest).components().collect(),
            Err(_) => p.clone(),
        };
        self.open = self.open.iter().map(moved).collect();
        self.project = moved(&self.project);
    }

    /// Pastas primeiro, depois arquivos, em ordem alfabética.
    fn list(&self) -> Vec<Entry> {
        let mut out = Vec::new();
        self.walk(&self.top, 0, &mut out);
        out
    }

    fn walk(&self, dir: &Path, depth: usize, out: &mut Vec<Entry>) {
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<Entry> = read
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                name != ".DS_Store"
                    && (self.hidden || !name.starts_with('.') || self.project.starts_with(p))
            })
            .map(|path| {
                let dir = path.is_dir();
                let look = dir && (self.open.contains(&path) || !self.guarded.contains(&path));
                let repo = look && is_repo(&path);
                Entry {
                    dir,
                    repo,
                    path,
                    depth,
                }
            })
            .collect();
        entries.sort_by_cached_key(|e| (!e.dir, e.name().to_lowercase()));
        for e in entries {
            let open = (e.dir && self.open.contains(&e.path)).then(|| e.path.clone());
            out.push(e);
            if let Some(path) = open {
                self.walk(&path, depth + 1, out);
            }
        }
    }
}

/// A pasta pessoal, onde a árvore começa.
fn home(cx: &App) -> PathBuf {
    match cx.try_global::<Home>() {
        Some(home) => home.0.clone(),
        None => std::env::home_dir().unwrap_or_else(|| "/".into()),
    }
}

/// As linhas à esquerda de uma fileira que está num repositório.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Lanes {
    /// Profundidade do repositório; o de fora, se houver um dentro do outro.
    repo: Option<usize>,
    /// Bit `n`: a linha da profundidade `n` continua abaixo desta fileira.
    next: u64,
}

fn lanes(entries: &[Entry]) -> Vec<Lanes> {
    let mut out = vec![Lanes::default(); entries.len()];
    let mut repo = None;
    for (e, lane) in entries.iter().zip(&mut out) {
        repo = repo.filter(|r| *r < e.depth).or(e.repo.then_some(e.depth));
        lane.repo = repo;
    }
    let mut next = 0u64;
    for (e, lane) in entries.iter().zip(&mut out).rev() {
        let bit = 1 << e.depth.min(62);
        lane.next = next;
        // acima desta fileira, as linhas mais fundas são de outra pasta
        next = next & (bit - 1) | bit;
    }
    out
}

/// Desenha as linhas, como no histórico do lagit: uma cor para cada profundidade.
fn rails(lane: Lanes, depth: usize) -> Vec<gpui::Div> {
    let Some(repo) = lane.repo else {
        return Vec::new();
    };
    let p = theme::palette();
    let colors = [p.blue, p.mauve, p.teal, p.pink, p.yellow, p.green];
    let mid = |d: usize| 8.0 + 16.0 * d as f32 + 5.5;
    let bar = |x: f32, y: f32, w: f32, h: f32, color| {
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
            .bg(theme::c(color))
    };
    let dot = |x: f32, color| bar(x - 3.5, 9.5, 7.0, 7.0, color).rounded_full();
    let mut out = Vec::new();
    let goes_on = |d: usize| lane.next & (1 << d.min(62)) != 0;
    if depth == repo && goes_on(depth + 1) {
        // a linha nasce na pasta do repositório
        out.push(bar(mid(repo) - 1.0, 21.0, 2.0, 5.0, colors[0]));
    }
    for d in repo..depth {
        let color = colors[(d - repo) % colors.len()];
        let own = d + 1 == depth;
        if own || goes_on(d + 1) {
            let h = if goes_on(d + 1) { 26.0 } else { 13.0 };
            out.push(bar(mid(d) - 1.0, 0.0, 2.0, h, color));
        }
        if own {
            out.push(dot(mid(d), color));
        }
    }
    out
}

pub struct Explorer {
    tree: Tree,
    entries: Vec<Entry>,
    selected: usize,
    focus: FocusHandle,
    ask: Option<Entity<Ask>>,
    scroll: UniformListScrollHandle,
}

impl EventEmitter<OpenFile> for Explorer {}
impl EventEmitter<ExplorerEvent> for Explorer {}

impl Explorer {
    /// Mostra a árvore inteira, com a pasta do projeto aberta e escolhida.
    pub fn new(project: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            tree: Tree::new(&home(cx), project),
            entries: Vec::new(),
            selected: 0,
            focus: cx.focus_handle(),
            ask: None,
            scroll: UniformListScrollHandle::new(),
        };
        this.refresh();
        this.show_project(None, cx);
        // arquivos criados por fora (pelo Claude, por exemplo) aparecem sozinhos
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let alive = this.update(cx, |this, cx| {
                    let before = std::mem::take(&mut this.entries);
                    let current = before.get(this.selected).cloned();
                    this.entries = this.tree.list();
                    if this.entries != before {
                        this.reselect(current.map(|e| e.path));
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        this
    }

    /// Lê o disco de novo, mantendo a seleção no mesmo arquivo.
    fn refresh(&mut self) {
        let current = self.entries.get(self.selected).map(|e| e.path.clone());
        self.entries = self.tree.list();
        self.reselect(current);
    }

    fn reselect(&mut self, path: Option<PathBuf>) {
        self.selected = path
            .and_then(|p| self.entries.iter().position(|e| e.path == p))
            .unwrap_or(self.selected)
            .min(self.entries.len().saturating_sub(1));
    }

    fn select(&mut self, i: usize, cx: &mut Context<Self>) {
        self.selected = i.min(self.entries.len().saturating_sub(1));
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn activate(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.entries.get(self.selected).cloned() else {
            return;
        };
        if !e.dir {
            cx.emit(OpenFile(e.path, None));
        } else {
            if !self.tree.open.remove(&e.path) {
                self.tree.open.insert(e.path);
            }
            self.refresh();
            cx.notify();
        }
    }

    /// Fecha a pasta; se já estiver fechada (ou for arquivo), sobe para a mãe.
    fn collapse(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.entries.get(self.selected).cloned() else {
            return;
        };
        if e.dir && self.tree.open.remove(&e.path) {
            self.refresh();
        } else if let Some(i) = self
            .entries
            .iter()
            .position(|x| Some(x.path.as_path()) == e.path.parent())
        {
            self.select(i, cx);
        }
        cx.notify();
    }

    /// Leva a seleção até um caminho, abrindo as pastas no meio.
    fn reveal(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.tree.open_to(path);
        self.entries = self.tree.list();
        if let Some(i) = self.entries.iter().position(|e| e.path == path) {
            self.select(i, cx);
        }
        cx.notify();
    }

    /// Faz a pergunta; `f` devolve `Err` para mostrar o erro e deixar corrigir.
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
            this.focus.focus(window, cx);
            if let Answer::Done(text) = answer
                && let Err(e) = f(this, text, cx)
            {
                ask.focus_handle(cx).focus(window, cx);
                return ask.update(cx, |a, cx| a.fail(e, cx));
            }
            this.ask = None;
            cx.notify();
        })
        .detach();
        self.ask = Some(ask);
        cx.notify();
    }

    /// A pasta escolhida, ou a do arquivo escolhido.
    pub fn folder(&self) -> PathBuf {
        match self.entries.get(self.selected) {
            Some(e) if e.dir => e.path.clone(),
            Some(e) => e.path.parent().unwrap_or(&self.tree.project).to_path_buf(),
            None => self.tree.project.clone(),
        }
    }

    fn terminal(&mut self, cx: &mut Context<Self>) {
        cx.emit(ExplorerEvent::Terminal(self.folder()));
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.folder();
        let name = dir.file_name().unwrap_or_default().to_string_lossy();
        let label = format!("Novo em {name}/ (termine com / para pasta)");
        self.question(label, "", window, cx, move |this, text, cx| {
            let path = create(&dir, text)?;
            this.reveal(&path, cx);
            if path.is_file() {
                cx.emit(OpenFile(path, None));
            }
            Ok(())
        });
    }

    fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.entries.get(self.selected).cloned() else {
            return;
        };
        let label = "Renomear para".to_string();
        self.question(label, &e.name(), window, cx, move |this, text, cx| {
            let new = rename(&e.path, text)?;
            let project = this.tree.project.clone();
            this.tree.renamed(&e.path, &new);
            this.reveal(&new, cx);
            cx.emit(ExplorerEvent::Renamed(e.path.clone(), new));
            if this.tree.project != project {
                cx.emit(ExplorerEvent::Root(this.tree.project.clone()));
            }
            Ok(())
        });
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.entries.get(self.selected).cloned() else {
            return;
        };
        let what = if e.dir { "a pasta" } else { "o arquivo" };
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Mandar {what} {} para a Lixeira?", e.name()),
            None,
            &["Cancelar", "Mandar para a Lixeira"],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await != Ok(1) {
                return;
            }
            let job = cx
                .background_executor()
                .spawn(async move { trash(&e.path) });
            let result = job.await;
            this.update(cx, |this, cx| {
                if let Err(e) = result {
                    cx.emit(ExplorerEvent::Error(format!("Não apaguei: {e}")));
                }
                // a pasta do projeto foi junto: fica a de cima
                let project = this.tree.project.clone();
                match project.ancestors().find(|d| d.is_dir()) {
                    Some(up) if up != project => this.set_project(up.to_path_buf(), cx),
                    _ => this.refresh(),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Muda a pasta do projeto e vai até ela. O resto da árvore continua lá.
    pub fn set_project(&mut self, project: PathBuf, cx: &mut Context<Self>) {
        let old = self.tree.project.clone();
        self.tree.go(&home(cx), project);
        self.refresh();
        self.show_project(Some(&old), cx);
        if self.tree.project != old {
            cx.emit(ExplorerEvent::Root(self.tree.project.clone()));
        }
    }

    /// Escolhe a pasta do projeto e a traz para perto do alto da lista, para
    /// aparecer o que há nela. O topo da árvore não tem linha: ali, fica
    /// escolhida a pasta de onde se veio (`from`), ou a primeira.
    fn show_project(&mut self, from: Option<&Path>, cx: &mut Context<Self>) {
        let at = |path: &Path| self.entries.iter().position(|e| e.path == path);
        let found = at(&self.tree.project).or_else(|| from.and_then(at));
        self.select(found.unwrap_or(0), cx);
        self.scroll
            .scroll_to_item_strict_with_offset(self.selected, ScrollStrategy::Top, 3);
    }
}

impl Focusable for Explorer {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.ask {
            Some(ask) => ask.focus_handle(cx),
            None => self.focus.clone(),
        }
    }
}

impl Render for Explorer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        let rows = cx.processor(
            move |this: &mut Self, range: std::ops::Range<usize>, _, cx| {
                let lanes = lanes(&this.entries);
                range
                    .filter_map(|i| Some((i, this.entries.get(i)?)))
                    .map(|(i, e)| {
                        let p = theme::palette();
                        let selected = i == this.selected;
                        let project = e.path == this.tree.project;
                        let (icon, color) = match e.dir {
                            true if this.tree.open.contains(&e.path) => ("\u{f07c}", p.blue),
                            true => ("\u{f07b}", p.blue),
                            false => ("\u{f15b}", p.overlay0),
                        };
                        div()
                            .id(i)
                            .h(px(26.0))
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_2()
                            .rounded(theme::small_radius())
                            .pl(px(8.0 + 16.0 * e.depth as f32))
                            .pr_2()
                            .group("linha")
                            .relative()
                            .children(rails(lanes[i], e.depth))
                            .when(selected, |d| {
                                d.bg(theme::c(if focused { p.surface1 } else { p.surface0 }))
                            })
                            .child(
                                div()
                                    .w(px(18.0))
                                    .flex_none()
                                    .text_color(theme::c(color))
                                    .relative()
                                    .child(icon)
                                    // repositório: o símbolo do git no canto da pasta
                                    .when(e.repo, |d| {
                                        d.child(
                                            div()
                                                .absolute()
                                                .left(px(6.0))
                                                .top(px(8.0))
                                                .text_size(px(11.0))
                                                .line_height(px(11.0))
                                                .text_color(theme::c(p.peach))
                                                .child("\u{e702}"),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .when(project, |d| d.font_weight(FontWeight::BOLD))
                                            .child(e.name()),
                                    ),
                            )
                            // abre um terminal ali: na linha escolhida, ou na do mouse
                            .child(
                                div()
                                    .id(("terminal", i))
                                    .debug_selector(move || format!("terminal-aqui-{i}"))
                                    .flex_none()
                                    .px_1()
                                    .rounded(theme::small_radius())
                                    .text_color(theme::c(p.subtext))
                                    .hover(|d| d.text_color(theme::c(p.peach)))
                                    .when(!selected, |d| {
                                        d.invisible().group_hover("linha", |d| d.visible())
                                    })
                                    .child("\u{f120}")
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.select(i, cx);
                                            this.terminal(cx);
                                        }),
                                    ),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.select(i, cx);
                                    this.activate(cx);
                                }),
                            )
                    })
                    .collect::<Vec<_>>()
            },
        );
        // o contexto fica só na lista: na pergunta, as letras são texto
        let list = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .key_context("Explorer")
            .track_focus(&self.focus)
            .on_action(
                cx.listener(|this, _: &Up, _, cx| this.select(this.selected.saturating_sub(1), cx)),
            )
            .on_action(cx.listener(|this, _: &Down, _, cx| this.select(this.selected + 1, cx)))
            .on_action(cx.listener(|this, _: &First, _, cx| this.select(0, cx)))
            .on_action(cx.listener(|this, _: &Last, _, cx| this.select(usize::MAX, cx)))
            .on_action(cx.listener(|this, _: &Open, _, cx| this.activate(cx)))
            .on_action(cx.listener(|this, _: &Collapse, _, cx| this.collapse(cx)))
            .on_action(cx.listener(|this, _: &Reload, _, cx| {
                this.refresh();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleHidden, _, cx| {
                this.tree.hidden = !this.tree.hidden;
                this.refresh();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Create, window, cx| this.create(window, cx)))
            .on_action(cx.listener(|this, _: &Rename, window, cx| this.rename(window, cx)))
            .on_action(cx.listener(|this, _: &Delete, window, cx| this.delete(window, cx)))
            .on_action(cx.listener(|this, _: &Terminal, _, cx| this.terminal(cx)))
            .on_action(cx.listener(|this, _: &GoUp, _, cx| {
                if let Some(up) = this.tree.project.parent() {
                    this.set_project(up.to_path_buf(), cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Enter, _, cx| {
                if let Some(e) = this.entries.get(this.selected).filter(|e| e.dir) {
                    this.set_project(e.path.clone(), cx);
                }
            }))
            .child(if self.entries.is_empty() {
                div()
                    .p_2()
                    .text_color(theme::c(theme::palette().overlay0))
                    .child("pasta vazia")
                    .into_any_element()
            } else {
                uniform_list("arquivos", self.entries.len(), rows)
                    .size_full()
                    .track_scroll(&self.scroll)
                    .into_any_element()
            });
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(Ask::view(&self.ask))
            .child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pastas_primeiro_e_ocultos_so_quando_pedido() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("zeta")).unwrap();
        for f in ["b.txt", "A.txt", ".oculto", "zeta/dentro.rs"] {
            std::fs::write(root.join(f), "").unwrap();
        }
        let mut tree = Tree::new(root, root.to_path_buf());
        let names = |tree: &Tree| {
            tree.list()
                .iter()
                .map(|e| (e.name(), e.depth))
                .collect::<Vec<_>>()
        };
        let n = |s: &str, d| (s.to_string(), d);
        assert_eq!(names(&tree), [n("zeta", 0), n("A.txt", 0), n("b.txt", 0)]);
        tree.hidden = true;
        assert_eq!(names(&tree).len(), 4);
        tree.hidden = false;
        tree.open.insert(root.join("zeta"));
        assert_eq!(names(&tree)[1], n("dentro.rs", 1));
    }

    #[test]
    fn raiz_do_repositorio() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for d in ["comum/a", "projeto/.git", "projeto/src/b", "worktree"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::create_dir_all(root.join("Documents/.git")).unwrap();
        std::fs::write(root.join("worktree/.git"), "gitdir: /x").unwrap();
        let mut tree = Tree::new(root, root.join("projeto/src"));
        let repo = |tree: &Tree, name: &str| {
            let list = tree.list();
            list.iter().find(|e| e.name() == name).unwrap().repo
        };
        for (name, want) in [
            ("projeto", true),
            ("src", false),
            ("b", false),
            ("worktree", true),
            ("comum", false),
            // protegida pelo macOS: só se sabe depois de abrir
            ("Documents", false),
        ] {
            assert_eq!(repo(&tree, name), want, "{name}");
        }
        tree.open.insert(root.join("Documents"));
        assert!(repo(&tree, "Documents"));
        // um git init feito depois aparece na próxima leitura
        std::fs::create_dir(root.join("comum/.git")).unwrap();
        assert!(repo(&tree, "comum"));
    }

    #[test]
    fn linhas_do_repositorio() {
        let entry = |depth, repo| Entry {
            path: PathBuf::new(),
            depth,
            dir: true,
            repo,
        };
        let list = [
            entry(0, false), // comum
            entry(1, false), //   dentro
            entry(0, true),  // projeto
            entry(1, false), //   docs
            entry(2, false), //     a
            entry(2, true),  //     outro repositório
            entry(3, false), //       b
            entry(1, false), //   src
            entry(0, false), // depois
        ];
        let lanes = lanes(&list);
        let repos: Vec<_> = lanes.iter().map(|l| l.repo).collect();
        let p = Some(0);
        assert_eq!(repos, [None, None, p, p, p, p, p, p, None]);
        let on = |i: usize, d: usize| lanes[i].next & (1 << d) != 0;
        // a linha do projeto passa por tudo e acaba no último item, src
        assert!((2..7).all(|i| on(i, 1)) && !on(7, 1));
        // a da docs vai de "a" até o outro repositório
        assert!(on(4, 2) && !on(5, 2) && !on(6, 2));
        assert!(on(5, 3) && !on(6, 3));
    }

    #[test]
    fn a_arvore_comeca_na_pasta_pessoal_ou_no_disco() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for d in ["casa/.config/app", "casa/.outra", "fora"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        let home = root.join("casa");
        let has = |t: &Tree, p: &Path| t.list().iter().any(|e| e.path == p);
        // o caminho até o projeto aparece, mesmo oculto; os outros ocultos, não
        let mut tree = Tree::new(&home, home.join(".config/app"));
        assert_eq!(tree.top, home);
        assert!(has(&tree, &home.join(".config/app")));
        assert!(!has(&tree, &home.join(".outra")));
        tree.go(&home, root.join("fora"));
        assert_eq!(tree.top, Path::new("/"));
        assert!(has(&tree, &root.join("fora")));
        // o projeto e o que estava aberto seguem o nome novo
        tree.renamed(&root.join("fora"), &root.join("nova"));
        assert_eq!(tree.project, root.join("nova"));
        assert!(tree.open.contains(&root.join("nova")));
    }

    #[test]
    fn criar_e_renomear_nunca_passam_por_cima() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let a = create(root, "sub/a.txt").unwrap();
        std::fs::write(&a, "importante").unwrap();
        assert!(create(root, "sub/a.txt").is_err());
        assert!(create(root, "pasta/").unwrap().is_dir());
        for bad in ["", "/", "../fora", "/tmp/x"] {
            assert!(create(root, bad).is_err(), "{bad}");
        }
        create(root, "sub/b.txt").unwrap();
        assert!(rename(&a, "b.txt").is_err());
        assert!(rename(&a, "A.txt").is_ok());
        assert_eq!(
            std::fs::read_to_string(root.join("sub/A.txt")).unwrap(),
            "importante"
        );
    }
}
