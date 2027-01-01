//! Cores, temas e fontes.

use gpui::{App, Font, FontFeatures, Hsla, Pixels, WindowBackgroundAppearance, px, rgb};
use gpui_component::{Theme, ThemeConfig, ThemeMode};
use serde_json::json;
use std::rc::Rc;

use crate::config;

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub id: &'static str,
    pub name: &'static str,
    pub light: bool,
    pub base: u32,
    pub mantle: u32,
    pub crust: u32,
    pub surface0: u32,
    pub surface1: u32,
    pub surface2: u32,
    pub overlay0: u32,
    pub comment: u32,
    pub subtext: u32,
    pub text: u32,
    pub red: u32,
    pub green: u32,
    pub blue: u32,
    pub mauve: u32,
    pub peach: u32,
    pub yellow: u32,
    pub teal: u32,
    pub sky: u32,
    pub pink: u32,
    pub maroon: u32,
    pub lavender: u32,
    pub flamingo: u32,
    pub cursor: u32,
    /// Cor do texto sobre pílulas e etiquetas coloridas.
    pub on_accent: u32,
    /// Cor que escurece o fundo atrás de menus e buscas.
    pub backdrop: u32,
    /// As 16 cores básicas do terminal.
    pub ansi: [u32; 16],
}

const MOCHA: Palette = Palette {
    id: "mocha",
    name: "Mocha",
    light: false,
    base: 0x1e1e2e,
    mantle: 0x181825,
    crust: 0x11111b,
    surface0: 0x313244,
    surface1: 0x45475a,
    surface2: 0x585b70,
    overlay0: 0x6c7086,
    comment: 0x7f849c,
    subtext: 0xa6adc8,
    text: 0xcdd6f4,
    red: 0xf38ba8,
    green: 0xa6e3a1,
    blue: 0x89b4fa,
    mauve: 0xcba6f7,
    peach: 0xfab387,
    yellow: 0xf9e2af,
    teal: 0x94e2d5,
    sky: 0x89dceb,
    pink: 0xf5c2e7,
    maroon: 0xeba0ac,
    lavender: 0xb4befe,
    flamingo: 0xf2cdcd,
    cursor: 0xf5e0dc,
    on_accent: 0x11111b,
    backdrop: 0x11111b,
    ansi: [
        0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xbac2de, //
        0x585b70, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xa6adc8,
    ],
};

const TOKYO: Palette = Palette {
    id: "tokyo",
    name: "Tokyo Night",
    light: false,
    base: 0x1a1b26,
    mantle: 0x16161e,
    crust: 0x101017,
    surface0: 0x24283b,
    surface1: 0x3b4261,
    surface2: 0x545c7e,
    overlay0: 0x565f89,
    comment: 0x6b749e,
    subtext: 0x9aa5ce,
    text: 0xc0caf5,
    red: 0xf7768e,
    green: 0x9ece6a,
    blue: 0x7aa2f7,
    mauve: 0xbb9af7,
    peach: 0xff9e64,
    yellow: 0xe0af68,
    teal: 0x73daca,
    sky: 0x7dcfff,
    pink: 0xf7768e,
    maroon: 0xdb4b4b,
    lavender: 0x9d7cd8,
    flamingo: 0xc0caf5,
    cursor: 0xc0caf5,
    on_accent: 0x15161e,
    backdrop: 0x0f0f14,
    ansi: [
        0x414868, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xa9b1d6, //
        0x565f89, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xc0caf5,
    ],
};

const GRUVBOX: Palette = Palette {
    id: "gruvbox",
    name: "Gruvbox",
    light: false,
    base: 0x282828,
    mantle: 0x1d2021,
    crust: 0x161819,
    surface0: 0x3c3836,
    surface1: 0x504945,
    surface2: 0x665c54,
    overlay0: 0x928374,
    comment: 0x928374,
    subtext: 0xbdae93,
    text: 0xebdbb2,
    red: 0xfb4934,
    green: 0xb8bb26,
    blue: 0x83a598,
    mauve: 0xd3869b,
    peach: 0xfe8019,
    yellow: 0xfabd2f,
    teal: 0x8ec07c,
    sky: 0x83a598,
    pink: 0xd3869b,
    maroon: 0xcc241d,
    lavender: 0x8ec07c,
    flamingo: 0xd5c4a1,
    cursor: 0xebdbb2,
    on_accent: 0x1d2021,
    backdrop: 0x141617,
    ansi: [
        0x504945, 0xfb4934, 0xb8bb26, 0xfabd2f, 0x83a598, 0xd3869b, 0x8ec07c, 0xd5c4a1, //
        0x928374, 0xfb4934, 0xb8bb26, 0xfabd2f, 0x83a598, 0xd3869b, 0x8ec07c, 0xebdbb2,
    ],
};

const LATTE: Palette = Palette {
    id: "latte",
    name: "Latte",
    light: true,
    base: 0xeff1f5,
    mantle: 0xe6e9ef,
    crust: 0xdce0e8,
    surface0: 0xdce0e8,
    surface1: 0xccd0da,
    surface2: 0xbcc0cc,
    overlay0: 0x6c6f85,
    comment: 0x7c7f93,
    subtext: 0x5c5f77,
    text: 0x4c4f69,
    red: 0xd20f39,
    green: 0x2f8a22,
    blue: 0x1e66f5,
    mauve: 0x8839ef,
    peach: 0xd95300,
    yellow: 0xb57300,
    teal: 0x179299,
    sky: 0x0482b8,
    pink: 0xd64ca8,
    maroon: 0xc83745,
    lavender: 0x5a6ee8,
    flamingo: 0xc95f5f,
    cursor: 0x4c4f69,
    on_accent: 0xffffff,
    backdrop: 0x11111b,
    ansi: [
        0x5c5f77, 0xd20f39, 0x2f8a22, 0xb57300, 0x1e66f5, 0xd64ca8, 0x179299, 0x8c8fa1, //
        0x6c6f85, 0xd20f39, 0x2f8a22, 0xb57300, 0x1e66f5, 0xd64ca8, 0x179299, 0xacb0be,
    ],
};

const PAPEL: Palette = Palette {
    id: "papel",
    name: "Papel",
    light: true,
    base: 0xfaf4ed,
    mantle: 0xf2e9e1,
    crust: 0xe8ddd3,
    surface0: 0xede4db,
    surface1: 0xdfdad9,
    surface2: 0xcecacd,
    overlay0: 0x797593,
    comment: 0x8a85a1,
    subtext: 0x6e6a86,
    text: 0x575279,
    red: 0xb4637a,
    green: 0x357552,
    blue: 0x286983,
    mauve: 0x7d6599,
    peach: 0xc45b38,
    yellow: 0xa86c10,
    teal: 0x3f7d87,
    sky: 0x327594,
    pink: 0xb4637a,
    maroon: 0xa34f68,
    lavender: 0x7d6599,
    flamingo: 0xc46d69,
    cursor: 0x575279,
    on_accent: 0xfaf4ed,
    backdrop: 0x191724,
    ansi: [
        0x575279, 0xb4637a, 0x357552, 0xa86c10, 0x286983, 0x7d6599, 0x3f7d87, 0x9893a5, //
        0x797593, 0xb4637a, 0x357552, 0xa86c10, 0x286983, 0x7d6599, 0x3f7d87, 0xcecacd,
    ],
};

/// Os temas disponíveis: três escuros e dois claros.
pub const THEMES: &[Palette] = &[MOCHA, TOKYO, GRUVBOX, LATTE, PAPEL];

pub fn find(id: &str) -> Option<&'static Palette> {
    THEMES.iter().find(|p| p.id == id)
}

pub fn palette() -> &'static Palette {
    find(&config::get().tema).unwrap_or(&MOCHA)
}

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
        c if c.desfoque > 0.0 => WindowBackgroundAppearance::Blurred,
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

fn hex(color: u32) -> String {
    format!("#{color:06x}")
}

fn hexa(color: u32, alpha: u8) -> String {
    format!("#{color:06x}{alpha:02x}")
}

fn editor_theme(p: &Palette) -> ThemeConfig {
    let colors = json!({
        "background": hex(p.base),
        "foreground": hex(p.text),
        "border": hex(p.surface1),
        "caret": hex(p.cursor),
        "input.border": hex(p.surface1),
        "accent.background": hex(p.surface0),
        "accent.foreground": hex(p.text),
        "muted.background": hex(p.surface0),
        "muted.foreground": hex(p.subtext),
        "popover.background": hex(p.mantle),
        "popover.foreground": hex(p.text),
        "primary.background": hex(p.blue),
        "primary.foreground": hex(p.on_accent),
        "secondary.background": hex(p.surface0),
        "secondary.foreground": hex(p.text),
        "selection.background": hexa(p.surface2, 0x99),
        "ring": hex(p.blue),
        "scrollbar.background": "#00000000",
        "scrollbar.thumb.background": hex(p.surface2),
        "list.active.background": hexa(p.blue, 0x33),
        "list.active.border": hex(p.blue),
        "link": hex(p.blue)
    });
    let mut syntax = serde_json::Map::new();
    for (name, color) in [
        ("attribute", p.yellow),
        ("boolean", p.peach),
        ("constant", p.peach),
        ("constructor", p.blue),
        ("embedded", p.text),
        ("enum", p.teal),
        ("function", p.blue),
        ("keyword", p.mauve),
        ("label", p.sky),
        ("link_text", p.blue),
        ("number", p.peach),
        ("operator", p.sky),
        ("preproc", p.pink),
        ("property", p.lavender),
        ("punctuation", p.subtext),
        ("punctuation.bracket", p.subtext),
        ("punctuation.delimiter", p.subtext),
        ("punctuation.list_marker", p.teal),
        ("punctuation.special", p.sky),
        ("string", p.green),
        ("string.escape", p.pink),
        ("string.regex", p.pink),
        ("string.special", p.pink),
        ("string.special.symbol", p.flamingo),
        ("tag", p.blue),
        ("text.literal", p.green),
        ("type", p.yellow),
        ("variable", p.text),
        ("variable.special", p.red),
        ("variant", p.teal),
    ] {
        syntax.insert(name.into(), json!({ "color": hex(color) }));
    }
    for (name, color) in [
        ("comment", p.comment),
        ("comment_doc", p.comment),
        ("emphasis", p.maroon),
        ("link_uri", p.cursor),
    ] {
        syntax.insert(
            name.into(),
            json!({ "color": hex(color), "font_style": "italic" }),
        );
    }
    for (name, color) in [("emphasis.strong", p.maroon), ("title", p.blue)] {
        syntax.insert(
            name.into(),
            json!({ "color": hex(color), "font_weight": 700 }),
        );
    }
    let value = json!({
        "name": format!("latty {}", p.name),
        "mode": if p.light { "light" } else { "dark" },
        "font.size": 15,
        "mono_font.family": "JetBrainsMono Nerd Font",
        "mono_font.size": 15,
        "radius": 8,
        "colors": colors,
        "highlight": {
            "editor.foreground": hex(p.text),
            "editor.background": hexa(p.base, 0x00),
            "editor.gutter.background": hexa(p.base, 0x00),
            "editor.active_line.background": hexa(p.surface0, 0x80),
            "editor.line_number": hex(p.overlay0),
            "editor.active_line_number": hex(p.mauve),
            "syntax": syntax
        }
    });
    serde_json::from_value(value).expect("tema do editor inválido")
}

pub fn init(cx: &mut App) {
    let p = palette();
    let mut theme = editor_theme(p);
    let config = config::get();
    theme.mono_font_family = Some(config.fonte.clone().into());
    theme.mono_font_size = Some(config.tamanho_fonte);
    theme.radius = Some(f32::from(small_radius()) as usize);
    let theme = Rc::new(theme);
    if p.light {
        Theme::global_mut(cx).light_theme = theme;
        Theme::change(ThemeMode::Light, None, cx);
    } else {
        Theme::global_mut(cx).dark_theme = theme;
        Theme::change(ThemeMode::Dark, None, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temas_do_editor_sao_validos() {
        assert_eq!(THEMES.iter().filter(|p| p.light).count(), 2);
        assert_eq!(THEMES.iter().filter(|p| !p.light).count(), 3);
        for (i, p) in THEMES.iter().enumerate() {
            assert!(THEMES[..i].iter().all(|q| q.id != p.id));
            let cfg = editor_theme(p);
            assert_eq!(
                cfg.mode,
                if p.light {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                }
            );
        }
    }
}
