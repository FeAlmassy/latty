//! O desenho do tile: cabeçalho, abas, listas, detalhe, comandos e as teclas embaixo.

use std::ops::Range;

use gpui::{
    AnyElement, App, Context, Div, MouseButton, ScrollHandle, SharedString, Stateful, Window,
    canvas, div, prelude::*, px, relative, uniform_list,
};

use latty_base::{
    Act,
    ask::Ask,
    config, theme,
    welcome::{self, Banner},
};

use super::*;

/// Mais estreito que isto, só o painel em uso aparece, em cima do detalhe.
const NARROW: f32 = 620.0;
const ROW: f32 = 24.0;
/// Fora do histórico, cada item tem o dobro da altura, para ler com calma.
const TALL: f32 = 44.0;
const ICONS: [&str; 5] = ["\u{f044}", "\u{e0a0}", "\u{f1da}", "\u{f187}", "\u{f06a9}"];
/// Lado de cada quadradinho do desenho das branches.
const LANE: f32 = 12.0;
const MAX_LANES: usize = 8;

impl GitView {
    fn narrow(&self) -> bool {
        self.size.0 < NARROW
    }

    fn render_list(&self, tab: Tab, focused: bool, cx: &mut Context<Self>) -> AnyElement {
        let rows = cx.processor(move |this: &mut Self, range: Range<usize>, _, cx| {
            let p = theme::palette();
            let active = tab == this.tab;
            // o histórico é largo e baixo: uma linha por commit
            let tall = tab != Tab::History;
            let row = |i: usize| {
                let target = this.target_in(tab, i)?;
                let row = div()
                    .id(i)
                    .h(px(if tall { TALL } else { ROW }))
                    .w_full()
                    .px_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded(theme::small_radius())
                    .when(active && i == this.at(), |d| {
                        d.bg(theme::c(p.surface1).opacity(if focused { 0.7 } else { 0.4 }))
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.show_tab(tab, cx);
                            this.inside = None;
                            this.welcome = false;
                            this.select(i, cx)
                        }),
                    );
                Some(match target {
                    Target::Change(c) | Target::Review(c, _) => change_row(row, c),
                    Target::Branch(b) => branch_row(row, b),
                    Target::Tag(t) => tag_row(row, t),
                    Target::Commit(c) => commit_row(row, c, this.lanes(i)),
                    Target::Saved(s) => saved_row(row, s),
                })
            };
            range.filter_map(row).collect::<Vec<_>>()
        });
        uniform_list(("lista", tab as usize), self.len_in(tab), rows)
            .size_full()
            .track_scroll(&self.list_scroll[tab as usize])
            .into_any_element()
    }

    /// O desenho das branches na linha `i`. Com filtro não faz sentido: faltam commits.
    fn lanes(&self, i: usize) -> Option<&[Cell]> {
        let all = self.filter[Tab::History as usize].is_empty();
        self.graph.get(i).filter(|_| all).map(Vec::as_slice)
    }

    /// O que dizer num painel vazio.
    fn nothing(&self, tab: Tab) -> String {
        match tab {
            _ if self.busy.is_some() => "",
            Tab::Changes if self.status.merging.is_some() => {
                "As duas branches ficaram iguais. c termina a junção."
            }
            Tab::Changes => "Nada mudou desde o último commit.",
            Tab::Branches if self.page[1] == 1 => "Nenhuma tag. n cria uma.",
            Tab::Branches | Tab::History => "Nenhum commit ainda.",
            Tab::Stashes => "Nada guardado. g, no painel 1, guarda.",
            Tab::Claude => match &self.review {
                None if tab == self.tab => {
                    "Nenhum pedido guardado aqui. Abra o Claude pelo latty (Cmd Shift C) e peça \
                     alguma coisa."
                }
                None => "Nenhum pedido guardado aqui.",
                Some(r) => match &r.request.problem {
                    Some(e) => return format!("Não guardei como estava antes deste pedido: {e}."),
                    None => "Nada para revisar. v mostra desde o pedido anterior.",
                },
            },
        }
        .into()
    }

    fn render_panel(&self, tab: Tab, focused: bool, cx: &mut Context<Self>) -> Div {
        let p = theme::palette();
        let active = tab == self.tab;
        let strong = if active { p.blue } else { p.overlay0 };
        let i = tab as usize;
        let names = pages(tab).iter().enumerate().map(|(n, name)| {
            let on = n == self.page[i];
            let color = match (active, on) {
                (true, true) => p.blue,
                (false, true) => p.subtext,
                _ => p.overlay0,
            };
            div()
                .id(*name)
                .flex_none()
                .text_color(theme::c(color))
                .when(active && on, |d| d.font_weight(gpui::FontWeight::BOLD))
                .child(*name)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.show_page(tab, n, cx)
                    }),
                )
        });
        let (len, total) = (self.len_in(tab), self.total(tab));
        let filter = &self.filter[i];
        let count = match (active, len) {
            (_, 0) => String::new(),
            (true, _) => format!("{} de {len}", self.selected[i] + 1),
            _ => len.to_string(),
        };
        let title = div()
            .id(("painel", i))
            .flex_none()
            .h(px(ROW))
            .px_2()
            .flex()
            .items_center()
            .gap_3()
            .text_size(px(13.0))
            .child(label((i + 1).to_string(), strong))
            .children(names)
            .child(div().flex_1())
            .when(!filter.is_empty(), |d| {
                let text = format!("/{filter}  {len} de {total}");
                d.child(label(text, p.yellow).min_w_0().flex_shrink_1().truncate())
            })
            .when(filter.is_empty(), |d| d.child(label(count, p.overlay0)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| this.show_tab(tab, cx)),
            );
        let list = if len == 0 {
            div()
                .px_2()
                .text_size(px(13.0))
                .text_color(theme::c(p.overlay0))
                .when(!active, |d| d.truncate())
                .child(self.nothing(tab))
                .into_any_element()
        } else {
            self.render_list(tab, focused, cx)
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .border_1()
            .border_color(theme::c(match (active, focused && self.inside.is_none()) {
                (true, true) => p.blue,
                (true, false) => p.surface2,
                _ => p.surface0,
            }))
            .rounded(theme::small_radius())
            .child(title)
            .flex_1()
            .min_h_0()
            .child(div().flex_1().min_h_0().px_1().pb_1().child(list))
    }

    fn render_welcome(&self, window: &Window) -> AnyElement {
        let p = theme::palette();
        let about = match self.status.changes.len() {
            0 => "Nada mudou desde o último commit.".into(),
            1 => "1 arquivo mudou desde o último commit.".into(),
            n => format!("{n} arquivos mudaram desde o último commit."),
        };
        let banner = Banner {
            name: "LAGIT",
            colors: (p.peach, p.pink),
            about: about.into(),
            foot: match self.len() {
                0 => "".into(),
                _ => "↑↓ mostra o que mudou em cada arquivo".into(),
            },
        };
        let rows = first_steps();
        let click = |i: usize, window: &mut Window, cx: &mut App| {
            if let Some(row) = first_steps().into_iter().nth(i) {
                window.dispatch_action(row.action, cx);
            }
        };
        let scroll = ScrollHandle::new();
        welcome::card(&banner, &rows, None, &scroll, window, click).into_any_element()
    }

    /// Onde estamos: repositório, branch e a distância do servidor.
    fn render_head(&self) -> Div {
        let p = theme::palette();
        let s = &self.status;
        let name = self.root.as_ref().and_then(|r| r.file_name());
        let name = name.unwrap_or_default().to_string_lossy().into_owned();
        let state = if s.merging.is_some() {
            let text = match s.conflicts() {
                0 => "junção pronta: c termina, x desiste".into(),
                1 => "juntando: 1 arquivo em conflito, t resolve, x desiste".into(),
                n => format!("juntando: {n} arquivos em conflito, t resolve, x desiste"),
            };
            vec![pill(text, p.yellow)]
        } else if s.rebasing {
            vec![pill("rebase pela metade", p.yellow)]
        } else {
            let mut all = Vec::new();
            if s.ahead > 0 {
                all.push(pill(format!("\u{2191}{} para enviar: p", s.ahead), p.peach));
            }
            if s.behind > 0 {
                all.push(pill(format!("\u{2193}{} para baixar: b", s.behind), p.sky));
            }
            if all.is_empty() && s.upstream.is_some() {
                all.push(label("\u{f00c} em dia com o servidor", p.green));
            }
            if s.upstream.is_none() && !s.branch.is_empty() {
                all.push(label("só neste computador", p.overlay0));
            }
            all
        };
        div()
            .flex_none()
            .h(px(28.0))
            .px_1()
            .flex()
            .items_center()
            .gap_2()
            .overflow_hidden()
            .text_size(px(13.0))
            .child(label(name, p.subtext))
            .child(label("\u{203a}", p.overlay0))
            .child(
                label(format!("\u{e0a0} {}", s.branch), p.green)
                    .font_weight(gpui::FontWeight::BOLD),
            )
            .children(state)
    }

    /// As abas; na falta de espaço, só a em uso diz o nome.
    fn render_tabs(&self, cx: &mut Context<Self>) -> Div {
        let p = theme::palette();
        let small = self.narrow();
        let tabs = TABS.map(|(tab, name)| {
            let (on, i) = (tab == self.tab, tab as usize);
            let count = self.total(tab);
            div()
                .id(name)
                .flex_none()
                .h(px(if small { 22.0 } else { 30.0 }))
                .px(px(if small { 8.0 } else { 12.0 }))
                .flex()
                .items_center()
                .gap_2()
                .rounded(theme::small_radius())
                .text_color(theme::c(if on { p.text } else { p.overlay0 }))
                .when(on, |d| d.bg(theme::c(p.surface0)))
                .child(label(
                    (i + 1).to_string(),
                    if on { p.peach } else { p.overlay0 },
                ))
                .when(!small, |d| d.child(ICONS[i]))
                .when(on || !small, |d| d.child(name))
                .when(!small && count > 0, |d| {
                    d.child(
                        pill(count.to_string(), if on { p.blue } else { p.overlay0 })
                            .text_size(px(11.0)),
                    )
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| this.show_tab(tab, cx)),
                )
        });
        div()
            .flex_none()
            .flex()
            .gap_1()
            .overflow_hidden()
            .text_size(px(if small { 13.0 } else { 14.0 }))
            .children(tabs)
    }

    /// No painel do Claude: desde qual pedido, e onde mais ele mexeu.
    fn render_request(&self) -> Option<Div> {
        let r = self.review.as_ref().filter(|_| self.tab == Tab::Claude)?;
        let p = theme::palette();
        let name = |path: &PathBuf| {
            let name = path.file_name().unwrap_or_default();
            name.to_string_lossy().into_owned()
        };
        let others: Vec<String> = r
            .places
            .iter()
            .filter(|p| Some(*p) != self.root.as_ref())
            .map(name)
            .collect();
        let others = (!others.is_empty())
            .then(|| label(format!("também em {} (r)", others.join(", ")), p.yellow));
        Some(
            div()
                .flex_none()
                .flex()
                .gap_3()
                .px_2()
                .pb_1()
                .text_size(px(13.0))
                .child(label(
                    format!("pedido {}:", review::ago(&r.request.id)),
                    p.overlay0,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(format!("\u{201c}{}\u{201d}", r.request.prompt)),
                )
                .children(others),
        )
    }

    fn render_detail(&self, focused: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let p = theme::palette();
        let blank = self.len() == 0;
        let welcome = self.welcome
            || (blank
                && self.tab == Tab::Changes
                && self.status.merging.is_none()
                && config::get().menu_ao_abrir);
        let inside = focused && self.inside.is_some();
        let count = |kind| self.diff.iter().filter(|l| l.kind == kind).count();
        let (more, less) = (count(Kind::Added), count(Kind::Removed));
        let marks = self.marks().len();
        let what = match self.current() {
            Some(Target::Change(_) | Target::Review(..)) => ("trecho", "trechos"),
            _ => ("arquivo", "arquivos"),
        };
        let place = match (self.inside, marks) {
            (_, 0) => String::new(),
            (Some(n), _) => format!("{} {} de {marks}", what.0, n + 1),
            (None, 1) => format!("1 {}", what.0),
            _ => format!("{marks} {}", what.1),
        };
        let name = match self.current() {
            Some(Target::Change(c) | Target::Review(c, _)) => c.path,
            Some(Target::Branch(b)) => b.name,
            Some(Target::Tag(t)) => t.name,
            Some(Target::Commit(c)) => c.subject,
            Some(Target::Saved(s)) => s.name,
            None => String::new(),
        };
        let title = div()
            .flex_none()
            .h(px(ROW))
            .px_2()
            .flex()
            .items_center()
            .gap_2()
            .text_size(px(13.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(theme::c(if inside { p.peach } else { p.text }))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(name),
            )
            .child(label(place, if inside { p.peach } else { p.overlay0 }))
            .when(more > 0, |d| d.child(label(format!("+{more}"), p.green)))
            .when(less > 0, |d| {
                d.child(label(format!("\u{2212}{less}"), p.red))
            });
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .border_1()
            .border_color(theme::c(if inside { p.peach } else { p.surface0 }))
            .rounded(theme::small_radius())
            .when(!welcome, |d| d.child(title).children(self.render_request()))
            .child(div().flex_1().min_h_0().w_full().child(if welcome {
                self.render_welcome(window)
            } else {
                self.render_diff(cx)
            }))
    }

    fn render_diff(&self, cx: &mut Context<Self>) -> AnyElement {
        let rows = cx.processor(|this: &mut Self, range: Range<usize>, _, cx| {
            let p = theme::palette();
            let marks = this.marks();
            let changes = matches!(this.tab, Tab::Changes | Tab::Claude);
            // de qual trecho é cada linha; no detalhe de um arquivo, os títulos não são de nenhum
            let owner = |i: usize, l: &Line| {
                let n = marks.partition_point(|b| *b <= i).checked_sub(1);
                n.filter(|_| !changes || l.kind != Kind::Title)
            };
            let digits = this.numbers.iter().flatten().max().unwrap_or(&0);
            let digits = digits.to_string().len().max(3);
            let row = |i: usize| {
                let l = this.diff.get(i)?;
                let block = owner(i, l);
                let here = block.is_some() && block == this.inside;
                let number = this.numbers.get(i).copied().flatten();
                let (fg, bg) = match l.kind {
                    Kind::Title => (p.mauve, None),
                    Kind::Hunk => (p.blue, None),
                    Kind::Added => (p.green, Some(p.green)),
                    Kind::Removed => (p.red, Some(p.red)),
                    Kind::Same => (p.subtext, None),
                    Kind::Mine => (p.green, Some(p.green)),
                    Kind::Other => (p.blue, Some(p.blue)),
                };
                // o sinal fica ao lado do número, e o texto alinhado
                let (sign, text) = match number {
                    Some(_) => l
                        .text
                        .split_at(l.text.chars().next().map_or(0, char::len_utf8)),
                    None => ("", l.text.as_str()),
                };
                let text = match l.kind {
                    Kind::Hunk => hunk_title(text),
                    _ => text.to_string(),
                };
                let row = div()
                    .id(i)
                    .h(px(20.0))
                    .w_full()
                    .pr_2()
                    .pl(px(6.0))
                    .flex()
                    .border_l_2()
                    .border_color(match here {
                        true => theme::c(p.peach),
                        false => gpui::transparent_black(),
                    })
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_color(theme::c(fg))
                    .when(here, |d| d.bg(theme::c(p.surface0).opacity(0.7)))
                    .when_some(bg, |d, bg| {
                        d.bg(theme::c(bg).opacity(if here { 0.2 } else { 0.1 }))
                    })
                    .when(l.kind == Kind::Title, |d| {
                        d.font_weight(gpui::FontWeight::BOLD)
                    })
                    .when_some(block, |d, n| {
                        let choose = cx.listener(move |this, _, _, cx| {
                            this.inside = Some(n);
                            cx.notify()
                        });
                        d.on_mouse_down(MouseButton::Left, choose)
                    })
                    .when_some(number, |d, n| {
                        let n = format!("{n:>digits$} ");
                        d.child(label(n, p.overlay0)).child(label(
                            format!("{} ", if sign.is_empty() { " " } else { sign }),
                            fg,
                        ))
                    })
                    .child(SharedString::from(text));
                Some(row)
            };
            range.filter_map(row).collect::<Vec<_>>()
        });
        uniform_list("diff", self.diff.len(), rows)
            .size_full()
            .text_size(px(13.0))
            .track_scroll(&self.diff_scroll)
            .into_any_element()
    }

    /// O que está acontecendo, e os últimos comandos do git.
    fn render_log(&self) -> Option<Div> {
        let p = theme::palette();
        let note = match (&self.busy, &self.message) {
            (Some(b), _) => Some((b.clone(), p.yellow)),
            (_, Some((m, true))) => Some((m.clone(), p.red)),
            (_, Some((m, false))) => Some((m.clone(), p.green)),
            _ => None,
        };
        let room = self.size.1 >= 620.0 && !self.narrow();
        if note.is_none() && !room {
            return None;
        }
        let lines = self.log.iter().rev().take(3).rev().map(|(text, ok)| {
            let (mark, color) = if *ok {
                ("\u{f00c}", p.green)
            } else {
                ("\u{f00d}", p.red)
            };
            div().flex().gap_2().child(label(mark, color)).child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(theme::c(p.subtext))
                    .child(text.clone()),
            )
        });
        let empty = room && self.log.is_empty();
        let border = theme::c(p.surface0);
        Some(
            div()
                .flex_none()
                .w_full()
                .px_2()
                .py_1()
                .border_1()
                .border_color(border)
                .rounded(theme::small_radius())
                .text_size(px(12.0))
                .overflow_hidden()
                .when(room, |d| {
                    d.child(label("Comandos do git", p.overlay0))
                        .children(lines)
                })
                .when(empty && note.is_none(), |d| {
                    d.child(label("o que o lagit fizer aparece aqui", p.surface2))
                })
                .children(note.map(|(text, color)| {
                    div().text_color(theme::c(color)).line_clamp(3).child(text)
                })),
        )
    }

    /// As teclas do que está em uso. Só as que cabem; um clique faz o mesmo.
    fn render_keys(&self) -> Div {
        let p = theme::palette();
        let keys = self.tips().into_iter().enumerate().map(|(i, tip)| {
            div()
                .id(("tecla", i))
                .flex_none()
                .h(px(20.0))
                .flex()
                .items_center()
                .gap_1()
                .child(label(tip.key, p.peach))
                .child(label(tip.what, p.subtext))
                .when_some(
                    match tip.act {
                        Act::Run(action) => Some(action),
                        _ => None,
                    },
                    |d, action| {
                        d.hover(|d| d.bg(theme::c(p.surface0))).on_mouse_down(
                            MouseButton::Left,
                            move |_, window, cx| {
                                window.dispatch_action(action.boxed_clone(), cx);
                            },
                        )
                    },
                )
        });
        div()
            .flex_none()
            .w_full()
            .h(px(20.0))
            .px_1()
            .flex()
            .gap_3()
            .text_size(px(12.0))
            .child(
                // o que não cabe desce para a linha de baixo, que fica escondida
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_wrap()
                    .gap_x_3()
                    .overflow_hidden()
                    .children(keys),
            )
            .child(label("Cmd+J todas", p.overlay0))
    }

    fn render_body(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette();
        let focused = self.focus.is_focused(window);
        if let Some(problem) = &self.problem {
            return div()
                .p_2()
                .text_color(theme::c(p.overlay0))
                .child(problem.clone())
                .into_any_element();
        }
        let detail = self.render_detail(focused, window, cx);
        if self.narrow() {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex_none()
                        .h(relative(0.42))
                        .flex()
                        .flex_col()
                        .child(self.render_panel(self.tab, focused, cx)),
                )
                .child(detail)
                .children(self.render_log())
                .into_any_element();
        }
        // a aba em uso de um lado; do outro, o histórico em cima e o detalhe embaixo
        let side = self.render_panel(self.side, focused, cx);
        let history = self.render_panel(Tab::History, focused, cx);
        let column = || div().h_full().flex().flex_col().gap_1();
        div()
            .size_full()
            .flex()
            .gap_1()
            .child(
                column()
                    .w(relative(0.36))
                    .max_w(px(480.0))
                    .flex_none()
                    .child(side),
            )
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex_none()
                            .h(relative(0.4))
                            .flex()
                            .flex_col()
                            .child(history),
                    )
                    .child(detail)
                    .children(self.render_log().filter(|_| self.message.is_some())),
            )
            .into_any_element()
    }

    /// O que recebe as teclas. Só as listas: numa pergunta, as letras são texto.
    fn listen(&self, cx: &mut Context<Self>) -> Div {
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
            .on_action(cx.listener(|this, _: &TakeOther, _, cx| this.take(Choice::Other, cx)))
            .on_action(cx.listener(|this, _: &TakeBoth, _, cx| this.take(Choice::Both, cx)))
            .on_action(cx.listener(|this, _: &Restart, _, cx| this.restart(cx)))
            .on_action(cx.listener(|this, _: &GiveUp, window, cx| this.give_up(window, cx)))
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save(window, cx)))
            .on_action(cx.listener(|this, _: &Stashes, _, cx| this.show_tab(Tab::Stashes, cx)))
            .on_action(cx.listener(|this, _: &DiffUp, _, cx| {
                this.scroll_diff(this.diff_top.saturating_sub(PAGE), cx)
            }))
            .on_action(
                cx.listener(|this, _: &DiffDown, _, cx| this.scroll_diff(this.diff_top + PAGE, cx)),
            )
            .on_action(cx.listener(|this, _: &Toggle, _, cx| this.toggle(cx)))
            .on_action(cx.listener(|this, _: &ToggleAll, _, cx| this.all(cx)))
            .on_action(cx.listener(|this, _: &Earlier, _, cx| this.earlier(cx)))
            .on_action(cx.listener(|this, _: &NextPlace, _, cx| this.next_place(cx)))
            .on_action(cx.listener(|this, _: &Claude, _, cx| this.show_tab(Tab::Claude, cx)))
            .on_action(cx.listener(|this, _: &Commit, window, cx| this.commit(false, window, cx)))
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
            .on_action(cx.listener(|this, _: &PrevTab, _, cx| this.turn_tab(TABS.len() - 1, cx)))
            .on_action(cx.listener(|this, _: &Changes, _, cx| this.show_tab(Tab::Changes, cx)))
            .on_action(cx.listener(|this, _: &Branches, _, cx| this.show_tab(Tab::Branches, cx)))
            .on_action(cx.listener(|this, _: &History, _, cx| this.show_tab(Tab::History, cx)))
            .on_action(cx.listener(|this, _: &NewBranch, window, cx| this.new_branch(window, cx)))
            .on_action(cx.listener(|this, _: &Delete, window, cx| this.delete(window, cx)))
            .on_action(cx.listener(|this, _: &NextPage, _, cx| this.turn_page(1, cx)))
            .on_action(cx.listener(|this, _: &PrevPage, _, cx| this.turn_page(-1, cx)))
            .on_action(cx.listener(|this, _: &Filter, window, cx| this.ask_filter(window, cx)))
            .on_action(cx.listener(|this, _: &Fetch, _, cx| {
                this.work("procurando…", "Procurei no servidor.", cx, |root, _| {
                    commits::fetch(&root)
                })
            }))
            .on_action(
                cx.listener(|this, _: &CommitLong, window, cx| this.commit(true, window, cx)),
            )
            .on_action(cx.listener(|this, _: &Amend, window, cx| this.amend(window, cx)))
            .on_action(cx.listener(|this, _: &Undo, window, cx| this.undo_commit(window, cx)))
            .on_action(cx.listener(|this, _: &Reword, window, cx| this.reword(window, cx)))
            .on_action(cx.listener(|this, _: &Revert, window, cx| this.revert(window, cx)))
            .on_action(cx.listener(|this, _: &Pick, window, cx| this.pick(window, cx)))
            .on_action(cx.listener(|this, _: &NewTag, window, cx| this.new_tag(window, cx)))
            .on_action(cx.listener(|this, _: &PushTag, _, cx| this.push_tag(cx)))
            .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy(cx)))
            .on_action(cx.listener(|this, _: &Web, _, cx| this.web(cx)))
    }

    /// Anota o tamanho do tile; se mudou, desenha de novo com ele.
    fn measure(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        let old = self.size;
        canvas(
            move |bounds, window, cx| {
                let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                if size != old {
                    window.defer(cx, move |_, cx| {
                        this.update(cx, |this, cx| {
                            this.size = size;
                            cx.notify();
                        })
                        .ok();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }
}

/// "@@ -1,5 +1,7 @@ fn x()" vira "linha 1  fn x()".
fn hunk_title(text: &str) -> String {
    let Some((place, rest)) = text.strip_prefix("@@ ").and_then(|t| t.split_once(" @@")) else {
        return text.into();
    };
    let line = place.split_once('+').map_or(place, |(_, n)| n);
    let line = line.split(',').next().unwrap_or(line);
    format!("linha {line} {rest}").trim_end().into()
}

fn label(text: impl Into<SharedString>, color: u32) -> Div {
    div()
        .flex_none()
        .text_color(theme::c(color))
        .child(text.into())
}

fn pill(text: impl Into<SharedString>, color: u32) -> Div {
    label(text, color)
        .px_2()
        .rounded(theme::small_radius())
        .bg(theme::c(color).opacity(0.15))
}

/// Há quanto tempo foi; depois de uma semana, a data.
fn ago(when: i64, date: &str) -> String {
    let now = std::time::SystemTime::UNIX_EPOCH.elapsed();
    let past = now.map_or(0, |t| t.as_secs() as i64) - when;
    match past {
        ..60 => "agora".into(),
        60..3600 => format!("{} min", past / 60),
        3600..86400 => format!("{} h", past / 3600),
        86400..604800 => format!("{} d", past / 86400),
        _ => date.split(' ').next().unwrap_or_default().into(),
    }
}

fn branch_row(row: Stateful<Div>, b: Branch) -> Stateful<Div> {
    let p = theme::palette();
    let color = match (b.current, b.remote) {
        (true, _) => p.green,
        (_, true) => p.overlay0,
        _ => p.text,
    };
    row.child(label(if b.current { "\u{25cf}" } else { "\u{e0a0}" }, color).w(px(12.0)))
        .child(
            div()
                .flex_1()
                .truncate()
                .text_color(theme::c(color))
                .child(b.name),
        )
        .child(label(b.track, p.peach).text_size(px(12.0)))
        .child(label(b.date, p.overlay0).text_size(px(12.0)))
}

fn tag_row(row: Stateful<Div>, t: Tag) -> Stateful<Div> {
    let p = theme::palette();
    row.child(label(t.name, p.yellow))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(theme::c(p.subtext))
                .child(t.commit.subject),
        )
        .child(label(ago(t.commit.when, &t.commit.date), p.overlay0).text_size(px(12.0)))
}

fn saved_row(row: Stateful<Div>, s: Saved) -> Stateful<Div> {
    let p = theme::palette();
    row.child(div().flex_1().truncate().child(s.name))
        .child(label(s.branch, p.mauve).text_size(px(12.0)))
        .child(label(s.date, p.overlay0).text_size(px(12.0)))
}

fn commit_row(row: Stateful<Div>, c: git::Commit, lanes: Option<&[Cell]>) -> Stateful<Div> {
    let p = theme::palette();
    // laranja = ainda não foi enviado
    let first = match lanes {
        Some(lanes) => draw_lanes(lanes, c.local),
        None => label(c.short, if c.local { p.peach } else { p.blue }).text_size(px(12.0)),
    };
    let chip = refs_chip(&c.refs);
    row.child(first)
        .child(div().flex_1().min_w_0().truncate().child(c.subject))
        .children(chip)
        .child(label(ago(c.when, &c.date), p.overlay0).text_size(px(12.0)))
}

/// Uma etiqueta com a branch ou a tag que está no commit.
fn refs_chip(refs: &str) -> Option<Div> {
    let p = theme::palette();
    // a branch atual e a tag dizem mais que as do servidor
    let mut refs: Vec<&str> = refs.split(", ").filter(|r| !r.is_empty()).collect();
    refs.retain(|r| *r != "HEAD" && *r != "origin/HEAD");
    refs.sort_by_key(|r| r.contains('/'));
    let extra = refs.len().saturating_sub(1);
    refs.first().map(|r| {
        let (name, color) = match r.strip_prefix("tag: ") {
            Some(tag) => (tag, p.yellow),
            None if r.contains('/') => (*r, p.mauve),
            None => (*r, p.green),
        };
        let more = match extra {
            0 => String::new(),
            n => format!(" +{n}"),
        };
        pill(format!("{name}{more}"), color)
            .text_size(px(11.0))
            .max_w(relative(0.3))
            .truncate()
    })
}

/// Uma caixinha, como numa lista de tarefas, no lugar das letras do git.
fn change_row(row: Stateful<Div>, c: Change) -> Stateful<Div> {
    let p = theme::palette();
    let (mark, color) = match (c.conflict, c.staged, c.unstaged) {
        (true, ..) => ("\u{f071}", p.yellow),
        (_, '.', _) => ("\u{f096}", p.overlay0),
        (_, _, '.') => ("\u{f14a}", p.green),
        // só uma parte está marcada
        _ => ("\u{f146}", p.peach),
    };
    let letter = if c.unstaged == '.' {
        c.staged
    } else {
        c.unstaged
    };
    let (what, tint) = match letter {
        _ if c.conflict => ("conflito", p.yellow),
        '?' | 'A' => ("novo", p.green),
        'D' => ("apagado", p.red),
        'R' => ("mudou de nome", p.mauve),
        _ => ("mudou", p.blue),
    };
    let cut = c.path.trim_end_matches('/').rfind('/').map_or(0, |i| i + 1);
    let (folder, name) = c.path.split_at(cut);
    let folder = if folder.is_empty() { "./" } else { folder };
    row.child(label(mark, color).w(px(16.0)))
        .child(two_lines(name.to_string(), folder.to_string()))
        .child(pill(what, tint).text_size(px(11.0)))
}

fn two_lines(top: String, below: String) -> Div {
    let p = theme::palette();
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .line_height(px(18.0))
        .child(div().truncate().child(top))
        .child(
            div()
                .truncate()
                .text_size(px(12.0))
                .text_color(theme::c(p.overlay0))
                .child(below),
        )
}

/// As linhas das branches que passam por um commit, com uma cor para cada coluna.
fn draw_lanes(lanes: &[Cell], local: bool) -> Div {
    let p = theme::palette();
    let colors = [
        p.blue, p.mauve, p.teal, p.pink, p.yellow, p.green, p.sky, p.red,
    ];
    let (w, mid) = (LANE, LANE / 2.0 - 1.0);
    let half = ROW / 2.0;
    let cells = lanes.iter().take(MAX_LANES).enumerate().map(|(i, c)| {
        let color = theme::c(colors[i % colors.len()]);
        let bar = |on: bool, x: f32, y: f32, w: f32, h: f32| {
            on.then(|| {
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(w))
                    .h(px(h))
                    .bg(color)
            })
        };
        let size = 8.0;
        let dot = c.dot.then(|| {
            div()
                .absolute()
                .left(px((w - size) / 2.0))
                .top(px((ROW - size) / 2.0))
                .size(px(size))
                .rounded_full()
                .bg(if local { theme::c(p.peach) } else { color })
        });
        div()
            .relative()
            .flex_none()
            .w(px(w))
            .h_full()
            .children(bar(c.up, mid, 0.0, 2.0, half))
            .children(bar(c.down, mid, half - 1.0, 2.0, half + 1.0))
            .children(bar(c.left, 0.0, half - 1.0, mid + 2.0, 2.0))
            .children(bar(c.right, mid, half - 1.0, w - mid, 2.0))
            .children(dot)
    });
    div().flex_none().h_full().flex().children(cells)
}

impl Render for GitView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.tab != Tab::History {
            self.side = self.tab;
        }
        let body = self.render_body(window, cx);
        let fine = self.problem.is_none();
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .gap_1()
            .child(self.measure(cx))
            .when(fine, |d| d.child(self.render_head()))
            .when(fine, |d| d.child(self.render_tabs(cx)))
            .children(Ask::view(&self.ask))
            .child(self.listen(cx).child(body))
            .when(fine, |d| d.child(self.render_keys()))
    }
}
