//! lagit: o Git do latty. `git` conversa com o programa, `view` é a tela.

pub mod commits;
pub mod conflict;
pub mod git;
pub mod graph;
pub mod hunks;
pub mod review;
pub mod stash;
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
        KeyBinding::new("4", view::Stashes, Some("Git")),
        KeyBinding::new("5", view::Claude, Some("Git")),
        KeyBinding::new("v", view::Earlier, Some("Git")),
        KeyBinding::new("r", view::NextPlace, Some("Git")),
        KeyBinding::new("g", view::Save, Some("Git")),
        KeyBinding::new("t", view::Blocks, Some("Git")),
        KeyBinding::new("escape", view::Leave, Some("Git")),
        KeyBinding::new("e", view::TakeMine, Some("Git")),
        KeyBinding::new("o", view::TakeOther, Some("Git")),
        KeyBinding::new("j", view::TakeBoth, Some("Git")),
        KeyBinding::new("z", view::Restart, Some("Git")),
        KeyBinding::new("x", view::GiveUp, Some("Git")),
        KeyBinding::new("n", view::NewBranch, Some("Git")),
        KeyBinding::new("m", view::Merge, Some("Git")),
        KeyBinding::new("d", view::Delete, Some("Git")),
        KeyBinding::new("tab", view::NextTab, Some("Git")),
        KeyBinding::new("shift-tab", view::PrevTab, Some("Git")),
        KeyBinding::new("]", view::NextPage, Some("Git")),
        KeyBinding::new("[", view::PrevPage, Some("Git")),
        KeyBinding::new("/", view::Filter, Some("Git")),
        KeyBinding::new("f", view::Fetch, Some("Git")),
        KeyBinding::new("shift-c", view::CommitLong, Some("Git")),
        KeyBinding::new("shift-a", view::Amend, Some("Git")),
        KeyBinding::new("u", view::Undo, Some("Git")),
        KeyBinding::new("w", view::Reword, Some("Git")),
        KeyBinding::new("i", view::Revert, Some("Git")),
        KeyBinding::new("k", view::Pick, Some("Git")),
        KeyBinding::new("shift-t", view::NewTag, Some("Git")),
        KeyBinding::new("shift-p", view::PushTag, Some("Git")),
        KeyBinding::new("y", view::Copy, Some("Git")),
        KeyBinding::new("l", view::Web, Some("Git")),
        KeyBinding::new("enter", view::Open, Some("Git")),
    ]);
}
