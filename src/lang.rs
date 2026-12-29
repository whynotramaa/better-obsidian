use std::collections::HashMap;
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

pub fn t(s: &str) -> &str {
    pick(NOW.load(Ordering::Relaxed), s)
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
        }
        assert_eq!((pick(0, "Settings"), pick(1, "Settings"), pick(3, "Settings"), pick(1, "My note")), ("Settings", "Ajustes", "Einstellungen", "My note"));
    }
}
