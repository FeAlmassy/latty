//! Preferências. Ficam em `~/.config/latty/config.toml`; tudo é opcional.
//! O modelo comentado é o `config.exemplo.toml`, na raiz do projeto.

use std::{
    path::PathBuf,
    sync::{Arc, RwLock},
};

use serde::Deserialize;

/// Teclas que valem com o Shift segurado: uma letra, ou "espaco".
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Walk {
    pub cima: String,
    pub baixo: String,
    pub esquerda: String,
    pub direita: String,
    pub palavra_anterior: String,
    pub proxima_palavra: String,
    pub linha_cima: String,
    pub linha_baixo: String,
    pub duplicar: String,
    pub apagar: String,
    pub proximo_igual: String,
    pub pular: String,
}

impl Default for Walk {
    fn default() -> Self {
        Self {
            cima: "w".into(),
            baixo: "s".into(),
            esquerda: "a".into(),
            direita: "d".into(),
            palavra_anterior: "q".into(),
            proxima_palavra: "e".into(),
            linha_cima: "r".into(),
            linha_baixo: "f".into(),
            duplicar: "c".into(),
            apagar: "x".into(),
            proximo_igual: "v".into(),
            pular: "g".into(),
        }
    }
}

impl Walk {
    fn check(&self) -> Result<(), String> {
        let all = [
            &self.cima,
            &self.baixo,
            &self.esquerda,
            &self.direita,
            &self.palavra_anterior,
            &self.proxima_palavra,
            &self.linha_cima,
            &self.linha_baixo,
            &self.duplicar,
            &self.apagar,
            &self.proximo_igual,
            &self.pular,
        ];
        for (i, key) in all.iter().enumerate() {
            let one = key.chars().count() == 1 && key.to_lowercase() == **key && *key != " ";
            if !one && *key != "espaco" {
                return Err(format!(
                    "em [andar], use uma letra minúscula ou espaco, não \"{key}\""
                ));
            }
            if all[..i].contains(key) {
                return Err(format!("em [andar], a tecla \"{key}\" aparece duas vezes"));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Tecla principal: "cmd", "alt" ou "ctrl".
    pub tecla: String,
    /// Tema de cores: "mocha", "tokyo", "gruvbox", "latte" ou "papel".
    pub tema: String,
    pub fonte: String,
    pub tamanho_fonte: f32,
    /// 1.0 = fundo opaco.
    pub opacidade: f32,
    /// Quanto embaça o que está atrás da janela, de 0 (nada) a 100. Os antigos
    /// `true` e `false` ainda valem.
    #[serde(deserialize_with = "blur")]
    pub desfoque: f32,
    /// Raio dos cantos dos tiles, em pixels (0 = retos).
    pub cantos: f32,
    /// Duração do deslize dos tiles, em milissegundos (0 desliga).
    pub animacao_ms: u64,
    /// Quanto Cmd+= / Cmd+- muda, em fração da tela.
    pub passo: f32,
    pub largura_explorador: f32,
    pub largura_editor: f32,
    pub largura_terminal: f32,
    pub largura_git: f32,
    pub largura_notas: f32,
    /// Comando do Cmd+Shift+C.
    pub claude: String,
    /// Comando do Cmd+Shift+G: o Antigravity CLI, que substituiu o Gemini CLI.
    pub gemini: String,
    /// Comando do Cmd+Shift+O: o Codex CLI, da OpenAI.
    pub gpt: String,
    /// Quantos terminais de cada agente o overkill abre, de 0 a `MOST_AGENTS`. 0 = não usar.
    pub overkill_claude: u8,
    pub overkill_gemini: u8,
    pub overkill_gpt: u8,
    /// No overkill, cada agente trabalha numa cópia do projeto só dele.
    pub overkill_copias: bool,
    /// Prompt só com a seta, em vez do que está no Starship do usuário.
    pub prompt_minimo: bool,
    /// Copiar o que foi selecionado com o mouse: "tudo", "terminal" ou "nao".
    pub copiar_ao_selecionar: String,
    /// Sugestões, erros e navegação no código, com o programa de cada linguagem.
    pub inteligencia: bool,
    pub formatar_ao_salvar: bool,
    /// Avisar quando um comando demorado termina ou o Claude espera resposta.
    pub avisos: bool,
    /// Mostra a tela de início ao abrir o latty.
    pub menu_ao_abrir: bool,
    /// O nome antigo, [caps], ainda vale.
    #[serde(alias = "caps")]
    pub andar: Walk,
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
            tema: "mocha".into(),
            fonte: "JetBrainsMono Nerd Font".into(),
            tamanho_fonte: 15.0,
            opacidade: 0.8,
            desfoque: BLUR,
            cantos: 12.0,
            animacao_ms: 180,
            passo: 0.05,
            largura_explorador: 0.18,
            largura_editor: 0.50,
            largura_terminal: 0.32,
            largura_git: 0.60,
            largura_notas: 0.32,
            claude: "claude".into(),
            gemini: "agy".into(),
            gpt: "codex".into(),
            overkill_claude: 1,
            overkill_gemini: 1,
            overkill_gpt: 0,
            overkill_copias: false,
            prompt_minimo: true,
            copiar_ao_selecionar: "tudo".into(),
            inteligencia: true,
            formatar_ao_salvar: true,
            avisos: true,
            menu_ao_abrir: true,
            andar: Walk::default(),
        }
    }
}

/// Quantos terminais de um mesmo agente o overkill abre de uma vez, no máximo.
pub const MOST_AGENTS: u8 = 4;

/// O desfoque de quem só o liga, sem dizer quanto.
pub const BLUR: f32 = 50.0;

fn blur<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Blur {
        On(bool),
        Amount(f32),
    }
    match Blur::deserialize(d) {
        Ok(Blur::On(on)) => Ok(if on { BLUR } else { 0.0 }),
        Ok(Blur::Amount(n)) if (0.0..=100.0).contains(&n) => Ok(n),
        _ => Err(serde::de::Error::custom(
            "desfoque deve ficar entre 0 e 100",
        )),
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
        c.largura_notas,
    ];
    if !["cmd", "alt", "ctrl"].contains(&c.tecla.as_str()) {
        return Err("tecla deve ser cmd, alt ou ctrl".into());
    }
    if crate::theme::find(&c.tema).is_none() {
        return Err("tema deve ser mocha, tokyo, gruvbox, latte ou papel".into());
    }
    if !(6.0..=60.0).contains(&c.tamanho_fonte) {
        return Err("tamanho_fonte deve ficar entre 6 e 60".into());
    }
    if !(0.0..=1.0).contains(&c.opacidade) {
        return Err("opacidade deve ficar entre 0 e 1".into());
    }
    if !["tudo", "terminal", "nao"].contains(&c.copiar_ao_selecionar.as_str()) {
        return Err("copiar_ao_selecionar deve ser tudo, terminal ou nao".into());
    }
    if !(0.0..=40.0).contains(&c.cantos) {
        return Err("cantos deve ficar entre 0 e 40".into());
    }
    if fractions.iter().any(|f| !(0.01..=1.0).contains(f)) {
        return Err("passo e larguras devem ficar entre 0.01 e 1".into());
    }
    let agents = [c.overkill_claude, c.overkill_gemini, c.overkill_gpt];
    if agents.iter().any(|n| *n > MOST_AGENTS) {
        return Err(format!(
            "overkill_claude, overkill_gemini e overkill_gpt devem ficar entre 0 e {MOST_AGENTS}"
        ));
    }
    c.andar.check()?;
    Ok(c)
}

/// Muda no texto do arquivo só o que ficou diferente, mantendo os comentários.
fn store(text: &str, new: &Config) -> Result<String, String> {
    let old = parse(text)?;
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|_| "arquivo inválido")?;
    // sem isto 0.8 viraria 0.800000011920929
    let num = |v: f32| (v as f64 * 100.0).round() / 100.0;
    let mut put = |changed: bool, key: &str, value: toml_edit::Value| {
        if changed {
            doc[key] = toml_edit::value(value);
        }
    };
    put(old.tema != new.tema, "tema", new.tema.as_str().into());
    put(
        old.opacidade != new.opacidade,
        "opacidade",
        num(new.opacidade).into(),
    );
    put(
        old.desfoque != new.desfoque,
        "desfoque",
        (new.desfoque.round() as i64).into(),
    );
    put(old.cantos != new.cantos, "cantos", num(new.cantos).into());
    put(old.fonte != new.fonte, "fonte", new.fonte.as_str().into());
    put(
        old.tamanho_fonte != new.tamanho_fonte,
        "tamanho_fonte",
        num(new.tamanho_fonte).into(),
    );
    put(
        old.prompt_minimo != new.prompt_minimo,
        "prompt_minimo",
        new.prompt_minimo.into(),
    );
    put(
        old.menu_ao_abrir != new.menu_ao_abrir,
        "menu_ao_abrir",
        new.menu_ao_abrir.into(),
    );
    put(
        old.copiar_ao_selecionar != new.copiar_ao_selecionar,
        "copiar_ao_selecionar",
        new.copiar_ao_selecionar.as_str().into(),
    );
    put(
        old.inteligencia != new.inteligencia,
        "inteligencia",
        new.inteligencia.into(),
    );
    put(
        old.formatar_ao_salvar != new.formatar_ao_salvar,
        "formatar_ao_salvar",
        new.formatar_ao_salvar.into(),
    );
    put(old.avisos != new.avisos, "avisos", new.avisos.into());
    put(
        old.overkill_copias != new.overkill_copias,
        "overkill_copias",
        new.overkill_copias.into(),
    );
    for (old, new, key) in [
        (old.overkill_claude, new.overkill_claude, "overkill_claude"),
        (old.overkill_gemini, new.overkill_gemini, "overkill_gemini"),
        (old.overkill_gpt, new.overkill_gpt, "overkill_gpt"),
    ] {
        put(old != new, key, i64::from(new).into());
    }
    Ok(doc.to_string())
}

#[derive(Default)]
struct State {
    config: Arc<Config>,
    problem: Option<String>,
    /// Onde guardar. Sem `load` (nos testes) não há arquivo e nada é gravado.
    file: Option<PathBuf>,
}

/// As preferências de agora: uma só para o programa todo.
#[cfg(not(feature = "test-support"))]
fn with<R>(f: impl FnOnce(&RwLock<State>) -> R) -> R {
    static STATE: std::sync::LazyLock<RwLock<State>> = std::sync::LazyLock::new(Default::default);
    f(&STATE)
}

/// Nos testes, cada um tem as suas: eles rodam ao mesmo tempo, cada um numa
/// thread, e o que um troca não pode aparecer no outro.
#[cfg(feature = "test-support")]
fn with<R>(f: impl FnOnce(&RwLock<State>) -> R) -> R {
    thread_local! {
        static STATE: RwLock<State> = RwLock::default();
    }
    STATE.with(f)
}

/// Lê as preferências do usuário. Só o programa de verdade chama; os testes
/// ficam com o padrão, para não depender de quem roda.
pub fn load() {
    let file = std::env::home_dir().map(|h| h.join(".config/latty/config.toml"));
    let read = file.as_ref().map(std::fs::read_to_string);
    let (config, problem) = match read {
        Some(Ok(text)) => match parse(&text) {
            Ok(c) => (c, None),
            Err(e) => (
                Config::default(),
                Some(format!("config.toml ignorado: {e}")),
            ),
        },
        _ => Default::default(),
    };
    let new = State {
        config: config.into(),
        problem,
        file,
    };
    with(|state| *state.write().unwrap() = new);
}

pub fn get() -> Arc<Config> {
    with(|state| state.read().unwrap().config.clone())
}

/// Passa a valer agora, sem gravar.
pub fn set(config: Config) {
    with(|state| state.write().unwrap().config = config.into());
}

/// Grava as preferências atuais. Se o arquivo tem erro, não mexe nele.
pub fn save() -> Result<(), String> {
    let (file, config) = with(|state| {
        let state = state.read().unwrap();
        (state.file.clone(), state.config.clone())
    });
    let Some(file) = &file else {
        return Ok(());
    };
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let new = store(&text, &config)?;
    if new == text {
        return Ok(());
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(file, new).map_err(|e| e.to_string())
}

/// O que havia de errado no arquivo, se houver.
pub fn problem() -> Option<String> {
    with(|state| state.read().unwrap().problem.clone())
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
        assert!(parse("tema = \"x\"").is_err());
        assert_eq!(parse("tema = \"latte\"").unwrap().tema, "latte");
        assert!(parse("opacidade = 3.0").is_err());
        assert!(parse("palavra_errada = 1").is_err());
        assert_eq!(parse("overkill_gpt = 2").unwrap().overkill_gpt, 2);
        assert!(parse("overkill_gpt = 9").is_err());
        // o desfoque era só sim ou não
        for (text, want) in [("true", BLUR), ("false", 0.0), ("30", 30.0), ("7.5", 7.5)] {
            let c = parse(&format!("desfoque = {text}")).unwrap();
            assert_eq!(c.desfoque, want);
        }
        for text in ["101", "-1", "\"x\""] {
            let e = parse(&format!("desfoque = {text}")).unwrap_err();
            assert!(e.contains("entre 0 e 100"), "{e}");
        }
        for name in ["andar", "caps"] {
            let c = parse(&format!("[{name}]\ncima = \"i\"")).unwrap();
            assert_eq!(c.andar.cima, "i");
        }
        // repetida, comprida ou maiúscula
        assert!(parse("[andar]\ncima = \"s\"").is_err());
        assert!(parse("[andar]\ncima = \"up\"").is_err());
        assert!(parse("[andar]\ncima = \"I\"").is_err());
    }

    #[test]
    fn exemplo_bate_com_o_padrao() {
        let text = include_str!("../../config.exemplo.toml");
        let on: String = text
            .lines()
            .map(|l| {
                l.strip_prefix("# ")
                    .filter(|l| l.contains(" = ") || l.starts_with('['))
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

    #[test]
    fn guardar_mantem_o_resto_do_arquivo() {
        let text = "# minha nota\nclaude = \"x\" # fica\nopacidade = 0.5\n";
        let mut c = parse(text).unwrap();
        assert_eq!(store(text, &c).unwrap(), text);
        c.opacidade = 0.8;
        c.cantos = 4.0;
        c.overkill_gemini = 3;
        c.overkill_copias = true;
        let new = store(text, &c).unwrap();
        assert!(new.starts_with("# minha nota\nclaude = \"x\" # fica\nopacidade = 0.8\n"));
        assert_eq!(parse(&new).unwrap(), c);
        assert!(store("isto não é toml", &c).is_err());
        // o `true` antigo só vira número quando o desfoque muda
        let mut c = parse("desfoque = true\n").unwrap();
        c.cantos = 4.0;
        assert!(
            store("desfoque = true\n", &c)
                .unwrap()
                .contains("desfoque = true\n")
        );
        c.desfoque = 30.0;
        assert!(
            store("desfoque = true\n", &c)
                .unwrap()
                .contains("desfoque = 30\n")
        );
    }
}
