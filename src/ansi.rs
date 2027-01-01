//! Cores que os programas do terminal pedem, traduzidas para as do tema.

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};
use latty_base::theme::{BASE, CURSOR, TEXT};

const ANSI: [u32; 16] = [
    0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xbac2de, //
    0x585b70, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xa6adc8,
];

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
}
