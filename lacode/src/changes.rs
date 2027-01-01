//! As marcas ao lado da linha: o que mudou no arquivo desde o último commit.

use std::{
    ops::Range,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};

use latty_base::theme;
use similar::{DiffTag, TextDiff};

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

/// Uma mudança: as linhas de antes e o trecho (em bytes) que ficou no lugar delas.
#[derive(Clone, PartialEq, Debug)]
pub struct Hunk {
    pub old: String,
    pub new: Range<usize>,
}

/// Onde cada linha começa, e o fim do texto.
fn starts(text: &str) -> Vec<usize> {
    let ends = text.split_inclusive('\n').scan(0, |at, line| {
        *at += line.len();
        Some(*at)
    });
    std::iter::once(0).chain(ends).collect()
}

fn diff<'a>(old: &'a str, new: &'a str) -> TextDiff<'a, 'a, 'a, str> {
    TextDiff::configure()
        // num arquivo enorme e todo diferente, responde algo menos exato em vez de demorar
        .timeout(Duration::from_millis(500))
        .diff_lines(old, new)
}

/// Os trechos de `new` (em bytes) que não são como em `old`.
pub fn compare(old: &str, new: &str) -> Vec<(Range<usize>, Kind)> {
    if old == new {
        return Vec::new();
    }
    let starts = starts(new);
    let mut marks = Vec::new();
    let mut mark = |from: usize, to: usize, kind| {
        if from < to || kind == Kind::Deleted {
            marks.push((starts[from]..starts[to], kind));
        }
    };
    for op in diff(old, new).ops() {
        let (old, new) = (op.old_range(), op.new_range());
        match op.tag() {
            DiffTag::Equal => {}
            DiffTag::Delete => mark(new.start, new.start, Kind::Deleted),
            DiffTag::Insert => mark(new.start, new.end, Kind::New),
            DiffTag::Replace => {
                // trocou 1 linha por 3: uma mudou, e duas são novas
                let changed = new.start + old.len().min(new.len());
                mark(new.start, changed, Kind::Changed);
                mark(changed, new.end, Kind::New);
            }
        }
    }
    marks
}

/// As mudanças, com o que havia antes em cada uma.
pub fn hunks(old: &str, new: &str) -> Vec<Hunk> {
    let (from, to) = (starts(old), starts(new));
    let diff = diff(old, new);
    let changed = diff.ops().iter().filter(|op| op.tag() != DiffTag::Equal);
    changed
        .map(|op| {
            let (o, n) = (op.old_range(), op.new_range());
            Hunk {
                old: old[from[o.start]..from[o.end]].into(),
                new: to[n.start]..to[n.end],
            }
        })
        .collect()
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
    fn desfazer_cada_trecho_volta_ao_de_antes() {
        for (old, new) in [
            ("a\nb\nc\n", "a\nX\nY\nc\nd\n"),
            ("a\nb\nc\n", "a\n"),
            ("a\nb", "a\nb\n"),
            ("é\n\nb\n", "\nb\nc"),
            ("a\n", ""),
            ("", "a\nb"),
            ("1\n2\n3\n4\n5\n", "2\nx\n4\n"),
        ] {
            let mut text = new.to_string();
            for h in hunks(old, new).into_iter().rev() {
                text.replace_range(h.new, &h.old);
            }
            assert_eq!(text, old, "{new:?}");
        }
        let all = hunks("a\nb\nc\n", "a\nX\nY\nc\n");
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].old.as_str(), all[0].new.clone()), ("b\n", 2..6));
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
