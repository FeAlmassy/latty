//! Preferências. Ficam em `~/.config/tpp/config.toml`; tudo é opcional.
//! O modelo comentado é o `config.exemplo.toml`, na raiz do projeto.

use std::{path::PathBuf, sync::OnceLock};

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Tecla principal: "cmd", "alt" ou "ctrl".
    pub tecla: String,
    pub fonte: String,
    pub tamanho_fonte: f32,
    /// 1.0 = fundo opaco.
    pub opacidade: f32,
    /// Duração do deslize dos tiles, em milissegundos (0 desliga).
    pub animacao_ms: u64,
    /// Quanto Cmd+= / Cmd+- muda, em fração da tela.
    pub passo: f32,
    pub largura_explorador: f32,
    pub largura_editor: f32,
    pub largura_terminal: f32,
    pub largura_git: f32,
    /// Comando do Cmd+Shift+C.
    pub claude: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            // no Linux a Super costuma ser do gerenciador de janelas
            tecla: if cfg!(target_os = "macos") {
                "cmd"
            } else {
                "alt"
            }
            .into(),
            fonte: "JetBrainsMono Nerd Font".into(),
            tamanho_fonte: 15.0,
            opacidade: 0.88,
            animacao_ms: 180,
            passo: 0.05,
            largura_explorador: 0.18,
            largura_editor: 0.50,
            largura_terminal: 0.32,
            largura_git: 0.60,
            claude: "claude".into(),
        }
    }
}

fn parse(text: &str) -> Result<Config, String> {
    let c: Config = toml::from_str(text).map_err(|e| e.message().to_string())?;
    let fractions = [
        c.passo,
        c.largura_explorador,
        c.largura_editor,
        c.largura_terminal,
        c.largura_git,
    ];
    if !["cmd", "alt", "ctrl"].contains(&c.tecla.as_str()) {
        return Err("tecla deve ser cmd, alt ou ctrl".into());
    }
    if !(6.0..=60.0).contains(&c.tamanho_fonte) {
        return Err("tamanho_fonte deve ficar entre 6 e 60".into());
    }
    if !(0.0..=1.0).contains(&c.opacidade) {
        return Err("opacidade deve ficar entre 0 e 1".into());
    }
    if fractions.iter().any(|f| !(0.01..=1.0).contains(f)) {
        return Err("passo e larguras devem ficar entre 0.01 e 1".into());
    }
    Ok(c)
}

fn path() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join(".config/tpp/config.toml"))
}

fn load() -> (Config, Option<String>) {
    // os testes não podem depender das preferências de quem roda
    if cfg!(test) {
        return Default::default();
    }
    match path().map(std::fs::read_to_string) {
        Some(Ok(text)) => match parse(&text) {
            Ok(c) => (c, None),
            Err(e) => (
                Config::default(),
                Some(format!("config.toml ignorado: {e}")),
            ),
        },
        _ => Default::default(),
    }
}

fn loaded() -> &'static (Config, Option<String>) {
    static LOADED: OnceLock<(Config, Option<String>)> = OnceLock::new();
    LOADED.get_or_init(load)
}

pub fn get() -> &'static Config {
    &loaded().0
}

/// O que havia de errado no arquivo, se houver.
pub fn problem() -> Option<String> {
    loaded().1.clone()
}

/// Nome da tecla principal para mostrar na tela.
pub fn key_name() -> &'static str {
    match get().tecla.as_str() {
        "cmd" => "Cmd",
        "ctrl" => "Ctrl",
        _ => "Alt",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferencias() {
        assert_eq!(parse("").unwrap(), Config::default());
        assert_eq!(parse("animacao_ms = 0").unwrap().animacao_ms, 0);
        assert!(parse("tecla = \"x\"").is_err());
        assert!(parse("opacidade = 3.0").is_err());
        assert!(parse("palavra_errada = 1").is_err());
    }

    #[test]
    fn exemplo_bate_com_o_padrao() {
        let text = include_str!("../config.exemplo.toml");
        let on: String = text
            .lines()
            .map(|l| {
                l.strip_prefix("# ")
                    .filter(|l| l.contains(" = "))
                    .unwrap_or("")
            })
            .collect::<Vec<_>>()
            .join("\n");
        let want = Config {
            tecla: "cmd".into(),
            ..Default::default()
        };
        assert_eq!(parse(&on).unwrap(), want);
    }
}
