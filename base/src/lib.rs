//! O que o tpp, a Lide e o lagit dividem.

pub mod ask;
pub mod config;
pub mod fuzzy;
pub mod picker;
pub mod theme;

use std::path::PathBuf;

/// Pedido para abrir um arquivo, de preferência numa linha (a partir de 1).
pub struct OpenFile(pub PathBuf, pub Option<u32>);

pub fn bind_keys(cx: &mut gpui::App) {
    use gpui::KeyBinding;
    let list = Some("Picker > Input");
    cx.bind_keys([
        KeyBinding::new("escape", ask::Cancel, Some("Ask > Input")),
        KeyBinding::new("escape", picker::Cancel, list),
        KeyBinding::new("up", picker::Up, list),
        KeyBinding::new("down", picker::Down, list),
        KeyBinding::new("pageup", picker::PageUp, list),
        KeyBinding::new("pagedown", picker::PageDown, list),
    ]);
}
