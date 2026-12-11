//! A self-contained HTML page for one case: the "case summary" view.

use crate::data::Db;
use crate::research::{cited_with, citing_summary, treatment, Signal};
use crate::statutes;
use crate::util::html_escape as e;

fn case_link(db: &Db, i: u32, linked: &dyn Fn(u32) -> bool) -> String {
    let c = &db.cases[i as usize];
    let name = e(&c.name);
    let cite = db.cites_of.get(&i).and_then(|v| v.first()).map(|s| format!(", {}", e(s))).unwrap_or_default();
    let body = format!("{name}{cite} <span class=meta>{} · {}</span>", e(db.court_name(i)), e(&c.date));
    if linked(i) {
        format!("<a href=\"{}.html\">{body}</a>", c.id)
    } else {
        format!("<a href=\"https://www.courtlistener.com/opinion/{}/x/\">{body}</a>", c.id)
    }
}

pub fn case_page(db: &Db, i: u32, linked: &dyn Fn(u32) -> bool) -> String {
    let c = &db.cases[i as usize];
    let s = citing_summary(db, i, 10);
    let with = cited_with(db, i, 10);
    let hints = treatment(db, i);
    let worst = hints.first().map(|h| h.signal);
    let mut h = String::new();
    h += "<!DOCTYPE html><html lang=en><head><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\">";
    h += &format!("<title>{}</title>", e(&c.name));
    h += r#"<style>
:root{--bg:#fbfaf7;--fg:#1d1d1b;--muted:#6b6a65;--line:#e4e1d8;--card:#fff;--accent:#2d5b8a;--neg:#b3261e;--warn:#a86200;--pos:#2e7d32}
@media (prefers-color-scheme:dark){:root{--bg:#161614;--fg:#ecebe6;--muted:#a19f97;--line:#34332f;--card:#1f1f1c;--accent:#8db7e3;--neg:#f2867e;--warn:#f0b35a;--pos:#86c98a}}
body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.55 system-ui,-apple-system,Segoe UI,sans-serif}
main{max-width:920px;margin:0 auto;padding:28px 20px 60px}
h1{font:600 26px/1.25 Georgia,serif;margin:0 0 6px}
h2{font-size:13px;text-transform:uppercase;letter-spacing:.06em;color:var(--muted);margin:28px 0 10px;border-bottom:1px solid var(--line);padding-bottom:6px}
.meta{color:var(--muted);font-size:13px}
.flag{display:inline-block;padding:2px 9px;border-radius:99px;font-size:12px;font-weight:600;border:1px solid currentColor;margin-right:6px}
.negative{color:var(--neg)}.caution{color:var(--warn)}.positive{color:var(--pos)}.none{color:var(--muted)}
.stats{display:flex;gap:28px;flex-wrap:wrap;margin:16px 0}
.stat b{display:block;font-size:24px}
.stat span{color:var(--muted);font-size:12px}
ul{padding-left:18px;margin:6px 0}li{margin:4px 0}
a{color:var(--accent);text-decoration:none}a:hover{text-decoration:underline}
.bars{display:grid;grid-template-columns:60px 1fr 50px;gap:4px 10px;align-items:center;font-size:13px}
.bar{height:10px;background:var(--accent);border-radius:3px;opacity:.75}
blockquote{margin:8px 0;padding:8px 12px;background:var(--card);border-left:3px solid var(--line);font-size:13px}
.op{white-space:pre-wrap;background:var(--card);border:1px solid var(--line);padding:14px;border-radius:6px;font:13px/1.5 Georgia,serif;max-height:420px;overflow:auto}
footer{margin-top:40px;color:var(--muted);font-size:12px}
</style></head><body><main>"#;
    h += &format!("<h1>{}</h1>", e(&c.name));
    let cites = db.cites_of.get(&i).map(|v| v.join(" · ")).unwrap_or_default();
    h += &format!(
        "<div class=meta>{} · decided {} · {} · CourtListener cluster {}{}</div>",
        e(db.court_name(i)),
        e(&c.date),
        if c.published { "published" } else { "unpublished" },
        c.id,
        if cites.is_empty() { String::new() } else { format!(" · {}", e(&cites)) }
    );
    h += "<div style=\"margin-top:10px\">";
    h += &match worst {
        Some(Signal::Negative) => "<span class=\"flag negative\">Possible negative treatment</span>".to_string(),
        Some(Signal::Caution) => "<span class=\"flag caution\">Distinguished or questioned</span>".to_string(),
        Some(Signal::Positive) => "<span class=\"flag positive\">Followed</span>".to_string(),
        None => "<span class=\"flag none\">No treatment found in loaded text</span>".to_string(),
    };
    h += "</div>";
    h += "<div class=stats>";
    h += &format!("<div class=stat><b>{}</b><span>citing cases in this state's data</span></div>", s.total);
    h += &format!("<div class=stat><b>{}</b><span>citing opinions anywhere (CourtListener)</span></div>", c.cited_by);
    h += &format!("<div class=stat><b>{}</b><span>cases it cites</span></div>", db.cited(i).len());
    h += &format!("<div class=stat><b>{}</b><span>statute sections it cites</span></div>", db.stat_by_case.get(&i).map(|v| v.len()).unwrap_or(0));
    h += "</div>";

    if !hints.is_empty() {
        h += "<h2>How later opinions treat it (from opinion text)</h2>";
        for x in hints.iter().take(8) {
            h += &format!(
                "<div><span class=\"flag {}\">{}</span> {}<blockquote>…{}…</blockquote></div>",
                x.signal.label(),
                e(&x.phrase),
                case_link(db, x.citing, linked),
                e(&x.snippet)
            );
        }
    }

    if !s.by_decade.is_empty() {
        h += "<h2>Citing cases by decade</h2><div class=bars>";
        let max = s.by_decade.iter().map(|d| d.1).max().unwrap_or(1) as f64;
        for (d, n) in &s.by_decade {
            h += &format!("<span>{d}s</span><div class=bar style=\"width:{:.1}%\"></div><span>{n}</span>", 100.0 * *n as f64 / max);
        }
        h += "</div>";
    }
    if !s.by_court.is_empty() {
        h += "<h2>Citing cases by court</h2><ul>";
        for (court, n) in s.by_court.iter().take(8) {
            h += &format!("<li>{} <span class=meta>{n}</span></li>", e(court));
        }
        h += "</ul>";
    }
    if !s.strongest.is_empty() {
        h += "<h2>Strongest citing cases</h2><ul>";
        for &x in &s.strongest {
            h += &format!("<li>{}</li>", case_link(db, x, linked));
        }
        h += "</ul><h2>Most recent citing cases</h2><ul>";
        for &x in &s.newest {
            h += &format!("<li>{}</li>", case_link(db, x, linked));
        }
        h += "</ul>";
    }
    if !with.is_empty() {
        h += "<h2>Cited with (cases often cited alongside this one)</h2><ul>";
        for w in &with {
            let rel = if w.relation.is_empty() { String::new() } else { format!(" · {}", w.relation) };
            h += &format!("<li>{} <span class=meta>together in {} opinions{rel}</span></li>", case_link(db, w.case, linked), w.together);
        }
        h += "</ul>";
    }
    let mut cited: Vec<u32> = db.cited(i).to_vec();
    if !cited.is_empty() {
        cited.sort_by_key(|&x| (db.court_rank(x), std::cmp::Reverse(db.cases[x as usize].cited_by)));
        h += &format!("<h2>Authorities it cites ({})</h2><ul>", cited.len());
        for &x in cited.iter().take(15) {
            h += &format!("<li>{}</li>", case_link(db, x, linked));
        }
        h += "</ul>";
    }
    if let Some(st) = db.stat_by_case.get(&i) {
        let mut st = st.clone();
        st.sort_by(|a, b| b.2.cmp(&a.2));
        h += "<h2>Statutes it cites</h2><ul>";
        for (code, sec, n) in st.iter().take(15) {
            let head = db.sections.get(&(code.clone(), sec.clone())).map(|x| format!(" — {}", e(x))).unwrap_or_default();
            h += &format!("<li>{}{head} <span class=meta>{n}×</span></li>", e(&statutes::display(code, sec)));
        }
        h += "</ul>";
    }
    if let Some(ops) = db.opinions.get(&i) {
        for op in ops {
            let text: String = op.text.chars().take(6000).collect();
            h += &format!("<h2>Opinion {} {}</h2><div class=op>{}{}</div>", e(&op.kind), e(&op.author), e(&text), if op.text.len() > text.len() { "\n…" } else { "" });
        }
    }
    h += "<footer>Built from CourtListener bulk data (Free Law Project) as sliced by lean-caselaw. Treatment flags are a keyword heuristic over the opinion text that is loaded, not editorial review. Not legal advice.</footer>";
    h += "</main></body></html>";
    h
}
