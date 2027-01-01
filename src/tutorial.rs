//! O tutorial: um cartão embaixo dos tiles pede um atalho por vez, e avança quando a
//! pessoa o usa na janela de verdade.

use gpui::{AnyElement, FontWeight, IntoElement, div, prelude::*, px};
use latty_base::theme;

use crate::strip::TileId;

pub const HEIGHT: f32 = 112.0;

/// O que está aberto por cima dos tiles, para os passos que abrem e fecham algo.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Above {
    #[default]
    Nothing,
    Files,
    Help,
    Other,
}

/// A janela num instante. Comparar dois diz o que a pessoa fez.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Seen {
    pub columns: Vec<Vec<TileId>>,
    pub widths: Vec<f32>,
    pub focus: Option<TileId>,
    pub zoomed: bool,
    pub explorer: Option<TileId>,
    pub git: Option<TileId>,
    pub above: Above,
}

impl Seen {
    fn tiles(&self) -> usize {
        self.columns.iter().map(Vec::len).sum()
    }

    fn sorted(&self) -> Vec<TileId> {
        let mut all = self.columns.concat();
        all.sort();
        all
    }

    fn on(&self, tile: Option<TileId>) -> bool {
        tile.is_some() && self.focus == tile
    }
}

enum Done {
    /// Mudou de um jeito entre o começo do passo e agora.
    Change(fn(&Seen, &Seen) -> bool),
    /// Entrou nisto e depois saiu.
    Visit(fn(&Seen) -> bool),
    /// Só para ler: acaba com a tecla de avançar.
    Read,
}

struct Step {
    /// Sem a tecla principal, no formato dos outros menus.
    key: &'static str,
    title: &'static str,
    about: &'static str,
    done: Done,
}

const STEPS: [Step; 12] = [
    Step {
        key: "Enter",
        title: "Abra um terminal ao lado",
        about: "Cada quadro da janela é um tile. Eles ficam lado a lado e se arrumam sozinhos: nenhum cobre o outro.",
        done: Done::Change(|a, b| b.columns.len() > a.columns.len()),
    },
    Step {
        key: "← →",
        title: "Passe para o outro tile",
        about: "As setas levam o teclado de um tile para o outro. O que está em uso tem a borda colorida.",
        done: Done::Change(|a, b| a.columns == b.columns && a.focus != b.focus),
    },
    Step {
        key: "Shift ← →",
        title: "Troque o tile de lugar",
        about: "Com o Shift junto, as setas carregam o tile em vez de só passar para o outro.",
        done: Done::Change(|a, b| a.columns != b.columns && a.sorted() == b.sorted()),
    },
    Step {
        key: "Shift Enter",
        title: "Abra um terminal embaixo",
        about: "Uma coluna pode ter vários tiles, um em cima do outro. Nela, ↑ e ↓ passam de um para o outro.",
        done: Done::Change(|a, b| b.tiles() > a.tiles() && b.columns.len() == a.columns.len()),
    },
    Step {
        key: "= ou -",
        title: "Mude a largura",
        about: "O = aumenta e o - diminui o tile em uso. O 0 volta às larguras padrão.",
        done: Done::Change(|a, b| a.columns == b.columns && a.widths != b.widths),
    },
    Step {
        key: "F",
        title: "Ponha em tela cheia, e volte",
        about: "Uma vez, o tile ocupa a janela toda. De novo, tudo volta ao lugar.",
        done: Done::Visit(|s| s.zoomed),
    },
    Step {
        key: "W",
        title: "Feche um tile",
        about: "Os outros ocupam o espaço. Se houver um arquivo não salvo, o latty pergunta antes.",
        done: Done::Change(|a, b| b.tiles() < a.tiles()),
    },
    Step {
        key: "E",
        title: "Abra o explorador de arquivos",
        about: "Setas andam e Enter abre o arquivo. O mesmo atalho mostra, leva o teclado até ele e esconde.",
        done: Done::Change(|a, b| b.on(b.explorer) && !a.on(a.explorer)),
    },
    Step {
        key: "P",
        title: "Busque um arquivo pelo nome, e feche com Esc",
        about: "Bastam alguns pedaços do nome. Para buscar um texto dentro dos arquivos, é com o T.",
        done: Done::Visit(|s| s.above == Above::Files),
    },
    Step {
        key: "G",
        title: "Abra o Git",
        about: "Mostra o que mudou no projeto. É igual ao explorador: o mesmo atalho mostra e esconde.",
        done: Done::Change(|a, b| b.on(b.git) && !a.on(a.git)),
    },
    Step {
        key: "K",
        title: "Veja todos os atalhos, e feche com Esc",
        about: "Não precisa decorar nada: aqui há uma aba para cada parte do latty.",
        done: Done::Visit(|s| s.above == Above::Help),
    },
    Step {
        key: "Shift P",
        title: "Pronto, você já sabe o principal!",
        about: "Esqueceu um atalho? Este abre a lista de tudo que o latty faz: escreva o que quer. O tutorial também está lá.",
        done: Done::Read,
    },
];

pub struct Tutorial {
    at: usize,
    /// Como a janela estava no começo do passo.
    before: Seen,
    visited: bool,
}

impl Tutorial {
    pub fn new(now: Seen) -> Self {
        Self {
            at: 0,
            before: now,
            visited: false,
        }
    }

    /// Confere se a pessoa fez o que o passo pede. Devolve se avançou.
    pub fn look(&mut self, now: &Seen) -> bool {
        let done = match STEPS[self.at].done {
            Done::Change(what) => what(&self.before, now),
            Done::Visit(what) => {
                let inside = what(now);
                let left = self.visited && !inside;
                self.visited |= inside;
                left
            }
            Done::Read => false,
        };
        done && self.next(now.clone())
    }

    /// Vai para o próximo passo. Devolve `false` se acabou.
    pub fn next(&mut self, now: Seen) -> bool {
        if self.at + 1 == STEPS.len() {
            return false;
        }
        *self = Self {
            at: self.at + 1,
            ..Self::new(now)
        };
        true
    }

    #[cfg(test)]
    pub fn at(&self) -> usize {
        self.at
    }

    /// O cartão. `key` põe a tecla principal na frente; `buttons` são o pular e o sair.
    pub fn render(&self, key: impl Fn(&str) -> String, buttons: Vec<AnyElement>) -> AnyElement {
        let p = theme::palette();
        let step = &STEPS[self.at];
        let dots = (0..STEPS.len()).map(|i| {
            div()
                .size(px(6.0))
                .rounded_full()
                .bg(theme::c(if i <= self.at { p.mauve } else { p.surface1 }))
        });
        let line = || div().flex().flex_none().items_center().gap_3();
        div()
            .debug_selector(|| "tutorial".into())
            .h(px(HEIGHT - 8.0))
            .mt(px(8.0))
            .mx(px(8.0))
            .flex_none()
            .px_4()
            .py_2()
            .flex()
            .flex_col()
            .justify_between()
            .overflow_hidden()
            .rounded(theme::radius())
            .border_1()
            .border_color(theme::c(p.mauve))
            .bg(theme::c(p.mantle))
            .child(
                line()
                    .child(
                        div()
                            .flex_none()
                            .px_2()
                            .rounded(theme::small_radius())
                            .bg(theme::c(p.mauve))
                            .text_color(theme::c(p.on_accent))
                            .font_weight(FontWeight::BOLD)
                            .child(key(step.key)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .child(step.title),
                    ),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .line_height(px(17.0))
                    .line_clamp(2)
                    .text_color(theme::c(p.subtext))
                    .child(step.about),
            )
            .child(
                line()
                    .text_size(px(12.0))
                    .child(div().flex().flex_1().min_w_0().gap_1().children(dots))
                    .children(buttons),
            )
            .into_any_element()
    }

    pub fn last(&self) -> bool {
        self.at + 1 == STEPS.len()
    }
}
