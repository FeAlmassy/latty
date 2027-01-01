//! lagit: o Git do latty. `git` conversa com o programa, `view` é a tela.

pub mod git;
pub mod view;

pub use view::GitView;

use gpui::{App, KeyBinding};

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", view::Up, Some("Git")),
        KeyBinding::new("down", view::Down, Some("Git")),
        KeyBinding::new("shift-up", view::DiffUp, Some("Git")),
        KeyBinding::new("shift-down", view::DiffDown, Some("Git")),
        KeyBinding::new("pageup", view::DiffUp, Some("Git")),
        KeyBinding::new("pagedown", view::DiffDown, Some("Git")),
        KeyBinding::new("space", view::Toggle, Some("Git")),
        KeyBinding::new("a", view::ToggleAll, Some("Git")),
        KeyBinding::new("c", view::Commit, Some("Git")),
        KeyBinding::new("p", view::Push, Some("Git")),
        KeyBinding::new("b", view::Pull, Some("Git")),
        KeyBinding::new("left", view::PrevTab, Some("Git")),
        KeyBinding::new("right", view::NextTab, Some("Git")),
        KeyBinding::new("1", view::Changes, Some("Git")),
        KeyBinding::new("2", view::Branches, Some("Git")),
        KeyBinding::new("3", view::History, Some("Git")),
        KeyBinding::new("n", view::NewBranch, Some("Git")),
        KeyBinding::new("m", view::Merge, Some("Git")),
        KeyBinding::new("d", view::Delete, Some("Git")),
        KeyBinding::new("enter", view::Open, Some("Git")),
    ]);
}
