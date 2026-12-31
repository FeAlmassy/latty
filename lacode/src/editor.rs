//! Tile de editor: um arquivo, usando o editor de código do gpui-component.

use std::{
    io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use gpui::{
    App, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, MouseButton,
    MouseDownEvent, Window, div, prelude::*, px,
};
use gpui_component::{
    RopeExt,
    input::{Editor, EditorState, InputEvent, Position, TabSize},
};
use tpp_base::config;

/// Avisa que o título mudou (salvou, editou ou o arquivo mudou no disco).
pub struct Changed;

const MAX_SIZE: u64 = 20 * 1024 * 1024;

pub struct FileEditor {
    path: PathBuf,
    state: Entity<EditorState>,
    /// Texto que está no disco, até onde sabemos (com quebras de linha \n).
    saved: String,
    crlf: bool,
    dirty: bool,
    /// O botão do mouse desceu aqui e ainda não subiu.
    selecting: bool,
    /// O arquivo mudou no disco enquanto havia edição não salva.
    conflict: bool,
    mtime: Option<SystemTime>,
}

impl EventEmitter<Changed> for FileEditor {}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

/// Lê um arquivo de texto. Devolve o texto com \n e se o original usava \r\n.
/// Recusa o que não conseguiríamos salvar de volta igual.
fn read(path: &Path) -> io::Result<(String, bool)> {
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() {
        return Err(invalid("não é um arquivo comum"));
    }
    if meta.len() > MAX_SIZE {
        return Err(invalid("arquivo grande demais (mais de 20 MB)"));
    }
    let text = String::from_utf8(std::fs::read(path)?)
        .ok()
        .filter(|t| !t.contains('\0'))
        .ok_or_else(|| invalid("não é um arquivo de texto UTF-8"))?;
    let crlf = text.contains("\r\n");
    let unix = text.replace("\r\n", "\n");
    if unix.contains('\r') || (crlf && unix.replace('\n', "\r\n") != text) {
        return Err(invalid("mistura tipos de quebra de linha"));
    }
    Ok((unix, crlf))
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

pub fn language(path: &Path) -> &'static str {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
    match ext {
        "rs" => "rust",
        "py" | "pyi" => "python",
        "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "tsx",
        "json" | "jsonc" => "json",
        "md" | "markdown" => "markdown",
        "html" | "htm" => "html",
        "css" | "scss" => "css",
        "toml" => "toml",
        "yml" | "yaml" => "yaml",
        "lua" => "lua",
        "go" => "go",
        "c" | "h" => "c",
        "cc" | "cpp" | "hpp" | "cxx" => "cpp",
        "sql" => "sql",
        "diff" | "patch" => "diff",
        "sh" | "bash" | "zsh" => "bash",
        _ if name.starts_with(".zsh") || name.starts_with(".bash") || name == ".profile" => "bash",
        _ if name == "cargo.lock" => "toml",
        _ => "text",
    }
}

/// Recuo que o arquivo já usa; sem pistas, 2 espaços.
fn indentation(text: &str) -> TabSize {
    let lines = || text.lines().take(1000).filter(|l| !l.trim().is_empty());
    let hard_tabs = lines().any(|l| l.starts_with('\t'));
    let spaces = |l: &str| l.len() - l.trim_start_matches(' ').len();
    // 1 espaço costuma ser só o alinhamento de um comentário
    let size = lines().map(spaces).filter(|n| *n > 1).min();
    TabSize {
        tab_size: if hard_tabs {
            4
        } else {
            size.unwrap_or(2).min(8)
        },
        hard_tabs,
    }
}

impl FileEditor {
    pub fn open(path: PathBuf, window: &mut Window, cx: &mut App) -> io::Result<Entity<Self>> {
        // caminho que ainda não existe: começa vazio e nasce ao salvar
        let (saved, crlf) = match read(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => (String::new(), false),
            r => r?,
        };
        let state = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(language(&path))
                .line_number(true)
                .searchable(true)
                .soft_wrap(false)
                .tab_size(indentation(&saved))
                .cursor_surrounding_lines(Some(6))
                .default_value(saved.clone())
        });
        Ok(cx.new(|cx| {
            cx.subscribe(&state, |this: &mut Self, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    this.update_dirty(cx);
                }
            })
            .detach();
            // o Claude Code edita arquivos por fora: fica de olho no disco
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(700))
                        .await;
                    if this
                        .update_in(cx, |this, window, cx| this.check_disk(window, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
            Self {
                mtime: mtime(&path),
                path,
                state,
                saved,
                crlf,
                dirty: false,
                selecting: false,
                conflict: false,
            }
        }))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn dirty(&self) -> bool {
        self.dirty
    }

    pub fn conflict(&self) -> bool {
        self.conflict
    }

    pub fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }

    /// O arquivo foi renomeado pelo explorador.
    pub fn set_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.mtime = mtime(&path);
        self.path = path;
        cx.emit(Changed);
    }

    /// Vai para uma linha (a partir de 1).
    pub fn go_to(&mut self, line: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |s, cx| {
            s.set_cursor_position(Position::new(line.saturating_sub(1), 0), window, cx)
        });
    }

    /// Para a barra de baixo: "rust  12:5  30%".
    pub fn place(&self, cx: &App) -> String {
        let s = self.state.read(cx);
        let at = s.cursor_position();
        let total = s.text().lines_len().max(1);
        let percent = (at.line as usize + 1).min(total) * 100 / total;
        format!(
            "{}  {}:{}  {percent}%",
            language(&self.path),
            at.line + 1,
            at.character + 1
        )
    }

    /// Soltou o botão do mouse: copia o que ficou selecionado.
    fn copy_selection(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.selecting) || config::get().copiar_ao_selecionar != "tudo" {
            return;
        }
        let text = self.state.read(cx).selected_value();
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
        }
    }

    fn update_dirty(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        // comparar tudo só quando o tamanho bate mantém a digitação leve
        let dirty = state.text().len() != self.saved.len() || state.value() != self.saved;
        if dirty != self.dirty {
            self.dirty = dirty;
            cx.emit(Changed);
        }
    }

    pub fn check_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = mtime(&self.path);
        if now == self.mtime {
            return;
        }
        self.mtime = now;
        let Ok((text, crlf)) = read(&self.path) else {
            return;
        };
        if text == self.saved {
            return;
        }
        if self.dirty {
            self.conflict = true;
        } else {
            self.saved = text.clone();
            self.crlf = crlf;
            let focused = window.focused(cx);
            self.state.update(cx, |s, cx| {
                let at = s.cursor_position();
                s.set_value(text, window, cx);
                s.set_cursor_position(at, window, cx);
            });
            // mexer no cursor puxa o foco para cá: devolve para quem estava
            if let Some(f) = focused {
                f.focus(window, cx);
            }
        }
        cx.emit(Changed);
        cx.notify();
    }

    /// Alguém mexeu no arquivo desde a última vez que lemos?
    pub fn changed_on_disk(&self) -> bool {
        match read(&self.path) {
            Ok((text, _)) => text != self.saved,
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(_) => true,
        }
    }

    pub fn save(&mut self, cx: &mut Context<Self>) -> io::Result<()> {
        let text = self.state.read(cx).value().to_string();
        let bytes = if self.crlf {
            text.replace('\n', "\r\n")
        } else {
            text.clone()
        };
        std::fs::write(&self.path, bytes)?;
        self.mtime = mtime(&self.path);
        self.saved = text;
        self.dirty = false;
        self.conflict = false;
        cx.emit(Changed);
        Ok(())
    }

    pub fn text(&self, cx: &App) -> String {
        self.state.read(cx).value().to_string()
    }
}

impl Focusable for FileEditor {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.state.focus_handle(cx)
    }
}

impl Render for FileEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .capture_any_mouse_down(cx.listener(|this, e: &MouseDownEvent, _, _| {
                this.selecting = e.button == MouseButton::Left;
            }))
            .capture_any_mouse_up(cx.listener(|this, _, _, cx| this.copy_selection(cx)))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.copy_selection(cx)),
            )
            .child(
                Editor::new(&self.state)
                    .appearance(false)
                    .bordered(false)
                    .p(px(0.0))
                    .h(gpui::relative(1.0)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leitura_segura() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a");
        let check = |bytes: &[u8]| {
            std::fs::write(&p, bytes).unwrap();
            read(&p).ok()
        };
        assert_eq!(check("olá\n".as_bytes()), Some(("olá\n".into(), false)));
        assert_eq!(check(b"a\r\nb\r\n"), Some(("a\nb\n".into(), true)));
        assert_eq!(check(b"a\r\nb\n"), None);
        assert_eq!(check(b"\xff\xfe"), None);
        assert_eq!(check(b"a\0b"), None);
    }

    #[test]
    fn recuo_do_arquivo() {
        let size = |t: &str| (indentation(t).tab_size, indentation(t).hard_tabs);
        assert_eq!(size(""), (2, false));
        assert_eq!(size("a\n    b\n        c"), (4, false));
        assert_eq!(size("/*\n * x\n */\na\n  b"), (2, false));
        assert_eq!(size("a\n\tb"), (4, true));
    }

    #[test]
    fn linguagem_pelo_nome() {
        assert_eq!(language(Path::new("/x/main.rs")), "rust");
        assert_eq!(language(Path::new("/x/.zshrc")), "bash");
        assert_eq!(language(Path::new("/x/LICENSE")), "text");
    }
}
