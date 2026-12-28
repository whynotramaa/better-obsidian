//! Line by line differences, and joining two edited copies of the same text.

/// Pairs of equal lines, as (index in `a`, index in `b`), in order.
fn pairs(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    let top = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let end = a[top..].iter().rev().zip(b[top..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[top..a.len() - end], &b[top..b.len() - end]);
    let mut out: Vec<(usize, usize)> = (0..top).map(|i| (i, i)).collect();
    let (n, m) = (x.len(), y.len());
    if n * m <= 16_000_000 {
        let w = m + 1;
        let mut t = vec![0u32; (n + 1) * w];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                t[i * w + j] = if x[i] == y[j] { t[(i + 1) * w + j + 1] + 1 } else { t[(i + 1) * w + j].max(t[i * w + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n && j < m {
            if x[i] == y[j] {
                out.push((top + i, top + j));
                i += 1;
                j += 1;
            } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    out.extend((0..end).map(|i| (a.len() - end + i, b.len() - end + i)));
    out
}

/// Every line of both texts, marked ' ' (in both), '-' (only in `a`) or '+' (only in `b`).
pub fn lines<'a>(a: &'a str, b: &'a str) -> Vec<(char, &'a str)> {
    let (x, y): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    let (mut i, mut j, mut o) = (0, 0, Vec::new());
    for (p, q) in pairs(&x, &y).into_iter().chain([(x.len(), y.len())]) {
        o.extend(x[i..p].iter().map(|l| ('-', *l)));
        o.extend(y[j..q].iter().map(|l| ('+', *l)));
        if p < x.len() {
            o.push((' ', x[p]));
        }
        (i, j) = (p + 1, q + 1);
    }
    o
}

/// Joins two edits of `base`. The second value counts the places where both sides changed the same lines.
/// In those places both versions stay in the text, marked the way Git marks them.
pub fn three(base: &str, ours: &str, theirs: &str) -> (String, usize) {
    if ours == theirs || theirs == base {
        return (ours.into(), 0);
    }
    if ours == base {
        return (theirs.into(), 0);
    }
    let cut = |t: &str| -> Vec<String> { t.split_inclusive('\n').map(str::to_string).collect() };
    let (b, x, y) = (cut(base), cut(ours), cut(theirs));
    fn refs(v: &[String]) -> Vec<&str> {
        v.iter().map(String::as_str).collect()
    }
    let (b, x, y) = (refs(&b), refs(&x), refs(&y));
    let (px, py) = (pairs(&b, &x), pairs(&b, &y));
    let mx: std::collections::HashMap<usize, usize> = px.into_iter().collect();
    let my: std::collections::HashMap<usize, usize> = py.into_iter().collect();
    let (mut i, mut j, mut k) = (0, 0, 0);
    let (mut o, mut n) = (String::new(), 0);
    let anchors = (0..b.len()).filter_map(|i| Some((i, *mx.get(&i)?, *my.get(&i)?))).chain([(b.len(), x.len(), y.len())]);
    for (p, q, r) in anchors {
        let (s, u, t) = (b[i..p].concat(), x[j..q].concat(), y[k..r].concat());
        if u == t || t == s {
            o += &u;
        } else if u == s {
            o += &t;
        } else {
            n += 1;
            let line = |o: &mut String, m: &str| {
                if !o.is_empty() && !o.ends_with('\n') {
                    o.push('\n');
                }
                o.push_str(m);
            };
            line(&mut o, "<<<<<<< This device\n");
            o += &u;
            line(&mut o, "=======\n");
            o += &t;
            line(&mut o, ">>>>>>> Other device\n");
        }
        if p < b.len() {
            o += b[p];
        }
        (i, j, k) = (p + 1, q + 1, r + 1);
    }
    (o, n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_edits_from_two_devices() {
        let b = "one\ntwo\nthree\nfour\n";
        assert_eq!(three(b, "ONE\ntwo\nthree\nfour\n", "one\ntwo\nthree\nfour\nfive\n"), ("ONE\ntwo\nthree\nfour\nfive\n".into(), 0));
        let (t, n) = three(b, "one\nA\nthree\nfour\n", "one\nB\nthree\nfour\n");
        assert_eq!((t.as_str(), n), ("one\n<<<<<<< This device\nA\n=======\nB\n>>>>>>> Other device\nthree\nfour\n", 1));
        assert_eq!(three(b, b, "x").0, "x");
        assert_eq!(three(b, "one\nthree\nfour\n", b).0, "one\nthree\nfour\n");
        assert_eq!(lines("a\nb\n", "a\nc\n"), [(' ', "a"), ('-', "b"), ('+', "c")]);
    }
}
