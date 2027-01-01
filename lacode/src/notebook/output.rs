//! Os resultados das células, prontos para a tela.

use std::sync::Arc;

use base64::Engine;
use gpui::{AnyElement, ElementId, Image, ImageFormat, SharedString, div, img, prelude::*, px};
use gpui_component::text::TextView;
use latty_base::{links, theme};
use serde_json::Value;

use super::ipynb;

/// Resultado maior que isto aparece resumido.
const SHORT: usize = 30;
const HEAD: usize = 6;
/// Nem inteiro passa disto, para a tela não travar.
const LONG: usize = 3000;

#[derive(Clone, Copy)]
pub enum Tone {
    Text,
    Peach,
    Red,
}

pub enum Shown {
    Text { text: String, tone: Tone },
    Image { image: Arc<Image>, width: f32 },
    Table(Vec<String>),
    Markdown(SharedString),
}

pub fn prepare(cell: &Value) -> Vec<Shown> {
    let list = cell["outputs"].as_array();
    list.into_iter().flatten().filter_map(one).collect()
}

fn one(output: &Value) -> Option<Shown> {
    let text = |text: String, tone| {
        let text = ipynb::clean(&text).trim_end().to_string();
        (!text.is_empty()).then_some(Shown::Text { text, tone })
    };
    match output["output_type"].as_str()? {
        "stream" => {
            let tone = match output["name"].as_str() {
                Some("stderr") => Tone::Peach,
                _ => Tone::Text,
            };
            text(ipynb::text(&output["text"]), tone)
        }
        "error" => {
            let lines = output["traceback"].as_array()?;
            let lines: Vec<_> = lines.iter().filter_map(Value::as_str).collect();
            let all = if lines.is_empty() {
                let part = |k: &str| output[k].as_str().unwrap_or("").to_string();
                format!("{}: {}", part("ename"), part("evalue"))
            } else {
                lines.join("\n")
            };
            text(all, Tone::Red)
        }
        _ => {
            let data = &output["data"];
            picture(data, &output["metadata"])
                .or_else(|| ipynb::table(&ipynb::text(&data["text/html"])).map(align))
                .or_else(|| {
                    let text = ipynb::text(&data["text/markdown"]);
                    (!text.is_empty()).then(|| Shown::Markdown(text.into()))
                })
                .or_else(|| text(ipynb::text(&data["text/plain"]), Tone::Text))
        }
    }
}

fn picture(data: &Value, meta: &Value) -> Option<Shown> {
    let svg = ipynb::text(&data["image/svg+xml"]);
    let (format, mime) = [
        (ImageFormat::Png, "image/png"),
        (ImageFormat::Jpeg, "image/jpeg"),
        (ImageFormat::Svg, "image/svg+xml"),
    ]
    .into_iter()
    .find(|(_, mime)| data.get(mime).is_some())?;
    let bytes = if format == ImageFormat::Svg {
        svg.into_bytes()
    } else {
        let text: String = ipynb::text(&data[mime]).split_whitespace().collect();
        let engine = base64::engine::general_purpose::STANDARD;
        engine.decode(text).ok()?
    };
    let natural = (format == ImageFormat::Png && bytes.len() > 24)
        .then(|| u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) as f32);
    let width = meta[mime]["width"].as_f64().map(|w| w as f32);
    Some(Shown::Image {
        width: width.or(natural).unwrap_or(560.0),
        image: Arc::new(Image::from_bytes(format, bytes)),
    })
}

/// Alinha as colunas com espaços: a fonte tem todas as letras da mesma largura.
fn align(rows: Vec<Vec<String>>) -> Shown {
    const WIDE: usize = 50;
    let short = |t: &str| {
        let mut t: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
        if t.chars().count() > WIDE {
            t = t.chars().take(WIDE - 1).chain(['\u{2026}']).collect();
        }
        t
    };
    let rows: Vec<Vec<String>> = rows
        .iter()
        .map(|r| r.iter().map(|t| short(t)).collect())
        .collect();
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let width = |i: usize| {
        let cells = rows.iter().filter_map(|r| r.get(i));
        cells.map(|t| t.chars().count()).max().unwrap_or(0)
    };
    let widths: Vec<_> = (0..columns).map(width).collect();
    let line = |r: &Vec<String>| {
        let cells = r.iter().zip(&widths).map(|(t, w)| format!("{t:>w$}"));
        cells.collect::<Vec<_>>().join("   ")
    };
    Shown::Table(rows.iter().map(line).collect())
}

/// O texto que aparece, e quantas linhas ficaram de fora.
fn shorten(text: &str, open: bool) -> (String, String, usize) {
    let lines: Vec<&str> = text.split('\n').collect();
    let max = if open { LONG } else { SHORT };
    if lines.len() <= max {
        return (text.into(), String::new(), 0);
    }
    let tail = lines.len() - (max - HEAD);
    (
        lines[..HEAD].join("\n"),
        lines[tail..].join("\n"),
        tail - HEAD,
    )
}

impl Shown {
    pub fn text(&self) -> String {
        match self {
            Shown::Text { text, .. } => text.clone(),
            Shown::Image { .. } => "[imagem]".into(),
            Shown::Table(rows) => rows.join("\n"),
            Shown::Markdown(text) => text.to_string(),
        }
    }

    pub fn render(&self, (cell, n): (u64, usize), open: bool) -> AnyElement {
        let p = theme::palette();
        let size = theme::font_size() * 0.93;
        let id = SharedString::from(format!("resultado-{cell}-{n}"));
        match self {
            Shown::Text { text, tone } => {
                let color = match tone {
                    Tone::Text => p.text,
                    Tone::Peach => p.peach,
                    Tone::Red => p.red,
                };
                let (head, tail, hidden) = shorten(text, open);
                let note = (hidden > 0).then(|| {
                    let more = if open { "" } else { ": o mostra tudo" };
                    div()
                        .text_color(theme::c(p.overlay0))
                        .child(format!("\u{2026} {hidden} linhas escondidas{more}"))
                });
                div()
                    .text_size(size)
                    .text_color(theme::c(color))
                    .child(links::text(head, size))
                    .children(note)
                    .when(hidden > 0, |d| d.child(links::text(tail, size)))
                    .into_any_element()
            }
            Shown::Image { image, width } => div()
                .child(
                    img(image.clone())
                        .w(px(*width))
                        .max_w_full()
                        .rounded(theme::small_radius()),
                )
                .into_any_element(),
            Shown::Table(rows) => div()
                .id(id)
                .overflow_x_scroll()
                .text_size(size)
                .children(rows.iter().enumerate().map(|(i, row)| {
                    div()
                        .px_2()
                        .whitespace_nowrap()
                        .when(i == 0, |d| {
                            d.text_color(theme::c(p.blue))
                                .border_b_1()
                                .border_color(theme::c(p.surface1))
                        })
                        .when(i > 0 && i % 2 == 0, |d| {
                            d.bg(theme::c(p.surface0).opacity(0.4))
                        })
                        .child(links::text(row.clone(), size))
                }))
                .into_any_element(),
            Shown::Markdown(text) => markdown(id, text.clone()).into_any_element(),
        }
    }
}

/// Texto formatado. Os links abrem com um clique, mas só os de páginas e e-mail: um
/// notebook baixado da internet não deve abrir coisas do computador.
pub fn markdown(id: impl Into<ElementId>, text: impl Into<SharedString>) -> TextView {
    TextView::markdown(id, text)
        .selectable(true)
        .on_link_click(|url, _, _, cx| {
            if links::allowed(url) {
                cx.open_url(url);
            }
        })
}

/// O que fazer quando falta uma biblioteca.
pub fn hint(error: &Value, system: bool) -> Option<String> {
    if error["ename"] != "ModuleNotFoundError" {
        return None;
    }
    let name = error["evalue"].as_str()?.split('\'').nth(1)?;
    let name = name.split('.').next()?;
    let package = match name {
        "sklearn" => "scikit-learn",
        "cv2" => "opencv-python",
        "PIL" => "pillow",
        "yaml" => "pyyaml",
        "bs4" => "beautifulsoup4",
        n => n,
    };
    Some(if system {
        format!(
            "Falta instalar o {package}. Este notebook está no Python do sistema; o melhor é criar um \
             ambiente para o projeto. No terminal, na pasta dele:\n\
             python3 -m venv .venv && .venv/bin/pip install {package}\n\
             Depois volte aqui e aperte 0 0 para reiniciar o Python."
        )
    } else {
        format!("Falta instalar o {package}. Rode numa célula: %pip install {package}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn resumo() {
        let text = (1..=100)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let (head, tail, hidden) = shorten(&text, false);
        assert!(head.ends_with("\n6") && tail.starts_with("77\n") && tail.ends_with("100"));
        assert_eq!(hidden, 70);
        assert_eq!(shorten(&text, true).2, 0);
    }

    #[test]
    fn conselho() {
        let e =
            json!({ "ename": "ModuleNotFoundError", "evalue": "No module named 'sklearn.svm'" });
        assert!(
            hint(&e, false)
                .unwrap()
                .ends_with("%pip install scikit-learn")
        );
        assert!(hint(&e, true).unwrap().contains("venv"));
        assert!(hint(&json!({ "ename": "ValueError" }), true).is_none());
    }

    #[test]
    fn escolhe_o_melhor() {
        let html = "<table><tr><th></th><th>nome</th></tr><tr><td>0</td><td>x</td></tr></table>";
        let cell = json!({ "outputs": [
            { "output_type": "execute_result", "data": { "text/html": html, "text/plain": "feio" } },
            { "output_type": "stream", "name": "stdout", "text": ["a\n", "b\n"] },
            { "output_type": "display_data", "data": { "image/png": "iVBORw0K\n", "text/plain": "f" } },
        ]});
        let all: Vec<_> = prepare(&cell).iter().map(Shown::text).collect();
        assert_eq!(all, ["    nome\n0      x", "a\nb", "[imagem]"]);
    }
}
