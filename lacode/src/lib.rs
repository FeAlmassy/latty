//! Lide: a parte de IDE do tpp. Editor, explorador e busca de arquivos.

pub mod editor;
pub mod explorer;
pub mod files;

use gpui::{App, KeyBinding};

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
        KeyBinding::new("a", explorer::Create, Some("Explorer")),
        KeyBinding::new("r", explorer::Rename, Some("Explorer")),
        KeyBinding::new("d", explorer::Delete, Some("Explorer")),
        KeyBinding::new("-", explorer::GoUp, Some("Explorer")),
        KeyBinding::new("shift-c", explorer::Enter, Some("Explorer")),
    ]);
}
