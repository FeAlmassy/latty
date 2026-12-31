//! Tile de Git: arquivos mudados de um lado, o que mudou do outro.

use std::{path::PathBuf, time::Duration};

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, MouseButton, ScrollStrategy,
    SharedString, UniformListScrollHandle, Window, div, prelude::*, px, relative, uniform_list,
};

use tpp_base::{
    OpenFile,
    ask::{Answer, Ask},
    theme,
};

use crate::git::{self, Change, Kind, Line, Status};

gpui::actions!(
    git,
    [
        Up, Down, DiffUp, DiffDown, Toggle, ToggleAll, Commit, Push, Pull, Open
    ]
);

const PAGE: usize = 15;

pub struct GitView {
    dir: PathBuf,
    root: Option<PathBuf>,
    status: Status,
    /// Não é um repositório, ou o git falhou ao ler.
    problem: Option<SharedString>,
    selected: usize,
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

impl EventEmitter<OpenFile> for GitView {}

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
            selected: 0,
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

    pub fn set_dir(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        self.dir = dir;
        self.refresh(cx);
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let dir = self.dir.clone();
        let read = cx.background_executor().spawn(async move {
            let root = git::top(&dir)?;
            let status = git::status(&root)?;
            Ok::<_, String>((dir, root, status))
        });
        cx.spawn(async move |this, cx| {
            let result = read.await;
            this.update(cx, |this, cx| {
                match result {
                    // a pasta mudou enquanto líamos: outra leitura já vem aí
                    Ok((dir, ..)) if dir != this.dir => return,
                    Ok((_, root, status)) => {
                        let current = this.current().map(|c| c.path.clone());
                        this.root = Some(root);
                        this.status = status;
                        this.problem = None;
                        let changes = &this.status.changes;
                        this.selected = current
                            .and_then(|p| changes.iter().position(|c| c.path == p))
                            .unwrap_or(this.selected)
                            .min(changes.len().saturating_sub(1));
                    }
                    Err(e) => {
                        this.root = None;
                        this.status = Status::default();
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

    fn current(&self) -> Option<&Change> {
        self.status.changes.get(self.selected)
    }

    fn load_diff(&mut self, cx: &mut Context<Self>) {
        let (Some(root), Some(change)) = (self.root.clone(), self.current().cloned()) else {
            self.diff.clear();
            self.diff_of = None;
            return;
        };
        let wanted = change.clone();
        let read = cx
            .background_executor()
            .spawn(async move { git::diff(&root, &change) });
        cx.spawn(async move |this, cx| {
            let diff = read.await;
            this.update(cx, |this, cx| {
                // a seleção andou enquanto o git trabalhava
                if this.current() != Some(&wanted) {
                    return;
                }
                if this.diff_of.as_ref() != Some(&wanted.path) {
                    this.diff_of = Some(wanted.path);
                    this.scroll_diff(0, cx);
                }
                if this.diff != diff {
                    this.diff = diff;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn select(&mut self, i: usize, cx: &mut Context<Self>) {
        self.selected = i.min(self.status.changes.len().saturating_sub(1));
        self.list_scroll
            .scroll_to_item(self.selected, ScrollStrategy::Nearest);
        self.load_diff(cx);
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
        let Some(root) = self.root.clone().filter(|_| self.busy.is_none()) else {
            return;
        };
        self.busy = Some(doing.to_string().into());
        self.message = None;
        let done: SharedString = done.to_string().into();
        let status = self.status.clone();
        let job = cx
            .background_executor()
            .spawn(async move { f(root, status) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |this, cx| {
                this.busy = None;
                this.message = match result {
                    Ok(()) if done.is_empty() => None,
                    Ok(()) => Some((done, false)),
                    Err(e) => Some((e.into(), true)),
                };
                this.refresh(cx);
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        if let Some(c) = self.current().cloned() {
            self.work("marcando…", "", cx, move |root, _| git::toggle(&root, &c));
        }
    }

    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let changes = &self.status.changes;
        if changes.iter().any(|c| c.conflict) {
            self.message = Some(("Resolva os conflitos antes do commit.".into(), true));
            return cx.notify();
        }
        let n = changes.iter().filter(|c| c.staged != '.').count();
        if n == 0 {
            self.message = Some((
                "Marque algum arquivo com espaço antes do commit.".into(),
                true,
            ));
            return cx.notify();
        }
        let files = if n == 1 {
            "1 arquivo".into()
        } else {
            format!("{n} arquivos")
        };
        let ask = Ask::open(format!("Mensagem do commit ({files})"), "", window, cx);
        cx.subscribe_in(&ask, window, |this, ask, answer, window, cx| {
            match answer {
                Answer::Done(text) if text.is_empty() => {
                    return ask.update(cx, |a, cx| a.fail("Escreva uma mensagem.", cx));
                }
                Answer::Done(text) => {
                    let text = text.clone();
                    this.work("fazendo commit…", "Commit feito.", cx, move |root, _| {
                        git::run(&root, &["commit", "-m", &text]).map(drop)
                    });
                }
                Answer::Canceled => {}
            }
            this.ask = None;
            this.focus.focus(window, cx);
            cx.notify();
        })
        .detach();
        self.ask = Some(ask);
        cx.notify();
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        let (Some(root), Some(c)) = (&self.root, self.current()) else {
            return;
        };
        let path = root.join(&c.path);
        if !path.exists() {
            self.message = Some(("Este arquivo foi apagado.".into(), true));
            return cx.notify();
        }
        let same = self.diff_of.as_ref() == Some(&c.path);
        let line = same.then(|| git::first_line(&self.diff)).flatten();
        cx.emit(OpenFile(path, line));
    }

    fn render_changes(&self, focused: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows = cx.processor(
            move |this: &mut Self, range: std::ops::Range<usize>, _, cx| {
                range
                    .filter_map(|i| Some((i, this.status.changes.get(i)?)))
                    .map(|(i, c)| {
                        let letter = |l: char, color| {
                            div()
                                .w(px(12.0))
                                .flex_none()
                                .text_color(theme::c(color))
                                .child(if l == '.' { " ".into() } else { l.to_string() })
                        };
                        let (a, b) = if c.conflict {
                            (theme::YELLOW, theme::YELLOW)
                        } else {
                            (theme::GREEN, theme::RED)
                        };
                        let ready = c.staged != '.' && c.unstaged == '.';
                        div()
                            .id(i)
                            .h(px(24.0))
                            .w_full()
                            .px_2()
                            .flex()
                            .items_center()
                            .gap_1()
                            .rounded(theme::small_radius())
                            .when(i == this.selected, |d| {
                                d.bg(theme::c(if focused {
                                    theme::SURFACE1
                                } else {
                                    theme::SURFACE0
                                }))
                            })
                            .child(letter(c.staged, a))
                            .child(letter(c.unstaged, b))
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .when(ready, |d| d.text_color(theme::c(theme::GREEN)))
                                    .child(c.path.clone()),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| this.select(i, cx)),
                            )
                    })
                    .collect::<Vec<_>>()
            },
        );
        uniform_list("mudancas", self.status.changes.len(), rows)
            .size_full()
            .track_scroll(&self.list_scroll)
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
        let s = &self.status;
        let mut head = format!("\u{e0a0} {}", s.branch);
        if s.ahead > 0 {
            head += &format!("  \u{2191}{} para enviar", s.ahead);
        }
        if s.behind > 0 {
            head += &format!("  \u{2193}{} para baixar", s.behind);
        }
        let (note, color) = match (&self.busy, &self.message) {
            (Some(b), _) => (b.clone(), theme::YELLOW),
            (_, Some((m, true))) => (m.clone(), theme::RED),
            (_, Some((m, false))) => (m.clone(), theme::GREEN),
            _ => (
                "espaço marca · a tudo · c commit · p enviar · b baixar · Enter abre".into(),
                theme::OVERLAY0,
            ),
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
        } else if s.changes.is_empty() {
            empty("Nada mudou desde o último commit.".into())
        } else {
            div()
                .size_full()
                .flex()
                .gap_2()
                .child(
                    div()
                        .w(relative(0.34))
                        .flex_none()
                        .h_full()
                        .child(self.render_changes(focused, cx)),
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
            .child(
                div()
                    .flex_none()
                    .px_2()
                    .pb_1()
                    .text_color(theme::c(theme::PEACH))
                    .when(self.problem.is_none(), |d| d.child(head)),
            )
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
                        this.select(this.selected.saturating_sub(1), cx)
                    }))
                    .on_action(
                        cx.listener(|this, _: &Down, _, cx| this.select(this.selected + 1, cx)),
                    )
                    .on_action(cx.listener(|this, _: &DiffUp, _, cx| {
                        this.scroll_diff(this.diff_top.saturating_sub(PAGE), cx)
                    }))
                    .on_action(cx.listener(|this, _: &DiffDown, _, cx| {
                        this.scroll_diff(this.diff_top + PAGE, cx)
                    }))
                    .on_action(cx.listener(|this, _: &Toggle, _, cx| this.toggle(cx)))
                    .on_action(cx.listener(|this, _: &ToggleAll, _, cx| {
                        this.work("marcando…", "", cx, |root, s| git::toggle_all(&root, &s))
                    }))
                    .on_action(cx.listener(|this, _: &Commit, window, cx| this.commit(window, cx)))
                    .on_action(cx.listener(|this, _: &Push, _, cx| {
                        this.work("enviando…", "Enviado.", cx, |root, s| {
                            git::push(&root, &s)
                        })
                    }))
                    .on_action(cx.listener(|this, _: &Pull, _, cx| {
                        // só avança: se houver commits dos dois lados, avisa em vez de misturar
                        this.work("baixando…", "Atualizado.", cx, |root, _| {
                            git::run(&root, &["pull", "--ff-only"]).map(drop)
                        })
                    }))
                    .on_action(cx.listener(|this, _: &Open, _, cx| this.open(cx)))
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
