//! lapdf: os PDFs do latty. `doc` lê o arquivo e desenha as páginas, `memory` guarda onde
//! a pessoa parou e o que marcou, `pages` faz as contas da rolagem, e `view` é a tela.
//! As imagens ficam à parte: `picture` abre, e `picture_view` é a tela.

pub mod doc;
pub mod memory;
pub mod pages;
pub mod picture;
pub mod picture_view;
pub mod view;

pub use doc::is;
pub use memory::Folder;
pub use picture_view::PictureView;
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
    // o zero continua sendo o tamanho normal: nenhuma página começa com ele
    let digits = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];
    cx.bind_keys(
        (1..)
            .zip(digits)
            .map(|(n, key)| KeyBinding::new(key, view::Digit(n), here)),
    );
    let here = Some("Picture");
    let copy = if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-shift-c"
    };
    cx.bind_keys([
        KeyBinding::new("left", picture_view::Previous, here),
        KeyBinding::new("right", picture_view::Next, here),
        KeyBinding::new("home", picture_view::First, here),
        KeyBinding::new("end", picture_view::Last, here),
        KeyBinding::new("up", picture_view::Up, here),
        KeyBinding::new("down", picture_view::Down, here),
        KeyBinding::new("shift-left", picture_view::PanLeft, here),
        KeyBinding::new("shift-right", picture_view::PanRight, here),
        KeyBinding::new("=", picture_view::ZoomIn, here),
        KeyBinding::new("+", picture_view::ZoomIn, here),
        KeyBinding::new("-", picture_view::ZoomOut, here),
        KeyBinding::new("0", picture_view::Fit, here),
        KeyBinding::new("1", picture_view::RealSize, here),
        KeyBinding::new(copy, picture_view::Copy, here),
        KeyBinding::new("t", picture_view::AsText, here),
    ]);
}
