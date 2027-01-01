//! Arquivos arrastados para dentro de um terminal: viram o caminho deles, escrito na linha.

use std::{
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

/// Por quanto tempo guardar a cópia de um print.
const KEEP: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Do jeito que o shell entende, com `\` antes do que é especial. É também como o
/// Claude reconhece uma imagem. `None` se o nome tem algo que não dá para escrever: uma
/// quebra de linha no nome seria um Enter.
fn escape(path: &Path) -> Option<String> {
    let text = path.to_str()?;
    if text.chars().any(char::is_control) {
        return None;
    }
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii() && !c.is_ascii_alphanumeric() && !"/._-+,:@%=".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    Some(out)
}

/// O que escrever no terminal. Termina com espaço, para continuar digitando.
pub fn text(paths: &[PathBuf]) -> String {
    let all = paths.iter().filter_map(|p| escape(p));
    all.map(|p| p + " ").collect()
}

/// O print arrastado direto da miniatura do Mac é um arquivo provisório, que some logo
/// depois. Guarda uma cópia em `folder`, para o Claude ainda achar quando for olhar.
pub fn keep(path: &Path, folder: &Path) -> PathBuf {
    let passing = path.components().any(|c| c.as_os_str() == "TemporaryItems");
    if !passing || !path.is_file() {
        return path.into();
    }
    let copy = || {
        let mut dir = std::fs::DirBuilder::new();
        dir.recursive(true).mode(0o700).create(folder).ok()?;
        let now = SystemTime::now();
        for old in std::fs::read_dir(folder).ok()?.flatten() {
            let made = old.metadata().and_then(|m| m.modified()).ok();
            let age = made.and_then(|t| now.duration_since(t).ok());
            if age.is_some_and(|a| a > KEEP) {
                std::fs::remove_file(old.path()).ok();
            }
        }
        let n = now.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_millis();
        let to = folder.join(format!("{n}-{}", path.file_name()?.to_str()?));
        // lê e grava, em vez de copiar, para a data ser a de agora
        std::fs::write(&to, std::fs::read(path).ok()?).ok()?;
        Some(to)
    };
    copy().unwrap_or_else(|| path.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caminho_para_o_terminal() {
        let p = |all: &[&str]| text(&all.iter().map(PathBuf::from).collect::<Vec<_>>());
        assert_eq!(p(&["/a/b-1.png"]), "/a/b-1.png ");
        assert_eq!(
            p(&["/a/Captura de Tela (1).png", "/ação/$x'.txt"]),
            "/a/Captura\\ de\\ Tela\\ \\(1\\).png /ação/\\$x\\'.txt "
        );
        // nunca pode apertar Enter sozinho
        assert_eq!(p(&["/a/x\nrm -rf b", "/a/ok"]), "/a/ok ");
    }

    #[test]
    fn print_provisorio_ganha_copia() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("TemporaryItems/x"), dir.path().join("c"));
        std::fs::create_dir_all(&from).unwrap();
        let shot = from.join("Tela 1.png");
        std::fs::write(&shot, "img").unwrap();
        std::fs::create_dir(&to).unwrap();
        std::fs::write(to.join("velho"), "").unwrap();
        let old = std::fs::File::options()
            .write(true)
            .open(to.join("velho"))
            .unwrap();
        old.set_modified(SystemTime::now() - KEEP * 2).unwrap();
        let copy = keep(&shot, &to);
        std::fs::remove_file(&shot).unwrap();
        assert_eq!(std::fs::read(&copy).unwrap(), b"img");
        assert!(copy.to_str().unwrap().ends_with("-Tela 1.png"));
        assert!(!to.join("velho").exists());
        // os outros ficam onde estão
        let plain = dir.path().join("a.txt");
        std::fs::write(&plain, "").unwrap();
        assert_eq!(keep(&plain, &to), plain);
    }
}
