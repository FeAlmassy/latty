//! Como rodar o arquivo aberto.

use std::path::{Path, PathBuf};

pub struct Run {
    pub folder: PathBuf,
    /// Para o shell da pessoa.
    pub command: String,
}

/// Para nomes com espaço ou aspas.
pub fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

fn quote_path(p: &Path) -> String {
    quote(&p.to_string_lossy())
}

pub fn command(file: &Path, language: &str) -> Option<Run> {
    let folder: PathBuf = file.parent()?.into();
    let q = quote_path(file);
    // o programa compilado de um arquivo solto não suja a pasta dele
    let out = quote_path(&std::env::temp_dir().join(format!(
        "latty-rodar-{}",
        file.file_stem()?.to_string_lossy().replace(' ', "_")
    )));
    let nearest = |mark: &str| folder.ancestors().find(|d| d.join(mark).exists());
    let command = match language {
        "rust" => match nearest("Cargo.toml") {
            Some(package) => {
                return Some(Run {
                    command: cargo(package, file),
                    folder: package.into(),
                });
            }
            None => format!("rustc --edition 2024 {q} -o {out} && {out}"),
        },
        "python" => match nearest(".venv") {
            Some(d) => format!("{} {q}", quote_path(&d.join(".venv/bin/python"))),
            None => format!("python3 {q}"),
        },
        "c" => format!("cc -Wall -g {q} -o {out} && {out}"),
        "cpp" => format!("c++ -std=c++20 -Wall -g {q} -o {out} && {out}"),
        "bash" => format!("bash {q}"),
        "javascript" => format!("node {q}"),
        "go" => format!("go run {q}"),
        "lua" => format!("lua {q}"),
        _ => return None,
    };
    Some(Run { folder, command })
}

fn cargo(package: &Path, file: &Path) -> String {
    let inside = file.strip_prefix(package).unwrap_or(file);
    let name = inside
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let folder = inside.parent().unwrap_or(Path::new(""));
    if folder == Path::new("examples") {
        return format!("cargo run --example {}", quote(&name));
    }
    if folder == Path::new("src/bin") {
        return format!("cargo run --bin {}", quote(&name));
    }
    let manifest = std::fs::read_to_string(package.join("Cargo.toml")).unwrap_or_default();
    let runs = package.join("src/main.rs").exists() || manifest.contains("[[bin]]");
    // biblioteca não tem o que rodar: roda os testes
    if runs { "cargo run" } else { "cargo test" }.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn como_rodar() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        std::fs::create_dir_all(d.join("p/src/bin")).unwrap();
        std::fs::write(d.join("p/Cargo.toml"), "[package]\n").unwrap();
        let c = |f: &str, l: &str| command(&d.join(f), l).unwrap().command;
        assert_eq!(c("p/src/lib.rs", "rust"), "cargo test");
        std::fs::write(d.join("p/src/main.rs"), "").unwrap();
        assert_eq!(c("p/src/lib.rs", "rust"), "cargo run");
        assert_eq!(c("p/src/bin/x.rs", "rust"), "cargo run --bin 'x'");
        assert_eq!(c("p/examples/y.rs", "rust"), "cargo run --example 'y'");
        assert!(c("solto.rs", "rust").starts_with("rustc "));
        assert!(c("d'água.py", "python").contains(r"d'\''água.py'"));
        assert!(command(&d.join("a.txt"), "text").is_none());
    }
}
