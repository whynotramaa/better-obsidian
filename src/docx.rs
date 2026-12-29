use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;

use crate::bits::{Bit, Body, Look, Pic, Run, Shape};
use crate::html::escape;
use crate::pdf::starts_rtl;

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG: &str = "http://schemas.openxmlformats.org/package/2006";
const TOP: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;

#[derive(Default)]
struct Doc {
    body: String,
    rels: String,
    pics: Vec<Pic>,
    links: usize,
    lists: Vec<u32>,
}

impl Doc {
    fn runs(&mut self, runs: &[Run], bold: bool) {
        for r in runs {
            match r {
                Run::Pic(p) => self.pic(p),
                Run::Text(t, l) => {
                    let run = words(t, l, bold);
                    match &l.link {
                        Some(u) => {
                            self.links += 1;
                            self.rels += &format!(r#"<Relationship Id="link{}" Type="{REL}/hyperlink" Target="{}" TargetMode="External"/>"#, self.links, escape(u));
                            self.body += &format!(r#"<w:hyperlink r:id="link{}">{run}</w:hyperlink>"#, self.links);
                        }
                        None => self.body += &run,
                    }
                }
            }
        }
    }

    fn pic(&mut self, p: &Pic) {
        self.pics.push(p.clone());
        let n = self.pics.len();
        self.rels += &format!(r#"<Relationship Id="pic{n}" Type="{REL}/image" Target="media/{n}.{}"/>"#, p.kind);
        let (w, h) = ((p.w * 12700.0) as u32, (p.h * 12700.0) as u32);
        let low = if p.down > 0.0 { format!(r#"<w:rPr><w:position w:val="-{}"/></w:rPr>"#, (p.down * 2.0).round()) } else { String::new() };
        self.body += &format!(
            r#"<w:r>{low}<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{w}" cy="{h}"/><wp:docPr id="{n}" name="Picture {n}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{n}" name="Picture {n}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="pic{n}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#
        );
    }

    fn para(&mut self, style: &str, props: &str, runs: &[Run]) {
        self.body += &format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/>{props}{}</w:pPr>"#, if starts_rtl(runs) { "<w:bidi/>" } else { "" });
        self.runs(runs, false);
        self.body += "</w:p>";
    }

    fn bit(&mut self, b: &Bit, before: Option<&Bit>) {
        let push = if b.deep > 0 { format!(r#"<w:ind w:left="{}"/>"#, b.deep as u32 * 360) } else { String::new() };
        let plain = if b.deep > 0 { "Quote" } else { "Normal" };
        match &b.body {
            Body::Text(Shape::Head(n), r) => self.para(&format!("Heading{}", (*n).clamp(1, 6)), &push, r),
            Body::Text(Shape::Para, r) => self.para(plain, &push, r),
            Body::Text(Shape::Bullet(l), r) => {
                let p = item(1, *l, b.deep);
                self.para("List", &p, r);
            }
            Body::Text(Shape::Number(l, n), r) => {
                let goes_on = matches!(before, Some(Bit { body: Body::Text(Shape::Bullet(_) | Shape::Task(..) | Shape::Number(..), _), .. }));
                if !goes_on || (*l == 0 && *n == 1) {
                    self.lists.push(*n);
                }
                let p = item(self.lists.len() + 1, *l, b.deep);
                self.para("List", &p, r);
            }
            Body::Text(Shape::Task(l, on), r) => {
                let mut v = vec![Run::Text(if *on { "☒ " } else { "☐ " }.into(), Look::default())];
                v.extend_from_slice(r);
                self.para("List", &format!(r#"<w:ind w:left="{}" w:hanging="300"/>"#, 300 + (*l + b.deep) as u32 * 360), &v);
            }
            Body::Code(t) => {
                self.body += &format!(r#"<w:p><w:pPr><w:pStyle w:val="Code"/>{push}</w:pPr><w:r>"#);
                for (i, l) in t.lines().enumerate() {
                    let br = if i > 0 { "<w:br/>" } else { "" };
                    self.body += &format!(r#"{br}<w:t xml:space="preserve">{}</w:t>"#, escape(l));
                }
                self.body += "</w:r></w:p>";
            }
            Body::Pic(p) => self.para(plain, "", &[Run::Pic(p.clone())]),
            Body::Rule => self.para("Normal", r#"<w:pBdr><w:bottom w:val="single" w:sz="4" w:space="1" w:color="D8D5CF"/></w:pBdr>"#, &[]),
            Body::Table(rows) => {
                let n = rows.iter().map(Vec::len).max().unwrap_or(0);
                if n == 0 {
                    return;
                }
                self.body += &format!(r#"<w:tbl><w:tblPr><w:tblStyle w:val="Grid"/><w:tblW w:w="5000" w:type="pct"/></w:tblPr><w:tblGrid>{}</w:tblGrid>"#, format!(r#"<w:gridCol w:w="{}"/>"#, 9344 / n).repeat(n));
                for (i, r) in rows.iter().enumerate() {
                    self.body += if i == 0 { "<w:tr><w:trPr><w:tblHeader/></w:trPr>" } else { "<w:tr>" };
                    for c in 0..n {
                        self.body += if i == 0 { r#"<w:tc><w:tcPr><w:shd w:val="clear" w:color="auto" w:fill="F5F4F1"/></w:tcPr>"# } else { "<w:tc>" };
                        self.body += r#"<w:p><w:pPr><w:pStyle w:val="Cell"/></w:pPr>"#;
                        self.runs(r.get(c).map_or(&[], Vec::as_slice), i == 0);
                        self.body += "</w:p></w:tc>";
                    }
                    self.body += "</w:tr>";
                }
                self.body += r#"</w:tbl><w:p><w:pPr><w:pStyle w:val="Cell"/></w:pPr></w:p>"#;
            }
        }
    }
}

fn item(num: usize, level: u8, deep: u8) -> String {
    format!(r#"<w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{num}"/></w:numPr><w:ind w:left="{}" w:hanging="300"/>"#, 300 + (level + deep) as u32 * 360)
}

fn words(t: &str, l: &Look, bold: bool) -> String {
    let mut p = String::new();
    if l.code {
        p += r#"<w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/>"#;
    }
    if l.bold || bold {
        p += "<w:b/>";
    }
    if l.italic {
        p += "<w:i/>";
    }
    if l.strike {
        p += "<w:strike/>";
    }
    if let Some([r, g, b]) = l.ink.or(l.link.as_ref().map(|_| [0x1f, 0x55, 0xc4])) {
        p += &format!(r#"<w:color w:val="{r:02X}{g:02X}{b:02X}"/>"#);
    }
    if l.mark {
        p += r#"<w:highlight w:val="yellow"/>"#;
    }
    if l.under {
        p += r#"<w:u w:val="single"/>"#;
    }
    if l.code {
        p += r#"<w:shd w:val="clear" w:color="auto" w:fill="EEECE8"/>"#;
    }
    if l.sup {
        p += r#"<w:vertAlign w:val="superscript"/>"#;
    }
    format!(r#"<w:r><w:rPr>{p}</w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#, escape(t))
}

fn styles() -> String {
    let mut s = format!(
        r#"{TOP}<w:styles {NS}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Calibri" w:eastAsia="Calibri"/><w:sz w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="140" w:line="300" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#
    );
    let mut add = |id: &str, name: &str, para: &str, run: &str| s += &format!(r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/><w:pPr>{para}</w:pPr><w:rPr>{run}</w:rPr></w:style>"#);
    for (i, z) in [40, 32, 26, 24, 22, 22].into_iter().enumerate() {
        add(&format!("Heading{}", i + 1), &format!("heading {}", i + 1), &format!(r#"<w:keepNext/><w:spacing w:before="{}" w:after="100"/><w:outlineLvl w:val="{i}"/>"#, 340 - i * 40), &format!(r#"<w:b/><w:sz w:val="{z}"/>"#));
    }
    add("Title", "Title", r#"<w:spacing w:after="200"/>"#, r#"<w:b/><w:sz w:val="48"/>"#);
    add("List", "List", r#"<w:spacing w:after="40"/>"#, "");
    add("Cell", "Cell", r#"<w:spacing w:before="40" w:after="40" w:line="260" w:lineRule="auto"/>"#, r#"<w:sz w:val="20"/>"#);
    add("Quote", "Quote", r#"<w:pBdr><w:left w:val="single" w:sz="16" w:space="10" w:color="D8D5CF"/></w:pBdr>"#, r#"<w:color w:val="4A4844"/>"#);
    add("Code", "Code", r#"<w:shd w:val="clear" w:color="auto" w:fill="F5F4F1"/><w:spacing w:line="260" w:lineRule="auto"/>"#, r#"<w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/><w:sz w:val="18"/>"#);
    let side = ["top", "left", "bottom", "right", "insideH", "insideV"].map(|x| format!(r#"<w:{x} w:val="single" w:sz="4" w:space="0" w:color="D8D5CF"/>"#)).concat();
    s + format!(r#"<w:style w:type="table" w:styleId="Grid"><w:name w:val="Table Grid"/><w:tblPr><w:tblBorders>{side}</w:tblBorders></w:tblPr></w:style></w:styles>"#).as_str()
}

fn numbering(lists: &[u32]) -> String {
    let level = |i: usize, f: &str, t: &str, from: u32| format!(r#"<w:lvl w:ilvl="{i}"><w:start w:val="{from}"/><w:numFmt w:val="{f}"/><w:lvlText w:val="{t}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{}" w:hanging="300"/></w:pPr></w:lvl>"#, 300 + i * 360);
    let mut o = format!(r#"{TOP}<w:numbering {NS}><w:abstractNum w:abstractNumId="0">"#);
    (0..9).for_each(|i| o += &level(i, "bullet", if i % 2 == 0 { "•" } else { "◦" }, 1));
    o += "</w:abstractNum>";
    for (n, from) in lists.iter().enumerate() {
        o += &format!(r#"<w:abstractNum w:abstractNumId="{}">"#, n + 1);
        (0..9).for_each(|i| o += &level(i, "decimal", &format!("%{}.", i + 1), if i == 0 { *from } else { 1 }));
        o += "</w:abstractNum>";
    }
    (0..=lists.len()).for_each(|n| o += &format!(r#"<w:num w:numId="{}"><w:abstractNumId w:val="{n}"/></w:num>"#, n + 1));
    o + "</w:numbering>"
}

pub fn make(title: &str, bits: &[Bit]) -> Result<Vec<u8>, String> {
    let mut d = Doc::default();
    if !matches!(bits.first(), Some(Bit { body: Body::Text(Shape::Head(1), _), .. })) {
        d.para("Title", "", &[Run::Text(title.into(), Look::default())]);
    }
    for (i, b) in bits.iter().enumerate() {
        d.bit(b, i.checked_sub(1).map(|i| &bits[i]));
    }
    let rel = |id: &str, kind: &str, to: &str| format!(r#"<Relationship Id="{id}" Type="{REL}/{kind}" Target="{to}"/>"#);
    let part = |n: &str, k: &str| format!(r#"<Override PartName="/word/{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.{k}+xml"/>"#);
    let files = [
        ("[Content_Types].xml", format!(r#"{TOP}<Types xmlns="{PKG}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Default Extension="gif" ContentType="image/gif"/>{}{}{}</Types>"#, part("document", "document.main"), part("styles", "styles"), part("numbering", "numbering"))),
        ("_rels/.rels", format!(r#"{TOP}<Relationships xmlns="{PKG}/relationships">{}</Relationships>"#, rel("r1", "officeDocument", "word/document.xml"))),
        ("word/_rels/document.xml.rels", format!(r#"{TOP}<Relationships xmlns="{PKG}/relationships">{}{}{}</Relationships>"#, rel("r1", "styles", "styles.xml"), rel("r2", "numbering", "numbering.xml"), d.rels)),
        ("word/styles.xml", styles()),
        ("word/numbering.xml", numbering(&d.lists)),
        ("word/document.xml", format!(r#"{TOP}<w:document {NS}><w:body>{}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1280" w:right="1280" w:bottom="1280" w:left="1280" w:header="640" w:footer="640" w:gutter="0"/></w:sectPr></w:body></w:document>"#, d.body)),
    ];
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut put = |n: &str, b: &[u8]| -> Result<(), String> {
        z.start_file(n, SimpleFileOptions::default()).map_err(|e| e.to_string())?;
        z.write_all(b).map_err(|e| e.to_string())
    };
    for (n, t) in files {
        put(n, t.as_bytes())?;
    }
    for (i, p) in d.pics.iter().enumerate() {
        put(&format!("word/media/{}.{}", i + 1, p.kind), &p.data)?;
    }
    z.finish().map(Cursor::into_inner).map_err(|e| e.to_string())
}
