//! Segurar o Shift no editor: as letras da mão esquerda andam e mexem em linhas.
//! As maiúsculas ficam com o Caps Lock. Símbolos com Shift escrevem normalmente.

use gpui::{Action, Modifiers};
use gpui_base::actions::{SelectDown, SelectLeft, SelectRight, SelectUp};
use gpui_component::input::{
    CopyLineDown, DeleteLine, MoveDown, MoveEnd, MoveHome, MoveLeft, MoveLineDown, MoveLineUp,
    MoveRight, MoveToNextWord, MoveToPreviousWord, MoveUp, SelectNextOccurrence,
    SelectToNextWordEnd, SelectToPreviousWordStart,
};
use latty_base::config::{self, Walk};

pub enum Do {
    Act(Box<dyn Action>),
    /// Pular para um ponto da tela.
    Hop,
}

/// A tecla que, junto com o Shift, seleciona. No Linux o Alt já é dos tiles.
const SELECT: &str = if cfg!(target_os = "macos") {
    "Option"
} else {
    "Ctrl"
};

/// Com estes modificadores as letras andam? `Some(true)` se também selecionam.
pub fn on(m: &Modifiers) -> Option<bool> {
    let (select, other) = if cfg!(target_os = "macos") {
        (m.alt, m.control)
    } else {
        (m.control, m.alt)
    };
    (m.shift && !m.platform && !other).then_some(select)
}

/// O que a tecla faz com o Shift segurado.
pub fn find(key: &str, select: bool) -> Option<Do> {
    let c = &config::get().andar;
    let key = if key == "space" { "espaco" } else { key };
    let pick = |plain: Box<dyn Action>, selecting: Box<dyn Action>| {
        Some(Do::Act(if select { selecting } else { plain }))
    };
    let act = |a: Box<dyn Action>| Some(Do::Act(a));
    match key {
        // as setas dos lados valem como Q e E; selecionando, o editor já vai de palavra em palavra
        "left" if !select => act(Box::new(MoveToPreviousWord)),
        "right" if !select => act(Box::new(MoveToNextWord)),
        "up" if !select => act(Box::new(MoveHome)),
        "down" if !select => act(Box::new(MoveEnd)),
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
    let Walk {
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
    } = &config::get().andar;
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
    .map(|(k, what)| (format!("Shift {}", name(k)), what.to_string()))
    .into();
    all.push(("Shift ← →".into(), "palavra anterior / próxima".into()));
    all.push(("Shift ↑ ↓".into(), "começo / fim da linha".into()));
    all.push((format!("Shift {SELECT}"), "andando, seleciona".into()));
    all.push(("Caps Lock".into(), "letras maiúsculas".into()));
    all
}
