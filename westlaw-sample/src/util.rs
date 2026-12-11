use flate2::read::MultiGzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;

pub fn gz_reader(p: &Path) -> Result<BufReader<MultiGzDecoder<File>>, String> {
    let f = File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(BufReader::with_capacity(1 << 20, MultiGzDecoder::new(f)))
}

pub fn gz_writer(p: &Path) -> Result<GzEncoder<BufWriter<File>>, String> {
    let f = File::create(p).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(GzEncoder::new(BufWriter::new(f), Compression::default()))
}

/// Drops tags and decodes the few entities opinions use. Block tags become line breaks.
pub fn strip_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    let mut tag = String::new();
    for ch in s.chars() {
        if in_tag {
            if ch == '>' {
                in_tag = false;
                let t = tag.trim_start_matches('/').to_ascii_lowercase();
                if ["p", "br", "div", "h1", "h2", "h3", "li", "blockquote", "pre"]
                    .iter()
                    .any(|b| t == *b || t.starts_with(&format!("{b} ")))
                {
                    out.push('\n');
                }
                tag.clear();
            } else {
                tag.push(ch);
            }
        } else if ch == '<' {
            in_tag = true;
        } else {
            out.push(ch);
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&sect;", "§")
        .replace("&#167;", "§")
        .replace("&amp;", "&")
}

pub const STOP: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "by", "for", "from", "in", "into", "is", "it", "of", "on", "or",
    "the", "to", "v", "vs", "was", "with", "inc", "llc", "co", "corp", "ltd", "ex", "parte", "re", "matter",
];

/// Lower-case word tokens, apostrophes and periods dropped.
pub fn tokens(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_string())
        .collect()
}

pub fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Collapses whitespace runs to one space.
pub fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
