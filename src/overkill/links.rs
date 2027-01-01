//! As ligações entre agentes: quando um termina, a resposta dele chega escrita no outro.

use std::{sync::Arc, time::Duration};

use super::*;
use crate::board::Wire;

/// Quantas vezes uma ligação aperta o Enter sozinha, antes de devolver para a pessoa.
pub(super) const ALONE: u8 = 5;
/// Entre colar e apertar o Enter: juntos, o programa acharia que o Enter faz parte do texto.
const BEFORE_ENTER: Duration = Duration::from_millis(400);
/// Depois de um Enter sozinho, o agente leva um instante para mostrar que está trabalhando.
const SETTLE: Duration = Duration::from_secs(3);

pub(super) struct Link {
    pub from: u64,
    pub to: u64,
    /// Quantos Enters ainda aperta sozinha. 0: quem aperta é a pessoa.
    pub alone: u8,
    /// A resposta que espera o outro ficar livre. Só a mais nova.
    pub waiting: Option<Arc<str>>,
}

/// O que um agente pode fazer com a resposta do outro, na ordem do painel.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Mode {
    Off,
    Typed,
    Alone,
}

const MODES: [Mode; 3] = [Mode::Off, Mode::Typed, Mode::Alone];

impl Overkill {
    /// Este conta quando termina? O GPT e o terminal comum, não.
    fn tells(&self, node: &Node) -> bool {
        node.helper().is_some() || self.watches.contains_key(&node.id)
    }

    fn targets(&self, from: u64) -> Vec<&Node> {
        // quem chamou um subagente já recebe a resposta dele
        let owner = self.node(from).and_then(Node::helper).map(|h| h.owner);
        let all = self.nodes.iter().filter(|n| Some(n.id) != owner);
        all.filter(|n| n.id != from && n.terminal().is_some() && n.agent != Agent::Shell)
            .collect()
    }

    fn mode(&self, from: u64, to: u64) -> Mode {
        match self.links.iter().find(|l| l.from == from && l.to == to) {
            None => Mode::Off,
            Some(l) if l.alone > 0 => Mode::Alone,
            Some(_) => Mode::Typed,
        }
    }

    pub(super) fn set_link(
        &mut self,
        from: u64,
        to: u64,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = self.links.iter().position(|l| l.from == from && l.to == to);
        let alone = if mode == Mode::Alone { ALONE } else { 0 };
        match (at, mode) {
            (Some(at), Mode::Off) => drop(self.links.remove(at)),
            (Some(at), _) => self.links[at].alone = alone,
            (None, Mode::Off) => {}
            (None, _) => {
                // um subagente que já terminou não vai terminar de novo
                let done = self.node(from).and_then(Node::helper);
                let done = done.filter(|h| h.seen.done);
                let waiting = done.and_then(|h| h.seen.answer()).map(Arc::from);
                self.links.push(Link {
                    from,
                    to,
                    alone,
                    waiting,
                });
                self.deliver(false, window, cx);
            }
        }
        cx.notify();
    }

    /// Os que fecharam levam as ligações deles.
    pub(super) fn cut_loose(&mut self) {
        let has = |id| self.nodes.iter().any(|n| n.id == id);
        self.links.retain(|l| has(l.from) && has(l.to));
    }

    /// Chegou uma resposta final: vai para quem estiver ligado a ele.
    pub(super) fn answered(&mut self, from: u64, text: Arc<str>) {
        for link in self.links.iter_mut().filter(|l| l.from == from) {
            link.waiting = Some(text.clone());
        }
    }

    /// Dá para escrever neste agora? No meio do trabalho, o texto poderia cair numa pergunta de
    /// permissão.
    fn free(&self, node: &Node) -> bool {
        let turn = self.watches.get(&node.id).map(|w| &w.turn);
        !node.failed
            && turn.is_none_or(|t| t.open && !t.busy)
            && node.alone_at.is_none_or(|t| t.elapsed() > SETTLE)
    }

    /// Escreve as respostas que esperam. `now`: mesmo com o outro trabalhando, porque a pessoa
    /// pediu.
    pub(super) fn deliver(&mut self, now: bool, window: &mut Window, cx: &mut Context<Self>) {
        for i in 0..self.links.len() {
            let (from, to) = (self.links[i].from, self.links[i].to);
            let (Some(text), Some(node)) = (self.links[i].waiting.clone(), self.node(to)) else {
                continue;
            };
            let Some(terminal) = node.terminal().cloned() else {
                continue;
            };
            // sem a colagem protegida, cada linha do texto seria um Enter
            let ready = terminal.read(cx).takes_paste() && (now || self.free(node));
            if !ready {
                continue;
            }
            let name = self.full_name(from);
            self.links[i].waiting = None;
            let (draft, enters) = terminal.update(cx, |t, cx| {
                let draft = t.draft();
                let before = if draft { "\n\n" } else { "" };
                t.paste_text(&format!("{before}O {name} respondeu:\n\n{text}"), cx);
                (draft, t.enters())
            });
            // com algo já escrito ali, o Enter é sempre da pessoa
            let alone = self.links[i].alone > 0 && !draft;
            if alone {
                self.links[i].alone -= 1;
                if self.links[i].alone == 0 {
                    let text = format!("{name}: já foram {ALONE} sozinho. Agora o Enter é seu");
                    self.notice = Some(text.into());
                }
                let terminal = terminal.downgrade();
                cx.spawn(async move |_, cx| {
                    cx.background_executor().timer(BEFORE_ENTER).await;
                    terminal.update(cx, |t, cx| t.press_enter(cx)).ok();
                })
                .detach();
            }
            if let Some(node) = self.nodes.iter_mut().find(|n| n.id == to) {
                node.alone_at = alone.then(Instant::now);
                node.got = (!alone).then_some((name, enters));
            }
            if !alone {
                self.bell(to, window, cx);
            }
            cx.notify();
        }
    }

    /// O nome, dizendo também de quem é, se for um subagente.
    fn full_name(&self, id: u64) -> String {
        let Some(node) = self.node(id) else {
            return "outro agente".into();
        };
        let owner = node.helper().and_then(|h| self.node(h.owner));
        match owner {
            Some(owner) => format!("subagente \"{}\" do {}", node.name(), owner.name()),
            None => node.name(),
        }
    }

    /// Manda agora a última resposta do que está em uso.
    pub(super) fn send_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(node) = self.current() else {
            return;
        };
        let id = node.id;
        let text: Option<Arc<str>> = match node.helper() {
            Some(h) => h.seen.answer().map(Arc::from),
            None => self.watches.get(&id).and_then(|w| w.turn.answer.clone()),
        };
        if !self.links.iter().any(|l| l.from == id) {
            return self.open_links(id, window, cx);
        }
        self.notice = match text {
            Some(text) => {
                self.answered(id, text);
                self.deliver(true, window, cx);
                None
            }
            None => Some(format!("O {} ainda não respondeu nada", self.full_name(id)).into()),
        };
        cx.notify();
    }

    // ----------------------------------------------------------- painel

    pub(super) fn open_links(&mut self, from: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(node) = self.node(from) else {
            return;
        };
        let why = if !self.tells(node) {
            Some("Só o Claude e o Gemini avisam quando terminam")
        } else if self.targets(from).is_empty() {
            Some("Não há outro agente para ligar")
        } else {
            None
        };
        if let Some(why) = why {
            self.notice = Some(why.into());
            return cx.notify();
        }
        self.open_panel(
            Panel::Links {
                from,
                row: 0,
                touched: false,
            },
            window,
            cx,
        );
    }

    pub(super) fn links_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Links { from, row, touched }) = self.panel else {
            return;
        };
        let targets: Vec<_> = self.targets(from).iter().map(|n| n.id).collect();
        let n = targets.len();
        let Some(to) = targets.get(row).copied() else {
            return self.sync(window, cx);
        };
        let put = |row, touched| Some(Panel::Links { from, row, touched });
        match key {
            "up" => self.panel = put((row + n - 1) % n, touched),
            "down" | "tab" => self.panel = put((row + 1) % n, touched),
            "left" | "right" | "space" => {
                self.turn_mode(from, to, key != "left", window, cx);
                self.panel = put(row, true);
            }
            "enter" => {
                // abrir e apertar Enter já liga
                if !touched && self.mode(from, to) == Mode::Off {
                    self.set_link(from, to, Mode::Typed, window, cx);
                }
                self.sync(window, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    fn turn_mode(
        &mut self,
        from: u64,
        to: u64,
        next: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = self.mode(from, to);
        let at = MODES.iter().position(|m| *m == now).unwrap_or(0);
        let n = MODES.len();
        let at = if next { at + 1 } else { at + n - 1 } % n;
        self.set_link(from, to, MODES[at], window, cx);
    }

    pub(super) fn render_links_panel(
        &self,
        from: u64,
        row: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::palette();
        let rows = self.targets(from).into_iter().enumerate().map(|(i, n)| {
            let (to, mode) = (n.id, self.mode(from, n.id));
            let (text, color) = match mode {
                Mode::Off => ("não mandar".to_string(), p.overlay0),
                Mode::Typed => ("eu aperto Enter".to_string(), p.green),
                Mode::Alone => {
                    let link = self.links.iter().find(|l| l.from == from && l.to == to);
                    let left = link.map_or(0, |l| l.alone);
                    (format!("sozinho, até {left} vezes"), p.peach)
                }
            };
            div()
                .id(("ligar", to as usize))
                .h(px(36.0))
                .px_3()
                .flex()
                .items_center()
                .gap_3()
                .cursor_pointer()
                .rounded(theme::small_radius())
                .when(i == row, |d| d.bg(theme::c(p.surface1)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.turn_mode(from, to, true, window, cx);
                        this.panel = Some(Panel::Links {
                            from,
                            row: i,
                            touched: true,
                        });
                    }),
                )
                .child(
                    div()
                        .text_color(theme::c(n.agent.color()))
                        .child(n.agent.icon()),
                )
                .child(div().flex_1().child(n.name()))
                .child(
                    div()
                        .text_color(theme::c(color))
                        .child(format!("\u{2039} {text} \u{203a}")),
                )
        });
        let rows: Vec<_> = rows.collect();
        self.panel_box(format!("Quando o {} terminar", self.full_name(from)))
            .child(div().flex().flex_col().gap_1().children(rows))
            .child(Self::small(
                "↑↓ escolhe · ←→ muda · Enter liga e fecha".into(),
            ))
            .into_any_element()
    }

    // ---------------------------------------------------------- desenho

    /// O botão do título: um clique abre o painel, e arrastando até outro terminal, liga.
    pub(super) fn render_port(
        &self,
        node: &Node,
        zoom: f32,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let id = node.id;
        self.tells(node).then(|| {
            div()
                .id(("elo", id as usize))
                .debug_selector(move || format!("elo-{id}"))
                .flex_none()
                .px(px(6.0 * zoom))
                .cursor(CursorStyle::Crosshair)
                .child("\u{f0c1}")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.drag = Some(Drag::Link(id, e.position));
                        cx.notify();
                    }),
                )
        })
    }

    /// Soltou a linha que puxava: em cima de outro agente, liga; no mesmo lugar, foi um clique.
    pub(super) fn drop_link(
        &mut self,
        from: u64,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let camera = self.camera.now();
        let (x, y) = Self::on_map(at);
        let under = |n: &&Node| {
            let r = camera.show(&n.place, self.view);
            x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
        };
        let hit: Vec<_> = self.nodes.iter().filter(under).map(|n| n.id).collect();
        // o que está em uso fica por cima; é o de onde a linha saiu
        if hit.contains(&from) {
            return self.open_links(from, window, cx);
        }
        let targets: Vec<_> = self.targets(from).iter().map(|n| n.id).collect();
        let Some(to) = hit.into_iter().rev().find(|id| targets.contains(id)) else {
            return;
        };
        if self.mode(from, to) == Mode::Off {
            self.set_link(from, to, Mode::Typed, window, cx);
        }
    }

    fn wires(&self) -> Vec<(&Link, Wire, u32)> {
        let all = self.links.iter().filter_map(|l| {
            let (from, to) = (self.node(l.from)?, self.node(l.to)?);
            let back = self.links.iter().any(|o| o.from == l.to && o.to == l.from);
            let curve = board::wire(&from.place, &to.place, back && l.from > l.to);
            Some((l, curve, from.agent.color()))
        });
        all.collect()
    }

    /// As linhas das ligações, com uma ponta de flecha, por baixo dos terminais.
    pub(super) fn render_wires(&self, camera: Camera) -> impl IntoElement + use<> {
        let view = self.view;
        let wires: Vec<_> = self
            .wires()
            .into_iter()
            .map(|(_, curve, color)| (curve.map(|at| camera.spot(at, view)), theme::c(color)))
            .collect();
        canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, _, window, _| {
                for (curve, color) in wires {
                    Self::paint_wire(bounds.origin, curve, color, camera.zoom, window);
                }
            },
        )
        .absolute()
        .inset_0()
    }

    fn paint_wire(
        origin: Point<Pixels>,
        curve: Wire,
        color: gpui::Hsla,
        zoom: f32,
        window: &mut Window,
    ) {
        let at = |(x, y): (f32, f32)| origin + point(px(x), px(y));
        let [a, b, c, d] = curve;
        let mut path = PathBuilder::stroke(px((3.0 * zoom).max(1.5)));
        path.move_to(at(a));
        path.cubic_bezier_to(at(d), at(b), at(c));
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
        // a flecha aponta para onde a linha chega
        let (dx, dy) = (d.0 - c.0, d.1 - c.1);
        let long = dx.hypot(dy).max(0.01);
        let size = (14.0 * zoom).max(6.0);
        let (ux, uy) = (dx / long * size, dy / long * size);
        let back = (d.0 - ux, d.1 - uy);
        let mut tip = PathBuilder::fill();
        tip.move_to(at(d));
        tip.line_to(at((back.0 - uy * 0.5, back.1 + ux * 0.5)));
        tip.line_to(at((back.0 + uy * 0.5, back.1 - ux * 0.5)));
        tip.close();
        if let Ok(tip) = tip.build() {
            window.paint_path(tip, color);
        }
    }

    /// No meio de cada linha, quem aperta o Enter nela. Um clique abre o painel.
    pub(super) fn render_tags(&self, camera: Camera, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = theme::palette();
        let tags = self
            .wires()
            .into_iter()
            .enumerate()
            .map(|(i, (l, curve, color))| {
                let (x, y) = camera.spot(board::middle(&curve), self.view);
                let from = l.from;
                let (text, color) = match (&l.waiting, l.alone) {
                    // há uma resposta esperando o outro ficar livre
                    (Some(_), _) => ("\u{f252}".to_string(), p.peach),
                    (None, 0) => ("\u{21b5}".to_string(), color),
                    (None, n) => (format!("\u{f021} {n}"), color),
                };
                let size = (26.0 * camera.zoom).clamp(16.0, 30.0);
                let wide = if l.alone > 0 { size * 1.9 } else { size };
                div()
                    .id(("etiqueta", i))
                    .debug_selector(move || format!("etiqueta-{i}"))
                    .absolute()
                    .left(px(x - wide / 2.0))
                    .top(px(y - size / 2.0))
                    .w(px(wide))
                    .h(px(size))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .rounded_full()
                    .border_1()
                    .border_color(theme::c(color))
                    .bg(theme::c(p.base))
                    .text_size(px(size * 0.55))
                    .text_color(theme::c(color))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.open_links(from, window, cx);
                        }),
                    )
                    .child(text)
                    .into_any_element()
            });
        tags.collect()
    }

    /// A linha que a pessoa está puxando agora, por cima de tudo.
    pub(super) fn render_pulled(&self, camera: Camera) -> Option<impl IntoElement + use<>> {
        let Some(Drag::Link(id, at)) = self.drag else {
            return None;
        };
        let node = self.node(id)?;
        let (x, y) = Self::on_map(at);
        let from = camera.show(&node.place, self.view);
        let inside = x >= from.x && x < from.x + from.w && y >= from.y && y < from.y + from.h;
        let to = Rect {
            x,
            y,
            w: 0.0,
            h: 0.0,
        };
        let curve = board::link(&from, &to);
        let (color, zoom) = (theme::c(node.agent.color()), camera.zoom);
        (!inside).then(|| {
            canvas(
                |_, _, _| (),
                move |bounds: Bounds<Pixels>, _, window, _| {
                    Self::paint_wire(bounds.origin, curve, color, zoom, window);
                },
            )
            .absolute()
            .inset_0()
        })
    }
}
