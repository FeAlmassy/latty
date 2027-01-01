//! Mexer em commits e tags: desfazer, corrigir, inverter, copiar. Nada de tela aqui.

use std::path::Path;

use crate::git::{Commit, LOG, Output, exec_bytes, merging, parse_log, run, status};

#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub name: String,
    /// O commit em que ela está.
    pub commit: Commit,
}

/// As tags, da mais nova à mais antiga.
pub fn tags(root: &Path) -> Result<Vec<Tag>, String> {
    // numa tag com mensagem, o commit é o *objectname
    let format = "--format=%(refname:strip=2)%00%(objectname)%00%(*objectname)%00%(creatordate:format:%d/%m/%y %H:%M)%00%(creatordate:unix)%00%(contents:subject)";
    let out = run(
        root,
        &["for-each-ref", "--sort=-creatordate", format, "refs/tags"],
    )?;
    let one = |line: &str| {
        let f: Vec<&str> = line.splitn(6, '\0').collect();
        let [name, hash, inner, date, when, subject] = f[..] else {
            return None;
        };
        let hash = if inner.is_empty() { hash } else { inner };
        Some(Tag {
            name: name.into(),
            commit: Commit {
                hash: hash.into(),
                short: hash.chars().take(7).collect(),
                date: date.into(),
                when: when.parse().unwrap_or(0),
                subject: subject.into(),
                ..Default::default()
            },
        })
    };
    Ok(out.lines().filter_map(one).collect())
}

pub fn create_tag(root: &Path, name: &str, hash: &str) -> Result<(), String> {
    let full = format!("refs/tags/{name}");
    if name.starts_with('-') || run(root, &["check-ref-format", &full]).is_err() {
        return Err(format!("\"{name}\" não serve como nome de tag."));
    }
    run(root, &["tag", "--no-sign", name, hash])
        .map(drop)
        .map_err(|e| {
            if e.contains("already exists") {
                format!("Já existe uma tag \"{name}\".")
            } else {
                e
            }
        })
}

pub fn delete_tag(root: &Path, name: &str) -> Result<(), String> {
    run(root, &["tag", "-d", name]).map(drop)
}

pub fn push_tag(root: &Path, name: &str) -> Result<(), String> {
    run(root, &["push", "origin", &format!("refs/tags/{name}")]).map(drop)
}

/// Por onde a branch atual passou, inclusive commits que nenhuma branch tem mais.
pub fn moves(root: &Path) -> Result<Vec<Commit>, String> {
    if run(root, &["rev-parse", "-q", "--verify", "HEAD"]).is_err() {
        return Ok(Vec::new());
    }
    // %gs: o que foi feito, no lugar do assunto do commit
    let format = LOG.replace("%s", "%gs");
    let out = run(
        root,
        &[
            "log",
            "-g",
            "-n200",
            "--no-show-signature",
            "--date=format:%d/%m/%y %H:%M",
            &format,
            "HEAD",
            "--",
        ],
    )?;
    Ok(parse_log(&out))
}

/// Busca as novidades do servidor sem mudar nenhum arquivo.
pub fn fetch(root: &Path) -> Result<(), String> {
    run(root, &["fetch", "--all", "-q"]).map(drop)
}

/// O último commit, se ainda dá para mexer nele sem atrapalhar ninguém.
fn last(root: &Path) -> Result<String, String> {
    free(root)?;
    let hash = run(root, &["rev-parse", "-q", "--verify", "HEAD"])
        .map_err(|_| "Ainda não há nenhum commit.".to_string())?;
    let hash = hash.trim().to_string();
    if !run(root, &["branch", "-r", "--contains", &hash])?
        .trim()
        .is_empty()
    {
        return Err("O último commit já foi enviado. Na aba 3, i inverte ele sem apagar.".into());
    }
    Ok(hash)
}

/// Não há nada pela metade.
fn free(root: &Path) -> Result<(), String> {
    let s = status(root)?;
    if s.merging.is_some() || s.rebasing || picking(root) {
        return Err("Há uma junção pela metade neste repositório. Termine ela antes.".into());
    }
    Ok(())
}

fn picking(root: &Path) -> bool {
    ["CHERRY_PICK_HEAD", "REVERT_HEAD"]
        .iter()
        .any(|h| run(root, &["rev-parse", "-q", "--verify", h]).is_ok())
}

fn parents(root: &Path, hash: &str) -> Result<usize, String> {
    let out = run(root, &["rev-list", "--parents", "-n1", hash, "--"])?;
    Ok(out.split_whitespace().count().saturating_sub(1))
}

/// Desfaz o último commit. O que havia nele volta a ficar marcado; nenhum arquivo muda.
pub fn undo(root: &Path) -> Result<(), String> {
    let hash = last(root)?;
    match parents(root, &hash)? {
        0 => Err("É o primeiro commit do repositório; não dá para desfazer.".into()),
        1 => run(root, &["reset", "--soft", "HEAD~1"]).map(drop),
        _ => Err("O último commit é uma junção; não dá para desfazer por aqui.".into()),
    }
}

/// Põe o que está marcado dentro do último commit.
pub fn amend(root: &Path) -> Result<(), String> {
    last(root)?;
    run(root, &["commit", "--amend", "--no-edit"]).map(drop)
}

/// Troca a primeira linha da mensagem do último commit. O resto dela e os arquivos ficam.
pub fn reword(root: &Path, subject: &str) -> Result<(), String> {
    last(root)?;
    let old = run(
        root,
        &["show", "-s", "--no-show-signature", "--format=%b", "HEAD"],
    )?;
    let text = format!("{subject}\n\n{}", old.trim());
    run(
        root,
        &["commit", "--amend", "--only", "-m", text.trim_end()],
    )
    .map(drop)
}

/// Um commit novo que faz o contrário deste.
pub fn revert(root: &Path, hash: &str) -> Result<(), String> {
    let mut args = vec!["revert", "--no-edit"];
    // numa junção, desfaz o que veio da outra branch
    if parents(root, hash)? > 1 {
        args.extend(["-m", "1"]);
    }
    args.push(hash);
    replay(root, &args, "revert")
}

/// Repete um commit de outra branch em cima da atual.
pub fn pick(root: &Path, hash: &str) -> Result<(), String> {
    if parents(root, hash)? > 1 {
        return Err("Este commit é uma junção. Copie os commits dela um a um.".into());
    }
    let inside = ["merge-base", "--is-ancestor", hash, "HEAD"];
    if run(root, &inside).is_ok() {
        return Err("Este commit já está nesta branch.".into());
    }
    replay(root, &["cherry-pick", hash], "cherry-pick")
}

/// Ou dá certo inteiro, ou fica tudo como antes.
fn replay(root: &Path, args: &[&str], what: &str) -> Result<(), String> {
    free(root)?;
    // com tudo em commits, desistir no meio é sempre seguro
    if status(root)?.changes.iter().any(|c| c.unstaged != '?') {
        return Err("Há mudanças sem commit. Faça o commit ou guarde (g na aba 1) antes.".into());
    }
    let args = [&["-c", "rerere.enabled=false"], args].concat();
    let Err(e) = run(root, &args) else {
        return Ok(());
    };
    if !picking(root) && !merging(root) {
        return Err(e);
    }
    let clash = status(root)?.conflicts() > 0;
    run(root, &[what, "--abort"]).map_err(|e| format!("Não consegui voltar atrás: {e}"))?;
    Err(if clash {
        "Não fiz, e está tudo como antes: ele muda as mesmas linhas que outro commit daqui.".into()
    } else {
        "Não fiz, e está tudo como antes: o que ele muda já está assim.".into()
    })
}

/// O endereço do repositório no navegador, se o servidor for um site.
pub fn web(root: &Path) -> Option<String> {
    let url = run(root, &["remote", "get-url", "origin"]).ok()?;
    web_of(url.trim())
}

fn web_of(url: &str) -> Option<String> {
    let rest = if let Some(rest) = url.strip_prefix("https://") {
        rest.to_string()
    } else if let Some(rest) = url.strip_prefix("ssh://") {
        rest.to_string()
    } else {
        // git@github.com:dono/projeto.git
        let (host, path) = url.split_once(':')?;
        if host.contains('/') || !host.contains('@') {
            return None;
        }
        format!("{host}/{path}")
    };
    let (host, path) = rest.split_once('/')?;
    // sem o usuário nem a senha, que podem estar no endereço
    let host = host.rsplit('@').next()?;
    let path = path.trim_end_matches('/').trim_end_matches(".git");
    Some(format!("https://{host}/{path}"))
}

/// Confere se o git tem este commit ou tag, para não abrir uma página que não existe.
pub fn sent(root: &Path, hash: &str) -> bool {
    run(root, &["branch", "-r", "--contains", hash]).is_ok_and(|o| !o.trim().is_empty())
}

/// Faz um commit com título e, se houver, descrição.
pub fn commit(root: &Path, title: &str, body: &str) -> Result<(), String> {
    let mut args = vec!["commit", "-m", title];
    if !body.is_empty() {
        args.extend(["-m", body]);
    }
    let (ok, out, err): (bool, Vec<u8>, String) = (exec_bytes(root, None, &args, &[]) as Output)?;
    if ok {
        return Ok(());
    }
    let out = String::from_utf8_lossy(&out);
    Err(if err.trim().is_empty() {
        out.trim()
    } else {
        err.trim()
    }
    .to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{History, create_branch, history, tests::repo};

    fn save(root: &Path, file: &str, text: &str, message: &str) {
        std::fs::write(root.join(file), text).unwrap();
        run(root, &["add", "-A"]).unwrap();
        run(root, &["commit", "-qm", message]).unwrap();
    }

    fn subjects(root: &Path) -> Vec<String> {
        let all = history(root, History::Here).unwrap();
        all.into_iter().map(|c| c.subject).collect()
    }

    fn read(root: &Path, file: &str) -> String {
        std::fs::read_to_string(root.join(file)).unwrap()
    }

    #[test]
    fn desfazer_corrigir_e_reescrever() {
        let dir = repo();
        let root = dir.path();
        assert!(undo(root).unwrap_err().contains("nenhum commit"));
        save(root, "a", "1\n", "um");
        assert!(undo(root).unwrap_err().contains("primeiro"));
        save(root, "a", "2\n", "dois\n\ncom corpo");

        undo(root).unwrap();
        assert_eq!(
            (subjects(root), read(root, "a")),
            (vec!["um".into()], "2\n".into())
        );
        assert_eq!(status(root).unwrap().changes[0].staged, 'M');
        run(root, &["commit", "-qm", "dois\n\ncom corpo"]).unwrap();

        // reescrever não leva junto o que está marcado
        std::fs::write(root.join("b"), "b\n").unwrap();
        run(root, &["add", "b"]).unwrap();
        reword(root, "DOIS").unwrap();
        assert_eq!(
            run(root, &["log", "-1", "--format=%B"]).unwrap().trim(),
            "DOIS\n\ncom corpo"
        );
        assert_eq!(status(root).unwrap().changes.len(), 1);
        // corrigir leva
        amend(root).unwrap();
        assert!(status(root).unwrap().changes.is_empty());
        assert_eq!(subjects(root), ["DOIS", "um"]);
        // e nada se perde: por onde passou continua na lista
        assert!(moves(root).unwrap().len() >= 5);
    }

    #[test]
    fn o_que_foi_enviado_nao_muda() {
        let (dir, remote) = (repo(), tempfile::tempdir().unwrap());
        let root = dir.path();
        run(remote.path(), &["init", "-q", "--bare"]).unwrap();
        run(
            root,
            &["remote", "add", "origin", remote.path().to_str().unwrap()],
        )
        .unwrap();
        save(root, "a", "1\n", "um");
        save(root, "a", "2\n", "dois");
        crate::git::push(root, &status(root).unwrap()).unwrap();
        for done in [undo(root), amend(root), reword(root, "x")] {
            assert!(done.unwrap_err().contains("já foi enviado"));
        }
        assert_eq!(subjects(root), ["dois", "um"]);
        fetch(root).unwrap();
        create_tag(root, "v1", "HEAD").unwrap();
        push_tag(root, "v1").unwrap();
        assert_eq!(run(remote.path(), &["tag"]).unwrap().trim(), "v1");
    }

    #[test]
    fn inverter_e_copiar() {
        let dir = repo();
        let root = dir.path();
        save(root, "a", "1\n", "um");
        create_branch(root, "ideia").unwrap();
        save(root, "b", "b\n", "traz b");
        let b = run(root, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_string();
        save(root, "a", "ideia\n", "muda a");
        let clash = run(root, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_string();
        run(root, &["switch", "-q", "main"]).unwrap();
        save(root, "a", "main\n", "outro a");

        pick(root, &b).unwrap();
        assert_eq!(read(root, "b"), "b\n");
        // conflito: volta tudo, e o arquivo solto fica
        std::fs::write(root.join("solto"), "s").unwrap();
        let before = run(root, &["rev-parse", "HEAD"]).unwrap();
        assert!(pick(root, &clash).unwrap_err().contains("como antes"));
        assert!(pick(root, &b).unwrap_err().contains("como antes"));
        assert_eq!(run(root, &["rev-parse", "HEAD"]).unwrap(), before);
        assert_eq!(
            (read(root, "a"), read(root, "solto")),
            ("main\n".into(), "s".into())
        );
        assert!(!picking(root));
        assert!(pick(root, before.trim()).unwrap_err().contains("já está"));

        revert(root, before.trim()).unwrap();
        assert!(!root.join("b").exists());
        // com mudança sem commit, nem começa
        std::fs::write(root.join("a"), "x\n").unwrap();
        assert!(
            revert(root, before.trim())
                .unwrap_err()
                .contains("sem commit")
        );
        assert_eq!(read(root, "a"), "x\n");
    }

    #[test]
    fn inverter_uma_juncao() {
        let dir = repo();
        let root = dir.path();
        save(root, "a", "1\n", "um");
        create_branch(root, "ideia").unwrap();
        save(root, "b", "b\n", "traz b");
        run(root, &["switch", "-q", "main"]).unwrap();
        run(root, &["merge", "-q", "--no-ff", "-m", "junta", "ideia"]).unwrap();
        assert!(undo(root).unwrap_err().contains("junção"));
        revert(root, "HEAD").unwrap();
        assert!(!root.join("b").exists());
    }

    #[test]
    fn tags_de_todo_tipo() {
        let dir = repo();
        let root = dir.path();
        save(root, "a", "1\n", "um");
        let head = run(root, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_string();
        create_tag(root, "v1", &head).unwrap();
        run(root, &["tag", "-a", "v2", "-m", "com mensagem"]).unwrap();
        let all = tags(root).unwrap();
        assert_eq!(all.len(), 2);
        assert!(all.iter().all(|t| t.commit.hash == head), "{all:?}");
        assert!(
            create_tag(root, "v1", &head)
                .unwrap_err()
                .contains("Já existe")
        );
        assert!(create_tag(root, "a b", &head).is_err() && create_tag(root, "-d", &head).is_err());
        delete_tag(root, "v1").unwrap();
        assert_eq!(tags(root).unwrap()[0].name, "v2");
    }

    #[test]
    fn endereco_no_navegador() {
        let site = Some("https://github.com/dono/projeto".to_string());
        for url in [
            "https://github.com/dono/projeto.git",
            "https://nome:segredo@github.com/dono/projeto",
            "git@github.com:dono/projeto.git",
            "ssh://git@github.com/dono/projeto.git",
        ] {
            assert_eq!(web_of(url), site, "{url}");
        }
        assert_eq!(web_of("/Users/x/projeto"), None);
        assert_eq!(web_of("../a:b"), None);
    }
}
