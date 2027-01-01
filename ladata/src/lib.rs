//! ladata: as tabelas do latty. `table` abre os arquivos, `query` filtra, ordena e resume,
//! `db` é a ligação com o motor, `sql` roda os comandos escritos pela pessoa, `value` e `formula` entendem números e datas, `view` é a tela
//! da tabela e `console` a do SQL.

pub mod console;
mod db;
mod formula;
mod query;
pub mod sql;
mod table;
mod value;
pub mod view;

pub use console::SqlView;
pub use table::{is, is_bank, is_text};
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
        KeyBinding::new("s", view::Sql, here),
        KeyBinding::new(copy, view::Copy, here),
    ]);
}

/// Os do SQL. Precisa vir depois dos do editor de código, que usa as mesmas teclas.
pub fn bind_sql_keys(cx: &mut App) {
    for here in ["Sql", "Sql > Input && mode == editor"] {
        let here = Some(here);
        cx.bind_keys([
            KeyBinding::new("f5", console::Run, here),
            KeyBinding::new("shift-enter", console::Run, here),
            KeyBinding::new("shift-f5", console::RunAll, here),
            KeyBinding::new("f2", console::Banks, here),
            KeyBinding::new("f3", console::Tables, here),
            KeyBinding::new("f4", console::Examples, here),
            KeyBinding::new("f6", console::Export, here),
            KeyBinding::new("f9", console::Unlock, here),
        ]);
    }
    let editor = Some("Sql > Input && mode == editor");
    cx.bind_keys([KeyBinding::new("escape", console::ToResult, editor)]);
}
