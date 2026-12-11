//! caselaw: a small case-law research tool over one state's CourtListener data,
//! as sliced by lean-caselaw. See README.md.

mod data;
mod html;
mod prep;
mod research;
mod statutes;
mod util;

use data::{Db, Need};
use research::*;
use std::path::PathBuf;
use std::process::exit;

const USAGE: &str = "caselaw: case-law research over one state's data

  caselaw prep --lean-caselaw DIR --state STATE --out DIR
               [--citations citations.csv] [--sections sections.csv] [--opinions FILE] [--no-copy]

  caselaw [--data DIR] search WORDS... [--text] [--court C] [--from YEAR] [--to YEAR] [--published] [--limit N]
  caselaw [--data DIR] case CASE              summary: citator, cited with, treatment, statutes
  caselaw [--data DIR] citing CASE [--court C] [--from YEAR] [--to YEAR] [--limit N]
  caselaw [--data DIR] cited-with CASE [--limit N]
  caselaw [--data DIR] statute CODE SECTION [--limit N]     e.g. statute penal 31.03
  caselaw [--data DIR] check FILE             check the citations in a brief (\"-\" reads stdin)
  caselaw [--data DIR] page CASE [--out FILE]  HTML case page
  caselaw [--data DIR] site CASE... --out DIR  HTML pages for some cases and the cases they link
  caselaw [--data DIR] top [--court C] [--limit N]
  caselaw [--data DIR] flags [--negative] [--limit N]   treatment found in the loaded opinion text

CASE is a CourtListener cluster id (894478) or a reporter citation (\"121 S.W.3d 735\").
--data defaults to $CASELAW_DATA, then data/texas.";

struct Args {
    pos: Vec<String>,
    flags: std::collections::HashMap<String, String>,
    switches: std::collections::HashSet<String>,
}

fn parse(argv: Vec<String>) -> Args {
    let mut a = Args { pos: vec![], flags: Default::default(), switches: Default::default() };
    let takes_value = ["--data", "--court", "--from", "--to", "--limit", "--out", "--lean-caselaw", "--state", "--citations", "--sections", "--opinions"];
    let mut it = argv.into_iter();
    while let Some(x) = it.next() {
        if takes_value.contains(&x.as_str()) {
            a.flags.insert(x, it.next().unwrap_or_default());
        } else if x.starts_with("--") {
            a.switches.insert(x);
        } else {
            a.pos.push(x);
        }
    }
    a
}

fn die(msg: &str) -> ! {
    eprintln!("{msg}");
    exit(1)
}

fn main() {
    let a = parse(std::env::args().skip(1).collect());
    if a.pos.is_empty() || a.switches.contains("--help") {
        println!("{USAGE}");
        return;
    }
    let cmd = a.pos[0].as_str();
    let rest = &a.pos[1..];
    let limit: usize = a.flags.get("--limit").and_then(|s| s.parse().ok()).unwrap_or(10);
    let filters = Filters {
        court: a.flags.get("--court").cloned(),
        from: a.flags.get("--from").and_then(|s| s.parse().ok()),
        to: a.flags.get("--to").and_then(|s| s.parse().ok()),
        published_only: a.switches.contains("--published"),
    };

    if cmd == "prep" {
        let get = |k: &str| a.flags.get(k).map(PathBuf::from);
        let r = prep::run(prep::PrepArgs {
            lean_caselaw: get("--lean-caselaw").unwrap_or_else(|| die("prep needs --lean-caselaw")),
            state: a.flags.get("--state").cloned().unwrap_or_else(|| die("prep needs --state")),
            out: get("--out").unwrap_or_else(|| die("prep needs --out")),
            citations: get("--citations"),
            sections: get("--sections"),
            opinions: get("--opinions"),
            no_copy: a.switches.contains("--no-copy"),
        });
        if let Err(e) = r {
            die(&e)
        }
        return;
    }

    let dir = a
        .flags
        .get("--data")
        .cloned()
        .or_else(|| std::env::var("CASELAW_DATA").ok())
        .unwrap_or_else(|| "data/texas".into());
    let need = match cmd {
        "search" if a.switches.contains("--text") => Need { opinions: true, reporters: true, ..Default::default() },
        "search" | "top" => Need { reporters: true, ..Default::default() },
        "citing" | "cited-with" => Need { edges: true, reporters: true, ..Default::default() },
        "statute" => Need { statutes: true, sections: true, reporters: true, ..Default::default() },
        _ => Need::all(),
    };
    let t0 = std::time::Instant::now();
    let db = Db::load(&PathBuf::from(&dir), need).unwrap_or_else(|e| die(&format!("loading {dir}: {e}")));
    if a.switches.contains("--timing") {
        eprintln!("loaded in {:.2}s", t0.elapsed().as_secs_f64());
    }
    let case_arg = |i: usize| -> u32 {
        let q = rest.get(i).unwrap_or_else(|| die("which case? give a cluster id or a citation"));
        db.resolve(q).unwrap_or_else(|| die(&format!("no case {q} in {dir}")))
    };

    match cmd {
        "search" => {
            let q = rest.join(" ");
            if a.switches.contains("--text") {
                let hits = search_text(&db, &q, &filters, limit);
                println!("Full-text search over {} opinions with text loaded:\n", db.opinions.len());
                for (i, s, snip) in hits {
                    println!("{}  [score {s:.1}, id {}]\n    …{snip}…\n", db.label(i), db.cases[i as usize].id);
                }
            } else {
                let (n, hits) = search_names(&db, &q, &filters, limit);
                println!("{n} cases match; most cited first:\n");
                for i in hits {
                    println!("{:>9}  {}  [cited by {}]", db.cases[i as usize].id, db.label(i), db.cases[i as usize].cited_by);
                }
            }
        }
        "flags" => {
            // Every case cited by an opinion whose text is loaded, with the worst
            // treatment the text suggests.
            let mut targets: std::collections::BTreeSet<u32> = Default::default();
            for &c in db.opinions.keys() {
                targets.extend(db.cited(c).iter().copied());
            }
            let mut rows: Vec<(Signal, u32, Hint)> = vec![];
            for t in targets {
                if let Some(h) = treatment(&db, t).into_iter().next() {
                    rows.push((h.signal, t, h));
                }
            }
            rows.sort_by_key(|r| (r.0, std::cmp::Reverse(db.cases[r.1 as usize].cited_by)));
            let want = |s: Signal| !a.switches.contains("--negative") || s == Signal::Negative;
            println!("Treatment found in {} opinions with text loaded:\n", db.opinions.len());
            for (s, t, h) in rows.into_iter().filter(|r| want(r.0)).take(limit) {
                println!("[{}] {}\n    \"{}\" in {}\n    …{}…\n", s.label(), db.label(t), h.phrase, db.label(h.citing), h.snippet);
            }
        }
        "top" => {
            let mut v: Vec<u32> = (0..db.cases.len() as u32).filter(|&i| filters.keep(&db, i)).collect();
            v.sort_by_key(|&i| std::cmp::Reverse(db.cases[i as usize].cited_by));
            for i in v.into_iter().take(limit) {
                println!("{:>9}  {}  [cited by {}]", db.cases[i as usize].id, db.label(i), db.cases[i as usize].cited_by);
            }
        }
        "case" => {
            let i = case_arg(0);
            let c = &db.cases[i as usize];
            println!("{}", db.label(i));
            if let Some(v) = db.cites_of.get(&i) {
                println!("  citations: {}", v.join("; "));
            }
            println!("  CourtListener cluster {} · {}", c.id, if c.published { "published" } else { "unpublished" });
            let s = citing_summary(&db, i, 5);
            println!("\nCitator: cited by {} cases in this state's data ({} opinions anywhere).", s.total, c.cited_by);
            let hints = treatment(&db, i);
            match hints.first() {
                Some(h) => println!(
                    "Treatment flag: {} (from {} citing opinions with text loaded)",
                    h.signal.label(),
                    db.citing(i).iter().filter(|c| db.opinions.contains_key(c)).count()
                ),
                None => println!(
                    "Treatment flag: none found ({} of the citing opinions have text loaded)",
                    db.citing(i).iter().filter(|c| db.opinions.contains_key(c)).count()
                ),
            }
            for h in hints.iter().take(3) {
                println!("  [{}] \"{}\" in {}\n      …{}…", h.signal.label(), h.phrase, db.label(h.citing), h.snippet);
            }
            if !s.by_court.is_empty() {
                println!("  by court: {}", s.by_court.iter().take(5).map(|(c, n)| format!("{c} {n}")).collect::<Vec<_>>().join(", "));
            }
            if !s.by_decade.is_empty() {
                println!("  by decade: {}", s.by_decade.iter().map(|(d, n)| format!("{d}s {n}")).collect::<Vec<_>>().join(", "));
            }
            if !s.strongest.is_empty() {
                println!("  strongest citing cases:");
                for &x in &s.strongest {
                    println!("    {}", db.label(x));
                }
            }
            let w = cited_with(&db, i, 5);
            if !w.is_empty() {
                println!("\nCited with:");
                for x in w {
                    let rel = if x.relation.is_empty() { String::new() } else { format!("; {}", x.relation) };
                    println!("  {}  [together in {} opinions{rel}]", db.label(x.case), x.together);
                }
            }
            println!("\nCites {} cases in this state's data.", db.cited(i).len());
            if let Some(st) = db.stat_by_case.get(&i) {
                let mut st = st.clone();
                st.sort_by(|a, b| b.2.cmp(&a.2));
                println!("Statutes it cites most:");
                for (code, sec, n) in st.iter().take(8) {
                    let head = db.sections.get(&(code.clone(), sec.clone())).map(|x| format!(" ({x})")).unwrap_or_default();
                    println!("  {}{head}  [{n}×]", statutes::display(code, sec));
                }
            }
        }
        "citing" => {
            let i = case_arg(0);
            let mut v: Vec<u32> = db.citing(i).iter().copied().filter(|&c| filters.keep(&db, c)).collect();
            v.sort_by(|&x, &y| db.cases[y as usize].date.cmp(&db.cases[x as usize].date));
            println!("{} cases cite {} (newest first):\n", v.len(), db.label(i));
            for c in v.into_iter().take(limit) {
                println!("  {}", db.label(c));
            }
        }
        "cited-with" => {
            let i = case_arg(0);
            println!("Cases most often cited alongside {}:\n", db.label(i));
            for x in cited_with(&db, i, limit) {
                let rel = if x.relation.is_empty() { "neither cites the other".to_string() } else { x.relation.to_string() };
                println!("  {}\n      together in {} opinions; {rel}", db.label(x.case), x.together);
            }
        }
        "statute" => {
            if rest.len() < 2 {
                die("statute needs a code and a section, e.g. statute penal 31.03")
            }
            let section = rest.last().unwrap();
            let code_s = rest[..rest.len() - 1].join(" ");
            let code = statutes::parse_code(&code_s).unwrap_or_else(|| die(&format!("unknown code {code_s}")));
            let n = statute_notes(&db, code, section, limit);
            println!("{}{}", statutes::display(code, section), n.heading.as_ref().map(|h| format!(" — {h}")).unwrap_or_default());
            if db.has.sections && !n.in_code {
                println!("  Not in the current code (repealed, renumbered, or a typo).");
            }
            println!("  Cited by {} cases. Leading cases:\n", n.total);
            for (c, k) in n.cases {
                println!("  {}  [cites it {k}×]", db.label(c));
            }
        }
        "check" => {
            let path = rest.first().unwrap_or_else(|| die("check needs a file"));
            let text = if path == "-" {
                let mut s = String::new();
                std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).unwrap();
                s
            } else {
                std::fs::read_to_string(path).unwrap_or_else(|e| die(&format!("{path}: {e}")))
            };
            let found = check(&db, &text);
            let (mut ok, mut flagged) = (0, 0);
            for (_, f) in &found {
                match f {
                    Finding::Case { cite, case, problems } => {
                        if problems.is_empty() {
                            ok += 1;
                            println!("OK       {cite} → {}", db.label(*case));
                        } else {
                            flagged += 1;
                            println!("CHECK    {cite} → {}", db.label(*case));
                            for p in problems {
                                println!("           {p}");
                            }
                        }
                    }
                    Finding::UnknownCase { cite } => {
                        flagged += 1;
                        println!("NOT FOUND {cite}: no case at this citation in this state's data");
                    }
                    Finding::OutsideData { cite } => println!("SKIPPED  {cite}: federal reporter, not in this data"),
                    Finding::Statute { cite, code, section, heading, cases } => match heading {
                        Some(h) => {
                            ok += 1;
                            println!("OK       {cite} → {} ({h}); cited by {cases} cases", statutes::display(code, section))
                        }
                        None if db.has.sections => {
                            flagged += 1;
                            println!("CHECK    {cite} → {} is not in the current code; cited by {cases} cases", statutes::display(code, section))
                        }
                        None => println!("FOUND    {cite} → {}; cited by {cases} cases", statutes::display(code, section)),
                    },
                }
            }
            println!("\n{} citations checked: {ok} OK, {flagged} to check.", found.len());
        }
        "page" => {
            let i = case_arg(0);
            let out = a.flags.get("--out").cloned().unwrap_or_else(|| format!("{}.html", db.cases[i as usize].id));
            std::fs::write(&out, html::case_page(&db, i, &|_| false)).unwrap_or_else(|e| die(&e.to_string()));
            println!("wrote {out}");
        }
        "site" => {
            let out = PathBuf::from(a.flags.get("--out").cloned().unwrap_or_else(|| die("site needs --out")));
            std::fs::create_dir_all(&out).unwrap();
            let roots: Vec<u32> = (0..rest.len()).map(case_arg).collect();
            // Each root plus the cases its page links to, so the pages link to each other.
            let mut set: std::collections::BTreeSet<u32> = roots.iter().copied().collect();
            for &r in &roots {
                let s = citing_summary(&db, r, 10);
                set.extend(s.strongest);
                set.extend(s.newest);
                set.extend(cited_with(&db, r, 10).into_iter().map(|w| w.case));
            }
            let linked = |x: u32| set.contains(&x);
            for &x in &set {
                std::fs::write(out.join(format!("{}.html", db.cases[x as usize].id)), html::case_page(&db, x, &linked)).unwrap();
            }
            let mut idx = String::from("<!DOCTYPE html><meta charset=utf-8><title>Case pages</title><style>body{font:15px system-ui;max-width:800px;margin:30px auto;padding:0 20px}</style><h1>Case pages</h1><ul>");
            for &r in &roots {
                idx += &format!("<li><a href=\"{}.html\">{}</a></li>", db.cases[r as usize].id, util::html_escape(&db.label(r)));
            }
            idx += &format!("</ul><p>{} pages in all; each links to the others.</p>", set.len());
            std::fs::write(out.join("index.html"), idx).unwrap();
            println!("wrote {} pages to {}", set.len() + 1, out.display());
        }
        _ => die(USAGE),
    }
}
