//! Segurar o Caps Lock no editor: as teclas da mão esquerda andam e mexem em
//! linhas. No Mac do usuário o Caps já chega como Esc, então vale para os dois.

use gpui::Action;
use gpui_base::actions::{SelectDown, SelectLeft, SelectRight, SelectUp};
use gpui_component::input::{
    CopyLineDown, DeleteLine, MoveDown, MoveLeft, MoveLineDown, MoveLineUp, MoveRight,
    MoveToNextWord, MoveToPreviousWord, MoveUp, SelectNextOccurrence, SelectToNextWordEnd,
    SelectToPreviousWordStart,
};
use tpp_base::config::{self, Caps};

pub enum Do {
    Act(Box<dyn Action>),
    /// Pular para um ponto da tela.
    Hop,
}

/// O que a tecla faz com o Caps segurado.
pub fn find(key: &str, shift: bool) -> Option<Do> {
    let c = &config::get().caps;
    let key = if key == "space" { "espaco" } else { key };
    let pick = |plain: Box<dyn Action>, select: Box<dyn Action>| {
        Some(Do::Act(if shift { select } else { plain }))
    };
    let act = |a: Box<dyn Action>| Some(Do::Act(a));
    match key {
        k if k == c.cima => pick(Box::new(MoveUp), Box::new(SelectUp)),
        k if k == c.baixo => pick(Box::new(MoveDown), Box::new(SelectDown)),
        k if k == c.esquerda => pick(Box::new(MoveLeft), Box::new(SelectLeft)),
        k if k == c.direita => pick(Box::new(MoveRight), Box::new(SelectRight)),
        k if k == c.palavra_anterior => pick(
            Box::new(MoveToPreviousWord),
            Box::new(SelectToPreviousWordStart),
        ),
        k if k == c.proxima_palavra => {
            pick(Box::new(MoveToNextWord), Box::new(SelectToNextWordEnd))
        }
        k if k == c.linha_cima => act(Box::new(MoveLineUp)),
        k if k == c.linha_baixo => act(Box::new(MoveLineDown)),
        k if k == c.duplicar => act(Box::new(CopyLineDown)),
        k if k == c.apagar => act(Box::new(DeleteLine)),
        k if k == c.proximo_igual => act(Box::new(SelectNextOccurrence)),
        k if k == c.pular => Some(Do::Hop),
        _ => None,
    }
}

/// Para o menu de atalhos.
pub fn list() -> Vec<(String, String)> {
    let Caps {
        cima,
        baixo,
        esquerda,
        direita,
        palavra_anterior,
        proxima_palavra,
        linha_cima,
        linha_baixo,
        duplicar,
        apagar,
        proximo_igual,
        pular,
    } = &config::get().caps;
    let name = |k: &str| {
        if k == "espaco" {
            "espaço".to_string()
        } else {
            k.to_uppercase()
        }
    };
    let mut all: Vec<_> = [
        (cima, "subir"),
        (baixo, "descer"),
        (esquerda, "letra anterior"),
        (direita, "próxima letra"),
        (palavra_anterior, "palavra anterior"),
        (proxima_palavra, "próxima palavra"),
        (linha_cima, "mover a linha para cima"),
        (linha_baixo, "mover a linha para baixo"),
        (duplicar, "duplicar a linha"),
        (apagar, "apagar a linha"),
        (proximo_igual, "selecionar o próximo igual"),
        (pular, "pular para um ponto da tela"),
    ]
    .map(|(k, what)| (format!("Caps {}", name(k)), what.to_string()))
    .into();
    all.push(("Caps Shift".into(), "andando, seleciona".into()));
    all.push(("Caps (toque)".into(), "Esc".into()));
    all
}
