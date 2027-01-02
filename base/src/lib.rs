//! O que o latty, a lacode, o lagit e a lanotes dividem.

pub mod ask;
pub mod config;
pub mod fuzzy;
pub mod links;
pub mod mascot;
pub mod picker;
pub mod theme;
pub mod trash;
pub mod welcome;

use std::path::PathBuf;

/// Pedido para abrir um arquivo, de preferência numa linha (a partir de 1).
pub struct OpenFile(pub PathBuf, pub Option<u32>);

/// O que acontece ao escolher uma dica.
pub enum Act {
    /// Só informa.
    Show,
    /// Escreve no terminal, sem apertar Enter.
    Type(&'static str),
    Run(Box<dyn gpui::Action>),
}

/// Um atalho ou comando do tile em uso, para os menus de atalhos.
pub struct Tip {
    pub key: &'static str,
    pub what: &'static str,
    pub act: Act,
}

impl Tip {
    pub fn show(key: &'static str, what: &'static str) -> Self {
        let act = Act::Show;
        Self { key, what, act }
    }

    pub fn run(key: &'static str, what: &'static str, action: impl gpui::Action) -> Self {
        let act = Act::Run(Box::new(action));
        Self { key, what, act }
    }
}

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
