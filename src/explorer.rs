//! Explorador de arquivos em árvore.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, MouseButton, ScrollStrategy,
    UniformListScrollHandle, Window, div, prelude::*, px, uniform_list,
};

use crate::theme;

gpui::actions!(
    explorer,
    [Up, Down, Open, Collapse, First, Last, ToggleHidden, Reload]
);

pub struct OpenFile(pub PathBuf);

#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub depth: usize,
    pub dir: bool,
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
            .map(|path| Entry {
                dir: path.is_dir(),
                path,
                depth,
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
    scroll: UniformListScrollHandle,
}

impl EventEmitter<OpenFile> for Explorer {}

impl Explorer {
    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            root,
            open: HashSet::new(),
            hidden: false,
            entries: Vec::new(),
            selected: 0,
            focus: cx.focus_handle(),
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
            cx.emit(OpenFile(e.path));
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
}

impl Focusable for Explorer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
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
                        let selected = i == this.selected;
                        let (icon, color) = match e.dir {
                            true if this.open.contains(&e.path) => ("\u{f07c}", theme::BLUE),
                            true => ("\u{f07b}", theme::BLUE),
                            false => ("\u{f15b}", theme::OVERLAY0),
                        };
                        div()
                            .id(i)
                            .h(px(26.0))
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_2()
                            .rounded_md()
                            .pl(px(8.0 + 16.0 * e.depth as f32))
                            .when(selected, |d| {
                                d.bg(theme::c(if focused {
                                    theme::SURFACE1
                                } else {
                                    theme::SURFACE0
                                }))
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
        div()
            .size_full()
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
            .child(if self.entries.is_empty() {
                div()
                    .p_2()
                    .text_color(theme::c(theme::OVERLAY0))
                    .child("pasta vazia")
                    .into_any_element()
            } else {
                uniform_list("arquivos", self.entries.len(), rows)
                    .size_full()
                    .track_scroll(&self.scroll)
                    .into_any_element()
            })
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
}
