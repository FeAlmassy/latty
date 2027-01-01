//! Entende o texto de uma célula: número ou data, do jeito brasileiro ou do americano.

/// Como os decimais aparecem numa coluna.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Decimal {
    Dot,
    Comma,
}

/// O que as planilhas e o pandas escrevem quando não há valor.
pub fn empty(text: &str) -> bool {
    let t = text.trim();
    t.is_empty()
        || ["na", "n/a", "nan", "null", "none", "nat", "#n/d", "-"]
            .iter()
            .any(|e| t.eq_ignore_ascii_case(e))
}

/// "1.234,5", "R$ 10", "12%", "-3e5". Código com zero na frente (CEP, CPF) não é número.
pub fn number(text: &str, decimal: Decimal) -> Option<f64> {
    let t = text.trim();
    let (negative, t) = match t.strip_prefix('-') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, t),
    };
    let t = t.strip_prefix("R$").or(t.strip_prefix('$')).unwrap_or(t);
    let t = t.strip_suffix('%').unwrap_or(t).trim();
    let (group, point) = match decimal {
        Decimal::Dot => (',', '.'),
        Decimal::Comma => ('.', ','),
    };
    if !t.starts_with(|c: char| c.is_ascii_digit() || c == point) {
        return None;
    }
    let (whole, rest) = match t.split_once(point) {
        Some((whole, rest)) => (whole, Some(rest)),
        None => (t, None),
    };
    if whole.len() > 1 && whole.starts_with('0') {
        return None;
    }
    let mut clean = String::with_capacity(t.len());
    if whole.contains(group) {
        // só vale de três em três: 1.234.567
        for (i, part) in whole.split(group).enumerate() {
            let fits = if i == 0 {
                (1..=3).contains(&part.len())
            } else {
                part.len() == 3
            };
            if !fits || !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            clean += part;
        }
    } else {
        clean += whole;
    }
    if let Some(rest) = rest {
        clean.push('.');
        clean += rest;
    }
    let plain = |b: u8| b.is_ascii_digit() || b".eE+-".contains(&b);
    let n: f64 = clean.bytes().all(plain).then(|| clean.parse().ok())??;
    n.is_finite().then_some(if negative { -n } else { n })
}

/// A ordem do dia e do mês: 31/12 ou 12/31.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DayOrder {
    DayFirst,
    MonthFirst,
}

/// Segundos desde 1970. Aceita 2026-12-31, 31/12/2026, com ou sem hora.
pub fn date(text: &str, order: DayOrder) -> Option<f64> {
    let t = text.trim();
    let (day, time) = match t.split_once(['T', ' ']) {
        Some((d, h)) => (d, Some(h)),
        None => (t, None),
    };
    let sep = day.chars().find(|c| ['-', '/'].contains(c))?;
    let mut parts = day.split(sep);
    let (a, b, c) = (parts.next()?, parts.next()?, parts.next()?);
    let n = |s: &str| {
        let digits = !s.is_empty() && s.len() <= 4 && s.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| s.parse::<i64>().ok())?
    };
    let (year, month, day) = match (a.len(), c.len(), order) {
        (4, 1..=2, _) => (n(a)?, n(b)?, n(c)?),
        (1..=2, 4, DayOrder::DayFirst) => (n(c)?, n(b)?, n(a)?),
        (1..=2, 4, DayOrder::MonthFirst) => (n(c)?, n(a)?, n(b)?),
        _ => return None,
    };
    let days = days(year, month, day)?;
    if parts.next().is_some() || civil(days) != (year, month, day) {
        return None;
    }
    let seconds = match time {
        None => 0.0,
        Some(time) => {
            // o fuso não muda a hora que está escrita
            let time = time.trim_end_matches('Z');
            let time = time.split(['+', '-']).next()?.trim();
            let mut parts = time.split(':');
            let (h, m) = (n(parts.next()?)?, n(parts.next()?)?);
            let s: f64 = match parts.next() {
                Some(s) => s.parse().ok()?,
                None => 0.0,
            };
            if h > 23 || m > 59 || !(0.0..61.0).contains(&s) {
                return None;
            }
            (h * 3600 + m * 60) as f64 + s
        }
    };
    Some(days as f64 * 86400.0 + seconds)
}

/// Dias desde 1970 (calendário de hoje, valendo para qualquer ano).
fn days(y: i64, m: i64, d: i64) -> Option<i64> {
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    Some(era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468)
}

fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, doy - (153 * mp + 2) / 5 + 1)
}

/// "2026-12-31", e a hora se houver.
#[cfg(test)]
pub fn iso(seconds: f64) -> String {
    let all = seconds.floor() as i64;
    let (y, m, d) = civil(all.div_euclid(86400));
    let s = all.rem_euclid(86400);
    let day = format!("{y:04}-{m:02}-{d:02}");
    match (s / 3600, s / 60 % 60, s % 60) {
        (0, 0, 0) => day,
        (h, m, 0) => format!("{day} {h:02}:{m:02}"),
        (h, m, s) => format!("{day} {h:02}:{m:02}:{s:02}"),
    }
}

/// "31/12/2026", para mostrar.
pub fn day(seconds: f64) -> String {
    let (y, m, d) = civil((seconds / 86400.0).floor() as i64);
    format!("{d:02}/{m:02}/{y:04}")
}

/// "1.234.567,89", com poucas casas.
pub fn show(n: f64) -> String {
    let size = n.abs();
    if size != 0.0 && !(1e-4..1e15).contains(&size) {
        return format!("{n:.3e}").replace('.', ",");
    }
    let places = match size {
        _ if n.fract() == 0.0 => 0,
        s if s >= 1.0 => 2,
        _ => 4,
    };
    let text = format!("{size:.places$}");
    let (whole, rest) = text.split_once('.').unwrap_or((&text, ""));
    let rest = rest.trim_end_matches('0');
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    if !rest.is_empty() {
        out = format!("{out},{rest}");
    }
    if n < 0.0 && out != "0" {
        out.insert(0, '-');
    }
    out
}

/// Sem acento e em minúsculas, para buscar sem se preocupar com isso.
pub fn fold(text: &str) -> String {
    let plain = |c: char| match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    };
    text.chars()
        .flat_map(char::to_lowercase)
        .map(plain)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeros() {
        let dot = |t| number(t, Decimal::Dot);
        let comma = |t| number(t, Decimal::Comma);
        assert_eq!(dot("1,234.5"), Some(1234.5));
        assert_eq!(comma("1.234,5"), Some(1234.5));
        assert_eq!(comma("-R$ 1.000"), Some(-1000.0));
        assert_eq!(dot("12%"), Some(12.0));
        assert_eq!(dot("-3e5"), Some(-3e5));
        assert_eq!(dot("0.5"), Some(0.5));
        assert_eq!(dot("0"), Some(0.0));
        for bad in [
            "01310", "1,23", "abc", "", "1 2", "inf", "1.2.3", "-", "12/10",
        ] {
            assert_eq!(dot(bad), None, "{bad}");
        }
    }

    #[test]
    fn datas() {
        let br = |t| date(t, DayOrder::DayFirst);
        assert_eq!(br("1970-01-02"), Some(86400.0));
        assert_eq!(br("02/01/1970"), Some(86400.0));
        assert_eq!(date("01/02/1970", DayOrder::MonthFirst), Some(86400.0));
        assert_eq!(br("1970-01-01T01:00:00Z"), Some(3600.0));
        assert_eq!(br("1970-01-01 00:01:02.5"), Some(62.5));
        for bad in [
            "30/02/2026",
            "13/13/2026",
            "1-2-3",
            "2026-01",
            "a/b/2026",
            "2026-01-01 25:00",
        ] {
            assert_eq!(br(bad), None, "{bad}");
        }
        for t in ["2024-02-29", "1899-12-30", "2026-12-31 23:59:59"] {
            assert_eq!(iso(br(t).unwrap()), t);
        }
        assert_eq!(day(0.0), "01/01/1970");
    }

    #[test]
    fn mostra() {
        assert_eq!(show(1234567.891), "1.234.567,89");
        assert_eq!(show(-1000.0), "-1.000");
        assert_eq!(show(0.1234), "0,1234");
        assert_eq!(show(2.50), "2,5");
        assert_eq!(show(0.0), "0");
        assert_eq!(fold("São JOSÉ"), "sao jose");
    }
}
