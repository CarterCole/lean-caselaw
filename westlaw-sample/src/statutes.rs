//! Statute names and a loose matcher for statute citations in text.
//!
//! The code abbreviations and names are the first state's (Texas), copied from
//! lean-caselaw's `caselaw_candidates.py` so both tools agree on what "PE 31.03"
//! means. Each new state needs its own table here; nothing else is state-specific.

use regex::Regex;

pub struct Code {
    pub abbr: &'static str,
    pub name: &'static str,
    pub variants: &'static [&'static str],
}

pub const CODES: &[Code] = &[
    Code { abbr: "AG", name: "Agriculture Code", variants: &["agriculture code", "agric. code"] },
    Code { abbr: "AL", name: "Alcoholic Beverage Code", variants: &["alcoholic beverage code", "alco. bev. code", "alcoholic bev. code"] },
    Code { abbr: "BC", name: "Business & Commerce Code", variants: &["business & commerce code", "business and commerce code", "bus. & com. code", "bus. & comm. code"] },
    Code { abbr: "BO", name: "Business Organizations Code", variants: &["business organizations code", "bus. orgs. code", "bus. org. code"] },
    Code { abbr: "CP", name: "Civil Practice and Remedies Code", variants: &["civil practice and remedies code", "civil practice & remedies code", "civ. prac. & rem. code"] },
    Code { abbr: "CR", name: "Code of Criminal Procedure", variants: &["code of criminal procedure", "crim. proc. code", "code crim. proc.", "crim. proc.", "c.c.p."] },
    Code { abbr: "ED", name: "Education Code", variants: &["education code", "educ. code"] },
    Code { abbr: "EL", name: "Election Code", variants: &["election code", "elec. code"] },
    Code { abbr: "ES", name: "Estates Code", variants: &["estates code", "est. code"] },
    Code { abbr: "FA", name: "Family Code", variants: &["family code", "fam. code"] },
    Code { abbr: "FI", name: "Finance Code", variants: &["finance code", "fin. code"] },
    Code { abbr: "GV", name: "Government Code", variants: &["government code", "gov't code", "govt. code", "gov. code"] },
    Code { abbr: "HS", name: "Health and Safety Code", variants: &["health and safety code", "health & safety code"] },
    Code { abbr: "HR", name: "Human Resources Code", variants: &["human resources code", "hum. res. code"] },
    Code { abbr: "IN", name: "Insurance Code", variants: &["insurance code", "ins. code"] },
    Code { abbr: "LA", name: "Labor Code", variants: &["labor code", "lab. code"] },
    Code { abbr: "LG", name: "Local Government Code", variants: &["local government code", "loc. gov't code", "loc. govt. code"] },
    Code { abbr: "NR", name: "Natural Resources Code", variants: &["natural resources code", "nat. res. code"] },
    Code { abbr: "OC", name: "Occupations Code", variants: &["occupations code", "occ. code"] },
    Code { abbr: "PW", name: "Parks and Wildlife Code", variants: &["parks and wildlife code", "parks & wildlife code", "parks & wild. code"] },
    Code { abbr: "PE", name: "Penal Code", variants: &["penal code"] },
    Code { abbr: "PR", name: "Property Code", variants: &["property code", "prop. code"] },
    Code { abbr: "SD", name: "Special District Local Laws Code", variants: &["special district local laws code", "spec. dist. code", "special districts code"] },
    Code { abbr: "TX", name: "Tax Code", variants: &["tax code"] },
    Code { abbr: "TN", name: "Transportation Code", variants: &["transportation code", "transp. code"] },
    Code { abbr: "UT", name: "Utilities Code", variants: &["utilities code", "util. code"] },
    Code { abbr: "WA", name: "Water Code", variants: &["water code"] },
];

pub fn code_name(abbr: &str) -> String {
    if abbr == "CN" {
        return "Constitution".into();
    }
    CODES.iter().find(|c| c.abbr == abbr).map(|c| c.name.to_string()).unwrap_or_else(|| abbr.to_string())
}

/// "PE 31.03" -> "Penal Code § 31.03"; "CN 1.10" -> "Constitution art. 1, § 10".
pub fn display(code: &str, section: &str) -> String {
    if code == "CN" {
        if let Some((art, sec)) = section.split_once('.') {
            return format!("Constitution art. {art}, § {}", sec.to_lowercase());
        }
    }
    format!("{} § {}", code_name(code), section.to_lowercase())
}

/// A code named by its abbreviation or by any of its names ("Penal Code", "penal").
pub fn parse_code(s: &str) -> Option<&'static str> {
    let l = s.trim().to_lowercase();
    if l == "cn" || l.starts_with("const") {
        return Some("CN");
    }
    CODES
        .iter()
        .find(|c| c.abbr.eq_ignore_ascii_case(&l) || c.variants.iter().any(|v| *v == l || v.trim_end_matches(" code") == l))
        .map(|c| c.abbr)
}

fn roman(s: &str) -> u32 {
    let v = |c: char| match c {
        'i' => 1,
        'v' => 5,
        'x' => 10,
        'l' => 50,
        _ => 0,
    };
    let cs: Vec<char> = s.to_lowercase().chars().collect();
    let mut t: i64 = 0;
    for (i, &c) in cs.iter().enumerate() {
        let a = v(c) as i64;
        if i + 1 < cs.len() && v(cs[i + 1]) as i64 > a {
            t -= a
        } else {
            t += a
        }
    }
    t.max(0) as u32
}

pub struct Found {
    pub code: String,
    pub section: String,
    pub start: usize,
    pub end: usize,
}

/// Statute citations in `text`: a code's name followed within 40 characters by a
/// section number ("Tex. Penal Code Ann. § 31.03"), or "Tex. Const. art. I, § 10".
pub fn find(text: &str) -> Vec<Found> {
    let lower = text.to_ascii_lowercase(); // same byte offsets as `text`
    let mut variants: Vec<(&str, &str)> = CODES.iter().flat_map(|c| c.variants.iter().map(move |v| (*v, c.abbr))).collect();
    variants.sort_by_key(|(v, _)| std::cmp::Reverse(v.len()));
    let names = Regex::new(&variants.iter().map(|(v, _)| regex::escape(v)).collect::<Vec<_>>().join("|")).unwrap();
    let num = Regex::new(r"^[^0-9]{0,40}?(?:§|sec\.|section|art\.|article)\s*§?\s*(\d+[a-z]?\.\d+[a-z]?(?:-[a-z0-9]+)?)").unwrap();
    let cons = Regex::new(r"const\.?\s*art\.?\s*([ivxl]+),?\s*§\s*(\d+[a-z]?(?:-[a-z]+)?)").unwrap();
    let mut out = Vec::new();
    for m in names.find_iter(&lower) {
        let abbr = variants.iter().find(|(v, _)| *v == m.as_str()).unwrap().1;
        if let Some(c) = num.captures(&lower[m.end()..]) {
            let g = c.get(1).unwrap();
            out.push(Found { code: abbr.into(), section: g.as_str().to_uppercase(), start: m.start(), end: m.end() + g.end() });
        }
    }
    for c in cons.captures_iter(&lower) {
        let all = c.get(0).unwrap();
        out.push(Found {
            code: "CN".into(),
            section: format!("{}.{}", roman(&c[1]), c[2].to_uppercase()),
            start: all.start(),
            end: all.end(),
        });
    }
    out.sort_by_key(|f| f.start);
    out
}
