# westlaw-sample

A working sample of the research features a paid service like Westlaw
Advantage sells, built on the open case law in this repository. One Rust
command-line tool, `caselaw`, does seven things:

| Command | What it does | Westlaw feature it stands in for |
|---|---|---|
| `case` | One case at a glance: citations, citator counts, treatment flag, strongest citing cases, Cited With, statutes it cites | KeyCite + case summary |
| `citing` | Every later case that cites it, filtered by court and year | KeyCite Citing References |
| `cited-with` | Cases most often cited in the same opinion, even when neither cites the other | KeyCite Cited With |
| `flags` | What citing opinions say about a case: overruled, abrogated, distinguished, followed | KeyCite flags (from text, not editors) |
| `statute` | The leading cases citing a statute section, with the section's heading | Notes of Decision |
| `search` | Case names with court and year filters; `--text` for full-text search over opinion text | Search / Precision Research |
| `check` | Reads a brief and checks every case and statute citation in it | Litigation Document Analyzer (citations only) |
| `page`, `site` | A self-contained HTML case page, or a set of linked pages | the case view |

It works for any state the repository holds. Texas is the only one so far, so
the examples use it.

## Try it

You need Rust (`cargo`) and this repository with a state's data (Texas comes
with the pull request that adds `Caselaw/Texas` and `data/texas`).

```bash
cd westlaw-sample
cargo build --release
# One-time: build the citation graph from Caselaw/Texas/Cites (about 15 seconds, no downloads).
./target/release/caselaw prep --lean-caselaw .. --state texas --out data/texas --no-copy
export CASELAW_DATA=data/texas
```

Then:

```bash
./target/release/caselaw case "121 S.W.3d 735"
./target/release/caselaw cited-with "696 S.W.2d 549"
./target/release/caselaw citing "696 S.W.2d 549" --court tex
./target/release/caselaw statute "civ. prac. & rem." 74.351
./target/release/caselaw search keller wilson
./target/release/caselaw search --text "sovereign immunity"
./target/release/caselaw flags
./target/release/caselaw check examples/sample-brief.txt
./target/release/caselaw site "121 S.W.3d 735" "696 S.W.2d 549" --out site
```

A case is a CourtListener cluster id (`894478`) or a reporter citation
(`"121 S.W.3d 735"`). Each command loads the data in 2 to 3 seconds.

### What `check` finds in the sample brief

```
OK       168 S.W.3d 802 → City of Keller v. Wilson, 168 S.W.3d 802 (Texas Supreme Court 2005)
CHECK    696 S.W.2d 549 → Cavnar v. Quality Control Parking, Inc., 696 S.W.2d 549 (Texas Supreme Court 1985)
           a later opinion limits or questions it: "abrogated on other grounds" in Chesser v. LifeCare …
NOT FOUND 999 S.W.3d 999: no case at this citation in this state's data
CHECK    168 S.W.3d 802 → City of Keller v. Wilson …
           the name given, "Brown v. Board of Regents", doesn't match the case at this cite
CHECK    827 S.W.2d 833 → Walker v. Packer …
           the year given is 1995, but the case was decided in 1992
OK       Penal Code Ann. § 31.03 → Penal Code § 31.03 (THEFT); cited by 2949 cases
CHECK    Penal Code § 31.99 → Penal Code § 31.99 is not in the current code; cited by 0 cases
SKIPPED  509 U.S. 579: federal reporter, not in this data
```

## Data

`data/<state>/` holds what the tool reads. Three files come from this
repository and are read from `../data/<state>/` rather than copied:
`courts.csv`, `cases.csv.gz` and `statute_citations.csv.gz`. The rest:

| File | From | Committed? |
|---|---|---|
| `edges.bin.gz` | `Caselaw/<State>/Cites/*.lean`, by `prep` (3,769,943 Texas-to-Texas citations, matching `summary.json`) | no, `prep` makes it |
| `reporters.csv.gz` | CourtListener `citations-2026-09-30.csv.bz2`, the state's cases only (512,277 reporter citations) | yes |
| `sections.csv.gz` | texas-law-lean `data/derived/sections.csv` at `35753a8` (123,382 sections with headings) | yes |
| `opinions.jsonl.gz` | opinion text: **a sample** of 81 Texas opinions from the first 200 MB of `opinions-2026-09-30.csv.bz2` | yes |

To rebuild them:

```bash
caselaw prep --lean-caselaw .. --state texas --out data/texas --no-copy \
  --citations citations-2026-09-30.csv \
  --sections ../../texas-law-lean/data/derived/sections.csv \
  --opinions texas-opinions.jsonl.gz
```

`--opinions` takes either the state slice that `fetch_caselaw.py` writes
(`*-opinions.jsonl.gz`) or a CourtListener opinions CSV, even one cut short.
**Point it at the full Texas slice (about 2.4 GB) to make `search --text`,
`flags` and the treatment checks cover every opinion instead of 81.**

## Adding a state

Only `src/statutes.rs` is state-specific: the table of code names that
statute citations are matched against. Everything else reads whatever
`data/<state>/` holds.

## Limits

- Treatment flags are a keyword heuristic over opinion text (subsequent
  history such as "overruled by" or "abrogated on other grounds" after a
  citation, "we overrule …" before it, "distinguishable" nearby). They are not
  editorial judgments, and with the text sample they cover few cases.
- Citations between cases are only those within the state; citations to other
  states and federal courts are counted in `summary.json`, not modelled.
- Not legal advice.

See `FEATURES.md` for each Westlaw Advantage feature against what is here.
