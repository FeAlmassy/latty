//! O modo leitura dos arquivos Markdown: o texto formatado, no lugar do editor.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use gpui::{App, Context, Entity, FocusHandle, ImageSource, ListOffset, SharedUri, prelude::*, px};
use gpui_component::text::{TextView, TextViewState};
use latty_base::{Tip, links, theme};

/// Para onde leva um link do texto.
#[derive(Debug, PartialEq)]
pub enum Target {
    /// Uma página ou e-mail.
    Web,
    /// Um título deste mesmo arquivo.
    Title(String),
    File(PathBuf),
}

/// O arquivo formatado, aberto no lugar do editor.
pub struct Reading {
    state: Entity<TextViewState>,
}

impl Reading {
    pub fn new(text: &str, cx: &mut App) -> Self {
        let state = cx.new(|cx| TextViewState::markdown(text, cx).scrollable(true));
        Self { state }
    }

    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.state.read(cx).focus_handle().clone()
    }

    pub fn set_text(&self, text: &str, cx: &mut App) {
        self.state.update(cx, |s, cx| s.set_text(text, cx));
    }

    /// Rola até um ponto do arquivo.
    pub fn reveal(&self, source: Range<usize>, cx: &mut App) {
        self.state.update(cx, |s, cx| {
            if let Some(range) = s.rendered_text().range_for_source(source) {
                s.reveal_range(range.start..range.start, cx).ok();
            }
        });
    }

    /// As teclas que andam pelo texto. `false` se a tecla não é uma delas.
    pub fn scroll(&self, key: &str, shift: bool, cx: &mut App) -> bool {
        let list = self.state.read(cx).list_state().clone();
        let line = theme::line_height();
        let page = (list.viewport_bounds().size.height - line * 2.0).max(line);
        match key {
            "up" => list.scroll_by(-line * 3.0),
            "down" => list.scroll_by(line * 3.0),
            "pageup" => list.scroll_by(-page),
            "space" if shift => list.scroll_by(-page),
            "pagedown" | "space" => list.scroll_by(page),
            "home" => list.scroll_to(ListOffset::default()),
            "end" => list.scroll_to_end(),
            _ => return false,
        }
        self.state.update(cx, |_, cx| cx.notify());
        true
    }

    pub fn view<V: 'static>(
        &self,
        folder: &Path,
        open: fn(&mut V, Target, &mut Context<V>),
        cx: &mut Context<V>,
    ) -> impl IntoElement + use<V> {
        let weak = cx.weak_entity();
        let (images, folder) = (folder.to_path_buf(), folder.to_path_buf());
        TextView::new(&self.state)
            .selectable(true)
            .scrollable(true)
            .image_source(move |uri| image(&images, uri))
            .on_link_click(move |url, _, _, cx| {
                let Some(target) = target(&folder, url) else {
                    return;
                };
                if target == Target::Web {
                    cx.open_url(url);
                } else {
                    weak.update(cx, |this, cx| open(this, target, cx)).ok();
                }
            })
            .size_full()
            .px(px(28.0))
            .py(px(16.0))
            .text_size(theme::font_size() + px(1.0))
    }
}

/// Um caminho escrito num link, a partir da pasta do arquivo.
fn local(folder: &Path, url: &str) -> PathBuf {
    let path = url.split(['#', '?']).next().unwrap_or_default();
    folder.join(path.replace("%20", " "))
}

fn image(folder: &Path, uri: &SharedUri) -> ImageSource {
    match uri.contains(':') {
        // da internet, ou embutida no texto
        true => uri.clone().into(),
        false => local(folder, uri).into(),
    }
}

/// `None` para o que não deve abrir: um link de `file:` ou de um aplicativo.
pub fn target(folder: &Path, url: &str) -> Option<Target> {
    if links::allowed(url) {
        return Some(Target::Web);
    }
    if let Some(title) = url.strip_prefix('#') {
        return Some(Target::Title(title.into()));
    }
    (!url.is_empty() && !url.contains(':')).then(|| Target::File(local(folder, url)))
}

/// Como o GitHub chama um título nos links: "Como usar?" vira "como-usar".
fn slug(title: &str) -> String {
    let title = title.trim().to_lowercase();
    let keep = |c: &char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_');
    title
        .chars()
        .filter(keep)
        .collect::<String>()
        .replace(' ', "-")
}

/// Onde começa o título que um link procura.
pub fn title(text: &str, wanted: &str) -> Option<usize> {
    let (mut at, mut code) = (0, false);
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            code = !code;
        }
        let name = trimmed.trim_start_matches('#');
        let level = trimmed.len() - name.len();
        if !code && (1..=6).contains(&level) && name.starts_with(' ') && slug(name) == wanted {
            return Some(start + line.len() - name.trim_start().len());
        }
    }
    None
}

pub fn tips() -> Vec<Tip> {
    vec![
        Tip::show("F5 / Esc", "voltar a escrever"),
        Tip::show("↑ ↓", "rolar"),
        Tip::show("espaço", "próxima página"),
        Tip::show("Shift espaço", "página anterior"),
        Tip::show("Home / End", "começo / fim"),
        Tip::show("clique", "abrir um link"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_do_texto() {
        let t = |url| target(Path::new("/a"), url);
        assert_eq!(t("https://a.com"), Some(Target::Web));
        assert_eq!(t("#como-usar"), Some(Target::Title("como-usar".into())));
        let file = Some(Target::File("/a/docs/um guia.md".into()));
        assert_eq!(t("docs/um%20guia.md#parte"), file);
        for url in [
            "file:///Applications/Calculator.app",
            "ssh://a",
            "javascript:1",
            "",
        ] {
            assert_eq!(t(url), None, "{url}");
        }
    }

    #[test]
    fn acha_o_titulo() {
        let text = "# Início\n```\n## Como usar?\n```\ntexto\n## Como usar?\n";
        let at = title(text, "como-usar").unwrap();
        assert_eq!(&text[at..], "Como usar?\n");
        assert_eq!(title(text, "início"), Some(2));
        assert_eq!(title(text, "nada"), None);
    }
}
