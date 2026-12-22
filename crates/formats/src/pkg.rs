//! An OPC package read part by part under size caps, and its relationships: what [`crate::pptx`]
//! needs to walk a presentation package. Kept out of [`crate::sheet`], which now reads
//! spreadsheets through the `craft-*` crates and no longer opens a zip itself.

use std::io::{Cursor, Read};

use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};

/// Largest zip entry inflated.
const MAX_ENTRY: u64 = 64 << 20;
/// Most bytes inflated from one package.
const MAX_TOTAL: u64 = 160 << 20;
/// Most relationships listed for one part.
const MAX_RELS: usize = 8_192;
/// Elements nested deeper than this are skipped.
const MAX_XML_DEPTH: usize = 256;

/// The parts of an OPC package, read under [`MAX_ENTRY`] and [`MAX_TOTAL`].
pub(crate) struct Package<'a> {
    zip: zip::ZipArchive<Cursor<&'a [u8]>>,
    total: u64,
}

impl<'a> Package<'a> {
    pub(crate) fn open(bytes: &'a [u8]) -> Result<Self, String> {
        let zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("not a valid package ({e})"))?;
        Ok(Package { zip, total: 0 })
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.zip.index_for_name(name).is_some()
    }

    /// Inflate an entry, refusing ones (or a package) larger than the caps.
    pub(crate) fn read(&mut self, name: &str) -> Result<Vec<u8>, String> {
        let f = self.zip.by_name(name).map_err(|_| format!("{name} is missing"))?;
        if f.size() > MAX_ENTRY {
            return Err(format!("{name} is too large"));
        }
        let mut out = Vec::new();
        f.take(MAX_ENTRY + 1).read_to_end(&mut out).map_err(|e| format!("{name}: {e}"))?;
        let len = out.len() as u64;
        self.total = self.total.saturating_add(len);
        if len > MAX_ENTRY || self.total > MAX_TOTAL {
            return Err(format!("{name} is too large"));
        }
        Ok(out)
    }
}

/// A streamed XML event with namespace prefixes dropped; elements deeper than
/// [`MAX_XML_DEPTH`] (and their text) are skipped.
pub(crate) enum Ev<'e> {
    Start(&'e BytesStart<'e>),
    End(Vec<u8>),
    Text(String),
}

pub(crate) fn walk(xml: &[u8], mut f: impl FnMut(Ev<'_>)) {
    let mut r = quick_xml::Reader::from_reader(xml);
    let cfg = r.config_mut();
    cfg.trim_text(false);
    cfg.check_end_names = false;
    cfg.allow_unmatched_ends = true;
    let mut buf = Vec::new();
    let mut depth = 0usize;
    loop {
        buf.clear();
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                depth = depth.saturating_add(1);
                if depth <= MAX_XML_DEPTH {
                    f(Ev::Start(&e));
                }
            }
            Ok(Event::Empty(e)) => {
                if depth < MAX_XML_DEPTH {
                    f(Ev::Start(&e));
                    f(Ev::End(e.local_name().as_ref().to_vec()));
                }
            }
            Ok(Event::End(e)) => {
                if depth <= MAX_XML_DEPTH {
                    f(Ev::End(e.local_name().as_ref().to_vec()));
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Text(t)) if depth <= MAX_XML_DEPTH => f(Ev::Text(t.decode().map(|c| c.into_owned()).unwrap_or_default())),
            Ok(Event::CData(t)) if depth <= MAX_XML_DEPTH => f(Ev::Text(String::from_utf8_lossy(&t).into_owned())),
            Ok(Event::GeneralRef(g)) if depth <= MAX_XML_DEPTH => {
                let s = match &g[..] {
                    b"amp" => "&".to_string(),
                    b"lt" => "<".to_string(),
                    b"gt" => ">".to_string(),
                    b"quot" => "\"".to_string(),
                    b"apos" => "'".to_string(),
                    _ => g.resolve_char_ref().ok().flatten().map(|c| c.to_string()).unwrap_or_default(),
                };
                f(Ev::Text(s));
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
    }
}

/// An attribute's value by local name.
pub(crate) fn attr(e: &BytesStart<'_>, name: &[u8]) -> Option<String> {
    e.attributes().with_checks(false).flatten().take(64).find(|a| a.key.local_name().as_ref() == name).map(|a| {
        a.normalized_value(XmlVersion::Explicit1_0).map(|c| c.into_owned()).unwrap_or_else(|_| String::from_utf8_lossy(&a.value).into_owned())
    })
}

/// One relationship of a part.
pub(crate) struct Rel {
    pub(crate) id: String,
    pub(crate) kind: String,
    pub(crate) target: String,
}

/// The relationships of a part in `dir` (targets resolved to package paths).
pub(crate) fn relationships(xml: &[u8], dir: &str) -> Vec<Rel> {
    let mut v = Vec::new();
    walk(xml, |ev| {
        if let Ev::Start(e) = ev
            && e.local_name().as_ref() == b"Relationship"
            && v.len() < MAX_RELS
        {
            if attr(e, b"TargetMode").is_some_and(|m| m.eq_ignore_ascii_case("External")) {
                return;
            }
            let target = attr(e, b"Target").unwrap_or_default();
            v.push(Rel { id: attr(e, b"Id").unwrap_or_default(), kind: attr(e, b"Type").unwrap_or_default(), target: join(dir, &target) });
        }
    });
    v
}

/// A relative part name resolved against `dir` (`/` = package root).
pub(crate) fn join(dir: &str, target: &str) -> String {
    let mut parts: Vec<&str> = if target.starts_with('/') { Vec::new() } else { dir.split('/').filter(|p| !p.is_empty()).collect() };
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

pub(crate) fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

pub(crate) fn rels_of(path: &str) -> String {
    match path.rsplit_once('/') {
        Some((d, f)) => format!("{d}/_rels/{f}.rels"),
        None => format!("_rels/{path}.rels"),
    }
}
