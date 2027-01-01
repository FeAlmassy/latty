//! O que estava aberto, guardado para o "Continuar de onde parei".

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Onde guardar. Só o programa de verdade define; sem isto, nada é guardado.
pub struct SessionFile(pub PathBuf);

impl gpui::Global for SessionFile {}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Saved {
    Explorer,
    Git(PathBuf),
    Notes,
    Terminal(PathBuf),
    Claude(PathBuf),
    Gemini(PathBuf),
    Gpt(PathBuf),
    File(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub tiles: Vec<Saved>,
    pub width: f32,
    /// A pessoa escolheu a largura.
    pub sized: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub root: PathBuf,
    pub columns: Vec<Column>,
    /// Coluna e posição do tile em uso.
    pub focus: (usize, usize),
}

impl Session {
    /// Só um terminal, ou só o explorador, é como o latty abre: não vale guardar
    /// por cima da sessão de antes.
    pub fn trivial(&self) -> bool {
        let mut all = self.columns.iter().flat_map(|c| &c.tiles);
        match (all.next(), all.next()) {
            (None, _) => true,
            (Some(one), None) => matches!(one, Saved::Terminal(_) | Saved::Explorer),
            _ => false,
        }
    }

    pub fn read(file: &Path) -> Option<Self> {
        let session: Self = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
        (!session.trivial()).then_some(session)
    }

    pub fn write(&self, file: &Path) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // troca de uma vez: se o computador desligar no meio, fica a anterior
        let new = file.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&new, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(new, file)
    }
}

/// O Claude Code tem conversa guardada desta pasta? Sem uma, `--continue` dá erro.
pub fn has_conversation(home: &Path, folder: &Path) -> bool {
    let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    let name: String = folder.to_string_lossy().chars().map(plain).collect();
    let list = std::fs::read_dir(home.join(".claude/projects").join(name));
    list.into_iter()
        .flatten()
        .flatten()
        .any(|e| e.path().extension().is_some_and(|e| e == "jsonl"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guarda_e_le() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a/sessao.json");
        let column = |tiles| Column {
            tiles,
            width: 0.4,
            sized: true,
        };
        let mut s = Session {
            root: "/x".into(),
            columns: vec![column(vec![Saved::Terminal("/x/y".into())])],
            focus: (0, 0),
        };
        assert!(s.trivial());
        s.columns.push(column(vec![Saved::File("/x/a.rs".into())]));
        s.write(&file).unwrap();
        assert_eq!(Session::read(&file), Some(s));
        std::fs::write(&file, "{").unwrap();
        assert_eq!(Session::read(&file), None);
    }

    #[test]
    fn conversa_da_pasta() {
        let home = tempfile::tempdir().unwrap();
        let talks = home.path().join(".claude/projects/-Users-a-meu-app");
        std::fs::create_dir_all(&talks).unwrap();
        let has = || has_conversation(home.path(), Path::new("/Users/a/meu.app"));
        assert!(!has());
        std::fs::write(talks.join("1.jsonl"), "").unwrap();
        assert!(has());
    }
}
