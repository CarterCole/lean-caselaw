# Westlaw Advantage against this sample

What Thomson Reuters sells, and how much of it open data gets us. Read from
the plans and pricing page and the features page on 2026-12-11:

- https://sales.legalsolutions.thomsonreuters.com/en-us/products/westlaw-advantage/plans-pricing
- https://legal.thomsonreuters.com/en/products/westlaw-advantage/features

## Price

- The online plans start at **$256.75 a month** for one federal circuit's
  primary law and **$399.75 a month** for all states and federal.
- Two- and three-year terms take 12% and 18% off.
- Online pricing is only for firms with 10 or fewer attorneys, and not for
  existing customers. Larger firms get a quote.
- The page links "Free trials & demos" to a request-a-trial form. I didn't
  open it or sign up.

## Feature by feature

| Westlaw feature | What this sample has | What's missing | Data it needs |
|---|---|---|---|
| **KeyCite citing references** | `citing`: every later in-state case citing a case, by court and decade, strongest and newest first, with court and year filters | Citations from other states, federal courts, briefs and secondary sources; depth-of-treatment bars | Cross-state citation edges (counted in `summary.json` but not kept), and dockets |
| **KeyCite flags** (red, yellow) | `flags` and the flag on `case`, `page` and `check`: reads citing opinions for "overruled", "abrogated", "superseded", "disapproved", "distinguished", "declined to follow", and "on other grounds" | Editors. Flags come from keywords in opinion text, so they miss treatment worded any other way and can misread a sentence. Coverage is limited to the 81 opinions in the sample | The full opinion text for the state (the `fetch_caselaw.py` slice) |
| **KeyCite Cited With** | `cited-with`: cases most often cited in the same opinion, with whether either cites the other | Nothing major | Already here |
| **Overruling Risk** | None yet. The pieces are here (the authorities a case cites, and flags on them), but nothing combines them | Marking a case whose authorities were overruled | Full opinion text, so the flags cover every case |
| **Headnotes, Key Number System** | None | All of it. Headnotes and the Key Number System are Thomson Reuters' own editorial work and are copyrighted | An open topic system (for example CourtListener tags, or topics generated from text) |
| **Notes of Decision** | `statute`: the cases most cited that cite a section, with its heading and whether the section is in the current code | Grouping by issue, one-line notes on each case | Opinion text, to write a note from the sentence around each citation |
| **Annotated statutes** | Section headings for 123,382 Texas sections from texas-law-lean, linked to the cases that cite them | Section text, history notes, cross references | texas-law-lean has the text; this sample only reads headings |
| **Search, Precision Research** | `search`: case names with court, year and published filters; `search --text`: ranked full-text search (BM25) with a snippet | Searching by the facts, outcome or motion type; natural-language questions | Full opinion text; labels for outcomes |
| **Case summary page** | `page` and `site`: one HTML page per case with its citator chart, flag, Cited With, authorities it cites, statutes and opinion text | Synopsis written by an editor or AI | Opinion text, and a model to summarize it |
| **Litigation Document Analyzer** | `check`: finds every case and statute citation in a brief and reports not found, wrong name, wrong year, negative treatment, or a section that isn't in the code | Checking quotes, pin cites and whether the case supports the point; suggesting authorities the brief left out | Opinion text for quotes; the rest needs a language model |
| **Deep Research, AI Jurisdictional Surveys, Claims Explorer** | None | All of it | A language model over the opinion text, and the other states' data for surveys |
| **Litigation Analytics, docket summaries** | None | All of it | Dockets (CourtListener's RECAP covers federal courts; state dockets are mostly not open) |
| **Secondary sources, practice materials, reference attorneys** | None | All of it | Treatises and practice guides are licensed content |

## What would close most of the gap

1. **Opinion text for the whole state.** It turns `flags`, `search --text`,
   `check` and the case pages from a sample into full coverage. `prep
   --opinions` already takes the `fetch_caselaw.py` slice.
2. **Citations that leave the state**, so a federal or other-state case that
   overrules a Texas case shows up.
3. **A language model pass** over the text for case summaries, notes of
   decision and checking whether a case supports what a brief says it does.
