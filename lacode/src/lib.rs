//! lacode: a parte de IDE do latty. Editor, explorador e busca de arquivos.

mod assist;
mod before;
mod changes;
pub mod editor;
mod edits;
pub mod explorer;
pub mod files;
mod hop;
pub mod lsp;
pub mod notebook;
pub mod reading;
pub mod run;
pub mod search;
mod servers;

use gpui::{App, KeyBinding};
use latty_base::Tip;

/// Os principais atalhos do explorador.
pub fn explorer_tips() -> Vec<Tip> {
    vec![
        Tip::run("Enter", "abrir", explorer::Open),
        Tip::run("t", "abrir um terminal aqui", explorer::Terminal),
        Tip::run("a", "criar", explorer::Create),
        Tip::run("r", "renomear", explorer::Rename),
        Tip::run("d", "mandar para a Lixeira", explorer::Delete),
        Tip::run("-", "subir uma pasta", explorer::GoUp),
        Tip::run("Shift C", "usar esta pasta como projeto", explorer::Enter),
        Tip::run(".", "mostrar ocultos", explorer::ToggleHidden),
        Tip::run("←", "fechar a pasta", explorer::Collapse),
    ]
}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", explorer::Up, Some("Explorer")),
        KeyBinding::new("down", explorer::Down, Some("Explorer")),
        KeyBinding::new("enter", explorer::Open, Some("Explorer")),
        KeyBinding::new("right", explorer::Open, Some("Explorer")),
        KeyBinding::new("left", explorer::Collapse, Some("Explorer")),
        KeyBinding::new("home", explorer::First, Some("Explorer")),
        KeyBinding::new("end", explorer::Last, Some("Explorer")),
        KeyBinding::new(".", explorer::ToggleHidden, Some("Explorer")),
        KeyBinding::new("shift-r", explorer::Reload, Some("Explorer")),
        KeyBinding::new("t", explorer::Terminal, Some("Explorer")),
        KeyBinding::new("a", explorer::Create, Some("Explorer")),
        KeyBinding::new("r", explorer::Rename, Some("Explorer")),
        KeyBinding::new("d", explorer::Delete, Some("Explorer")),
        KeyBinding::new("-", explorer::GoUp, Some("Explorer")),
        KeyBinding::new("shift-c", explorer::Enter, Some("Explorer")),
    ]);
}
