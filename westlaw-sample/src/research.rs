//! The research features, shared by the command line and the HTML case page.

use crate::data::{cite_key, Db};
use crate::statutes;
use crate::util::{squash, tokens, STOP};
use regex::Regex;
use std::collections::{HashMap, HashSet};

// ---------- citator ----------

pub struct CitingSummary {
    pub total: usize,
    pub by_court: Vec<(String, usize)>,
    pub by_decade: Vec<(u32, usize)>,
    /// Citing cases that are themselves most cited, highest courts first.
    pub strongest: Vec<u32>,
    pub newest: Vec<u32>,
}

pub fn citing_summary(db: &Db, i: u32, k: usize) -> CitingSummary {
    let citing = db.citing(i);
    let mut by_court: HashMap<String, usize> = HashMap::new();
    let mut by_decade: HashMap<u32, usize> = HashMap::new();
    for &c in citing {
        *by_court.entry(db.court_name(c).to_string()).or_default() += 1;
        let y = db.year(c);
        if y > 0 {
            *by_decade.entry(y / 10 * 10).or_default() += 1;
        }
    }
    let mut by_court: Vec<_> = by_court.into_iter().collect();
    by_court.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut by_decade: Vec<_> = by_decade.into_iter().collect();
    by_decade.sort();
    let mut strongest = citing.to_vec();
    strongest.sort_by_key(|&c| (db.court_rank(c), std::cmp::Reverse(db.cases[c as usize].cited_by)));
    strongest.truncate(k);
    let mut newest = citing.to_vec();
    newest.sort_by(|&a, &b| db.cases[b as usize].date.cmp(&db.cases[a as usize].date));
    newest.truncate(k);
    CitingSummary { total: citing.len(), by_court, by_decade, strongest, newest }
}

// ---------- KeyCite "Cited With" ----------

pub struct CitedWith {
    pub case: u32,
    /// How many opinions cite both cases.
    pub together: u32,
    /// "cites it", "cited by it" or "" when neither cites the other.
    pub relation: &'static str,
}

/// Cases most often cited in the same opinion as `i`.
pub fn cited_with(db: &Db, i: u32, k: usize) -> Vec<CitedWith> {
    let mut counts: HashMap<u32, u32> = HashMap::new();
    for &c in db.citing(i) {
        for &x in db.cited(c) {
            if x != i {
                *counts.entry(x).or_default() += 1;
            }
        }
    }
    let out_set: HashSet<u32> = db.cited(i).iter().copied().collect();
    let in_set: HashSet<u32> = db.citing(i).iter().copied().collect();
    let mut v: Vec<(u32, u32)> = counts.into_iter().filter(|&(_, n)| n >= 2).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(db.cases[b.0 as usize].cited_by.cmp(&db.cases[a.0 as usize].cited_by)));
    v.truncate(k);
    v.into_iter()
        .map(|(x, n)| CitedWith {
            case: x,
            together: n,
            relation: if out_set.contains(&x) {
                "this case cites it"
            } else if in_set.contains(&x) {
                "it cites this case"
            } else {
                ""
            },
        })
        .collect()
}

// ---------- treatment hints from opinion text ----------

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Signal {
    Negative,
    Caution,
    Positive,
}

impl Signal {
    pub fn label(self) -> &'static str {
        match self {
            Signal::Negative => "negative",
            Signal::Caution => "caution",
            Signal::Positive => "positive",
        }
    }
}

pub struct Hint {
    pub citing: u32,
    pub signal: Signal,
    pub phrase: String,
    pub snippet: String,
}

/// A regex for a reporter citation that tolerates spacing ("S.W. 3d", "S. W.3d").
pub fn cite_regex(cite: &str) -> Option<Regex> {
    let parts: Vec<&str> = cite.split_whitespace().collect();
    if parts.len() < 3 {
        return None;
    }
    let vol = parts[0];
    let page = parts[parts.len() - 1];
    let rep = parts[1..parts.len() - 1].join(" ");
    let rep_re = regex::escape(&rep).replace(r"\.", r"\.\s*").replace(' ', r"\s*");
    Regex::new(&format!(r"\b{}\s+{}\s*{}\b", regex::escape(vol), rep_re, regex::escape(page))).ok()
}

fn floor_char(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

pub fn window(s: &str, start: usize, end: usize, before: usize, after: usize) -> String {
    let a = floor_char(s, start.saturating_sub(before));
    let b = floor_char(s, (end + after).min(s.len()));
    squash(&s[a..b])
}

/// What citing opinions say around their citation of case `i`. Only opinions whose
/// text is loaded can be read, so this is a sample until the full text is prepared.
pub fn treatment(db: &Db, i: u32) -> Vec<Hint> {
    let Some(cites) = db.cites_of.get(&i) else { return vec![] };
    let res: Vec<Regex> = cites.iter().filter_map(|c| cite_regex(c)).collect();
    // Subsequent history written right after the citation: "…, 123 S.W.3d 1 (Tex. 2003),
    // overruled by …" or "…, rev'd on other grounds, …".
    let after_neg = Regex::new(r"(?i)^[^;]{0,120}?\b(overruled|disapproved|abrogated|superseded|rev'd|reversed)\b([^;.]{0,40}?on other grounds)?").unwrap();
    // The citing court acting on the case: "we overrule Smith", "Smith is disapproved".
    let before_neg = Regex::new(r"(?i)\b(we (?:expressly |now |today )?(?:overrule|disapprove|abrogate)|(?:is|was|are|were) (?:overruled|disapproved|abrogated)|no longer (?:good|valid) law)\b[^.]{0,160}$").unwrap();
    let caution = Regex::new(r"(?i)\b(declin\w* to (?:follow|extend|apply)|distinguish\w*|limited to its facts|criticiz\w*|questioned)\b").unwrap();
    // Signals that introduce the citation: "(quoting Smith, …)", "following Smith", "accord Smith".
    let positive = Regex::new(r"(?i)\b(followed|following|accord|we agree with|relying on|quoting|reaffirm\w*)\b[^;()]{0,80}$").unwrap();
    let mut out = Vec::new();
    for &c in db.citing(i) {
        let Some(ops) = db.opinions.get(&c) else { continue };
        let mut best: Option<Hint> = None;
        for op in ops {
            for re in &res {
                for m in re.find_iter(&op.text) {
                    let before = &op.text[floor_char(&op.text, m.start().saturating_sub(220))..m.start()];
                    let after = &op.text[m.end()..floor_char(&op.text, (m.end() + 220).min(op.text.len()))];
                    let near = window(&op.text, m.start(), m.end(), 120, 60);
                    // A word that starts a new sentence ("… 47 S.W. 731. Reversed and
                    // remanded.") is the citing court's own disposition, not history.
                    let history = after_neg.captures(after).filter(|x| !after[..x.get(1).unwrap().start()].trim_end().ends_with('.'));
                    let (signal, phrase) = if let Some(x) = history {
                        let other = x.get(2).is_some();
                        (if other { Signal::Caution } else { Signal::Negative }, squash(&x[0][x.get(1).unwrap().start()..]))
                    } else if let Some(x) = before_neg.captures(before) {
                        (Signal::Negative, x[1].to_string())
                    } else if let Some(x) = caution.captures(&near) {
                        (Signal::Caution, x[1].to_string())
                    } else if let Some(x) = positive.captures(before) {
                        (Signal::Positive, x[1].to_string())
                    } else {
                        continue;
                    };
                    if best.as_ref().map(|b| signal < b.signal).unwrap_or(true) {
                        best = Some(Hint { citing: c, signal, phrase, snippet: window(&op.text, m.start(), m.end(), 240, 200) });
                    }
                }
            }
        }
        out.extend(best);
    }
    out.sort_by_key(|h| h.signal);
    out
}

// ---------- statute notes ("Notes of Decision") ----------

pub struct StatuteNotes {
    pub heading: Option<String>,
    pub in_code: bool,
    /// (case, times the opinion cites the section), best authorities first.
    pub cases: Vec<(u32, u32)>,
    pub total: usize,
}

pub fn statute_notes(db: &Db, code: &str, section: &str, k: usize) -> StatuteNotes {
    let key = (code.to_string(), section.to_uppercase());
    let heading = db.sections.get(&key).cloned();
    let mut cases = db.stat_by_section.get(&key).cloned().unwrap_or_default();
    let total = cases.len();
    cases.sort_by_key(|&(c, n)| (db.court_rank(c), std::cmp::Reverse(n.min(10)), std::cmp::Reverse(db.cases[c as usize].cited_by)));
    cases.truncate(k);
    StatuteNotes { in_code: heading.is_some(), heading, cases, total }
}

// ---------- search ----------

pub struct Filters {
    pub court: Option<String>,
    pub from: Option<u32>,
    pub to: Option<u32>,
    pub published_only: bool,
}

impl Filters {
    pub fn keep(&self, db: &Db, i: u32) -> bool {
        if let Some(c) = &self.court {
            let id = db.court_id(i);
            let name = db.court_name(i).to_lowercase();
            // A court id ("tex", "txctapp14") must match exactly; anything else is
            // matched against the court's name ("houston", "criminal").
            let keep = if db.court_idx.contains_key(c) { id == c } else { name.contains(&c.to_lowercase()) };
            if !keep {
                return false;
            }
        }
        let y = db.year(i);
        if self.from.map(|f| y < f).unwrap_or(false) || self.to.map(|t| y > t).unwrap_or(false) {
            return false;
        }
        !(self.published_only && !db.cases[i as usize].published)
    }
}

/// Case names containing every query word, most cited first.
pub fn search_names(db: &Db, q: &str, f: &Filters, k: usize) -> (usize, Vec<u32>) {
    let words: Vec<String> = tokens(q);
    let mut hits: Vec<u32> = (0..db.cases.len() as u32)
        .filter(|&i| {
            let name = db.cases[i as usize].name.to_lowercase();
            let nt: HashSet<&str> = name.split(|c: char| !c.is_alphanumeric()).collect();
            words.iter().all(|w| nt.contains(w.as_str())) && f.keep(db, i)
        })
        .collect();
    let n = hits.len();
    hits.sort_by_key(|&i| (std::cmp::Reverse(db.cases[i as usize].cited_by), db.court_rank(i)));
    hits.truncate(k);
    (n, hits)
}

/// BM25 over the loaded opinion text, with a passage around the best match.
pub fn search_text(db: &Db, q: &str, f: &Filters, k: usize) -> Vec<(u32, f64, String)> {
    let words: Vec<String> = tokens(q).into_iter().filter(|w| !STOP.contains(&w.as_str())).collect();
    if words.is_empty() {
        return vec![];
    }
    let docs: Vec<(u32, String)> = db
        .opinions
        .iter()
        .filter(|(i, _)| f.keep(db, **i))
        .map(|(i, ops)| (*i, ops.iter().map(|o| o.text.as_str()).collect::<Vec<_>>().join("\n")))
        .collect();
    let toks: Vec<Vec<String>> = docs.iter().map(|(_, t)| tokens(t)).collect();
    let n = docs.len() as f64;
    let avg = toks.iter().map(|t| t.len()).sum::<usize>() as f64 / n.max(1.0);
    let df: HashMap<&str, f64> = words
        .iter()
        .map(|w| (w.as_str(), toks.iter().filter(|t| t.iter().any(|x| x == w)).count() as f64))
        .collect();
    let mut scored: Vec<(usize, f64)> = toks
        .iter()
        .enumerate()
        .map(|(d, t)| {
            let len = t.len() as f64;
            let s: f64 = words
                .iter()
                .map(|w| {
                    let tf = t.iter().filter(|x| *x == w).count() as f64;
                    let idf = ((n - df[w.as_str()] + 0.5) / (df[w.as_str()] + 0.5) + 1.0).ln();
                    idf * tf * 2.2 / (tf + 1.2 * (0.25 + 0.75 * len / avg.max(1.0)))
                })
                .sum();
            (d, s)
        })
        .filter(|&(_, s)| s > 0.0)
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    scored.truncate(k);
    let pat = Regex::new(&format!(r"(?i)\b(?:{})\b", words.iter().map(|w| regex::escape(w)).collect::<Vec<_>>().join("|"))).unwrap();
    scored
        .into_iter()
        .map(|(d, s)| {
            let text = &docs[d].1;
            let snip = pat.find(text).map(|m| window(text, m.start(), m.end(), 160, 200)).unwrap_or_default();
            (docs[d].0, s, snip)
        })
        .collect()
}

// ---------- brief check ("Litigation Document Analyzer", citations only) ----------

pub enum Finding {
    Case {
        cite: String,
        case: u32,
        problems: Vec<String>,
    },
    UnknownCase {
        cite: String,
    },
    OutsideData {
        cite: String,
    },
    Statute {
        cite: String,
        code: String,
        section: String,
        heading: Option<String>,
        cases: usize,
    },
}

const FEDERAL: &str = r"U\.\s*S\.|S\.\s*Ct\.|L\.\s*Ed\.(?:\s*2d)?|F\.\s*(?:2d|3d|4th)|F\.|F\.\s*Supp\.(?:\s*(?:2d|3d))?|F\.\s*App'x|B\.\s*R\.";

pub fn check(db: &Db, text: &str) -> Vec<(usize, Finding)> {
    let mut reps: Vec<String> = db.reporters.clone();
    reps.sort_by_key(|r| std::cmp::Reverse(r.len()));
    let alt = reps
        .iter()
        .filter(|r| !r.trim().is_empty())
        .map(|r| regex::escape(r).replace(r"\.", r"\.\s*").replace(' ', r"\s*"))
        .collect::<Vec<_>>()
        .join("|");
    let state_re = Regex::new(&format!(r"\b(\d{{1,4}})\s+({alt})\s*(\d{{1,5}})\b")).unwrap();
    let fed_re = Regex::new(&format!(r"\b(\d{{1,4}})\s+({FEDERAL})\s*(\d{{1,5}})\b")).unwrap();
    let name_re = Regex::new(r"((?:[A-Z][\w.'&-]*,?\s+){0,6}v\.\s+(?:[\w.'&-]+,?\s+){0,6}?|(?:Ex parte|In re)\s+[\w.'&-]+(?:\s+[\w.'&-]+)?),?\s*$").unwrap();
    let year_re = Regex::new(r"^\s*(?:,\s*[\d\-–]+)?\s*\(([^()]*?)\b(1[6-9]\d\d|20\d\d)\b[^()]*\)").unwrap();
    let ignore: HashSet<&str> = ["see", "also", "cf", "state", "texas", "tex", "united", "states", "city", "county", "inc", "co", "corp", "l", "p", "ltd", "llc", "of", "the", "and", "in", "re", "ex", "parte", "v"]
        .into_iter()
        .collect();

    let mut out: Vec<(usize, Finding)> = Vec::new();
    let mut taken: Vec<(usize, usize)> = Vec::new();
    for m in state_re.captures_iter(text) {
        let all = m.get(0).unwrap();
        taken.push((all.start(), all.end()));
        let cite = squash(all.as_str());
        let Some(&ci) = db.by_cite.get(&cite_key(&m[1], &m[2], &m[3])) else {
            out.push((all.start(), Finding::UnknownCase { cite }));
            continue;
        };
        let mut problems = Vec::new();
        let before = &text[floor_char(text, all.start().saturating_sub(160))..all.start()];
        if let Some(nm) = name_re.captures(before) {
            let given: Vec<String> = tokens(&nm[1]).into_iter().filter(|w| w.len() > 2 && !ignore.contains(w.as_str())).collect();
            let actual: HashSet<String> = tokens(&db.cases[ci as usize].name).into_iter().collect();
            if !given.is_empty() && !given.iter().any(|w| actual.contains(w)) {
                problems.push(format!("the name given, \"{}\", doesn't match the case at this cite", squash(&nm[1]).trim_end_matches(|c: char| c == ',' || c == ' ')));
            }
        }
        if let Some(y) = year_re.captures(&text[all.end()..]) {
            let given: u32 = y[2].parse().unwrap_or(0);
            let actual = db.year(ci);
            if given != 0 && actual != 0 && given != actual {
                problems.push(format!("the year given is {given}, but the case was decided in {actual}"));
            }
        }
        if let Some(h) = treatment(db, ci).into_iter().find(|h| h.signal != Signal::Positive) {
            let how = if h.signal == Signal::Negative { "may treat it negatively" } else { "limits or questions it" };
            problems.push(format!("a later opinion {how}: \"{}\" in {}", h.phrase, db.label(h.citing)));
        }
        out.push((all.start(), Finding::Case { cite, case: ci, problems }));
    }
    for m in fed_re.captures_iter(text) {
        let all = m.get(0).unwrap();
        if taken.iter().any(|&(a, b)| all.start() < b && a < all.end()) {
            continue;
        }
        out.push((all.start(), Finding::OutsideData { cite: squash(all.as_str()) }));
    }
    for f in statutes::find(text) {
        let key = (f.code.clone(), f.section.clone());
        out.push((
            f.start,
            Finding::Statute {
                cite: squash(&text[f.start..f.end]),
                heading: db.sections.get(&key).cloned(),
                cases: db.stat_by_section.get(&key).map(|v| v.len()).unwrap_or(0),
                code: f.code,
                section: f.section,
            },
        ));
    }
    out.sort_by_key(|(p, _)| *p);
    out
}
