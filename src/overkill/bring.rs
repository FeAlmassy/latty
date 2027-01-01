//! As cópias do projeto: abrir um agente na dele, e trazer o trabalho de volta.

use super::*;
use crate::copies::Place;

/// Quantos nomes de arquivos cabem na confirmação.
const FILES: usize = 10;

/// O que se sabe do trabalho de uma cópia.
pub(super) enum Work {
    Looking,
    Found(Vec<String>),
    Bringing,
}

impl Overkill {
    /// Os agentes do menu, cada um numa cópia. Copiar pode demorar: é feito em segundo plano.
    pub(super) fn add_with_copies(
        &mut self,
        agents: Vec<Agent>,
        first: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if std::mem::replace(&mut self.copying, true) {
            return;
        }
        self.notice = Some("Copiando o projeto…".into());
        let root = self.root.clone();
        let copy = cx.background_executor().spawn(async move {
            let open = |a: Agent| (a, copies::open(&root, a.slug()));
            agents.into_iter().map(open).collect::<Vec<_>>()
        });
        cx.spawn_in(window, async move |this, cx| {
            let made = copy.await;
            this.update_in(cx, |this, window, cx| {
                this.copying = false;
                this.notice = None;
                let mut last = None;
                for (agent, twin) in made {
                    match twin {
                        Ok(twin) => last = this.add(agent, Some(twin), window, cx).or(last),
                        // sem a cópia ele não abre: mexeria no projeto sem a pessoa saber
                        Err(e) => {
                            let text = format!("Não abri o {}: {e}", agent.name());
                            this.notice = Some(text.into());
                        }
                    }
                }
                if first {
                    this.started(window, cx);
                } else if let Some(id) = last {
                    this.focused = Some(id);
                    this.follow();
                    this.sync(window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Mostra o que vai vir da cópia do agente em uso, e espera o Enter.
    pub(super) fn ask_bring(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(node) = self.main_node() else {
            return;
        };
        let (id, name) = (node.id, node.name());
        let Some(place) = node.twin.as_ref().map(|t| t.0.clone()) else {
            let text = format!("O {name} já trabalha no próprio projeto: não há o que trazer");
            self.notice = Some(text.into());
            return cx.notify();
        };
        let looking = place.clone();
        let look = cx
            .background_executor()
            .spawn(async move { looking.work() });
        self.open_panel(
            Panel::Bring {
                id,
                work: Work::Looking,
            },
            window,
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let found = look.await;
            this.update_in(cx, |this, window, cx| {
                let asked = matches!(this.panel, Some(Panel::Bring { id: now, .. }) if now == id);
                if !asked {
                    return;
                }
                match found {
                    Ok(files) if files.is_empty() => {
                        this.notice = Some(format!("O {name} ainda não mudou nada").into());
                        this.sync(window, cx);
                    }
                    Ok(files) => {
                        let work = Work::Found(files);
                        this.panel = Some(Panel::Bring { id, work });
                    }
                    Err(e) => {
                        this.notice = Some(e.into());
                        this.sync(window, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn bring_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Bring { id, work }) = &self.panel else {
            return;
        };
        let id = *id;
        if key != "enter" || !matches!(work, Work::Found(_)) {
            return;
        }
        let Some(node) = self.node(id) else {
            return self.sync(window, cx);
        };
        let (Some(twin), name) = (&node.twin, node.name()) else {
            return;
        };
        let place: Place = twin.0.clone();
        self.panel = Some(Panel::Bring {
            id,
            work: Work::Bringing,
        });
        let bring = cx.background_executor().spawn(async move {
            let done = place.bring(&name);
            let stuck = done.is_err() && place.half_way();
            (done, stuck, place.project)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (done, stuck, project) = bring.await;
            this.update_in(cx, |this, window, cx| {
                this.notice = Some(match done {
                    Ok(text) => text.into(),
                    Err(_) if stuck => this.resolve(&project),
                    Err(e) => e.into(),
                });
                if matches!(this.panel, Some(Panel::Bring { .. })) {
                    this.sync(window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Os dois mexeram no mesmo lugar: quem escolhe é a pessoa, na tela do lagit.
    fn resolve(&self, project: &Path) -> SharedString {
        #[cfg(not(test))]
        if let Err(e) = remote::launch(&[remote::NEW_GIT.into()], project) {
            return format!("Conflito, e não consegui abrir o Git: {e}").into();
        }
        #[cfg(test)]
        let _ = project;
        "Os dois mexeram no mesmo lugar: escolha na janela do Git que abriu".into()
    }

    pub(super) fn render_bring_panel(&self, id: u64, work: &Work) -> AnyElement {
        let p = theme::palette();
        let Some(node) = self.node(id) else {
            return div().into_any_element();
        };
        let panel = self.panel_box(format!(
            "Trazer o trabalho do {} para o projeto",
            node.name()
        ));
        let files = match work {
            Work::Looking => return panel.child("Olhando…").into_any_element(),
            Work::Bringing => return panel.child("Trazendo…").into_any_element(),
            Work::Found(files) => files,
        };
        let busy = self.watches.get(&id).is_some_and(|w| w.turn.busy);
        let more = files.len().saturating_sub(FILES);
        let names = files.iter().take(FILES).map(|f| {
            div()
                .w_full()
                .truncate()
                .text_color(theme::c(p.subtext))
                .child(f.clone())
        });
        panel
            .child(match files.len() {
                1 => "1 arquivo mudou:".to_string(),
                n => format!("{n} arquivos mudaram:"),
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .text_size(px(13.0))
                    .children(names)
                    .when(more > 0, |d| d.child(format!("… e mais {more}"))),
            )
            .when(busy, |d| {
                let text = "Ele ainda está trabalhando: pode vir pela metade";
                d.child(div().text_color(theme::c(p.peach)).child(text))
            })
            .child(Self::small("Enter traz · Esc desiste".into()))
            .into_any_element()
    }
}
