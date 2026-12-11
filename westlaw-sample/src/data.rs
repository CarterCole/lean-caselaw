//! Loads a prepared data folder (see `prep.rs`) into memory.

use crate::util::gz_reader;
use std::collections::HashMap;
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};

pub struct Court {
    pub id: String,
    pub name: String,
    pub parent: String,
    /// CourtListener's jurisdiction code: "S" is a state's highest courts.
    pub jurisdiction: String,
}

pub struct Case {
    pub id: u32,
    pub court: u16,
    pub date: String,
    pub published: bool,
    /// CourtListener's count of all citing opinions, any jurisdiction.
    pub cited_by: u32,
    pub name: String,
}

pub struct Opinion {
    pub kind: String,
    pub author: String,
    pub text: String,
}

#[derive(Default)]
pub struct Need {
    pub edges: bool,
    pub reporters: bool,
    pub statutes: bool,
    pub sections: bool,
    pub opinions: bool,
}

impl Need {
    pub fn all() -> Need {
        Need { edges: true, reporters: true, statutes: true, sections: true, opinions: true }
    }
}

#[derive(Default)]
pub struct Db {
    pub dir: PathBuf,
    pub courts: Vec<Court>,
    pub court_idx: HashMap<String, u16>,
    pub cases: Vec<Case>,
    pub idx: HashMap<u32, u32>,
    /// Citations as two compressed-sparse-row graphs over case indexes.
    pub out_off: Vec<u32>,
    pub out_to: Vec<u32>,
    pub in_off: Vec<u32>,
    pub in_from: Vec<u32>,
    pub cites_of: HashMap<u32, Vec<String>>,
    pub by_cite: HashMap<String, u32>,
    pub reporters: Vec<String>,
    pub stat_by_case: HashMap<u32, Vec<(String, String, u32)>>,
    pub stat_by_section: HashMap<(String, String), Vec<(u32, u32)>>,
    pub sections: HashMap<(String, String), String>,
    pub opinions: HashMap<u32, Vec<Opinion>>,
    pub has: Need,
}

/// "S.W.3d" and "S.W. 3d" and "sw3d" are the same reporter.
pub fn norm_reporter(r: &str) -> String {
    r.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

pub fn cite_key(vol: &str, rep: &str, page: &str) -> String {
    format!("{} {} {}", vol.trim(), norm_reporter(rep), page.trim())
}

pub fn norm_section(s: &str) -> String {
    s.trim().to_uppercase()
}

fn csr(n: usize, pairs: &[(u32, u32)]) -> (Vec<u32>, Vec<u32>) {
    let mut off = vec![0u32; n + 1];
    for &(a, _) in pairs {
        off[a as usize + 1] += 1;
    }
    for i in 0..n {
        off[i + 1] += off[i];
    }
    let mut fill = off.clone();
    let mut to = vec![0u32; pairs.len()];
    for &(a, b) in pairs {
        to[fill[a as usize] as usize] = b;
        fill[a as usize] += 1;
    }
    (off, to)
}

/// The lean-caselaw checkout a data folder sits in, if any: the nearest parent
/// folder with a `lakefile.toml`.
fn repo_root(dir: &Path) -> Option<PathBuf> {
    let mut d = std::fs::canonicalize(dir).ok()?;
    loop {
        if d.join("lakefile.toml").exists() {
            return Some(d);
        }
        if !d.pop() {
            return None;
        }
    }
}

impl Db {
    /// A data file: from the data folder itself, else from the repository's own
    /// `data/<state>/`, so courts, cases and statute citations aren't stored twice.
    fn file(&self, name: &str) -> PathBuf {
        let here = self.dir.join(name);
        if here.exists() {
            return here;
        }
        if let (Some(root), Some(state)) = (repo_root(&self.dir), self.dir.file_name()) {
            let there = root.join("data").join(state).join(name);
            if there.exists() {
                return there;
            }
        }
        here
    }

    pub fn load(dir: &Path, need: Need) -> Result<Db, String> {
        let mut db = Db { dir: dir.to_path_buf(), ..Default::default() };

        let courts = db.file("courts.csv");
        let mut r = csv::Reader::from_path(&courts).map_err(|e| format!("{}: {e}", courts.display()))?;
        for rec in r.records() {
            let rec = rec.map_err(|e| e.to_string())?;
            db.court_idx.insert(rec[0].to_string(), db.courts.len() as u16);
            db.courts.push(Court { id: rec[0].to_string(), parent: rec[1].to_string(), jurisdiction: rec[2].to_string(), name: rec[4].to_string() });
        }

        let mut r = csv::Reader::from_reader(gz_reader(&db.file("cases.csv.gz"))?);
        for rec in r.records() {
            let rec = rec.map_err(|e| e.to_string())?;
            let Ok(id) = rec[0].parse::<u32>() else { continue };
            let court = match db.court_idx.get(&rec[1]) {
                Some(&c) => c,
                None => {
                    db.court_idx.insert(rec[1].to_string(), db.courts.len() as u16);
                    db.courts.push(Court { id: rec[1].to_string(), name: rec[1].to_string(), parent: String::new(), jurisdiction: String::new() });
                    (db.courts.len() - 1) as u16
                }
            };
            db.idx.insert(id, db.cases.len() as u32);
            db.cases.push(Case {
                id,
                court,
                date: rec[2].to_string(),
                published: &rec[3] == "Published",
                cited_by: rec[4].parse().unwrap_or(0),
                name: rec[5].to_string(),
            });
        }

        let n = db.cases.len();
        if need.edges && dir.join("edges.bin.gz").exists() {
            let mut buf = Vec::new();
            gz_reader(&dir.join("edges.bin.gz"))?.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            let mut pairs = Vec::with_capacity(buf.len() / 8);
            for ch in buf.chunks_exact(8) {
                let a = u32::from_le_bytes([ch[0], ch[1], ch[2], ch[3]]);
                let b = u32::from_le_bytes([ch[4], ch[5], ch[6], ch[7]]);
                if let (Some(&a), Some(&b)) = (db.idx.get(&a), db.idx.get(&b)) {
                    pairs.push((a, b));
                }
            }
            let (o, t) = csr(n, &pairs);
            db.out_off = o;
            db.out_to = t;
            let rev: Vec<(u32, u32)> = pairs.iter().map(|&(a, b)| (b, a)).collect();
            let (o, t) = csr(n, &rev);
            db.in_off = o;
            db.in_from = t;
            db.has.edges = true;
        }

        if need.reporters && dir.join("reporters.csv.gz").exists() {
            let mut r = csv::Reader::from_reader(gz_reader(&dir.join("reporters.csv.gz"))?);
            let mut reps: HashMap<String, String> = HashMap::new();
            for rec in r.records() {
                let rec = rec.map_err(|e| e.to_string())?;
                let Some(&ci) = rec[0].parse::<u32>().ok().and_then(|id| db.idx.get(&id)) else { continue };
                let shown = format!("{} {} {}", &rec[1], &rec[2], &rec[3]);
                // CourtListener sometimes has two clusters for one decision; a
                // citation resolves to the one more often cited.
                let key = cite_key(&rec[1], &rec[2], &rec[3]);
                let better = match db.by_cite.get(&key) {
                    Some(&old) => db.cases[ci as usize].cited_by > db.cases[old as usize].cited_by,
                    None => true,
                };
                if better {
                    db.by_cite.insert(key, ci);
                }
                db.cites_of.entry(ci).or_default().push(shown);
                reps.entry(norm_reporter(&rec[2])).or_insert_with(|| rec[2].to_string());
            }
            db.reporters = reps.into_values().collect();
            db.has.reporters = true;
        }

        if need.statutes && db.file("statute_citations.csv.gz").exists() {
            let mut r = csv::Reader::from_reader(gz_reader(&db.file("statute_citations.csv.gz"))?);
            for rec in r.records() {
                let rec = rec.map_err(|e| e.to_string())?;
                let Some(&ci) = rec[0].parse::<u32>().ok().and_then(|id| db.idx.get(&id)) else { continue };
                let (code, sec, count) = (rec[1].to_string(), norm_section(&rec[2]), rec[3].parse().unwrap_or(1));
                db.stat_by_section.entry((code.clone(), sec.clone())).or_default().push((ci, count));
                db.stat_by_case.entry(ci).or_default().push((code, sec, count));
            }
            db.has.statutes = true;
        }

        if need.sections && dir.join("sections.csv.gz").exists() {
            let mut r = csv::Reader::from_reader(gz_reader(&dir.join("sections.csv.gz"))?);
            for rec in r.records() {
                let rec = rec.map_err(|e| e.to_string())?;
                db.sections.insert((rec[0].to_string(), norm_section(&rec[1])), rec[2].to_string());
            }
            db.has.sections = true;
        }

        if need.opinions && dir.join("opinions.jsonl.gz").exists() {
            for line in gz_reader(&dir.join("opinions.jsonl.gz"))?.lines() {
                let line = line.map_err(|e| e.to_string())?;
                let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
                let cl = v["cluster_id"].as_u64().or_else(|| v["cluster_id"].as_str().and_then(|s| s.parse().ok()));
                let Some(&ci) = cl.and_then(|c| db.idx.get(&(c as u32))) else { continue };
                db.opinions.entry(ci).or_default().push(Opinion {
                    kind: v["type"].as_str().unwrap_or("").to_string(),
                    author: v["author"].as_str().unwrap_or("").to_string(),
                    text: v["text"].as_str().unwrap_or("").to_string(),
                });
            }
            db.has.opinions = true;
        }
        Ok(db)
    }

    pub fn cited(&self, i: u32) -> &[u32] {
        if !self.has.edges {
            return &[];
        }
        &self.out_to[self.out_off[i as usize] as usize..self.out_off[i as usize + 1] as usize]
    }

    pub fn citing(&self, i: u32) -> &[u32] {
        if !self.has.edges {
            return &[];
        }
        &self.in_from[self.in_off[i as usize] as usize..self.in_off[i as usize + 1] as usize]
    }

    pub fn court_name(&self, i: u32) -> &str {
        &self.courts[self.cases[i as usize].court as usize].name
    }

    pub fn court_id(&self, i: u32) -> &str {
        &self.courts[self.cases[i as usize].court as usize].id
    }

    /// 0 for a state's highest courts, 1 for the rest; used to rank authorities.
    pub fn court_rank(&self, i: u32) -> u8 {
        if self.courts[self.cases[i as usize].court as usize].jurisdiction == "S" { 0 } else { 1 }
    }

    pub fn year(&self, i: u32) -> u32 {
        self.cases[i as usize].date.get(..4).and_then(|y| y.parse().ok()).unwrap_or(0)
    }

    /// "Wal-Mart Stores, Inc. v. Canchola, 121 S.W.3d 735 (Tex. Supreme Court 2003)"
    pub fn label(&self, i: u32) -> String {
        let c = &self.cases[i as usize];
        let cite = self.cites_of.get(&i).and_then(|v| v.first()).map(|s| format!(", {s}")).unwrap_or_default();
        format!("{}{} ({} {})", c.name, cite, self.court_name(i), c.date.get(..4).unwrap_or(""))
    }

    /// A case by CourtListener cluster id or by reporter citation.
    pub fn resolve(&self, q: &str) -> Option<u32> {
        let q = q.trim();
        if let Ok(id) = q.parse::<u32>() {
            return self.idx.get(&id).copied();
        }
        let re = regex::Regex::new(r"^(\d+)\s+(.+?)\s+(\d+)$").unwrap();
        let m = re.captures(q)?;
        self.by_cite.get(&cite_key(&m[1], &m[2], &m[3])).copied()
    }
}
