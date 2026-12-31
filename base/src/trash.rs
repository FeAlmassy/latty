//! A Lixeira do sistema.

use std::path::Path;

/// Manda para a Lixeira. Se não der, não apaga nada.
pub fn trash(path: &Path) -> Result<(), String> {
    let mut cmd = if cfg!(target_os = "macos") {
        std::process::Command::new("/usr/bin/trash")
    } else {
        let mut c = std::process::Command::new("gio");
        c.args(["trash", "--"]);
        c
    };
    match cmd.arg(path).output() {
        Ok(out) if out.status.success() => Ok(()),
        Ok(out) => Err(String::from_utf8_lossy(&out.stderr).trim().to_string()),
        Err(e) => Err(format!("não consegui usar a Lixeira: {e}")),
    }
}
