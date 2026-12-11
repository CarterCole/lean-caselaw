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

## Contributing

Changes come in as pull requests against `main`. A pull request that adds
data says where it came from and includes the tool that made it; generated
Lean is never edited by hand.

## License

Code: MIT. The case data is derived from CourtListener's bulk data; see the
Free Law Project's terms for that data.
