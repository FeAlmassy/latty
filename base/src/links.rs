//! Links clicáveis: o que é um link, e a camada que os abre por cima de um texto.
//! O terminal tem a parte dele em `latty/src/links.rs`.

use std::ops::Range;

use gpui::{
    App, Bounds, CursorStyle, DispatchPhase, Global, HitboxBehavior, IntoElement, Modifiers,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, Styled,
    StyledText, Window, canvas, div, fill, point, prelude::*, px, size,
};

use crate::{Tip, config, theme};

/// A tecla que transforma o clique em "abrir o link" está apertada.
pub fn key_held(m: &Modifiers) -> bool {
    match config::get().tecla.as_str() {
        "cmd" => m.platform,
        "ctrl" => m.control,
        // no Linux, muitos sistemas usam Alt+clique para mover a janela
        _ => m.alt || (cfg!(not(target_os = "macos")) && m.control),
    }
}

/// Para os menus de atalhos.
pub fn tip() -> Tip {
    let key = match config::get().tecla.as_str() {
        "cmd" => "Cmd clique",
        "ctrl" => "Ctrl clique",
        _ => "Alt clique",
    };
    Tip::show(key, "abrir o link")
}

/// Só páginas e e-mail: o texto de um link pode esconder outro endereço, e
/// `file:` ou o de um aplicativo abriria coisas no computador.
pub fn allowed(url: &str) -> bool {
    let url = url.to_ascii_lowercase();
    ["http://", "https://", "mailto:"]
        .iter()
        .any(|s| url.len() > s.len() && url.starts_with(s))
}

/// Onde estão os endereços num texto.
pub fn urls(text: &[char]) -> Vec<std::ops::Range<usize>> {
    let starts = |i: usize, s: &str| {
        s.chars()
            .enumerate()
            .all(|(n, c)| text.get(i + n).is_some_and(|t| t.eq_ignore_ascii_case(&c)))
    };
    let mut found = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let Some(scheme) = ["https://", "http://"].into_iter().find(|s| starts(i, s)) else {
            i += 1;
            continue;
        };
        let body = i + scheme.len();
        let len = text[body..].iter().take_while(|c| is_part(**c)).count();
        let end = trim(text, body, body + len);
        // com reticências, o endereço foi cortado e abriria a página errada
        if end > body && text.get(body + len) != Some(&'\u{2026}') {
            found.push(i..end);
        }
        i = body + len;
    }
    found
}

/// Pode fazer parte de um endereço.
pub fn is_part(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_graphic() && !matches!(c, '<' | '>' | '"' | '`' | '{' | '}' | '|' | '\\' | '^')
    } else {
        // acentos sim; molduras, setas e reticências não
        c.is_alphanumeric()
    }
}

/// Tira do fim a pontuação da frase e o parêntese que abriu antes do link.
fn trim(text: &[char], start: usize, mut end: usize) -> usize {
    let count = |end: usize, c: char| text[start..end].iter().filter(|t| **t == c).count();
    while end > start {
        let drop = match text[end - 1] {
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '*' => true,
            ')' => count(end, ')') > count(end, '('),
            ']' => count(end, ']') > count(end, '['),
            _ => false,
        };
        if !drop {
            break;
        }
        end -= 1;
    }
    end
}

/// Quantos bytes olhar para cada lado, para uma linha gigante não travar.
const AROUND: usize = 4096;

/// O endereço que passa por `at`, ou termina nele. Tudo em bytes.
pub fn near(line: &str, at: usize) -> Option<(Range<usize>, String)> {
    let from = line.floor_char_boundary(at.saturating_sub(AROUND));
    let to = line.ceil_char_boundary((at + AROUND).min(line.len()));
    let (starts, chars): (Vec<usize>, Vec<char>) = line.get(from..to)?.char_indices().unzip();
    let byte = |i: usize| from + starts.get(i).copied().unwrap_or(to - from);
    urls(&chars)
        .into_iter()
        .map(|r| byte(r.start)..byte(r.end))
        .find(|r| (r.start..=r.end).contains(&at))
        .map(|r| (r.clone(), line[r].to_string()))
}

/// Um link na tela: o endereço e os retângulos das letras.
pub struct Spot {
    pub url: String,
    pub places: Vec<Bounds<Pixels>>,
}

impl Spot {
    /// `place` diz onde fica a letra que começa em cada byte do endereço.
    pub fn new(
        url: String,
        letter: gpui::Size<Pixels>,
        place: impl Fn(usize) -> Option<Point<Pixels>>,
    ) -> Self {
        let starts = url.char_indices().map(|(i, _)| i);
        let places = starts
            .filter_map(|i| Some(Bounds::new(place(i)?, letter)))
            .collect();
        Self { url, places }
    }
}

/// O link em que o botão desceu. Abre se subir no mesmo. O mouse é um só.
#[derive(Default)]
struct Pressed(Option<String>);
impl Global for Pressed {}

/// Camada invisível para pôr por cima de um texto, dentro de um elemento
/// `relative`. Com a tecla segurada, sublinha o link e o clique abre; o resto do
/// mouse passa direto. `find` diz o link mais perto de um ponto.
pub fn layer(
    find: impl Fn(Point<Pixels>, &Window, &App) -> Option<Spot> + 'static,
) -> impl IntoElement {
    let find = move |p: Point<Pixels>, window: &Window, cx: &App| {
        find(p, window, cx).filter(|s| s.places.iter().any(|b| b.contains(&p)))
    };
    let find = std::rc::Rc::new(find);
    let seek = find.clone();
    canvas(
        move |bounds, window, cx| {
            let mouse = window.mouse_position();
            let on = key_held(&window.modifiers()) && bounds.contains(&mouse);
            let spot = on.then(|| seek(mouse, window, cx)).flatten();
            (spot, window.insert_hitbox(bounds, HitboxBehavior::Normal))
        },
        move |_, (spot, hitbox), window, _| {
            if let Some(spot) = spot {
                window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
                for b in spot.places {
                    let at = b.origin + point(px(0.0), b.size.height - px(2.0));
                    let line = Bounds::new(at, size(b.size.width, px(1.0)));
                    window.paint_quad(fill(line, theme::c(theme::palette().blue)));
                }
            }
            let over = hitbox.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, _| {
                if phase == DispatchPhase::Bubble
                    && key_held(&e.modifiers)
                    && over.is_hovered(window)
                {
                    window.refresh();
                }
            });
            // antes de todos (Capture), senão o texto levaria o clique
            let (over, seek) = (hitbox.clone(), find.clone());
            window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
                    return;
                }
                cx.default_global::<Pressed>().0 = None;
                if !key_held(&e.modifiers) || !over.is_hovered(window) {
                    return;
                }
                if let Some(spot) = seek(e.position, window, cx) {
                    cx.default_global::<Pressed>().0 = Some(spot.url);
                    cx.stop_propagation();
                }
            });
            window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture
                    || e.button != MouseButton::Left
                    || !hitbox.is_hovered(window)
                {
                    return;
                }
                let Some(url) = cx.default_global::<Pressed>().0.take() else {
                    return;
                };
                if find(e.position, window, cx).is_some_and(|s| s.url == url) {
                    cx.open_url(&url);
                }
                cx.stop_propagation();
            });
        },
    )
    .absolute()
    .inset_0()
}

/// Um texto parado, com os links dele clicáveis. `font_size` é o tamanho da letra.
pub fn text(text: impl Into<SharedString>, font_size: Pixels) -> impl IntoElement {
    let text: SharedString = text.into();
    let styled = StyledText::new(text.clone());
    let layout = styled.layout().clone();
    div()
        .relative()
        .child(styled)
        .child(layer(move |p, window, _| {
            let at = layout.index_for_position(p).unwrap_or_else(|at| at);
            let start = text.get(..at)?.rfind('\n').map_or(0, |i| i + 1);
            let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
            let (range, url) = near(&text[start..end], at - start)?;
            let letter = size(letter_width(font_size, window), layout.line_height());
            Some(Spot::new(url, letter, |i| {
                layout.position_for_index(start + range.start + i)
            }))
        }))
}

/// Largura de uma letra; na nossa fonte, todas têm a mesma.
pub fn letter_width(font_size: Pixels, window: &Window) -> Pixels {
    let system = window.text_system();
    let font = system.resolve_font(&theme::mono());
    system
        .ch_advance(font, font_size)
        .unwrap_or(font_size * 0.6)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &str) -> Vec<String> {
        let text: Vec<char> = text.chars().collect();
        let found = urls(&text);
        found
            .into_iter()
            .map(|r| text[r].iter().collect())
            .collect()
    }

    #[test]
    fn acha_enderecos_no_texto() {
        let one = [
            (
                "veja https://a.com/b?c=1&d=2#e agora",
                "https://a.com/b?c=1&d=2#e",
            ),
            ("em http://localhost:3000/.", "http://localhost:3000/"),
            ("(https://a.com/x).", "https://a.com/x"),
            (
                "https://pt.wikipedia.org/wiki/Rio_(filme)",
                "https://pt.wikipedia.org/wiki/Rio_(filme)",
            ),
            ("[texto](https://a.com)", "https://a.com"),
            ("'https://a.com/x',", "https://a.com/x"),
            ("<a href=\"https://a.com\">", "https://a.com"),
            ("│https://a.com/ação│", "https://a.com/ação"),
            ("HTTPS://A.com", "HTTPS://A.com"),
            (
                "https://web.archive.org/web/https://a.com",
                "https://web.archive.org/web/https://a.com",
            ),
        ];
        for (text, want) in one {
            assert_eq!(all(text), [want], "{text}");
        }
        assert_eq!(
            all("https://a.com, https://b.com"),
            ["https://a.com", "https://b.com"]
        );
        for text in [
            "",
            "https://",
            "https://a.com/b\u{2026}",
            "http:// a",
            "a.com",
            "file:///etc",
        ] {
            assert!(all(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn posicao_em_bytes() {
        let text = "é ação https://a.com/ção, fim";
        let (range, url) = near(text, 15).unwrap();
        assert_eq!(
            (&text[range], url.as_str()),
            ("https://a.com/ção", "https://a.com/ção")
        );
        assert!(near(text, 0).is_none() && near("", 0).is_none());
        // numa linha gigante, só olha em volta
        let big = format!(
            "{}https://a.com {}",
            "é".repeat(50_001),
            "x".repeat(100_000)
        );
        assert_eq!(near(&big, 100_010).unwrap().1, "https://a.com");
    }

    #[test]
    fn so_abre_paginas_e_email() {
        assert!(allowed("https://a.com") && allowed("mailto:a@b.com"));
        for url in [
            "file:///Applications/Calculator.app",
            "ssh://a",
            "https://",
            "javascript:1",
        ] {
            assert!(!allowed(url), "{url}");
        }
    }
}
