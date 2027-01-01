//! Tarefas e listas no texto de uma nota, sem tela. As posições são em bytes.

use std::ops::Range;

const TODO: &str = "- [ ] ";
const DONE: &str = "- [x] ";

/// Uma troca no texto, e onde o cursor fica.
#[derive(Debug, PartialEq)]
pub struct Edit {
    pub range: Range<usize>,
    pub text: String,
    pub cursor: usize,
}

/// A linha em que a posição está.
fn line(text: &str, at: usize) -> Range<usize> {
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
    start..end
}

/// O espaço do começo, e o sinal de lista que vem depois dele.
fn marker(line: &str) -> (&str, &str) {
    let indent = line.len() - line.trim_start().len();
    let (indent, rest) = line.split_at(indent);
    let found = [TODO, DONE, "- [X] ", "- ", "* "];
    let found = found.into_iter().find(|m| rest.starts_with(m));
    (indent, &rest[..found.map_or(0, str::len)])
}

/// Linha comum vira tarefa; tarefa fica feita, e feita volta a ficar por fazer.
pub fn check(text: &str, at: usize) -> Edit {
    let line = line(text, at);
    let (indent, old) = marker(&text[line.clone()]);
    let new = if old == TODO { DONE } else { TODO };
    let start = line.start + indent.len();
    let range = start..start + old.len();
    // o cursor fica na mesma letra; em cima do sinal, vai para depois dele
    let cursor = if at >= range.end {
        at - old.len() + new.len()
    } else {
        start + new.len()
    };
    Edit {
        range,
        text: new.into(),
        cursor,
    }
}

/// O Enter: numa lista, a linha nova já vem com o sinal; num item vazio, a lista acaba.
pub fn new_line(text: &str, selected: Range<usize>) -> Edit {
    let line = line(text, selected.start);
    let (indent, mark) = marker(&text[line.clone()]);
    let body = line.start + indent.len() + mark.len();
    if !mark.is_empty() && selected.is_empty() && text[body..line.end].trim().is_empty() {
        return Edit {
            range: line.clone(),
            text: String::new(),
            cursor: line.start,
        };
    }
    let mark = if mark.starts_with("- [") { TODO } else { mark };
    let new = match selected.start {
        at if at >= body => format!("\n{indent}{mark}"),
        // antes do texto do item: só desce a linha
        _ => "\n".into(),
    };
    Edit {
        cursor: selected.start + new.len(),
        range: selected,
        text: new,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Aplica a mudança e mostra o cursor com uma barra.
    fn show(text: &str, e: Edit) -> String {
        let mut text = text.to_string();
        text.replace_range(e.range, &e.text);
        text.insert(e.cursor, '|');
        text
    }

    #[test]
    fn marcar_tarefa() {
        let go = |text: &str| {
            let at = text.find('|').unwrap();
            let text = text.replace('|', "");
            show(&text, check(&text, at))
        };
        assert_eq!(go("a\npão| x\nb"), "a\n- [ ] pão| x\nb");
        assert_eq!(go("  - [ ] pão|"), "  - [x] pão|");
        assert_eq!(go("- [x] |pão"), "- [ ] |pão");
        assert_eq!(go("- pão|"), "- [ ] pão|");
        assert_eq!(go("|- [ ] pão"), "- [x] |pão");
        assert_eq!(go("|"), "- [ ] |");
    }

    #[test]
    fn enter_continua_a_lista() {
        let go = |text: &str| {
            let at = text.find('|').unwrap();
            let text = text.replace('|', "");
            show(&text, new_line(&text, at..at))
        };
        assert_eq!(go("- [x] pão|\nb"), "- [x] pão\n- [ ] |\nb");
        assert_eq!(go("  * pão|"), "  * pão\n  * |");
        assert_eq!(go("a\n- [ ] |\nb"), "a\n|\nb");
        assert_eq!(go("|- pão"), "\n|- pão");
        assert_eq!(go("olá|"), "olá\n|");
        assert_eq!(go("  olá|"), "  olá\n  |");
        // com algo selecionado, troca a seleção
        assert_eq!(show("abc", new_line("abc", 1..2)), "a\n|c");
    }
}
