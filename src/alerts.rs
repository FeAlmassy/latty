//! Avisos: um comando demorado terminou, ou o Claude espera a pessoa. Aqui fica só
//! o que não depende da tela; quem decide se avisa é o `Workspace`.

use std::{path::Path, time::Duration};

use lacode::run::quote;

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
    Some(name_of(front).unwrap_or_else(|| "comando".into()))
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
pub fn with_hooks(command: &str, bell: bool, latty: Option<&Path>) -> String {
    let claude = command.split_whitespace().next() == Some("claude");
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
            assert_eq!(with_hooks(same, true, None), same);
        }
        assert_eq!(with_hooks("claude", false, None), "claude");
        // passa por um shell de verdade, para conferir as aspas
        let sh = |script: &str| {
            let out = std::process::Command::new("/bin/sh")
                .args(["-c", script])
                .output();
            String::from_utf8(out.unwrap().stdout).unwrap()
        };
        let line = with_hooks("claude --continue", true, Some(Path::new("/bin/echo")));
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
    }
}
