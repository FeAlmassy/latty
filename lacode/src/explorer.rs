//! Explorador de arquivos em árvore.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, MouseButton, PromptLevel,
    ScrollStrategy, UniformListScrollHandle, Window, div, prelude::*, px, uniform_list,
};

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
        Enter
    ]
);

/// Mudanças que interessam ao resto do latty.
pub enum ExplorerEvent {
    Root(PathBuf),
    Renamed(PathBuf, PathBuf),
    Error(String),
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

/// Cria um arquivo vazio, ou uma pasta se o nome terminar com "/".
fn create(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let path = inside(dir, name)?;
    if path.symlink_metadata().is_ok() {
        return Err("Já existe algo com esse nome.".into());
    }
    let made = if name.ends_with('/') {
        std::fs::create_dir_all(&path)
    } else {
        std::fs::create_dir_all(path.parent().unwrap_or(dir))
            .and_then(|_| std::fs::File::create_new(&path).map(drop))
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

impl Entry {
    fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
}

/// Lista a árvore aberta: pastas primeiro, depois arquivos, em ordem alfabética.
pub fn list(root: &Path, open: &HashSet<PathBuf>, hidden: bool) -> Vec<Entry> {
    fn walk(dir: &Path, depth: usize, open: &HashSet<PathBuf>, hidden: bool, out: &mut Vec<Entry>) {
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<Entry> = read
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                name != ".DS_Store" && (hidden || !name.starts_with('.'))
            })
            .map(|path| {
                let dir = path.is_dir();
                Entry {
                    dir,
                    // em worktrees e submódulos, o .git é um arquivo
                    repo: dir && path.join(".git").exists(),
                    path,
                    depth,
                }
            })
            .collect();
        entries.sort_by_cached_key(|e| (!e.dir, e.name().to_lowercase()));
        for e in entries {
            let inside = (e.dir && open.contains(&e.path)).then(|| e.path.clone());
            out.push(e);
            if let Some(path) = inside {
                walk(&path, depth + 1, open, hidden, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, 0, open, hidden, &mut out);
    out
}

pub struct Explorer {
    root: PathBuf,
    open: HashSet<PathBuf>,
    hidden: bool,
    entries: Vec<Entry>,
    selected: usize,
    focus: FocusHandle,
    ask: Option<Entity<Ask>>,
    scroll: UniformListScrollHandle,
}

impl EventEmitter<OpenFile> for Explorer {}
impl EventEmitter<ExplorerEvent> for Explorer {}

impl Explorer {
    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            root,
            open: HashSet::new(),
            hidden: false,
            entries: Vec::new(),
            selected: 0,
            focus: cx.focus_handle(),
            ask: None,
            scroll: UniformListScrollHandle::new(),
        };
        this.refresh();
        // arquivos criados por fora (pelo Claude, por exemplo) aparecem sozinhos
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let alive = this.update(cx, |this, cx| {
                    let before = std::mem::take(&mut this.entries);
                    let current = before.get(this.selected).cloned();
                    this.entries = list(&this.root, &this.open, this.hidden);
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
        self.entries = list(&self.root, &self.open, self.hidden);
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
            if !self.open.remove(&e.path) {
                self.open.insert(e.path);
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
        if e.dir && self.open.remove(&e.path) {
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
        for dir in path.ancestors().skip(1).take_while(|d| *d != self.root) {
            self.open.insert(dir.to_path_buf());
        }
        self.entries = list(&self.root, &self.open, self.hidden);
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

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = match self.entries.get(self.selected) {
            Some(e) if e.dir => e.path.clone(),
            Some(e) => e.path.parent().unwrap_or(&self.root).to_path_buf(),
            None => self.root.clone(),
        };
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
            if this.open.remove(&e.path) {
                this.open.insert(new.clone());
            }
            this.reveal(&new, cx);
            cx.emit(ExplorerEvent::Renamed(e.path.clone(), new));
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
                this.refresh();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Passa a mostrar outra pasta.
    pub fn set_root(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.root, root.clone());
        self.selected = 0;
        self.refresh();
        if old.starts_with(&root) {
            self.open.insert(old.clone());
            self.reveal(&old, cx);
        }
        cx.emit(ExplorerEvent::Root(root));
        cx.notify();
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
                range
                    .filter_map(|i| Some((i, this.entries.get(i)?)))
                    .map(|(i, e)| {
                        let p = theme::palette();
                        let selected = i == this.selected;
                        // roxo é a cor do branch na barra de baixo
                        let folder = if e.repo { p.mauve } else { p.blue };
                        let (icon, color) = match e.dir {
                            true if this.open.contains(&e.path) => ("\u{f07c}", folder),
                            true => ("\u{f07b}", folder),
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
                            .when(selected, |d| {
                                d.bg(theme::c(if focused { p.surface1 } else { p.surface0 }))
                            })
                            .child(
                                div()
                                    .w(px(18.0))
                                    .flex_none()
                                    .text_color(theme::c(color))
                                    .child(icon),
                            )
                            .child(div().flex_1().truncate().child(e.name()))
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
                this.hidden = !this.hidden;
                this.refresh();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Create, window, cx| this.create(window, cx)))
            .on_action(cx.listener(|this, _: &Rename, window, cx| this.rename(window, cx)))
            .on_action(cx.listener(|this, _: &Delete, window, cx| this.delete(window, cx)))
            .on_action(cx.listener(|this, _: &GoUp, _, cx| {
                if let Some(up) = this.root.parent() {
                    this.set_root(up.to_path_buf(), cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Enter, _, cx| {
                if let Some(e) = this.entries.get(this.selected).filter(|e| e.dir) {
                    this.set_root(e.path.clone(), cx);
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
        let names = |open: &HashSet<PathBuf>, hidden| {
            list(root, open, hidden)
                .iter()
                .map(|e| (e.name(), e.depth))
                .collect::<Vec<_>>()
        };
        let n = |s: &str, d| (s.to_string(), d);
        assert_eq!(
            names(&HashSet::new(), false),
            [n("zeta", 0), n("A.txt", 0), n("b.txt", 0)]
        );
        assert_eq!(names(&HashSet::new(), true).len(), 4);
        let open = HashSet::from([root.join("zeta")]);
        assert_eq!(names(&open, false)[1], n("dentro.rs", 1));
    }

    #[test]
    fn so_a_raiz_do_repositorio_e_marcada() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for d in ["comum", "projeto/.git", "projeto/src", "worktree"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("worktree/.git"), "gitdir: /x").unwrap();
        let open = HashSet::from([root.join("projeto")]);
        let repos = || {
            list(root, &open, false)
                .iter()
                .filter(|e| e.repo)
                .map(Entry::name)
                .collect::<Vec<_>>()
        };
        assert_eq!(repos(), ["projeto", "worktree"]);
        // um git init feito depois aparece na próxima leitura
        std::fs::create_dir(root.join("comum/.git")).unwrap();
        assert_eq!(repos(), ["comum", "projeto", "worktree"]);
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
