use std::collections::HashMap;
use std::fmt::{Display, Write};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const NAMES: [&str; 5] = ["English", "Español", "Français", "Deutsch", "हिन्दी"];

const TABLE: &str = include_str!("../assets/lang.tsv");

static WORDS: LazyLock<HashMap<&str, [&str; 4]>> = LazyLock::new(|| {
    TABLE.lines().filter_map(|l| {
        let mut f = l.split('\t');
        Some((f.next()?, [f.next()?, f.next()?, f.next()?, f.next()?]))
    }).collect()
});

static NOW: AtomicUsize = AtomicUsize::new(0);

pub fn set(i: usize) {
    NOW.store(i, Ordering::Relaxed);
}

fn pick(i: usize, s: &str) -> &str {
    i.checked_sub(1).and_then(|i| WORDS.get(s)?.get(i).copied()).unwrap_or(s)
}

pub fn tr(s: &str) -> &str {
    pick(NOW.load(Ordering::Relaxed), s)
}

fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut parts = template.split('{');
    let mut out = parts.next().unwrap_or_default().to_string();
    let mut next = 0;
    for part in parts {
        let slot = part.split_once('}').and_then(|(n, rest)| Some((if n.is_empty() { next } else { n.parse().ok()? }, rest)));
        match slot.and_then(|(i, rest)| Some((args.get(i)?, i, rest))) {
            Some((a, i, rest)) => {
                let _ = write!(out, "{a}{rest}");
                next = i + 1;
            }
            None => {
                out.push('{');
                out.push_str(part);
            }
        }
    }
    out
}

pub fn trf(s: &str, args: &[&dyn Display]) -> String {
    fill(tr(s), args)
}

fn single(i: usize, n: usize) -> bool {
    n == 1 || (n == 0 && (i == 2 || i == 4))
}

pub fn trn(n: usize, one: &str, many: &str) -> String {
    trf(if single(NOW.load(Ordering::Relaxed), n) { one } else { many }, &[&n])
}

pub fn date(s: &str) -> String {
    s.split(' ').map(tr).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_has_all_four_languages_once() {
        let mut seen = std::collections::HashSet::new();
        for l in TABLE.lines() {
            let f: Vec<&str> = l.split('\t').collect();
            assert!(f.len() == 5 && f.iter().all(|x| !x.trim().is_empty()), "{l}");
            assert!(seen.insert(f[0]), "twice: {}", f[0]);
            assert!(f.iter().all(|x| x.matches('{').count() == f[0].matches('{').count()), "slots: {l}");
        }
        assert_eq!((pick(0, "Settings"), pick(1, "Settings"), pick(3, "Settings"), pick(1, "My note")), ("Settings", "Ajustes", "Einstellungen", "My note"));
    }

    fn literals(source: &str, out: &mut Vec<String>) {
        let code: Vec<char> = source.split("#[cfg(test)]").next().unwrap_or_default().chars().collect();
        let word = |c: char| c.is_alphanumeric() || c == '_';
        for start in 0..code.len() {
            let Some(open) = ["tr(", "trf(", "trn("].iter().find_map(|f| code[start..].iter().take(f.len()).copied().eq(f.chars()).then_some(start + f.len())) else { continue };
            if start > 0 && (word(code[start - 1]) || code[..start].ends_with(&['f', 'n', ' '])) {
                continue;
            }
            let (mut i, mut depth) = (open, 1);
            while depth > 0 && !(depth == 1 && code[i..].starts_with(&['&', '['])) {
                match code[i] {
                    '"' => {
                        let mut s = String::new();
                        i += 1;
                        while code[i] != '"' {
                            i += usize::from(code[i] == '\\');
                            s.push(code[i]);
                            i += 1;
                        }
                        out.push(s);
                    }
                    '\'' if code.get(i + 2) == Some(&'\'') => i += 2,
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => depth -= 1,
                    _ => {}
                }
                i += 1;
            }
        }
    }

    #[test]
    fn every_shown_string_is_in_every_language() {
        let mut keys = Vec::new();
        for f in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap() {
            literals(&std::fs::read_to_string(f.unwrap().path()).unwrap(), &mut keys);
        }
        assert!(keys.len() > 500);
        let named = crate::app::ACTIONS.iter().map(|a| a.1)
            .chain(crate::app::SLASH.iter().map(|a| a.1))
            .chain(crate::grid::KINDS.iter().map(|k| k.1))
            .chain(crate::grid::CALCS.iter().map(|k| k.1))
            .chain(crate::grid::ADD.iter().flat_map(|k| [k.1, k.3]))
            .chain(crate::grid::SUMS)
            .chain(crate::pad::TINTS.iter().map(|t| t.0))
            .chain(crate::theme::ACCENTS.iter().map(|a| a.0))
            .chain(crate::ui::FONT_FIELDS);
        keys.extend(named.filter(|k| !k.is_empty()).map(String::from));
        keys.extend(crate::theme::LABELS.iter().map(|l| crate::app::cap(l)));
        keys.extend(crate::face::SIZES.iter().chain(&crate::face::WIDTHS).map(|x| x.0.to_string()));
        let mut day = jiff::civil::date(2026, 1, 1);
        while day.year() == 2026 {
            keys.extend(["%B", "%b", "%a"].map(|f| day.strftime(f).to_string()));
            day = day.tomorrow().unwrap();
        }
        let have: std::collections::HashSet<&str> = TABLE.lines().filter_map(|l| l.split('\t').next()).collect();
        let mut missing: Vec<&String> = keys.iter().filter(|k| k.contains(char::is_alphabetic) && !have.contains(k.as_str())).collect();
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "{missing:#?}");
    }

    #[test]
    fn counts_read_for_one_and_many() {
        assert_eq!([single(0, 1), single(1, 2), single(2, 0), single(3, 0), single(4, 1)], [true, false, true, false, true]);
        assert_eq!(fill(pick(1, "{} notes"), &[&3]), "3 notas");
        assert_eq!(fill(pick(1, "{} note"), &[&1]), "1 nota");
        assert_eq!(fill(pick(4, "{} of {}"), &[&2, &9]), "9 में से 2");
        assert_eq!(fill("{} {x} }{", &[&1]), "1 {x} }{");
    }
}
