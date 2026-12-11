//! `caselaw prep`: turn one state's lean-caselaw data, plus optional
//! CourtListener bulk files, into the small data folder the other commands read.
//!
//! Inputs (all optional except the lean-caselaw checkout):
//! - `<lean-caselaw>/data/<state>/{courts.csv,cases.csv.gz,statute_citations.csv.gz}`
//! - `<lean-caselaw>/Caselaw/<State>/Cites/*.lean`, the packed citation lists
//! - `--citations`: CourtListener `citations-<date>.csv[.bz2 decompressed]`, for
//!   reporter citations ("121 S.W.3d 735") of the state's cases
//! - `--sections`: a statute section list (`code,chapter,label,heading,...`), such
//!   as texas-law-lean's `data/derived/sections.csv`
//! - `--opinions`: either a state slice written by fetch_caselaw.py
//!   (`*-opinions.jsonl.gz`: id, cluster_id, type, author, text) or a (possibly
//!   partial) CourtListener `opinions-<date>.csv`; only the state's opinions are kept.

use crate::util::{gz_reader, gz_writer, strip_html};
use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};

pub struct PrepArgs {
    pub lean_caselaw: PathBuf,
    pub state: String,
    pub out: PathBuf,
    pub citations: Option<PathBuf>,
    pub sections: Option<PathBuf>,
    pub opinions: Option<PathBuf>,
    /// Leave courts, cases and statute citations in the repository's data folder.
    pub no_copy: bool,
}

fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

pub fn run(a: PrepArgs) -> Result<(), String> {
    let src = a.lean_caselaw.join("data").join(&a.state);
    fs::create_dir_all(&a.out).map_err(|e| e.to_string())?;
    for f in ["courts.csv", "cases.csv.gz", "statute_citations.csv.gz", "summary.json"] {
        let p = src.join(f);
        if a.no_copy {
            if f == "cases.csv.gz" && !p.exists() {
                return Err(format!("missing {}", p.display()));
            }
            continue;
        }
        if p.exists() {
            fs::copy(&p, a.out.join(f)).map_err(|e| format!("{}: {e}", p.display()))?;
            eprintln!("copied {f}");
        } else if f == "cases.csv.gz" {
            return Err(format!("missing {}", p.display()));
        }
    }

    // The state's case ids, to filter the bulk files.
    let mut ids: HashSet<u32> = HashSet::new();
    let mut rdr = csv::Reader::from_reader(gz_reader(&src.join("cases.csv.gz"))?);
    for r in rdr.records() {
        let r = r.map_err(|e| e.to_string())?;
        if let Ok(id) = r[0].parse() {
            ids.insert(id);
        }
    }
    eprintln!("{} cases", ids.len());

    // Citations between cases, from the packed Lean lists.
    let cites_dir = a.lean_caselaw.join("Caselaw").join(capitalized(&a.state)).join("Cites");
    let edges = pack_edges(&cites_dir, &a.out.join("edges.bin.gz"), &ids)?;
    eprintln!("{edges} citations between cases");

    if let Some(p) = &a.citations {
        let n = reporters(p, &a.out.join("reporters.csv.gz"), &ids)?;
        eprintln!("{n} reporter citations");
    }
    if let Some(p) = &a.sections {
        let n = sections(p, &a.out.join("sections.csv.gz"))?;
        eprintln!("{n} statute sections");
    }
    if let Some(p) = &a.opinions {
        let n = opinions(p, &a.out.join("opinions.jsonl.gz"), &ids)?;
        eprintln!("{n} opinions with text");
    }
    Ok(())
}

/// Reads every `def packed : List Nat := [ ... ]` (citing id, count, cited ids, ...)
/// and writes little-endian u32 pairs (citing, cited).
fn pack_edges(dir: &Path, out: &Path, ids: &HashSet<u32>) -> Result<usize, String> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().map(|x| x == "lean").unwrap_or(false))
        .collect();
    files.sort();
    let mut w = gz_writer(out)?;
    let (mut n, mut unknown) = (0usize, 0usize);
    for f in files {
        let text = fs::read_to_string(&f).map_err(|e| e.to_string())?;
        let Some(start) = text.find("def packed : List Nat := [") else { continue };
        let body = &text[start + "def packed : List Nat := [".len()..];
        let end = body.find(']').ok_or("unterminated packed list")?;
        let nums: Vec<u32> = body[..end]
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<u32>().map_err(|e| format!("{}: {s}: {e}", f.display())))
            .collect::<Result<_, _>>()?;
        let mut i = 0;
        while i + 1 < nums.len() {
            let (citing, count) = (nums[i], nums[i + 1] as usize);
            for &cited in &nums[i + 2..(i + 2 + count).min(nums.len())] {
                if !ids.contains(&citing) || !ids.contains(&cited) {
                    unknown += 1;
                    continue;
                }
                w.write_all(&citing.to_le_bytes()).map_err(|e| e.to_string())?;
                w.write_all(&cited.to_le_bytes()).map_err(|e| e.to_string())?;
                n += 1;
            }
            i += 2 + count;
        }
    }
    w.finish().map_err(|e| e.to_string())?;
    if unknown > 0 {
        eprintln!("warning: {unknown} citations name a case not in cases.csv; skipped");
    }
    Ok(n)
}

fn open_maybe_gz(p: &Path) -> Result<Box<dyn Read>, String> {
    if p.extension().map(|x| x == "gz").unwrap_or(false) {
        Ok(Box::new(gz_reader(p)?))
    } else {
        Ok(Box::new(fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?))
    }
}

/// CourtListener writes its CSVs with PostgreSQL COPY: quotes inside a field are
/// escaped with a backslash, not doubled.
fn bulk_reader<R: Read>(r: R) -> csv::Reader<R> {
    csv::ReaderBuilder::new()
        .escape(Some(b'\\'))
        .double_quote(false)
        .flexible(true)
        .from_reader(r)
}

fn reporters(p: &Path, out: &Path, ids: &HashSet<u32>) -> Result<usize, String> {
    let mut r = bulk_reader(open_maybe_gz(p)?);
    let h = r.headers().map_err(|e| e.to_string())?.clone();
    let col = |n: &str| h.iter().position(|x| x == n).ok_or(format!("no column {n}"));
    let (v, rep, pg, cl) = (col("volume")?, col("reporter")?, col("page")?, col("cluster_id")?);
    let mut w = csv::Writer::from_writer(gz_writer(out)?);
    w.write_record(["cluster", "volume", "reporter", "page"]).map_err(|e| e.to_string())?;
    let mut n = 0;
    for rec in r.records() {
        let Ok(rec) = rec else { continue };
        let Ok(id) = rec.get(cl).unwrap_or("").parse::<u32>() else { continue };
        if ids.contains(&id) {
            w.write_record([&rec[cl], &rec[v], &rec[rep], &rec[pg]]).map_err(|e| e.to_string())?;
            n += 1;
        }
    }
    w.into_inner().map_err(|e| e.to_string())?.finish().map_err(|e| e.to_string())?;
    Ok(n)
}

fn sections(p: &Path, out: &Path) -> Result<usize, String> {
    let mut r = csv::Reader::from_reader(open_maybe_gz(p)?);
    let h = r.headers().map_err(|e| e.to_string())?.clone();
    let col = |n: &str| h.iter().position(|x| x == n).ok_or(format!("no column {n}"));
    let (c, l, hd) = (col("code")?, col("label")?, col("heading")?);
    let mut w = csv::Writer::from_writer(gz_writer(out)?);
    w.write_record(["code", "section", "heading"]).map_err(|e| e.to_string())?;
    let mut n = 0;
    for rec in r.records() {
        let Ok(rec) = rec else { continue };
        w.write_record([&rec[c], &rec[l], &rec[hd]]).map_err(|e| e.to_string())?;
        n += 1;
    }
    w.into_inner().map_err(|e| e.to_string())?.finish().map_err(|e| e.to_string())?;
    Ok(n)
}

fn opinions(p: &Path, out: &Path, ids: &HashSet<u32>) -> Result<usize, String> {
    let mut w = gz_writer(out)?;
    let mut n = 0;
    let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    if name.contains(".jsonl") {
        // fetch_caselaw.py's slice: already the state's opinions.
        let r = std::io::BufReader::new(open_maybe_gz(p)?);
        for line in r.lines() {
            let line = line.map_err(|e| e.to_string())?;
            let v: serde_json::Value = match serde_json::from_str(&line) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let cl = v["cluster_id"].as_u64().or_else(|| v["cluster_id"].as_str().and_then(|s| s.parse().ok()));
            if cl.map(|c| ids.contains(&(c as u32))).unwrap_or(false) {
                writeln!(w, "{line}").map_err(|e| e.to_string())?;
                n += 1;
            }
        }
    } else {
        // A CourtListener opinions CSV, maybe cut short (the end is ignored).
        let mut r = bulk_reader(open_maybe_gz(p)?);
        let h = r.headers().map_err(|e| e.to_string())?.clone();
        let col = |n: &str| h.iter().position(|x| x == n);
        let cl = col("cluster_id").ok_or("no cluster_id column")?;
        let id = col("id").ok_or("no id column")?;
        let ty = col("type");
        let au = col("author_str");
        let text_cols: Vec<usize> = ["plain_text", "html_with_citations", "html", "html_lawbox", "html_columbia", "xml_harvard", "html_anon_2020"]
            .iter()
            .filter_map(|c| col(c))
            .collect();
        for rec in r.records() {
            let Ok(rec) = rec else { break };
            if rec.len() != h.len() {
                continue;
            }
            let Ok(c) = rec[cl].parse::<u32>() else { continue };
            if !ids.contains(&c) {
                continue;
            }
            let text = text_cols
                .iter()
                .map(|&i| &rec[i])
                .find(|t| !t.trim().is_empty())
                .map(|t| if t.contains('<') { strip_html(t) } else { t.to_string() })
                .unwrap_or_default();
            if text.trim().is_empty() {
                continue;
            }
            let v = serde_json::json!({
                "id": rec[id].parse::<u64>().unwrap_or(0),
                "cluster_id": c,
                "type": ty.map(|i| rec[i].to_string()).unwrap_or_default(),
                "author": au.map(|i| rec[i].to_string()).unwrap_or_default(),
                "text": text,
            });
            writeln!(w, "{v}").map_err(|e| e.to_string())?;
            n += 1;
        }
    }
    w.finish().map_err(|e| e.to_string())?;
    Ok(n)
}
