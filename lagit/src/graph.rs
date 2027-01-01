//! O desenho das branches ao lado do histórico: que linhas passam por cada commit.

use crate::git::Commit;

/// Um quadradinho do desenho: para que lados sai linha, e se o commit está nele.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cell {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub dot: bool,
}

/// Uma fileira de quadradinhos para cada commit, do mais novo ao mais antigo.
pub fn draw(commits: &[Commit]) -> Vec<Vec<Cell>> {
    // em cada coluna, qual commit a linha está esperando
    let mut lanes: Vec<Option<&str>> = Vec::new();
    let free = |lanes: &mut Vec<Option<&str>>, avoid: &[usize]| {
        let at = (0..lanes.len()).find(|i| lanes[*i].is_none() && !avoid.contains(i));
        at.unwrap_or_else(|| {
            lanes.push(None);
            lanes.len() - 1
        })
    };
    let mut rows = Vec::with_capacity(commits.len());
    for c in commits {
        let hash = c.hash.as_str();
        let waiting: Vec<usize> = (0..lanes.len())
            .filter(|i| lanes[*i] == Some(hash))
            .collect();
        let at = match waiting.first() {
            Some(at) => *at,
            None => free(&mut lanes, &[]),
        };
        let before: Vec<bool> = lanes.iter().map(Option::is_some).collect();
        // as outras linhas que chegam aqui terminam nele
        let mut ends = waiting.clone();
        for i in &waiting {
            lanes[*i] = None;
        }
        let mut parents = c.parents.iter().map(String::as_str);
        lanes[at] = parents.next();
        for parent in parents {
            let there = (0..lanes.len()).find(|i| *i != at && lanes[*i] == Some(parent));
            let to = there.unwrap_or_else(|| free(&mut lanes, &waiting));
            lanes[to] = Some(parent);
            ends.push(to);
        }
        let low = ends.iter().copied().min().unwrap_or(at).min(at);
        let high = ends.iter().copied().max().unwrap_or(at).max(at);
        let row = (0..lanes.len()).map(|i| Cell {
            up: before.get(i).copied().unwrap_or(false),
            down: lanes[i].is_some(),
            left: low < i && i <= high,
            right: low <= i && i < high,
            dot: i == at,
        });
        rows.push(row.collect());
        while lanes.last().is_some_and(Option::is_none) {
            lanes.pop();
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commits(all: &[(&str, &[&str])]) -> Vec<Commit> {
        let one = |(hash, parents): &(&str, &[&str])| Commit {
            hash: hash.to_string(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            ..Default::default()
        };
        all.iter().map(one).collect()
    }

    fn text(all: &[(&str, &[&str])]) -> Vec<String> {
        let cell = |c: &Cell| match (c.dot, c.up, c.down, c.left, c.right) {
            (true, ..) => '*',
            (_, true, true, true, _) => '+',
            (_, true, true, ..) => '|',
            (_, true, ..) => '/',
            (_, _, true, ..) => '\\',
            (.., true, true) => '-',
            _ => ' ',
        };
        let rows = draw(&commits(all));
        rows.iter().map(|r| r.iter().map(cell).collect()).collect()
    }

    #[test]
    fn linha_reta() {
        assert_eq!(text(&[("c", &["b"]), ("b", &["a"]), ("a", &[])]), ["*"; 3]);
    }

    #[test]
    fn junta_e_separa() {
        // m junta c e b, que saíram de a
        let all: &[(&str, &[&str])] =
            &[("m", &["c", "b"]), ("c", &["a"]), ("b", &["a"]), ("a", &[])];
        assert_eq!(text(all), ["*\\", "*|", "|*", "*/"]);
    }

    #[test]
    fn duas_pontas_e_tres_lados() {
        let all: &[(&str, &[&str])] = &[("x", &["a"]), ("y", &["a"]), ("a", &[])];
        assert_eq!(text(all), ["*", "|*", "*/"]);
        // três lados de uma vez
        let all: &[(&str, &[&str])] = &[("m", &["a", "b", "c"]), ("c", &["a"])];
        assert_eq!(text(all), ["*\\\\", "||*"]);
    }
}
