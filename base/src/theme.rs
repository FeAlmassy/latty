//! Cores e fontes (Catppuccin Mocha, as mesmas do Ghostty do usuário).

use gpui::{App, Font, FontFeatures, Hsla, Pixels, WindowBackgroundAppearance, px, rgb};
use gpui_component::{Theme, ThemeConfig, ThemeMode};
use std::rc::Rc;

use crate::config;

pub const BASE: u32 = 0x1e1e2e;
pub const MANTLE: u32 = 0x181825;
pub const CRUST: u32 = 0x11111b;
pub const SURFACE0: u32 = 0x313244;
pub const SURFACE1: u32 = 0x45475a;
pub const OVERLAY0: u32 = 0x6c7086;
pub const SUBTEXT: u32 = 0xa6adc8;
pub const TEXT: u32 = 0xcdd6f4;
pub const RED: u32 = 0xf38ba8;
pub const GREEN: u32 = 0xa6e3a1;
pub const BLUE: u32 = 0x89b4fa;
pub const MAUVE: u32 = 0xcba6f7;
pub const PEACH: u32 = 0xfab387;
pub const YELLOW: u32 = 0xf9e2af;
pub const CURSOR: u32 = 0xf5e0dc;

pub fn font_size() -> Pixels {
    px(config::get().tamanho_fonte)
}

/// Altura da linha do terminal, em pixel inteiro para não borrar.
pub fn line_height() -> Pixels {
    px((config::get().tamanho_fonte * 1.53).round())
}

pub fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

pub fn mono() -> Font {
    Font {
        features: FontFeatures::disable_ligatures(),
        ..gpui::font(config::get().fonte.clone())
    }
}

/// Cantos dos tiles e das janelinhas.
pub fn radius() -> Pixels {
    px(config::get().cantos)
}

/// Cantos do que é pequeno: linhas escolhidas, campos.
pub fn small_radius() -> Pixels {
    px((config::get().cantos / 2.0).min(8.0))
}

/// Cantos dos nomes na barra do topo.
pub fn pill_radius() -> Pixels {
    px(config::get().cantos.min(12.0))
}

/// Espaço mínimo entre a borda e o conteúdo para o canto não cortar nada.
pub fn corner_pad() -> Pixels {
    px(config::get().cantos * 0.3)
}

pub fn background() -> WindowBackgroundAppearance {
    match &*config::get() {
        c if c.opacidade >= 1.0 => WindowBackgroundAppearance::Opaque,
        c if c.desfoque => WindowBackgroundAppearance::Blurred,
        _ => WindowBackgroundAppearance::Transparent,
    }
}

/// Fontes instaladas em que todas as letras têm a mesma largura.
pub fn mono_fonts(cx: &App) -> Vec<String> {
    let text = cx.text_system();
    let mut names = text.all_font_names();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names.retain(|name| {
        let id = text.resolve_font(&gpui::font(name.clone()));
        let width = |c| text.advance(id, px(100.0), c).ok().map(|s| s.width);
        let i = width('i');
        !name.starts_with('.') && i.is_some() && i == width('W') && i == width('á')
    });
    names
}

pub fn init(cx: &mut App) {
    let mut theme: ThemeConfig =
        serde_json::from_str(include_str!("theme.json")).expect("theme.json inválido");
    let config = config::get();
    theme.mono_font_family = Some(config.fonte.clone().into());
    theme.mono_font_size = Some(config.tamanho_fonte);
    theme.radius = Some(f32::from(small_radius()) as usize);
    Theme::global_mut(cx).dark_theme = Rc::new(theme);
    Theme::change(ThemeMode::Dark, None, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tema_do_editor_e_valido() {
        serde_json::from_str::<ThemeConfig>(include_str!("theme.json")).unwrap();
    }
}
