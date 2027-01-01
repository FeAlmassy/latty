//! O Python que roda as células: ligar, mandar código, interromper.

use std::{
    io::{BufRead, BufReader, Write},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
};

use futures::channel::mpsc;
use serde_json::{Value, json};

use crate::servers;

pub struct Kernel {
    child: Child,
    input: ChildStdin,
}

/// O Python escolhido e de onde ele veio.
#[derive(Clone, Debug, PartialEq)]
pub struct Python {
    pub program: PathBuf,
    /// A pasta do ambiente, se não for o Python do sistema.
    pub env: Option<PathBuf>,
}

/// O ambiente mais perto do notebook: qualquer pasta com `pyvenv.cfg`, em geral `.venv`.
pub fn environment(folder: &Path) -> Option<PathBuf> {
    let home = std::env::home_dir();
    for dir in folder.ancestors() {
        let is = |d: &Path| d.join("pyvenv.cfg").exists() && d.join("bin/python").exists();
        for name in [".venv", "venv", "env"] {
            if is(&dir.join(name)) {
                return Some(dir.join(name));
            }
        }
        // na pasta do usuário e acima, só os nomes conhecidos
        if Some(dir) == home.as_deref() || dir.parent().is_none() {
            break;
        }
        let inside = std::fs::read_dir(dir).into_iter().flatten().flatten();
        let mut found: Vec<_> = inside.map(|e| e.path()).filter(|p| is(p)).collect();
        found.sort();
        if let Some(first) = found.into_iter().next() {
            return Some(first);
        }
    }
    None
}

/// Demora: pergunta o PATH ao shell. Chame em segundo plano.
pub fn find_python(folder: &Path) -> Option<(Python, String)> {
    let path = servers::user_path();
    let python = match environment(folder) {
        Some(env) => Python {
            program: env.join("bin/python"),
            env: Some(env),
        },
        None => Python {
            program: servers::find("python3", &path)?,
            env: None,
        },
    };
    Some((python, path))
}

/// Põe os programas em Python numa pasta do usuário e diz onde.
fn scripts() -> std::io::Result<PathBuf> {
    let home = std::env::home_dir().ok_or(std::io::ErrorKind::NotFound)?;
    let dir = home.join(".cache/latty/notebook");
    std::fs::create_dir_all(&dir)?;
    for (name, text) in [
        ("kernel.py", include_str!("kernel.py")),
        ("latty_graficos.py", include_str!("latty_graficos.py")),
    ] {
        let path = dir.join(name);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text) {
            // troca de uma vez: outro notebook pode estar abrindo agora
            let new = dir.join(format!("{name}.{}", std::process::id()));
            std::fs::write(&new, text)?;
            std::fs::rename(new, path)?;
        }
    }
    Ok(dir)
}

impl Kernel {
    /// Liga o Python. As respostas chegam pelo canal, que fecha quando ele acaba.
    pub fn start(
        python: &Python,
        path: &str,
        folder: &Path,
    ) -> std::io::Result<(Self, mpsc::UnboundedReceiver<Value>)> {
        let mut command = Command::new(&python.program);
        if let Some(env) = &python.env {
            // para os `!comandos` acharem os programas do ambiente
            command.env("VIRTUAL_ENV", env);
            command.env("PATH", format!("{}:{path}", env.join("bin").display()));
        } else {
            command.env("PATH", path);
        }
        let mut child = command
            .arg("-u")
            .arg(scripts()?.join("kernel.py"))
            .current_dir(folder)
            .env("MPLBACKEND", "module://latty_graficos")
            .env("PYTHONIOENCODING", "utf-8")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            // um grupo próprio, para desligar também o que a célula abriu
            .process_group(0)
            .spawn()?;
        let input = child.stdin.take().expect("pedimos a entrada");
        let output = child.stdout.take().expect("pedimos a saída");
        let (tx, rx) = mpsc::unbounded();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else { break };
                if let Ok(message) = serde_json::from_str(&line)
                    && tx.unbounded_send(message).is_err()
                {
                    break;
                }
            }
        });
        Ok((Self { child, input }, rx))
    }

    pub fn run(&mut self, id: u64, code: &str) -> std::io::Result<()> {
        let line = json!({ "id": id, "code": code }).to_string() + "\n";
        self.input.write_all(line.as_bytes())
    }

    fn signal(&self, signal: i32, group: bool) {
        let pid = self.child.id() as i32;
        // SAFETY: o processo é nosso e ainda não foi recolhido (só no `drop`),
        // então o número não pode ser de outro.
        unsafe {
            libc::kill(if group { -pid } else { pid }, signal);
        }
    }

    /// Como o Ctrl+C.
    pub fn interrupt(&self) {
        self.signal(libc::SIGINT, true);
    }
}

impl Drop for Kernel {
    fn drop(&mut self) {
        self.signal(libc::SIGKILL, true);
        self.child.wait().ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acha_o_ambiente() {
        let dir = tempfile::tempdir().unwrap();
        let make = |p: &str| {
            let p = dir.path().join(p);
            std::fs::create_dir_all(p.join("bin")).unwrap();
            std::fs::write(p.join("bin/python"), "").unwrap();
            std::fs::write(p.join("pyvenv.cfg"), "").unwrap();
            p
        };
        let deep = dir.path().join("a/b");
        std::fs::create_dir_all(&deep).unwrap();
        let other = make("venv_ag");
        assert_eq!(environment(&deep), Some(other));
        let usual = make(".venv");
        assert_eq!(environment(&deep), Some(usual));
        let near = make("a/meu");
        assert_eq!(environment(&deep), Some(near));
    }
}
