//! Traduz teclas para os bytes que os programas de terminal esperam.
//!
//! Texto comum não passa por aqui: ele chega pelo sistema (veja
//! `EntityInputHandler` em terminal.rs), para acentos funcionarem.

use alacritty_terminal::term::TermMode;
use gpui::Keystroke;

/// `None` quer dizer "é texto comum, deixe o sistema tratar".
pub fn to_bytes(k: &Keystroke, mode: TermMode) -> Option<Vec<u8>> {
    let m = &k.modifiers;
    if m.platform {
        return None;
    }
    // número que os terminais usam para dizer quais modificadores estão apertados
    let mods = 1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.control as u8;
    let kitty = mode.contains(TermMode::DISAMBIGUATE_ESC_CODES);
    let all = mode.contains(TermMode::REPORT_ALL_KEYS_AS_ESC);

    let code = match k.key.as_str() {
        "enter" => Some((13, "\r")),
        "tab" => Some((9, "\t")),
        "backspace" => Some((127, "\x7f")),
        "escape" => Some((27, "\x1b")),
        "space" if mods > 1 => Some((32, " ")),
        _ => None,
    };
    if let Some((code, plain)) = code {
        // shift+espaço é só um espaço
        if code == 32 && mods == 2 && !all {
            return None;
        }
        if all || (kitty && (mods > 1 || code == 27)) {
            return Some(csi_u(code, mods));
        }
        let mut s = match (code, m.control, m.shift) {
            (9, _, true) => "\x1b[Z",
            (32, true, _) => "\0",
            (127, true, _) => "\x08",
            // sem o protocolo novo, shift+enter vira alt+enter, que o Claude
            // Code e outros entendem como "nova linha"
            (13, _, true) => "\x1b\r",
            _ => plain,
        }
        .as_bytes()
        .to_vec();
        if m.alt && s.first() != Some(&0x1b) {
            s.insert(0, 0x1b);
        }
        return Some(s);
    }

    let letter = match k.key.as_str() {
        "up" => Some('A'),
        "down" => Some('B'),
        "right" => Some('C'),
        "left" => Some('D'),
        "home" => Some('H'),
        "end" => Some('F'),
        "f1" => Some('P'),
        "f2" => Some('Q'),
        "f3" if !kitty => Some('R'),
        "f4" => Some('S'),
        _ => None,
    };
    if let Some(c) = letter {
        let ss3 = matches!(c, 'P'..='S') || mode.contains(TermMode::APP_CURSOR);
        return Some(
            match (mods, ss3) {
                (1, true) => format!("\x1bO{c}"),
                (1, false) => format!("\x1b[{c}"),
                _ => format!("\x1b[1;{mods}{c}"),
            }
            .into_bytes(),
        );
    }

    let number = match k.key.as_str() {
        "insert" => Some(2),
        "delete" => Some(3),
        "pageup" => Some(5),
        "pagedown" => Some(6),
        "f3" => Some(13),
        "f5" => Some(15),
        "f6" => Some(17),
        "f7" => Some(18),
        "f8" => Some(19),
        "f9" => Some(20),
        "f10" => Some(21),
        "f11" => Some(23),
        "f12" => Some(24),
        _ => None,
    };
    if let Some(n) = number {
        return Some(
            if mods == 1 {
                format!("\x1b[{n}~")
            } else {
                format!("\x1b[{n};{mods}~")
            }
            .into_bytes(),
        );
    }

    let mut chars = k.key.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return None;
    };
    if !m.control && !m.alt {
        return all.then(|| csi_u(c as u32, mods));
    }
    if kitty {
        return Some(csi_u(c.to_ascii_lowercase() as u32, mods));
    }
    let mut out = Vec::new();
    if m.alt {
        out.push(0x1b);
    }
    if m.control {
        out.push(match c.to_ascii_lowercase() {
            c @ 'a'..='z' => c as u8 & 0x1f,
            '@' | '2' => 0,
            '[' | '3' => 0x1b,
            '\\' | '4' => 0x1c,
            ']' | '5' => 0x1d,
            '^' | '6' => 0x1e,
            '_' | '-' | '/' | '7' => 0x1f,
            '8' => 0x7f,
            _ => return None,
        });
    } else {
        let c = if m.shift { c.to_ascii_uppercase() } else { c };
        out.extend(c.encode_utf8(&mut [0; 4]).as_bytes());
    }
    Some(out)
}

fn csi_u(code: u32, mods: u8) -> Vec<u8> {
    if mods == 1 {
        format!("\x1b[{code}u")
    } else {
        format!("\x1b[{code};{mods}u")
    }
    .into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(key: &'static str, mode: TermMode) -> Option<String> {
        to_bytes(&Keystroke::parse(key).unwrap(), mode).map(|b| String::from_utf8(b).unwrap())
    }

    #[test]
    fn texto_comum_fica_com_o_sistema() {
        for k in ["a", "shift-a", "space", "shift-space", "ç", "cmd-c"] {
            assert_eq!(send(k, TermMode::NONE), None, "{k}");
        }
    }

    #[test]
    fn teclas_classicas() {
        for (k, want) in [
            ("enter", "\r"),
            ("shift-enter", "\x1b\r"),
            ("alt-enter", "\x1b\r"),
            ("shift-tab", "\x1b[Z"),
            ("backspace", "\x7f"),
            ("alt-backspace", "\x1b\x7f"),
            ("escape", "\x1b"),
            ("ctrl-c", "\x03"),
            ("ctrl-space", "\0"),
            ("ctrl-[", "\x1b"),
            ("alt-b", "\x1bb"),
            ("up", "\x1b[A"),
            ("ctrl-right", "\x1b[1;5C"),
            ("delete", "\x1b[3~"),
            ("f1", "\x1bOP"),
            ("f5", "\x1b[15~"),
        ] {
            assert_eq!(send(k, TermMode::NONE).as_deref(), Some(want), "{k}");
        }
        assert_eq!(send("up", TermMode::APP_CURSOR).as_deref(), Some("\x1bOA"));
    }

    #[test]
    fn protocolo_kitty() {
        let k = TermMode::DISAMBIGUATE_ESC_CODES;
        for (key, want) in [
            ("shift-enter", "\x1b[13;2u"),
            ("enter", "\r"),
            ("escape", "\x1b[27u"),
            ("ctrl-c", "\x1b[99;5u"),
            ("alt-b", "\x1b[98;3u"),
            ("up", "\x1b[A"),
        ] {
            assert_eq!(send(key, k).as_deref(), Some(want), "{key}");
        }
        assert_eq!(send("a", k), None);
    }
}
