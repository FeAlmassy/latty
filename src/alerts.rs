//! Avisos: um comando demorado terminou, ou o Claude espera a pessoa. Aqui fica só
//! o que não depende da tela; quem decide se avisa é o `Workspace`.

use std::{path::Path, time::Duration};

use lacode::run::quote;

use crate::helpers::TALK;

/// Como o Claude Code chama o latty para contar de um pedido.
pub const REQUEST: &str = "--pedido";

/// Comando mais rápido que isto não avisa.
pub const LONG: Duration = Duration::from_secs(10);

/// O programa que está com o terminal, se não for o próprio shell (`shell` é o
/// processo dele). Pergunta ao sistema, então não precisa mudar nada no zsh.
pub fn program(shell: u32) -> Option<String> {
    let (own, front) = groups(shell)?;
    // 0 ou negativo: ninguém está com o terminal
    if front == own || front as i32 <= 0 {
        return None;
    }
    let name = called(&args_of(front)).or_else(|| name_of(front));
    Some(name.unwrap_or_else(|| "comando".into()))
}

/// O nome que a pessoa digitou. O do sistema não serve: o do Claude é o número da
/// versão, e o de um script é o de quem o roda (`node`, `python`).
fn called(args: &[String]) -> Option<String> {
    let base = |text: &str| text.rsplit('/').next().unwrap_or_default().to_string();
    let name = base(args.first()?.trim_start_matches('-'));
    let low = name.to_lowercase();
    let runs_scripts = ["sh", "bash", "zsh", "node", "bun", "ruby", "perl"].contains(&&*low)
        || low.starts_with("python");
    // um comando instalado não tem extensão; `python treino.py` continua `python`
    let script = args[1..].iter().find(|a| !a.starts_with('-'));
    let script = script.map(|s| base(s)).filter(|s| {
        let plain = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
        runs_scripts && !s.is_empty() && s.chars().all(plain)
    });
    script.or(Some(name)).filter(|n| !n.is_empty())
}

/// O comando e os argumentos de um processo. Vazio se não der para saber.
#[cfg(target_os = "macos")]
fn args_of(pid: u32) -> Vec<String> {
    let mut ask = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid as libc::c_int];
    let mut read = |buffer: *mut libc::c_void, size: &mut usize| {
        // SAFETY: o sistema escreve no máximo `size` bytes; com ponteiro nulo, só diz
        // o tamanho.
        unsafe { libc::sysctl(ask.as_mut_ptr(), 3, buffer, size, std::ptr::null_mut(), 0) == 0 }
    };
    let mut size = 0;
    if !read(std::ptr::null_mut(), &mut size) {
        return Vec::new();
    }
    let mut data = vec![0u8; size];
    if !read(data.as_mut_ptr().cast(), &mut size) {
        return Vec::new();
    }
    data.truncate(size);
    split_args(&data).unwrap_or_default()
}

/// Quantos argumentos, o caminho do programa, zeros, e os argumentos. Depois deles vêm
/// as variáveis da pessoa, que não interessam.
#[cfg(target_os = "macos")]
fn split_args(data: &[u8]) -> Option<Vec<String>> {
    let (count, rest) = data.split_first_chunk::<4>()?;
    let count = usize::try_from(i32::from_ne_bytes(*count)).ok()?;
    let rest = &rest[rest.iter().position(|b| *b == 0)?..];
    let rest = &rest[rest.iter().position(|b| *b != 0)?..];
    let args = rest.split(|b| *b == 0).take(count);
    Some(args.map(|a| String::from_utf8_lossy(a).into()).collect())
}

#[cfg(not(target_os = "macos"))]
fn args_of(pid: u32) -> Vec<String> {
    let data = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let args = data.split(|b| *b == 0).filter(|a| !a.is_empty());
    args.map(|a| String::from_utf8_lossy(a).into()).collect()
}

/// Grupo do processo e grupo que está com o terminal dele.
#[cfg(target_os = "macos")]
fn groups(pid: u32) -> Option<(u32, u32)> {
    // SAFETY: a struct só tem números, então zerada é válida; o sistema escreve no
    // máximo `size` bytes nela.
    unsafe {
        let mut info: libc::proc_bsdinfo = std::mem::zeroed();
        let size = std::mem::size_of_val(&info) as libc::c_int;
        let wrote = libc::proc_pidinfo(
            pid as libc::c_int,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast(),
            size,
        );
        (wrote == size).then_some((info.pbi_pgid, info.e_tpgid))
    }
}

#[cfg(target_os = "macos")]
fn name_of(pid: u32) -> Option<String> {
    let mut name = [0u8; 256];
    // SAFETY: o sistema escreve no máximo o tamanho informado.
    let n = unsafe {
        libc::proc_name(
            pid as libc::c_int,
            name.as_mut_ptr().cast(),
            name.len() as u32,
        )
    };
    let name = name.get(..usize::try_from(n).ok()?)?;
    (!name.is_empty()).then(|| String::from_utf8_lossy(name).into_owned())
}

#[cfg(not(target_os = "macos"))]
fn groups(pid: u32) -> Option<(u32, u32)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // o nome, entre parênteses, pode ter espaços: conta a partir do último ")"
    let mut rest = stat.rsplit_once(')')?.1.split_whitespace();
    let own = rest.nth(2)?.parse().ok()?;
    let front: i32 = rest.nth(2)?.parse().ok()?;
    Some((own, front as u32))
}

#[cfg(not(target_os = "macos"))]
fn name_of(pid: u32) -> Option<String> {
    let name = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    Some(name.trim().into()).filter(|n: &String| !n.is_empty())
}

/// Ganchos do Claude Code. Com `bell`, ele toca o sino do terminal ao terminar e ao
/// pedir permissão. Com `latty` (este programa), avisa a cada pedido e antes de mexer
/// em arquivos, para a revisão saber como tudo estava. Vale só para esta vez: as
/// configurações da pessoa não mudam, e os ganchos dela continuam valendo.
///
/// Com `notes`, dá para achar os subagentes (veja `helpers`): o Claude anota ali cada conversa em
/// que entra, e o Antigravity põe ali o registro dele.
pub fn with_hooks(command: &str, bell: bool, latty: Option<&Path>, notes: Option<&Path>) -> String {
    let program = command.split_whitespace().next();
    if let (Some("agy"), Some(notes)) = (program, notes)
        && !command.contains("--log-file")
    {
        return format!("{command} --log-file {}", quote(&notes.to_string_lossy()));
    }
    let claude = program == Some("claude");
    if !claude || command.contains("--settings") || (!bell && latty.is_none()) {
        return command.into();
    }
    // o Claude Code não deixa um gancho escrever no terminal: ele devolve o que
    // quer escrever, e o Claude escreve
    let sound = serde_json::json!({ "terminalSequence": "\u{7}" }).to_string();
    let ring = serde_json::json!([{
        "type": "command",
        "command": format!("printf %s {}", quote(&sound)),
    }]);
    let mut hooks = serde_json::Map::new();
    if bell {
        hooks.insert("Stop".into(), serde_json::json!([{ "hooks": ring }]));
        let when = "permission_prompt|elicitation_dialog";
        let ring = serde_json::json!([{ "matcher": when, "hooks": ring }]);
        hooks.insert("Notification".into(), ring);
    }
    if let Some(latty) = latty {
        let tell = serde_json::json!([{
            "type": "command",
            "command": format!("{} {REQUEST}", quote(&latty.to_string_lossy())),
            "timeout": 30,
        }]);
        let asked = serde_json::json!([{ "hooks": tell }]);
        hooks.insert("UserPromptSubmit".into(), asked);
        let tools = "Edit|MultiEdit|Write|NotebookEdit|Bash";
        let tools = serde_json::json!([{ "matcher": tools, "hooks": tell }]);
        hooks.insert("PreToolUse".into(), tools);
        if let Some(notes) = notes {
            let program = quote(&latty.to_string_lossy());
            let note = format!("{program} {TALK} {}", quote(&notes.to_string_lossy()));
            let note = serde_json::json!([{ "type": "command", "command": note, "timeout": 10 }]);
            let note = serde_json::json!([{ "hooks": note }]);
            hooks.insert("SessionStart".into(), note);
        }
    }
    let settings = serde_json::json!({ "hooks": hooks });
    format!("{command} --settings {}", quote(&settings.to_string()))
}

/// "42 s", "3 min 5 s", "1 h 20 min"
pub fn took(time: Duration) -> String {
    let s = time.as_secs();
    match (s / 3600, s / 60 % 60, s % 60) {
        (0, 0, s) => format!("{s} s"),
        (0, m, 0) => format!("{m} min"),
        (0, m, s) => format!("{m} min {s} s"),
        (h, 0, _) => format!("{h} h"),
        (h, m, _) => format!("{h} h {m} min"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nome_digitado() {
        let name = |line: &str| {
            let args: Vec<_> = line.split(' ').map(String::from).collect();
            called(&args).unwrap()
        };
        assert_eq!(name("claude --continue"), "claude");
        assert_eq!(name("/usr/bin/git log"), "git");
        // um comando feito em outra linguagem
        assert_eq!(name("node /opt/homebrew/bin/gemini -m x"), "gemini");
        assert_eq!(name("node --no-warnings /opt/bin/codex"), "codex");
        assert_eq!(name("python3 treino.py"), "python3");
        assert_eq!(name("-zsh"), "zsh");
        assert_eq!(name("nvim claude"), "nvim");
        assert_eq!(called(&[]), None);
    }

    /// O sistema conta os argumentos do jeito que esperamos.
    #[test]
    fn argumentos_de_um_processo() {
        let args: Vec<_> = std::env::args().collect();
        assert_eq!(args_of(std::process::id()), args);
    }

    #[test]
    fn tempo_em_palavras() {
        let t = |s| took(Duration::from_secs(s));
        assert_eq!(
            [t(42), t(120), t(185), t(3600), t(4800)],
            ["42 s", "2 min", "3 min 5 s", "1 h", "1 h 20 min"]
        );
    }

    #[test]
    fn claude_toca_o_sino() {
        for same in ["cat", "agy", "claude --settings x", "claudete"] {
            assert_eq!(with_hooks(same, true, None, None), same);
        }
        assert_eq!(with_hooks("claude", false, None, None), "claude");
        // passa por um shell de verdade, para conferir as aspas
        let sh = |script: &str| {
            let out = std::process::Command::new("/bin/sh")
                .args(["-c", script])
                .output();
            String::from_utf8(out.unwrap().stdout).unwrap()
        };
        let notes = Path::new("/tmp/uma pasta/1");
        let agy = with_hooks("agy", true, None, Some(notes));
        assert_eq!(
            sh(&format!("echo {agy}")),
            "agy --log-file /tmp/uma pasta/1\n"
        );
        let echo = Some(Path::new("/bin/echo"));
        let line = with_hooks("claude --continue", true, echo, Some(notes));
        let args = line.strip_prefix("claude ").unwrap();
        let out = sh(&format!("printf '%s\\n' {args}"));
        let lines: Vec<_> = out.lines().collect();
        assert_eq!(lines[..2], ["--continue", "--settings"]);
        let settings: serde_json::Value = serde_json::from_str(lines[2]).unwrap();
        for event in ["Stop", "Notification"] {
            let hook = settings["hooks"][event][0]["hooks"][0]["command"].as_str();
            let said: serde_json::Value = serde_json::from_str(&sh(hook.unwrap())).unwrap();
            assert_eq!(said["terminalSequence"], "\u{7}");
        }
        for event in ["UserPromptSubmit", "PreToolUse"] {
            let hook = settings["hooks"][event][0]["hooks"][0]["command"].as_str();
            assert_eq!(sh(hook.unwrap()), "--pedido\n");
        }
        let hook = settings["hooks"]["SessionStart"][0]["hooks"][0]["command"].as_str();
        assert_eq!(sh(hook.unwrap()), "--conversa /tmp/uma pasta/1\n");
    }
}
