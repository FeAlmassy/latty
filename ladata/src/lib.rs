//! ladata: as tabelas do latty. `table` abre os arquivos, `query` filtra, ordena e resume,
//! `db` é a ligação com o motor, `value` e `formula` entendem números e datas, e `view` é a tela.

mod db;
mod formula;
mod query;
mod table;
mod value;
pub mod view;

pub use table::{is, is_text};
pub use view::DataView;

use gpui::{App, KeyBinding};

pub fn bind_keys(cx: &mut App) {
    let here = Some("Table");
    let copy = if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-shift-c"
    };
    cx.bind_keys([
        KeyBinding::new("up", view::Up, here),
        KeyBinding::new("down", view::Down, here),
        KeyBinding::new("left", view::Left, here),
        KeyBinding::new("right", view::Right, here),
        KeyBinding::new("pageup", view::PageUp, here),
        KeyBinding::new("pagedown", view::PageDown, here),
        KeyBinding::new("home", view::Top, here),
        KeyBinding::new("end", view::Bottom, here),
        KeyBinding::new("shift-left", view::First, here),
        KeyBinding::new("shift-right", view::Last, here),
        KeyBinding::new("/", view::FilterBy, here),
        KeyBinding::new("space", view::Same, here),
        KeyBinding::new("escape", view::Leave, here),
        KeyBinding::new("o", view::Order, here),
        KeyBinding::new("g", view::Chart, here),
        KeyBinding::new("enter", view::Record, here),
        KeyBinding::new("t", view::AsText, here),
        KeyBinding::new("a", view::NextSheet, here),
        KeyBinding::new(copy, view::Copy, here),
    ]);
}
