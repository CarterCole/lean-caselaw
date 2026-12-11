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

## What is here

From CourtListener's bulk data of 2026-09-30 (`data/texas/summary.json`):

| | |
|---|---|
| Texas courts | 703 (23 have decisions in the data) |
| Cases (opinion clusters) | 635,896 |
| Opinions in them | 691,439 |
| Citations from one Texas case to another (distinct pairs) | 3,769,943 |
| Citations from Texas cases to opinions outside Texas (not modelled yet) | 598,741 |
| (case, statute section) citations | 556,736, made 1,058,090 times, by 191,249 cases |

**Kernel-checked**, each in the file that holds the data:

- `Caselaw/Texas/Courts.lean`: every court's parent is listed before it, so no
  court is its own ancestor (`no_court_is_its_own_ancestor`).
- `Caselaw/Texas/Cases/S###.lean` (156 files): each shard is a search tree on
  CourtListener cluster ids, so no case is listed twice; every case's court
  exists; every key is in the shard's range.
- `Caselaw/Texas/Cites/C###.lean` (218 files): every citing case and every
  cited case is a Texas case in the index (`citesResolve`, made to mean that
  by `citesResolve_sound`).
- `Caselaw/Texas/Statutes/T###.lean` (64 files): every case that cites a
  statute is in the index. Whether the cited *section* exists is not checked
  here yet: that needs the statute corpus (texas-law-lean), and is the next
  step.

**How references are checked.** The statute corpora check a reference by a
position hint, which costs a list walk per reference. With 3.8 million
citations that is too slow, so cases are stored as balanced search trees
written out by the generator (`Caselaw/KeyTree.lean`), and a lookup costs
about 20 comparisons. Lookups are sound whatever the tree looks like
(`KTree.find?_mem`); the shard theorems check it is a real search tree.

**Not in the Lean**, kept in `data/texas/` for reading: case names
(`cases.csv.gz`) and statute section labels (`statute_citations.csv.gz`).

## Rebuilding the data

On a machine with the CourtListener bulk files and texas-law-lean's Texas slice:

```bash
python3 -I tools/texas/extract.py DUMP_DIR TEXAS_DIR out --jobs 10
```

```bash
python3 -I tools/texas/generate.py out
```

```bash
lake build
```

`extract.py` finds statute citations with texas-law-lean's matcher
(`tools/texas/caselaw_candidates.py`, copied unchanged).

## Next

1. Check every statute citation against texas-law-lean's corpus, and list the
   citations to sections that no longer exist.
2. Binding precedent: which courts' decisions bind which, from the court tree.
3. What courts say words mean: a court's definition of a statutory term,
   quoted word for word, for the sections the rules blocks model.

## Contributing

Changes come in as pull requests against `main`. A pull request that adds
data says where it came from and includes the tool that made it; generated
Lean is never edited by hand.

## License

Code: MIT. The case data is derived from CourtListener's bulk data; see the
Free Law Project's terms for that data.
