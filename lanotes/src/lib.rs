//! lanotes: as notas do latty. `notes` são os arquivos, `text` as tarefas, `view` é a tela.

pub mod notes;
pub mod text;
pub mod view;

pub use view::NotesView;

use std::path::PathBuf;

use gpui::{App, KeyBinding};
use latty_base::config;

/// A pasta das notas. O latty define ao abrir; nos testes, é uma do teste.
pub struct Folder(pub PathBuf);

impl gpui::Global for Folder {}

/// Chame depois dos atalhos do latty: dentro de uma nota, o Shift+Enter não roda código.
pub fn bind_keys(cx: &mut App) {
    let list = Some("Notes");
    // só no texto da nota, e não na busca dentro dela
    let text = Some("NoteText > Input && mode == editor");
    let find = Some("NoteFind > Input");
    let check: &'static str = format!("{}-d", config::get().tecla).leak();
    cx.bind_keys([
        KeyBinding::new("up", view::Up, list),
        KeyBinding::new("down", view::Down, list),
        KeyBinding::new("enter", view::Write, list),
        KeyBinding::new("n", view::New, list),
        KeyBinding::new("d", view::Delete, list),
        KeyBinding::new("/", view::Find, list),
        KeyBinding::new("escape", view::Leave, text),
        KeyBinding::new("enter", view::NewLine, text),
        KeyBinding::new("shift-enter", view::NewLine, text),
        KeyBinding::new(check, view::Check, text),
        KeyBinding::new("up", view::Up, find),
        KeyBinding::new("down", view::Down, find),
        KeyBinding::new("enter", view::Write, find),
        KeyBinding::new("escape", view::Leave, find),
    ]);
}
