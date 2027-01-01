//! Liga o editor ao programa da linguagem: sugestões, explicações, ir para a
//! definição, renomear e consertos. A parte de tela é do gpui-component.

use std::{cell::RefCell, ops::Range, rc::Rc};

use anyhow::{Result, anyhow};
use gpui::{App, Entity, SharedString, Task, WeakEntity, Window};
use gpui_component::{
    RopeExt,
    input::{
        CodeActionProvider, CompletionProvider, DefinitionProvider, DocumentHighlightProvider,
        EditorState, HoverProvider, RenameProvider, Rope, SignatureHelpProvider,
    },
};
use latty_base::fuzzy;
use lsp_types::*;
use serde_json::json;

use crate::{
    editor::{FileEditor, Jump},
    edits::{self, Change},
    lsp::{self, Doc},
    servers,
};

/// Sugestões que cabem mostrar.
const MAX: usize = 60;

pub struct Assist {
    doc: Rc<Doc>,
    editor: WeakEntity<FileEditor>,
    /// A última resposta, para a próxima letra não esperar.
    last: Rc<RefCell<Option<Answered>>>,
    refresh: RefCell<Task<()>>,
}

/// Sugestões já recebidas, com as colunas do editor.
struct Answered {
    items: Vec<CompletionItem>,
    /// Começo do nome, em bytes, e a linha até ali.
    start: usize,
    before: String,
    /// Tamanho do texto sem o nome.
    rest: usize,
    /// Onde o cursor estava.
    cursor: Position,
    incomplete: bool,
}

/// O nome que está sendo digitado: começo, a linha antes dele e ele.
struct Typing {
    start: usize,
    before: String,
    word: String,
}

impl Typing {
    fn new(text: &Rope, offset: usize) -> Self {
        let start = word_start(text, offset);
        let row = text.offset_to_position(offset).line as usize;
        Self {
            start,
            before: text.slice(text.line_start_offset(row)..start).to_string(),
            word: text.slice(start..offset).to_string(),
        }
    }
}

impl Answered {
    /// Só o nome cresceu (ou encolheu) desde a resposta?
    fn serves(&self, now: &Typing, text: &Rope) -> bool {
        self.start == now.start
            && self.rest == text.len() - now.word.len()
            && self.before == now.before
    }

    fn pick(&self, now: &Typing, cursor: Position) -> Vec<CompletionItem> {
        let mut items = choose(&self.items, &now.word);
        for i in &mut items {
            // a troca vai até o cursor, que andou
            if let Some(CompletionTextEdit::Edit(e)) = &mut i.text_edit
                && e.range.end.line == cursor.line
                && e.range.end.character >= self.cursor.character
            {
                e.range.end.character =
                    e.range.end.character - self.cursor.character + cursor.character;
            }
        }
        items
    }
}

type Painter = dyn Fn(&str, &CompletionItem) -> Vec<Range<usize>>;

/// O que pintar em cada sugestão: as letras do nome digitado.
fn paint(query: &str, item: &CompletionItem) -> Vec<Range<usize>> {
    let word = &query[query.trim_end_matches(is_word).len()..];
    let mut wanted = word.chars().flat_map(char::to_lowercase).peekable();
    let mut out = Vec::new();
    for (i, c) in item.label.char_indices() {
        if wanted.peek().is_some_and(|w| c.to_lowercase().eq([*w])) {
            wanted.next();
            out.push(i..i + c.len_utf8());
        }
    }
    // nem todas acharam lugar: não pinta pela metade
    if wanted.peek().is_some() {
        out.clear();
    }
    out
}

impl Assist {
    pub fn new(doc: Rc<Doc>, editor: WeakEntity<FileEditor>) -> Self {
        Self {
            doc,
            editor,
            last: Rc::default(),
            refresh: RefCell::new(Task::ready(())),
        }
    }

    pub fn painter() -> Rc<Painter> {
        Rc::new(paint)
    }

    /// Pergunta as sugestões e guarda a resposta.
    fn suggest(
        &self,
        text: &Rope,
        offset: usize,
        cx: &mut App,
    ) -> Task<Result<Vec<CompletionItem>>> {
        let now = Typing::new(text, offset);
        // no meio de um nome, quem chamou foi a letra
        let before = if now.word.is_empty() {
            now.before
        } else {
            String::new()
        };
        let triggers = &self.doc.client.completion_triggers;
        let trigger = triggers.iter().find(|t| before.ends_with(t.as_str()));
        let mut ask = self.doc.at(text, offset);
        ask["context"] = match trigger {
            Some(t) => json!({ "triggerKind": 2, "triggerCharacter": t }),
            None => json!({ "triggerKind": 1 }),
        };
        let answer =
            self.doc
                .ask::<Option<CompletionResponse>>("textDocument/completion", text, ask, cx);
        let (text, utf16) = (text.clone(), self.doc.client.utf16);
        let answered = cx.background_executor().spawn(async move {
            let (items, incomplete) = match answer.await.map_err(|e| anyhow!(e))? {
                Some(CompletionResponse::Array(items)) => (items, false),
                Some(CompletionResponse::List(list)) => (list.items, list.is_incomplete),
                None => (Vec::new(), false),
            };
            let now = Typing::new(&text, offset);
            let cursor = text.offset_to_position(offset);
            let here = lsp_types::Range::new(text.offset_to_position(now.start), cursor);
            let answered = Answered {
                items: prepare(items, &text, here, utf16),
                start: now.start,
                rest: text.len() - now.word.len(),
                before: now.before.clone(),
                cursor,
                incomplete,
            };
            let picked = answered.pick(&now, cursor);
            Ok::<_, anyhow::Error>((answered, picked))
        });
        let last = self.last.clone();
        cx.spawn(async move |_| {
            let (answered, picked) = answered.await?;
            *last.borrow_mut() = Some(answered);
            Ok(picked)
        })
    }
}

/// Traduz as colunas e deixa toda sugestão dizendo o que trocar.
fn prepare(
    mut items: Vec<CompletionItem>,
    text: &Rope,
    here: lsp_types::Range,
    utf16: bool,
) -> Vec<CompletionItem> {
    let fix = |r: lsp_types::Range| edits::range_from_server(text, r, utf16);
    for i in &mut items {
        let edit = match i.text_edit.take() {
            Some(CompletionTextEdit::Edit(e)) => TextEdit::new(fix(e.range), e.new_text),
            Some(CompletionTextEdit::InsertAndReplace(e)) => {
                TextEdit::new(fix(e.insert), e.new_text)
            }
            None => {
                let new = i.insert_text.take().unwrap_or_else(|| i.label.clone());
                TextEdit::new(here, new)
            }
        };
        i.text_edit = Some(CompletionTextEdit::Edit(edit));
        for e in i.additional_text_edits.iter_mut().flatten() {
            e.range = fix(e.range);
        }
        i.filter_text.get_or_insert_with(|| i.label.trim().into());
        i.sort_text.get_or_insert_with(|| i.label.clone());
        i.label = shorten(i.label.trim(), 50);
        i.detail = i.detail.as_ref().map(|d| shorten(d, 40));
    }
    items
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Começo do nome que está sendo digitado.
fn word_start(text: &Rope, offset: usize) -> usize {
    let row = text.offset_to_position(offset).line as usize;
    let start = text.line_start_offset(row);
    let line = text.slice(start..offset).to_string();
    start + line.trim_end_matches(is_word).len()
}

/// Escolhe e ordena: primeiro o que começa igual, depois o que combina.
fn choose(items: &[CompletionItem], typed: &str) -> Vec<CompletionItem> {
    let folded = fuzzy::fold(typed);
    let mut found: Vec<_> = items
        .iter()
        .filter_map(|i| {
            let name = i.filter_text.as_ref().unwrap_or(&i.label);
            let name = name.trim_start();
            let rank = if name.starts_with(typed) {
                0
            } else {
                let name = fuzzy::fold(name);
                if name.starts_with(&folded) {
                    1
                } else {
                    fuzzy::score(&folded, &name)?;
                    2
                }
            };
            let order = i.sort_text.as_ref().unwrap_or(&i.label);
            Some((rank, order, i))
        })
        .collect();
    found.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    found.truncate(MAX);
    found.into_iter().map(|(_, _, i)| i.clone()).collect()
}

fn shorten(text: &str, max: usize) -> String {
    let line = text.lines().next().unwrap_or_default();
    if line.chars().count() <= max {
        return line.into();
    }
    line.chars().take(max).chain(['…']).collect()
}

impl CompletionProvider for Assist {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        _: CompletionContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let now = Typing::new(text, offset);
        let ready = self.last.borrow().as_ref().and_then(|last| {
            let good = last.serves(&now, text);
            let items = good.then(|| last.pick(&now, text.offset_to_position(offset)))?;
            (!items.is_empty()).then_some((items, last.incomplete))
        });
        if let Some((items, incomplete)) = ready {
            if incomplete {
                let fresh = self.suggest(text, offset, cx);
                *self.refresh.borrow_mut() = cx.spawn(async move |_| {
                    fresh.await.ok();
                });
            }
            return Task::ready(Ok(CompletionResponse::Array(items)));
        }
        let items = self.suggest(text, offset, cx);
        cx.spawn(async move |_| Ok(CompletionResponse::Array(items.await?)))
    }

    fn is_completion_trigger(&self, _: usize, new_text: &str, _: &mut App) -> bool {
        let mut chars = new_text.chars();
        // só ao digitar: colar um texto não abre a lista
        let (Some(c), None) = (chars.next(), chars.next()) else {
            return false;
        };
        let triggers = &self.doc.client.completion_triggers;
        is_word(c) || (!c.is_whitespace() && triggers.iter().any(|t| t.ends_with(c)))
    }
}

impl HoverProvider for Assist {
    fn hover(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Option<Hover>>> {
        let at = self.doc.at(text, offset);
        let answer = self
            .doc
            .ask::<Option<Hover>>("textDocument/hover", text, at, cx);
        let (text, utf16) = (text.clone(), self.doc.client.utf16);
        cx.background_executor().spawn(async move {
            let mut hover = answer.await.map_err(|e| anyhow!(e))?;
            if let Some(r) = hover.as_mut().and_then(|h| h.range.as_mut()) {
                *r = edits::range_from_server(&text, *r, utf16);
            }
            Ok(hover)
        })
    }
}

impl SignatureHelpProvider for Assist {
    fn signature_help(
        &self,
        text: &Rope,
        offset: usize,
        _: SignatureHelpContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Option<SignatureHelp>>> {
        let at = self.doc.at(text, offset);
        let answer = self.doc.ask("textDocument/signatureHelp", text, at, cx);
        cx.background_executor()
            .spawn(async move { answer.await.map_err(|e| anyhow!(e)) })
    }

    fn is_signature_help_trigger(&self, _: usize, new_text: &str, _: &mut App) -> bool {
        let triggers = &self.doc.client.signature_triggers;
        // `ends_with` porque o "(" pode vir junto com o ")" automático
        new_text.chars().count() <= 2 && triggers.iter().any(|t| new_text.contains(t.as_str()))
    }
}

impl DocumentHighlightProvider for Assist {
    fn document_highlights(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Vec<DocumentHighlight>>> {
        let at = self.doc.at(text, offset);
        let answer = self.doc.ask::<Option<Vec<DocumentHighlight>>>(
            "textDocument/documentHighlight",
            text,
            at,
            cx,
        );
        let (text, utf16) = (text.clone(), self.doc.client.utf16);
        cx.background_executor().spawn(async move {
            let mut all = answer.await.map_err(|e| anyhow!(e))?.unwrap_or_default();
            for h in &mut all {
                h.range = edits::range_from_server(&text, h.range, utf16);
            }
            Ok(all)
        })
    }
}

/// Coluna certa também em outro arquivo.
fn fix_place(uri: &Uri, range: lsp_types::Range, utf16: bool) -> lsp_types::Range {
    if !utf16 {
        return range;
    }
    let text = edits::to_path(uri).and_then(|p| std::fs::read_to_string(p).ok());
    text.map_or(range, |t| {
        edits::range_from_server(&Rope::from(t), range, true)
    })
}

impl DefinitionProvider for Assist {
    fn definitions(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Vec<LocationLink>>> {
        let at = self.doc.at(text, offset);
        let answer =
            self.doc
                .ask::<Option<GotoDefinitionResponse>>("textDocument/definition", text, at, cx);
        let (text, utf16) = (text.clone(), self.doc.client.utf16);
        cx.background_executor().spawn(async move {
            let plain = |l: Location| LocationLink {
                origin_selection_range: None,
                target_uri: l.uri,
                target_range: l.range,
                target_selection_range: l.range,
            };
            let mut links = match answer.await.map_err(|e| anyhow!(e))? {
                Some(GotoDefinitionResponse::Scalar(l)) => vec![plain(l)],
                Some(GotoDefinitionResponse::Array(l)) => l.into_iter().map(plain).collect(),
                Some(GotoDefinitionResponse::Link(l)) => l,
                None => Vec::new(),
            };
            for l in &mut links {
                l.target_selection_range =
                    fix_place(&l.target_uri, l.target_selection_range, utf16);
                l.origin_selection_range = l
                    .origin_selection_range
                    .map(|r| edits::range_from_server(&text, r, utf16));
            }
            Ok(links)
        })
    }
}

impl RenameProvider for Assist {
    fn rename(
        &self,
        text: &Rope,
        offset: usize,
        new_name: &str,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Vec<TextEdit>>> {
        // sem conhecer o projeto todo, renomearia só uma parte
        if self.doc.client.status().is_some() {
            return Task::ready(Err(anyhow!("ainda estou analisando; tente daqui a pouco")));
        }
        let mut ask = self.doc.at(text, offset);
        ask["newName"] = json!(new_name);
        let (doc, editor, text) = (self.doc.clone(), self.editor.clone(), text.clone());
        let old = text.word_at(offset);
        cx.spawn(async move |cx| {
            doc.client.refresh(cx).await;
            let answer = cx.update(|cx| {
                doc.ask::<Option<WorkspaceEdit>>("textDocument/rename", &text, ask, cx)
            });
            let edit = answer.await.map_err(|e| anyhow!(e))?;
            let edit = edit.ok_or(anyhow!("não dá para renomear isto"))?;
            let here = edits_here(&doc, &edit, &text)?;
            // os outros arquivos por último, quando nada mais pode falhar
            let others =
                lsp::apply_all(&doc.client, edit, Some(&doc.path), Some(&old), cx)
                    .map_err(|e| anyhow!(e))?;
            if others > 0 {
                let what = format!(
                    "Renomeado aqui e em mais {others} arquivo{}. Os abertos ainda não foram salvos.",
                    if others == 1 { "" } else { "s" }
                );
                editor.update(cx, |_, cx| cx.emit(crate::editor::Say(what))).ok();
            }
            Ok(here
                .into_iter()
                .map(|(r, new)| {
                    let range = lsp_types::Range::new(
                        text.offset_to_position(r.start),
                        text.offset_to_position(r.end),
                    );
                    TextEdit::new(range, new)
                })
                .collect())
        })
    }

    fn prepare_rename(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Option<PrepareRenameResponse>>> {
        let at = self.doc.at(text, offset);
        let answer = self.doc.ask::<Option<PrepareRenameResponse>>(
            "textDocument/prepareRename",
            text,
            at,
            cx,
        );
        let (text, utf16) = (text.clone(), self.doc.client.utf16);
        cx.background_executor().spawn(async move {
            let fix = |r| edits::range_from_server(&text, r, utf16);
            Ok(answer.await.map_err(|e| anyhow!(e))?.map(|p| match p {
                PrepareRenameResponse::Range(r) => PrepareRenameResponse::Range(fix(r)),
                PrepareRenameResponse::RangeWithPlaceholder { range, placeholder } => {
                    PrepareRenameResponse::RangeWithPlaceholder {
                        range: fix(range),
                        placeholder,
                    }
                }
                other => other,
            }))
        })
    }
}

/// As mudanças que são deste arquivo, em bytes.
fn edits_here(doc: &Doc, edit: &WorkspaceEdit, text: &Rope) -> Result<Vec<Change>> {
    let files = edits::by_file(edit.clone()).map_err(|e| anyhow!(e))?;
    let here = files.into_iter().find(|(p, _)| *p == doc.path);
    let list = here.map(|(_, l)| l).unwrap_or_default();
    edits::in_bytes(&text.to_string(), &list, doc.client.utf16)
        .ok_or(anyhow!("mudanças que se atropelam"))
}

impl CodeActionProvider for Assist {
    fn id(&self) -> SharedString {
        "lsp".into()
    }

    fn code_actions(
        &self,
        state: Entity<EditorState>,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Vec<CodeAction>>> {
        let text = state.read(cx).text().clone();
        let utf16 = self.doc.client.utf16;
        let start = edits::to_server(&text, range.start, utf16);
        let end = edits::to_server(&text, range.end, utf16);
        let near: Vec<_> = self
            .doc
            .raw
            .borrow()
            .iter()
            .filter(|d| d.range.start.line <= end.line && d.range.end.line >= start.line)
            .cloned()
            .collect();
        let ask =
            json!({ "range": { "start": start, "end": end }, "context": { "diagnostics": near } });
        let doc = self.doc.clone();
        cx.spawn(async move |cx| {
            doc.client.refresh(cx).await;
            let answer = cx.update(|cx| {
                doc.ask::<Option<CodeActionResponse>>("textDocument/codeAction", &text, ask, cx)
            });
            let all = answer.await.map_err(|e| anyhow!(e))?.unwrap_or_default();
            Ok(all
                .into_iter()
                .map(|a| match a {
                    CodeActionOrCommand::CodeAction(a) => a,
                    CodeActionOrCommand::Command(c) => CodeAction {
                        title: c.title.clone(),
                        command: Some(c),
                        ..Default::default()
                    },
                })
                // sobra só o que dá mesmo para fazer
                .filter(|a| {
                    let command = a.command.as_ref();
                    a.disabled.is_none()
                        && (a.edit.is_some()
                            || command.is_some_and(|c| doc.client.knows(&c.command)))
                })
                .collect())
        })
    }

    fn perform_code_action(
        &self,
        state: Entity<EditorState>,
        action: CodeAction,
        _: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<()>> {
        let (doc, editor) = (self.doc.clone(), self.editor.clone());
        window.spawn(cx, async move |cx| {
            // só aqui dentro: quem chamou ainda está mexendo no editor
            let text = state.read_with(cx, |s, _| s.text().clone());
            let done = async {
                if servers::is_library(&doc.path) {
                    return Err(anyhow!("isto é uma biblioteca"));
                }
                if let Some(edit) = action.edit {
                    let here = edits_here(&doc, &edit, &text)?;
                    lsp::apply_all(&doc.client, edit, Some(&doc.path), None, cx)
                        .map_err(|e| anyhow!(e))?;
                    editor.update(cx, |e, cx| e.change(here, cx))?;
                }
                if let Some(c) = action.command.filter(|c| doc.client.knows(&c.command)) {
                    doc.client.execute(c).await.map_err(|e| anyhow!(e))?;
                }
                Ok::<_, anyhow::Error>(())
            };
            if let Err(e) = done.await {
                let what = format!("Não consegui: {e}");
                editor
                    .update(cx, |_, cx| cx.emit(crate::editor::Say(what)))
                    .ok();
            }
            Ok(())
        })
    }
}

/// Todos os lugares que usam o nome no byte `offset`.
pub fn references(
    doc: &Rc<Doc>,
    text: &Rope,
    offset: usize,
    cx: &App,
) -> Task<Result<Vec<(Jump, String)>, String>> {
    let mut ask = doc.at(text, offset);
    ask["context"] = json!({ "includeDeclaration": true });
    let answer = doc.ask::<Option<Vec<Location>>>("textDocument/references", text, ask, cx);
    let (utf16, here, now) = (doc.client.utf16, doc.path.clone(), text.to_string());
    cx.background_executor().spawn(async move {
        let mut files = std::collections::HashMap::new();
        let mut out = Vec::new();
        for l in answer.await?.unwrap_or_default().into_iter().take(1000) {
            let Some(path) = edits::to_path(&l.uri) else {
                continue;
            };
            let text = files.entry(path.clone()).or_insert_with(|| {
                Rope::from(if path == here {
                    now.clone()
                } else {
                    std::fs::read_to_string(&path).unwrap_or_default()
                })
            });
            let at = edits::from_server(text, l.range.start, utf16);
            let line = if (at.line as usize) < text.lines_len() {
                text.slice_line(at.line as usize).to_string()
            } else {
                String::new()
            };
            let jump = Jump {
                path,
                line: at.line,
                column: at.character,
            };
            out.push((jump, shorten(line.trim(), 160)));
        }
        out.sort_by(|(a, _), (b, _)| (&a.path, a.line).cmp(&(&b.path, b.line)));
        Ok(out)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordem_das_sugestoes() {
        let item = |label: &str, sort: &str| CompletionItem {
            label: label.into(),
            sort_text: Some(sort.into()),
            ..Default::default()
        };
        let all = vec![
            item("HashPush", "a"),
            item("push_str", "c"),
            item("Push", "a"),
            item("push", "b"),
            item("pop", "a"),
        ];
        let got: Vec<_> = choose(&all, "pus").into_iter().map(|i| i.label).collect();
        assert_eq!(got, ["push", "push_str", "Push", "HashPush"]);
    }

    #[test]
    fn a_proxima_letra_nao_espera() {
        let text = Rope::from("x.pu");
        let here = lsp_types::Range::new(Position::new(0, 2), Position::new(0, 4));
        let names = ["push", "pull", "push_str"].map(|n| CompletionItem {
            label: n.into(),
            ..Default::default()
        });
        let now = Typing::new(&text, 4);
        let last = Answered {
            items: prepare(names.into(), &text, here, false),
            start: 2,
            before: "x.".into(),
            rest: 2,
            cursor: here.end,
            incomplete: false,
        };
        assert!(last.serves(&now, &text));
        let text = Rope::from("x.push");
        let now = Typing::new(&text, 6);
        assert!(last.serves(&now, &text));
        let got = last.pick(&now, Position::new(0, 6));
        assert_eq!(got.len(), 2);
        let Some(CompletionTextEdit::Edit(e)) = &got[0].text_edit else {
            panic!()
        };
        assert_eq!((e.range.start.character, e.range.end.character), (2, 6));
        assert_eq!(paint("x.ps", &got[0]), [0..1, 2..3]);
        assert!(paint("x.", &got[0]).is_empty());
        for other in ["y.push", "x.a.push", "x.push;"] {
            let text = Rope::from(other);
            let end = other.trim_end_matches(';').len();
            assert!(!last.serves(&Typing::new(&text, end), &text), "{other}");
        }
    }

    #[test]
    fn comeco_do_nome() {
        let text = Rope::from("um\nfoo.ação_1(x)");
        let at = text.to_string().find('(').unwrap();
        assert_eq!(text.slice(word_start(&text, at)..at).to_string(), "ação_1");
        assert_eq!(word_start(&text, 3), 3);
    }
}
