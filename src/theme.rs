//! Cores e fontes (Catppuccin Mocha, as mesmas do Ghostty do usuário).

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};
use gpui::{App, Font, FontFeatures, Hsla, Pixels, px, rgb};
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

const ANSI: [u32; 16] = [
    0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xbac2de, //
    0x585b70, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xa6adc8,
];

pub fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

pub fn mono() -> Font {
    Font {
        features: FontFeatures::disable_ligatures(),
        ..gpui::font(config::get().fonte.clone())
    }
}

pub fn init(cx: &mut App) {
    let mut theme: ThemeConfig =
        serde_json::from_str(include_str!("theme.json")).expect("theme.json inválido");
    theme.mono_font_family = Some(config::get().fonte.clone().into());
    theme.mono_font_size = Some(config::get().tamanho_fonte);
    Theme::global_mut(cx).dark_theme = Rc::new(theme);
    Theme::change(ThemeMode::Dark, None, cx);
}

fn pack(c: Rgb) -> u32 {
    (c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32
}

pub fn unpack(hex: u32) -> Rgb {
    Rgb {
        r: (hex >> 16) as u8,
        g: (hex >> 8) as u8,
        b: hex as u8,
    }
}

/// Cor número `i` da paleta de 256 (mais as especiais: texto, fundo, cursor).
pub fn indexed(i: usize) -> u32 {
    match i {
        0..16 => ANSI[i],
        16..232 => {
            let level = |n: usize| if n == 0 { 0 } else { 55 + 40 * n as u32 };
            let i = i - 16;
            level(i / 36) << 16 | level(i / 6 % 6) << 8 | level(i % 6)
        }
        232..256 => (8 + 10 * (i as u32 - 232)) * 0x010101,
        _ if i == NamedColor::Background as usize => BASE,
        _ if i == NamedColor::Cursor as usize => CURSOR,
        _ if i >= NamedColor::DimBlack as usize && i <= NamedColor::DimWhite as usize => {
            ANSI[i - NamedColor::DimBlack as usize]
        }
        _ => TEXT,
    }
}

/// Cor de uma célula do terminal, respeitando o que o programa redefiniu.
pub fn resolve(color: Color, bold: bool, colors: &Colors) -> u32 {
    let i = match color {
        Color::Spec(rgb) => return pack(rgb),
        Color::Indexed(i) => i as usize,
        Color::Named(n) => n as usize,
    };
    // negrito nas 8 primeiras cores usa a versão clara
    let i = if bold && i < 8 { i + 8 } else { i };
    colors[i].map_or_else(|| indexed(i), pack)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paleta_de_256_cores() {
        assert_eq!(indexed(16), 0x000000);
        assert_eq!(indexed(196), 0xff0000);
        assert_eq!(indexed(231), 0xffffff);
        assert_eq!(indexed(255), 0xeeeeee);
        assert_eq!(indexed(NamedColor::Background as usize), BASE);
    }

    #[test]
    fn tema_do_editor_e_valido() {
        serde_json::from_str::<ThemeConfig>(include_str!("theme.json")).unwrap();
    }
}
