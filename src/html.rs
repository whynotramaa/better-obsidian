use crate::md::{self, Ink, Kind};

pub fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut o = String::with_capacity(s.len());
    let mut r = s;
    while let Some(i) = r.find('&') {
        o.push_str(&r[..i]);
        r = &r[i..];
        let Some(e) = r.find(';').filter(|e| *e < 12) else {
            o.push('&');
            r = &r[1..];
            continue;
        };
        let c = match &r[1..e] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "mdash" => Some('\u{2014}'),
            "ndash" => Some('\u{2013}'),
            "hellip" => Some('\u{2026}'),
            "rsquo" => Some('\u{2019}'),
            "lsquo" => Some('\u{2018}'),
            "rdquo" => Some('\u{201d}'),
            "ldquo" => Some('\u{201c}'),
            x => x.strip_prefix('#').and_then(|n| n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())).and_then(char::from_u32),
        };
        match c {
            Some(c) => {
                o.push(c);
                r = &r[e + 1..];
            }
            None => {
                o.push('&');
                r = &r[1..];
            }
        }
    }
    o.push_str(r);
    o
}

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn attr(tag: &str, k: &str) -> Option<String> {
    let l = tag.to_ascii_lowercase();
    let i = l.find(&format!("{k}="))? + k.len() + 1;
    let q = *tag.as_bytes().get(i)?;
    Some(unescape(if q == b'"' || q == b'\'' { tag[i + 1..].split(q as char).next()? } else { tag[i..].split([' ', '>']).next()? }))
}

pub fn to_md(h: &str) -> Option<String> {
    Some(convert(h, false)).filter(|(s, rich)| *rich && !s.is_empty()).map(|x| x.0)
}

pub fn markdown(h: &str) -> String {
    convert(h, true).0
}

fn convert(h: &str, local: bool) -> (String, bool) {
    let mut o = String::with_capacity(h.len() / 2);
    let mut lists: Vec<Option<u32>> = Vec::new();
    let mut hrefs: Vec<(String, usize)> = Vec::new();
    let (mut skip, mut pre, mut quote) = (0usize, false, 0usize);
    let mut row: Option<(Vec<String>, usize)> = None;
    let mut rows = 0;
    let mut r = h;
    let mut rich = false;
    let nl = |o: &mut String, n: usize| {
        while o.ends_with(' ') {
            o.pop();
        }
        let have = o.len() - o.trim_end_matches('\n').len();
        if !o.is_empty() {
            (have..n).for_each(|_| o.push('\n'));
        }
    };
    while !r.is_empty() {
        if !r.starts_with('<') {
            let e = r.find('<').unwrap_or(r.len());
            if skip == 0 {
                let s = unescape(&r[..e]);
                if pre {
                    o.push_str(&s);
                } else {
                    for w in s.split_inclusive(char::is_whitespace) {
                        let t = w.trim_end();
                        if quote > 0 && o.ends_with('\n') && !t.is_empty() {
                            o.push_str("> ");
                        }
                        o.push_str(t);
                        if t.len() < w.len() && !o.ends_with([' ', '\n']) && !o.is_empty() {
                            o.push(' ');
                        }
                    }
                }
            }
            r = &r[e..];
            continue;
        }
        if r.starts_with("<!--") {
            r = r.find("-->").map_or("", |i| &r[i + 3..]);
            continue;
        }
        let Some(e) = r.find('>') else { break };
        let tag = &r[1..e];
        r = &r[e + 1..];
        let end = tag.starts_with('/');
        let name = tag.trim_start_matches('/').split([' ', '/', '\n', '\t']).next().unwrap_or("").to_ascii_lowercase();
        match name.as_str() {
            "script" | "style" | "head" | "svg" | "noscript" | "title" | "nav" | "footer" | "aside" => skip = if end { skip.saturating_sub(1) } else { skip + 1 },
            _ if skip > 0 => {}
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                rich = true;
                nl(&mut o, 2);
                if !end {
                    o.push_str(&"#".repeat((name.as_bytes()[1] - b'0') as usize));
                    o.push(' ');
                }
            }
            "p" | "div" | "section" | "article" | "table" if row.is_none() => nl(&mut o, if name == "div" || !lists.is_empty() { 1 } else { 2 }),
            "br" => {
                if row.is_some() { o.push(' ') } else { o.push('\n') }
            }
            "hr" => {
                nl(&mut o, 2);
                o.push_str("---\n");
            }
            "b" | "strong" if !attr(tag, "style").is_some_and(|s| s.contains("normal")) => {
                rich = true;
                mark(&mut o, "**", end);
            }
            "i" | "em" => {
                rich = true;
                mark(&mut o, "*", end);
            }
            "s" | "del" | "strike" => mark(&mut o, "~~", end),
            "mark" => mark(&mut o, "==", end),
            "code" if !pre => {
                rich = true;
                o.push('`');
            }
            "pre" => {
                rich = true;
                pre = !end;
                nl(&mut o, if end { 1 } else { 2 });
                o.push_str("```\n");
            }
            "blockquote" => {
                rich = true;
                nl(&mut o, 2);
                quote = if end { quote.saturating_sub(1) } else { quote + 1 };
            }
            "ul" | "ol" => {
                rich = true;
                if end {
                    lists.pop();
                    nl(&mut o, if lists.is_empty() { 2 } else { 1 });
                } else {
                    nl(&mut o, if lists.is_empty() { 2 } else { 1 });
                    lists.push((name == "ol").then_some(0));
                }
            }
            "en-todo" if !end => o.push_str(if attr(tag, "checked").is_some_and(|v| v == "true") { "- [x] " } else { "- [ ] " }),
            "li" if !end => {
                nl(&mut o, 1);
                o.push_str(&"    ".repeat(lists.len().saturating_sub(1)));
                match lists.last_mut() {
                    Some(Some(n)) => {
                        *n += 1;
                        o.push_str(&format!("{n}. "));
                    }
                    _ => o.push_str("- "),
                }
            }
            "a" => {
                if end {
                    if let Some((u, at)) = hrefs.pop() {
                        let t = o[at..].trim().to_string();
                        if u.starts_with("http") && !t.is_empty() {
                            rich = true;
                            o.truncate(at);
                            o.push_str(&if t == u { u } else { format!("[{t}]({u})") });
                        }
                    }
                } else {
                    hrefs.push((attr(tag, "href").unwrap_or_default(), o.len()));
                }
            }
            "img" => {
                if let Some(u) = attr(tag, "src").filter(|u| u.starts_with("http") || local && !u.starts_with("data:")) {
                    rich = true;
                    o.push_str(&format!("![{}]({})", attr(tag, "alt").unwrap_or_default().replace(['[', ']'], ""), u.replace(' ', "%20")));
                }
            }
            "tr" => {
                if !end {
                    row = Some((Vec::new(), o.len()));
                } else if let Some((c, at)) = row.take() {
                    rich = true;
                    o.truncate(at);
                    nl(&mut o, if rows == 0 { 2 } else { 1 });
                    o.push_str(&format!("| {} |\n", c.join(" | ")));
                    if rows == 0 {
                        o.push_str(&format!("|{}\n", " --- |".repeat(c.len())));
                    }
                    rows += 1;
                }
            }
            "td" | "th" => {
                if let Some((c, at)) = &mut row {
                    if end {
                        c.push(o[*at..].trim().replace('|', "\\|").replace('\n', " "));
                        o.truncate(*at);
                    } else {
                        *at = (*at).min(o.len());
                        o.truncate(*at);
                    }
                }
            }
            _ => {}
        }
        if name == "table" && end {
            rows = 0;
        }
    }
    (o.trim().to_string(), rich)
}

fn mark(o: &mut String, m: &str, end: bool) {
    if end {
        let n = o.trim_end().len();
        let ws = o[n..].to_string();
        o.truncate(n);
        if o.ends_with(m) {
            o.truncate(n - m.len());
        } else {
            o.push_str(m);
        }
        o.push_str(&ws);
    } else {
        o.push_str(m);
    }
}

pub fn inline(s: &str) -> String {
    let mut k = Vec::new();
    md::inline(s, 0..s.len(), &mut k);
    let mut cuts: Vec<(usize, usize, String)> = Vec::new();
    for t in &k {
        let (a, z) = match t.ink {
            Ink::Bold => ("<strong>".to_string(), "</strong>"),
            Ink::Italic => ("<em>".into(), "</em>"),
            Ink::Strike => ("<del>".into(), "</del>"),
            Ink::Mark => ("<mark>".into(), "</mark>"),
            Ink::Code => ("<code>".into(), "</code>"),
            Ink::Under => ("<u>".into(), "</u>"),
            Ink::Link | Ink::Url => {
                let to = &s[t.dest.clone()];
                let scheme = to.trim_start_matches(['<', ' ']).split(['/', '?', '#']).next().and_then(|x| x.split_once(':')).map(|x| x.0.to_ascii_lowercase());
                if scheme.is_some_and(|x| !["http", "https", "mailto", "tel"].contains(&x.as_str())) {
                    continue;
                }
                (format!("<a href=\"{}\">", escape(to)), "</a>")
            }
            Ink::Wiki => (format!("<a class=\"note\" href=\"{}.html\">", escape(s[t.dest.clone()].split('#').next().unwrap_or(""))), "</a>"),
            Ink::Color => (format!("<span style=\"color:{}\">", escape(&s[t.dest.clone()])), "</span>"),
            Ink::Back => (format!("<mark style=\"background:{}\">", escape(&s[t.dest.clone()])), "</mark>"),
            Ink::Comment | Ink::BlockId => {
                cuts.push((t.at.start, t.at.end, String::new()));
                continue;
            }
            _ => continue,
        };
        cuts.push((t.at.start, t.body.start, a));
        cuts.push((t.body.end, t.at.end, z.into()));
    }
    cuts.sort_by_key(|c| c.0);
    let mut o = String::new();
    let mut p = 0;
    for (a, b, x) in cuts {
        if a > p {
            o.push_str(&escape(&s[p..a]));
        }
        o.push_str(&x);
        p = p.max(b);
    }
    o.push_str(&escape(s.get(p..).unwrap_or("")));
    o
}

pub fn from_md(t: &str) -> String {
    let mut o = String::new();
    let mut stack: Vec<(u16, &str)> = Vec::new();
    for b in md::blocks(t, md::front(t)) {
        let s = &t[b.at.clone()];
        if b.kind != Kind::Item && b.kind != Kind::Blank {
            while let Some((_, l)) = stack.pop() {
                o.push_str(&format!("</li></{l}>"));
            }
        }
        match b.kind {
            Kind::Blank | Kind::Comment => {}
            Kind::Head(n) => o.push_str(&format!("<h{n} id=\"{}\">{}</h{n}>\n", escape(&md::slug(&t[b.mark..b.at.end])), inline(&t[b.mark..b.at.end]))),
            Kind::Para | Kind::Embed | Kind::Html => o.push_str(&format!("<p>{}</p>\n", inline(s))),
            Kind::Quote => o.push_str(&format!("<blockquote>{}</blockquote>\n", from_md(&unquote(s)))),
            Kind::Callout => {
                let q = unquote(s);
                let (h, r) = q.split_once('\n').unwrap_or((&q, ""));
                let title = h.split_once(']').map_or("", |x| x.1).trim_start_matches(['-', '+']).trim();
                o.push_str(&format!("<blockquote><strong>{}</strong>{}</blockquote>\n", inline(title), from_md(r)));
            }
            Kind::Code => o.push_str(&format!("<pre><code class=\"language-{}\">{}</code></pre>\n", escape(&t[b.lang.clone()]), escape(b.code_body(t)))),
            Kind::Math => o.push_str(&format!("<pre class=\"math\">{}</pre>\n", escape(s.trim_matches(['$', '\n'])))),
            Kind::Rule => o.push_str("<hr>\n"),
            Kind::Table => {
                o.push_str("<table>");
                for (i, l) in s.lines().enumerate().filter(|x| x.0 != 1) {
                    let c = if i == 0 { "th" } else { "td" };
                    o.push_str("<tr>");
                    md::cells(l).into_iter().for_each(|r| o.push_str(&format!("<{c}>{}</{c}>", inline(&l[r]))));
                    o.push_str("</tr>");
                }
                o.push_str("</table>\n");
            }
            Kind::Item => {
                let l = if t[b.at.start..b.mark].trim_start().starts_with(|c: char| c.is_ascii_digit()) { "ol" } else { "ul" };
                while stack.last().is_some_and(|x| x.0 > b.indent) {
                    let (_, l) = stack.pop().unwrap();
                    o.push_str(&format!("</li></{l}>"));
                }
                if stack.last().is_some_and(|x| x.0 == b.indent) {
                    o.push_str("</li>");
                } else {
                    o.push_str(&format!("<{l}>"));
                    stack.push((b.indent, l));
                }
                let body = &t[(b.mark + if b.task.is_some() { 4 } else { 0 }).min(b.at.end)..b.at.end];
                let tick = b.task.map_or(String::new(), |c| format!("<input type=\"checkbox\" disabled{}> ", if c == b' ' { "" } else { " checked" }));
                o.push_str(&format!("<li>{tick}{}", inline(body)));
            }
        }
    }
    while let Some((_, l)) = stack.pop() {
        o.push_str(&format!("</li></{l}>"));
    }
    o
}

pub fn unquote(s: &str) -> String {
    s.lines().map(|l| l.strip_prefix("> ").or_else(|| l.strip_prefix('>')).unwrap_or(l)).collect::<Vec<_>>().join("\n")
}

pub fn plain(t: &str) -> String {
    let mut o = String::new();
    for b in md::blocks(t, md::front(t)) {
        let s = &t[b.at.clone()];
        match b.kind {
            Kind::Head(_) => o.push_str(&md::plain(&t[b.mark..b.at.end])),
            Kind::Code => o.push_str(b.code_body(t)),
            Kind::Quote => o.push_str(&md::plain(&unquote(s))),
            _ => o.push_str(&md::plain(s)),
        }
        o.push('\n');
    }
    o.trim_end().to_string()
}
