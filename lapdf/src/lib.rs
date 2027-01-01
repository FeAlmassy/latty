//! lapdf: os PDFs do latty. `doc` lê o arquivo e desenha as páginas, `memory` guarda onde
//! a pessoa parou e o que marcou, `pages` faz as contas da rolagem, e `view` é a tela.

pub mod doc;
pub mod memory;
pub mod pages;
pub mod view;

pub use doc::is;
pub use memory::Folder;
pub use view::PdfView;

use gpui::{App, KeyBinding};

pub fn bind_keys(cx: &mut App) {
    let here = Some("Pdf");
    cx.bind_keys([
        KeyBinding::new("up", view::Up, here),
        KeyBinding::new("down", view::Down, here),
        KeyBinding::new("left", view::Previous, here),
        KeyBinding::new("right", view::Next, here),
        KeyBinding::new("space", view::ScreenDown, here),
        KeyBinding::new("shift-space", view::ScreenUp, here),
        KeyBinding::new("pagedown", view::ScreenDown, here),
        KeyBinding::new("pageup", view::ScreenUp, here),
        KeyBinding::new("home", view::Top, here),
        KeyBinding::new("end", view::Bottom, here),
        KeyBinding::new("shift-left", view::PanLeft, here),
        KeyBinding::new("shift-right", view::PanRight, here),
        KeyBinding::new("g", view::GoTo, here),
        KeyBinding::new("m", view::Mark, here),
        KeyBinding::new("v", view::OnlyMarked, here),
        KeyBinding::new("n", view::NextMark, here),
        KeyBinding::new("b", view::PreviousMark, here),
        KeyBinding::new("enter", view::OpenHere, here),
        KeyBinding::new("escape", view::Leave, here),
        KeyBinding::new("=", view::ZoomIn, here),
        KeyBinding::new("+", view::ZoomIn, here),
        KeyBinding::new("-", view::ZoomOut, here),
        KeyBinding::new("0", view::ZoomReset, here),
    ]);
}
