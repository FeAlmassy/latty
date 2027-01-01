//! Uma cópia do projeto para cada agente do overkill, para um não mexer no arquivo do outro. É um
//! `git worktree`: outra pasta do mesmo repositório, numa branch só dela. Nada de tela.
//!
//! A cópia fica ao lado do projeto (`projeto-claude-1`), e não numa pasta escondida: caminhos como
//! `../outro` continuam valendo, e a pessoa acha o trabalho.

use std::path::{Path, PathBuf};

use lagit::git;

/// Quem está usando uma cópia fica escrito na trava do `worktree`, seguido do processo.
const MARK: &str = "overkill ";
const MOST: usize = 50;

/// Onde está uma cópia.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// O projeto de verdade.
    pub project: PathBuf,
    pub folder: PathBuf,
    pub branch: String,
    /// Onde o agente abre: o overkill pode ter sido aberto numa pasta de dentro do projeto.
    pub inside: PathBuf,
}

/// Uma cópia em uso por um agente. Ao soltar, some se ninguém mexeu nela; senão fica, para a
/// próxima vez.
pub struct Twin(pub Place);

impl Drop for Twin {
    fn drop(&mut self) {
        self.0.let_go();
    }
}

/// Dá para fazer cópias daqui? `Ok(true)`: dá, mas há mudanças sem commit, que não vão junto.
pub fn possible(root: &Path) -> Result<bool, String> {
    let top = git::top(root).map_err(|_| "esta pasta não tem Git")?;
    git::run(&top, &["rev-parse", "--verify", "-q", "HEAD"])
        .map_err(|_| "o projeto ainda não tem nenhum commit")?;
    Ok(!git::status(&top)?.changes.is_empty())
}

pub fn alive(pid: i32) -> bool {
    // SAFETY: o sinal 0 não faz nada; só diz se o processo existe
    pid > 0 && unsafe { libc::kill(pid, 0) } == 0
}

/// As pastas que o Git conhece: onde, em que branch e por que está travada.
fn known(project: &Path) -> Result<Vec<(PathBuf, String, Option<String>)>, String> {
    let out = git::run(project, &["worktree", "list", "--porcelain"])?;
    let mut all: Vec<(PathBuf, String, Option<String>)> = Vec::new();
    for line in out.lines() {
        match (line.split_once(' ').unwrap_or((line, "")), all.last_mut()) {
            (("worktree", path), _) => all.push((path.into(), String::new(), None)),
            (("branch", name), Some(last)) => {
                last.1 = name.trim_start_matches("refs/heads/").into();
            }
            (("locked", why), Some(last)) => last.2 = Some(why.into()),
            _ => {}
        }
    }
    Ok(all)
}

/// A primeira cópia livre deste agente: uma de antes, com o trabalho que ficou nela, ou uma nova.
pub fn open(root: &Path, agent: &str) -> Result<Twin, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let project = git::top(&root)?;
    let (Some(parent), Some(name)) = (project.parent(), project.file_name()) else {
        return Err("não há onde pôr a cópia".into());
    };
    let inside = root.strip_prefix(&project).unwrap_or(Path::new(""));
    let why = format!("{MARK}{}", std::process::id());
    let known = known(&project)?;
    for n in 1..=MOST {
        let folder = parent.join(format!("{}-{agent}-{n}", name.to_string_lossy()));
        let branch = format!("overkill/{agent}-{n}");
        let place = Place {
            project: project.clone(),
            inside: folder.join(inside),
            folder,
            branch,
        };
        let path = place.folder.to_string_lossy().into_owned();
        if place.folder.exists() {
            // só serve se for mesmo uma cópia nossa, e ninguém a estiver usando
            let ours = known
                .iter()
                .find(|(folder, branch, _)| *folder == place.folder && *branch == place.branch);
            let Some((_, _, lock)) = ours else {
                continue;
            };
            if let Some(lock) = lock {
                let pid = lock.strip_prefix(MARK).and_then(|p| p.parse().ok());
                if pid.is_none_or(alive) {
                    continue;
                }
                git::run(&project, &["worktree", "unlock", &path])?;
            }
            git::run(&project, &["worktree", "lock", "--reason", &why, &path])?;
            let twin = Twin(place);
            if twin.0.untouched(false) {
                // nada a perder: começa do projeto como está agora
                let now = git::run(&project, &["rev-parse", "HEAD"])?;
                git::run(&twin.0.folder, &["merge", "--ff-only", now.trim()])?;
            }
            return Ok(twin);
        }
        let used = format!("refs/heads/{}", place.branch);
        if git::run(&project, &["rev-parse", "--verify", "-q", &used]).is_ok() {
            // a pasta foi apagada, mas o trabalho ainda está na branch
            continue;
        }
        let args = [
            "worktree",
            "add",
            "--lock",
            "--reason",
            &why,
            "-b",
            &place.branch,
            &path,
            "HEAD",
        ];
        git::run(&project, &args)?;
        return Ok(Twin(place));
    }
    Err(format!("já há {MOST} cópias ao lado do projeto"))
}

impl Place {
    /// Commits que o projeto ainda não tem.
    fn ahead(&self) -> Result<usize, String> {
        let now = git::run(&self.project, &["rev-parse", "HEAD"])?;
        let range = format!("{}..{}", now.trim(), self.branch);
        let n = git::run(&self.project, &["rev-list", "--count", &range])?;
        n.trim()
            .parse()
            .map_err(|_| "resposta estranha do git".into())
    }

    /// Ninguém mexeu. `all`: nem nos arquivos que o Git ignora.
    fn untouched(&self, all: bool) -> bool {
        let ignored = if all { "--ignored" } else { "--ignored=no" };
        let changes = git::run(&self.folder, &["status", "--porcelain", ignored]);
        changes.is_ok_and(|c| c.is_empty()) && self.ahead() == Ok(0)
    }

    /// O agente fechou. Só some o que é igual ao projeto; qualquer arquivo a mais, e a pasta fica.
    fn let_go(&self) {
        let path = self.folder.to_string_lossy();
        let empty = self.untouched(true);
        git::run(&self.project, &["worktree", "unlock", &path]).ok();
        if empty && git::run(&self.project, &["worktree", "remove", &path]).is_ok() {
            // `-d` e não `-D`: o próprio Git recusa se houver o que perder
            git::run(&self.project, &["branch", "-d", &self.branch]).ok();
        }
    }

    /// Os arquivos diferentes do ponto de onde a cópia saiu.
    pub fn work(&self) -> Result<Vec<String>, String> {
        let now = git::run(&self.project, &["rev-parse", "HEAD"])?;
        let base = git::run(&self.folder, &["merge-base", now.trim(), "HEAD"])?;
        let out = git::run(&self.folder, &["diff", "--name-only", base.trim()])?;
        let mut all: Vec<String> = out.lines().map(Into::into).collect();
        let new = git::status(&self.folder)?.changes;
        all.extend(
            new.into_iter()
                .filter(|c| c.unstaged == '?')
                .map(|c| c.path),
        );
        all.sort();
        all.dedup();
        Ok(all)
    }

    /// Traz o trabalho para o projeto: um commit na cópia, e a junção. Devolve o que contar.
    pub fn bring(&self, name: &str) -> Result<String, String> {
        let changed = git::status(&self.project)?.changes;
        if changed.iter().any(|c| c.unstaged != '?') {
            return Err("O projeto tem mudanças sem commit. Faça o commit delas antes.".into());
        }
        if !git::status(&self.folder)?.changes.is_empty() {
            git::run(&self.folder, &["add", "-A"])?;
            let message = format!("Trabalho do {name} no overkill");
            git::run(&self.folder, &["commit", "-m", &message])?;
        }
        if self.ahead()? == 0 {
            return Ok(format!("O projeto já tem tudo do {name}."));
        }
        git::merge(&self.project, &self.branch, &self.branch)?;
        Ok(format!("O trabalho do {name} já está no projeto."))
    }

    /// A junção parou no meio: os dois mexeram no mesmo lugar.
    pub fn half_way(&self) -> bool {
        git::status(&self.project).is_ok_and(|s| s.merging.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(folder: &Path, name: &str, text: &str) {
        std::fs::write(folder.join(name), text).unwrap();
    }

    /// Um projeto com um commit, dentro de uma pasta só dele.
    fn project(dir: &Path) -> PathBuf {
        let root = dir.canonicalize().unwrap().join("loja");
        std::fs::create_dir_all(root.join("src")).unwrap();
        let git = |args: &[&str]| git::run(&root, args).unwrap();
        git(&["init", "-q", "-b", "main"]);
        git(&["config", "user.name", "Teste"]);
        git(&["config", "user.email", "teste@example.com"]);
        write(&root, "src/a.txt", "um\n");
        write(&root, ".gitignore", "lixo\n");
        git(&["add", "-A"]);
        git(&["commit", "-qm", "começo"]);
        root
    }

    #[test]
    fn abre_usa_e_solta() {
        let dir = tempfile::tempdir().unwrap();
        assert!(possible(dir.path()).is_err());
        let root = project(dir.path());
        assert_eq!(possible(&root), Ok(false));
        let side = |n: &str| root.with_file_name(n);
        // uma pasta da pessoa com o mesmo nome não é tocada
        std::fs::create_dir(side("loja-claude-1")).unwrap();
        let one = open(&root.join("src"), "claude").unwrap();
        assert_eq!(one.0.folder, side("loja-claude-2"));
        assert_eq!(one.0.inside, side("loja-claude-2").join("src"));
        assert!(one.0.inside.join("a.txt").exists());
        // em uso: a próxima é outra
        let two = open(&root, "claude").unwrap();
        assert_eq!(two.0.folder, side("loja-claude-3"));
        // intocada, some com a branch; mexida, fica
        write(&one.0.folder, "novo.txt", "oi\n");
        drop((one, two));
        assert!(!side("loja-claude-3").exists() && side("loja-claude-1").exists());
        let branches = git::run(&root, &["branch", "--list", "overkill/*"]).unwrap();
        assert!(branches.contains("claude-2") && !branches.contains("claude-3"));
        // e volta para o próximo agente, com o trabalho
        let again = open(&root, "claude").unwrap();
        assert_eq!(again.0.folder, side("loja-claude-2"));
        assert_eq!(again.0.work().unwrap(), ["novo.txt"]);
        // um arquivo que o Git ignora também segura a pasta
        let other = open(&root, "gemini").unwrap();
        write(&other.0.folder, "lixo", "x");
        drop(other);
        assert!(side("loja-gemini-1/lixo").exists());
    }

    #[test]
    fn traz_o_trabalho() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path());
        let (one, two) = (
            open(&root, "claude").unwrap(),
            open(&root, "gemini").unwrap(),
        );
        write(&one.0.folder, "src/a.txt", "dois\n");
        write(&one.0.folder, "b.txt", "novo\n");
        assert_eq!(one.0.work().unwrap(), ["b.txt", "src/a.txt"]);
        // com o projeto no meio de uma mudança, não mexe
        write(&root, "src/a.txt", "meu\n");
        assert_eq!(possible(&root), Ok(true));
        assert!(one.0.bring("Claude 1").is_err());
        assert_eq!(
            std::fs::read_to_string(root.join("src/a.txt")).unwrap(),
            "meu\n"
        );
        write(&root, "src/a.txt", "um\n");
        one.0.bring("Claude 1").unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("src/a.txt")).unwrap(),
            "dois\n"
        );
        assert!(root.join("b.txt").exists() && one.0.work().unwrap().is_empty());
        assert!(one.0.bring("Claude 1").unwrap().contains("já tem tudo"));
        // o outro mexeu no mesmo lugar: para no meio, para a pessoa escolher
        write(&two.0.folder, "src/a.txt", "três\n");
        assert!(two.0.bring("Gemini 1").is_err() && two.0.half_way());
        git::give_up(&root).unwrap();
        // já trazida, a cópia some; a outra tem trabalho, e fica
        let (a, b) = (one.0.folder.clone(), two.0.folder.clone());
        drop((one, two));
        assert!(!a.exists() && b.exists());
    }
}
