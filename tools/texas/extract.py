#!/usr/bin/env python3
"""Extract the Texas case-law tables this repo formalizes, from CourtListener's bulk data.

    python3 -I tools/texas/extract.py DUMP_DIR TEXAS_DIR OUT [--jobs N]

DUMP_DIR   CourtListener bulk files: courts-<date>.csv.bz2, citation-map-<date>.csv.bz2
TEXAS_DIR  the Texas slice (texas-courts.csv, texas-dockets.csv, texas-clusters.csv,
           texas-opinions.jsonl.gz), as written by texas-law-lean's tools/fetch_caselaw.py
OUT        writes, all UTF-8 CSV:
           courts.csv            id, parent, jurisdiction, short_name, full_name, start, end, in_use
           cases.csv             cluster, court, date_filed, status, cited_by, name
           case_citations.csv    citing, cited, depth   (cluster to cluster, both Texas)
           statute_citations.csv cluster, code, section, count
           summary.json          counts, and the citations that leave Texas or name nothing

A *case* is a CourtListener opinion cluster (one decision, all its opinions).
CourtListener's citation map links opinions; both ends are mapped to their
clusters here, and citations within one cluster are dropped. Statute citations
are found by texas-law-lean's matcher (tools/texas/caselaw_candidates.py, the
same file), counted per cluster.
"""
import bz2
import collections
import csv
import glob
import gzip
import io
import json
import multiprocessing as mp
import pathlib
import re
import subprocess
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import caselaw_candidates as cc  # noqa: E402

csv.field_size_limit(1 << 30)
MARK = re.compile(r"(§|section|sec\.|art\.|article|arts\.|articles)[\s§()\da-z,.-]{0,20}$")


def statutes(text):
    """(code, section) pairs cited in one opinion; texas-law-lean tools/caselaw_count.py `scan`."""
    t = cc.norm(text)
    out = []
    for m in cc.NUM.finditer(t):
        if not MARK.search(t[max(0, m.start() - 30):m.start()]):
            continue
        num = m.group(1).upper()
        back = t[max(0, m.start() - 120):m.start()]
        code, best = None, -1
        for nm in cc.NAME_RE.finditer(back):
            if nm.end() >= best:
                code, best = cc.NAME_CODE[nm.group(0)], nm.end()
        if code is None:
            nm = cc.NAME_RE.search(t[m.end():m.end() + 50])
            if nm:
                code = cc.NAME_CODE[nm.group(0)]
        if code:
            out.append((code, num))
    for m in cc.CONST.finditer(t):
        out.append(("CN", f"{cc.roman(m.group(1))}.{m.group(2)}".upper()))
    return out


def scan(line):
    op = json.loads(line)
    return op["id"], op["cluster_id"], statutes(op.get("text") or "")


def stream(cmd, path):
    p = subprocess.Popen([cmd, "-dc", str(path)], stdout=subprocess.PIPE)
    return p, io.TextIOWrapper(p.stdout, encoding="utf-8", newline="")


def main(dump, tdir, out, jobs):
    out.mkdir(parents=True, exist_ok=True)
    one = lambda pat: sorted(glob.glob(str(dump / pat)))[-1]
    texas_ids = {r["id"] for r in csv.DictReader(open(tdir / "texas-courts.csv", newline=""))}

    # Courts, with their parents, from the full courts table.
    with bz2.open(one("courts-*.csv.bz2"), "rt", newline="") as f:
        rows = [r for r in csv.DictReader(f, escapechar="\\") if r["id"] in texas_ids]
    with open(out / "courts.csv", "w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["id", "parent", "jurisdiction", "short_name", "full_name", "start", "end", "in_use"])
        for r in sorted(rows, key=lambda r: r["id"]):
            w.writerow([r["id"], r["parent_court_id"], r["jurisdiction"], r["short_name"], r["full_name"],
                        r["start_date"], r["end_date"], r["in_use"]])
    print(f"courts: {len(rows)}", flush=True)

    docket_court = {r["id"]: r["court_id"] for r in csv.DictReader(open(tdir / "texas-dockets.csv", newline=""))}
    cases = {}
    no_court = 0
    for r in csv.DictReader(open(tdir / "texas-clusters.csv", newline="")):
        court = docket_court.get(r["docket_id"])
        if court is None:
            no_court += 1
            continue
        cases[r["id"]] = (court, r["date_filed"], r["precedential_status"], r["citation_count"], r["case_name"])
    del docket_court
    print(f"cases: {len(cases):,} ({no_court:,} clusters with no Texas docket dropped)", flush=True)

    # Opinions: their cluster, and the statutes they cite.
    op_cluster = {}
    stat = collections.Counter()
    p, lines = stream("gzip", tdir / "texas-opinions.jsonl.gz")
    with mp.Pool(jobs) as pool:
        for n, (oid, cid, found) in enumerate(pool.imap_unordered(scan, lines, chunksize=64), 1):
            if cid in cases:
                op_cluster[oid] = cid
                for code, sec in found:
                    stat[(cid, code, sec)] += 1
            if n % 100_000 == 0:
                print(f"  {n:,} opinions", flush=True)
    p.wait()
    print(f"opinions in Texas cases: {len(op_cluster):,}", flush=True)
    with open(out / "statute_citations.csv", "w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["cluster", "code", "section", "count"])
        for (cid, code, sec), k in sorted(stat.items(), key=lambda x: (int(x[0][0]), x[0][1], x[0][2])):
            w.writerow([cid, code, sec, k])

    # Citation map: opinion to opinion, mapped to cluster to cluster.
    edges = {}
    leave, self_cites, rows_read = 0, 0, 0
    p, lines = stream("bzip2", one("citation-map-*.csv.bz2"))
    for r in csv.DictReader(lines, escapechar="\\"):
        rows_read += 1
        a = op_cluster.get(r["citing_opinion_id"])
        if a is None:
            continue
        b = op_cluster.get(r["cited_opinion_id"])
        if b is None:
            leave += 1
            continue
        if a == b:
            self_cites += 1
            continue
        edges[(a, b)] = edges.get((a, b), 0) + int(r["depth"] or 1)
        if rows_read % 10_000_000 == 0:
            print(f"  {rows_read:,} citation rows", flush=True)
    p.wait()
    with open(out / "case_citations.csv", "w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["citing", "cited", "depth"])
        for (a, b), d in sorted(edges.items(), key=lambda x: (int(x[0][0]), int(x[0][1]))):
            w.writerow([a, b, d])

    with open(out / "cases.csv", "w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["cluster", "court", "date_filed", "status", "cited_by", "name"])
        for cid in sorted(cases, key=int):
            w.writerow([cid, *cases[cid]])

    summary = {
        "courts": len(rows), "cases": len(cases), "clusters_without_texas_docket": no_court,
        "opinions_in_texas_cases": len(op_cluster),
        "citation_map_rows_read": rows_read,
        "case_citations_texas_to_texas": len(edges),
        "citations_from_texas_to_elsewhere": leave,
        "citations_within_one_case_dropped": self_cites,
        "statute_citations": sum(stat.values()),
        "cases_citing_a_statute": len({k[0] for k in stat}),
        "courts_by_cases": collections.Counter(c[0] for c in cases.values()).most_common(),
    }
    (out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps({k: v for k, v in summary.items() if k != "courts_by_cases"}, indent=2))


if __name__ == "__main__":
    a = sys.argv[1:]
    jobs = 10
    if "--jobs" in a:
        i = a.index("--jobs")
        jobs = int(a[i + 1])
        del a[i:i + 2]
    main(pathlib.Path(a[0]), pathlib.Path(a[1]), pathlib.Path(a[2]), jobs)
