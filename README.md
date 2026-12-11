![LEAN CASE LAW](.github/banner.png)

# lean-caselaw

Court decisions as Lean 4 data, so the Lean kernel can check what the case law
says about itself: which court decided a case, whose decisions bind whom,
that every citation from one opinion to another names a case that exists, and
which statute sections each case cites.

Texas first. The data comes from the
[CourtListener](https://www.courtlistener.com/help/api/bulk-data/) bulk export
by the Free Law Project (2026-09-30). Built on
[lean-law-core](https://github.com/CarterCole/lean-law-core), the definitions
shared with [lean-us-law](https://github.com/lexifina/lean-us-law),
[lean-canadian-law](https://github.com/richardsondx/lean-canadian-law) and
texas-law-lean, so a case's citation of "Penal Code § 31.03" can be checked
against the statute corpora.

Not legal advice.

## Plan

1. **Courts.** Every Texas court CourtListener knows, with its parent court,
   and theorems about the hierarchy (no court is its own ancestor; which
   courts' decisions bind which).
2. **Cases.** Every Texas decision (an opinion cluster): its court and its
   date.
3. **Citations between cases.** Every Texas-to-Texas citation in the
   citation map, checked by the kernel to name a case that exists.
4. **Citations of statutes.** Every section of a Texas code each case cites,
   to be checked against texas-law-lean.
5. **What courts say words mean.** Later, and only for the sections rules
   blocks already model: a court's definition of a statutory term, quoted word
   for word and checked against the opinion.

## Contributing: add your state

Changes come in as pull requests against `main`. A pull request that adds
data says where it came from and includes the tool that made it; generated
Lean is never edited by hand. To take on a state, open an issue saying which
one, so two people don't do the same state.

A state goes through four steps. The first works for anyone today; the rest
were written for the first state and still need generalizing, as each step
says.

### 1. Get the bulk data (about 63.5 GB)

The source is CourtListener's bulk data, from the Free Law Project
([about the files](https://www.courtlistener.com/help/api/bulk-data/)). The
snapshot used so far is dated 2026-09-30. It is six bzip2-compressed CSV files
at `https://com-courtlistener-storage.s3-us-west-2.amazonaws.com/bulk-data/`:

| File | Size | What it holds |
|---|---|---|
| `opinions-2026-09-30.csv.bz2` | 55.3 GB | every opinion, with its text and `cluster_id` |
| `dockets-2026-09-30.csv.bz2` | 5.1 GB | every docket, with its `court_id` |
| `opinion-clusters-2026-09-30.csv.bz2` | 2.5 GB | every decision (a cluster of opinions), with its `docket_id` |
| `citation-map-2026-09-30.csv.bz2` | 533 MB | opinion-to-opinion citations: `cited_opinion_id`, `citing_opinion_id`, `depth` |
| `citations-2026-09-30.csv.bz2` | 127 MB | reporter citations of clusters |
| `courts-2026-09-30.csv.bz2` | 81 KB | every court, with `jurisdiction` and `parent_court_id` |

The download is resumable; run this again to pick up where it stopped:

```bash
B=https://com-courtlistener-storage.s3-us-west-2.amazonaws.com/bulk-data
for f in courts citations citation-map opinion-clusters dockets opinions; do
  curl --fail -C - --retry 20 --retry-delay 10 --retry-all-errors -o "$f-2026-09-30.csv.bz2" "$B/$f-2026-09-30.csv.bz2"
done
```

The first download took about an hour on a fast connection. This loop isn't
in the repo as a script yet.

When reading the CSVs, note that CourtListener writes them with PostgreSQL
`COPY`, so a quote inside a field is escaped with a backslash, not doubled.
Read them with Python's `csv` module and `escapechar="\\"`, or almost every
opinion row splits in the wrong place.

### 2. Break it into pieces

**No tool splits the bulk files yet.** The existing tools never decompress
a file to disk: each `.bz2` is streamed through `bzip2 -dc` and only the rows
needed are kept. Reading the 55 GB opinions file this way takes a few hours.

So far, "pieces" means two things:

- **One state's slice.** Step 3 cuts the dump down to one state's courts,
  dockets, decisions and opinions. For the first state that came to about
  2.4 GB from 63.5 GB.
- **Shard files in Lean.** Step 4 writes a state's cases and citations as
  hundreds of small files: 4,096 cases per file, and at most 20,000 citations
  and 2,000 citing decisions per citation file. Lean builds them in parallel,
  and each one stays inside Lean's elaboration and recursion limits.

A splitter that cuts the opinions file into chunks several people or
machines can filter in parallel would be a welcome pull request.

### 3. Filter it down to your state

The filter that exists is `tools/fetch_caselaw.py` in the first state's
statute project
([source](https://github.com/neopunisher/texas-law-lean/blob/main/tools/fetch_caselaw.py)).
It is not in this repo yet. It follows the chain the files share:

1. **courts**: the state's courts from `courts-<date>.csv.bz2`
2. **dockets**: dockets whose `court_id` is one of those courts
3. **clusters**: decisions whose `docket_id` was kept
4. **opinions**: opinions whose `cluster_id` was kept, written as gzipped
   JSON lines (`id`, `cluster_id`, `type`, `author`, `text`)
5. **statute citations**: specific to that state's codes

```bash
python3 -I tools/fetch_caselaw.py PROJECT_ROOT --bulk-dir DIR_WITH_THE_BZ2_FILES --out OUT_DIR
```

To test the whole chain in minutes, `--sample-mb 50` reads only the first
50 MB of each file. It downloads them with HTTP range requests, so leave out
`--bulk-dir`. Every stage is resumable: a stage whose output file already
exists is skipped.

**Not generalized yet.** The choice of state is hard-coded: `stage_courts`
keeps state courts (`jurisdiction` starting with `S`) whose `full_name`
contains the state's name. The output files are also named for that state.
For a new state, change that test and the file names. A `--state` option,
and moving the filter into this repo, would be the first useful pull
request for state number two.

### 4. Turn your slice into Lean

The first state's scripts come with
[pull request #1](https://github.com/CarterCole/lean-caselaw/pull/1), under
`tools/<state>/`:

```bash
python3 -I tools/<state>/extract.py DUMP_DIR STATE_SLICE_DIR out --jobs 10
```

```bash
python3 -I tools/<state>/generate.py out
```

```bash
lake build
```

`extract.py` reads the slice and, from the full dump, `courts-*.csv.bz2` and
`citation-map-*.csv.bz2`. It writes `courts.csv`, `cases.csv`,
`case_citations.csv`, `statute_citations.csv` and `summary.json`.
`generate.py` writes the Lean modules, each with its own theorem, plus a
readable copy of the data under `data/<state>/`. For scale, the first state
came to 636,000 decisions and 3.8 million citations between them. Its full
`lake build` took about 24 minutes on 12 cores.

**Not generalized yet:**

- Both scripts hard-code the first state's slice file names, Lean
  namespace and output folders. For now, copy them into `tools/<state>/` and
  change those names.
- Statute citations are found by a matcher (`caselaw_candidates.py`) that
  knows only the first state's code names. Your state needs its own matcher.
  Until it has one, its pull request can leave statute citations out.
- Citations to opinions outside the state are counted, not modelled.

### What a state's pull request contains

- the tools that made the data, in `tools/<state>/`
- `data/<state>/summary.json` and the readable CSVs
- the generated modules under `Caselaw/<State>/`
- `lake build` passing, with no `sorry`

## License

Code: MIT. The case data is derived from CourtListener's bulk data; see the
Free Law Project's terms for that data.
