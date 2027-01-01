//! As marcas ao lado da linha: o que mudou no arquivo desde o último commit.

use std::{
    ops::Range,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};

use latty_base::theme;
use similar::{DiffOp, TextDiff};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    New,
    Changed,
    /// Havia linhas aqui. O trecho é vazio, na divisa entre duas linhas.
    Deleted,
}

impl Kind {
    pub fn color(self) -> u32 {
        let p = theme::palette();
        match self {
            Kind::New => p.green,
            Kind::Changed => p.yellow,
            Kind::Deleted => p.red,
        }
    }
}

/// O que o git sabe do arquivo.
#[derive(Clone, Default)]
pub struct Base {
    /// O texto no último commit. `None` se o arquivo não está nele.
    pub text: Option<String>,
    /// Arquivo que o git muda a cada commit ou troca de branch.
    log: Option<PathBuf>,
    when: Option<SystemTime>,
}

fn modified(path: &Path) -> Option<SystemTime> {
    path.metadata().and_then(|m| m.modified()).ok()
}

fn git(folder: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(["--no-optional-locks", "-C"])
        .arg(folder)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then_some(())?;
    String::from_utf8(out.stdout).ok()
}

impl Base {
    /// Pergunta ao git. Demora um pouco: chame fora da janela.
    pub fn read(path: &Path) -> Self {
        let find = || {
            let folder = path.parent()?;
            let log = git(folder, &["rev-parse", "--git-path", "logs/HEAD"])?;
            Some((folder, folder.join(log.trim_end_matches('\n'))))
        };
        let Some((folder, log)) = find() else {
            return Self::default();
        };
        // a hora vem antes do texto: um commit no meio faz ler de novo, e não se perde
        let when = modified(&log);
        let name = path.file_name().and_then(|n| n.to_str());
        let text = name.and_then(|n| git(folder, &["cat-file", "blob", &format!("HEAD:./{n}")]));
        Self {
            text: text.map(|t| t.replace("\r\n", "\n")),
            log: Some(log),
            when,
        }
    }

    /// Teve commit, troca de branch ou algo assim desde a leitura?
    pub fn stale(&self) -> bool {
        self.log.as_ref().is_some_and(|l| modified(l) != self.when)
    }

    pub fn has_git(&self) -> bool {
        self.log.is_some()
    }
}

/// Os trechos de `new` (em bytes) que não são como em `old`.
pub fn compare(old: &str, new: &str) -> Vec<(Range<usize>, Kind)> {
    if old == new {
        return Vec::new();
    }
    let diff = TextDiff::configure()
        // num arquivo enorme e todo diferente, responde algo menos exato em vez de demorar
        .timeout(Duration::from_millis(500))
        .diff_lines(old, new);
    // onde cada linha começa, e o fim do texto
    let mut starts = vec![0];
    starts.extend(new.split_inclusive('\n').scan(0, |at, line| {
        *at += line.len();
        Some(*at)
    }));
    let mut marks = Vec::new();
    let mut mark = |from: usize, to: usize, kind| {
        if from < to || kind == Kind::Deleted {
            marks.push((starts[from]..starts[to], kind));
        }
    };
    for op in diff.ops() {
        match *op {
            DiffOp::Equal { .. } => {}
            DiffOp::Delete { new_index, .. } => mark(new_index, new_index, Kind::Deleted),
            DiffOp::Insert {
                new_index, new_len, ..
            } => mark(new_index, new_index + new_len, Kind::New),
            DiffOp::Replace {
                old_len,
                new_index,
                new_len,
                ..
            } => {
                // trocou 1 linha por 3: uma mudou, e duas são novas
                let changed = new_index + old_len.min(new_len);
                mark(new_index, changed, Kind::Changed);
                mark(changed, new_index + new_len, Kind::New);
            }
        }
    }
    marks
}

/// Onde começa cada mudança. Marcas encostadas (uma linha mudada e as novas logo abaixo)
/// são uma mudança só.
pub fn places(marks: Vec<Range<usize>>) -> Vec<usize> {
    let mut places = Vec::new();
    let mut end = None;
    for m in marks {
        if end != Some(m.start) {
            places.push(m.start);
        }
        end = Some(m.end);
    }
    places
}

#[cfg(test)]
mod tests {
    use super::*;
    use Kind::*;

    #[test]
    fn encostadas_contam_como_uma() {
        assert_eq!(places(vec![2..4, 4..8, 9..9, 12..14]), [2, 9, 12]);
        assert!(places(Vec::new()).is_empty());
    }

    #[test]
    fn o_que_mudou() {
        let c = |old, new| compare(old, new);
        assert_eq!(c("a\nb\n", "a\nb\n"), []);
        assert_eq!(
            c("a\nb\nc\n", "a\nX\nc\nd\n"),
            [(2..4, Changed), (6..8, New)]
        );
        // linha em branco nova: o trecho tem a quebra, senão pareceria uma divisa
        assert_eq!(c("a\nb\n", "a\n\nb\n"), [(2..3, New)]);
        assert_eq!(c("a\nb\nc\n", "a\nc\n"), [(2..2, Deleted)]);
        assert_eq!(c("a\nb\n", "a\n"), [(2..2, Deleted)]);
        assert_eq!(c("a\n", ""), [(0..0, Deleted)]);
        assert_eq!(c("", "é\nb"), [(0..4, New)]);
        // uma linha virou três
        assert_eq!(
            c("a\nb\nc\n", "a\nX\nY\nZ\nc\n"),
            [(2..4, Changed), (4..8, New)]
        );
        // três viraram uma
        assert_eq!(c("a\n1\n2\n3\nc\n", "a\nX\nc\n"), [(2..4, Changed)]);
    }
}
