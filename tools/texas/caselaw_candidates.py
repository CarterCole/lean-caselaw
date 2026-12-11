#!/usr/bin/env python3
"""Candidate opinions for each open question in the rules blocks. See docs/CASELAW.md.

    python3 -I tools/caselaw_candidates.py QUESTIONS TEXAS_DIR CITATIONS_BZ2 OUT [--jobs N] [--top K]

QUESTIONS      data/derived/caselaw/questions.json (every OpenQuestion: name, module,
               sections, question, assumed), written by a Lean metaprogram
TEXAS_DIR      the Texas slice written by fetch_caselaw.py: texas-opinions.jsonl.gz,
               texas-clusters.csv, texas-dockets.csv, texas-courts.csv
CITATIONS_BZ2  CourtListener's citations-<date>.csv.bz2 (reporter citations of clusters)
OUT            writes candidates.json (per question, the best K opinions with passages
               around each citation of its sections) and opinions/<id>.txt (the full
               text of every candidate)

An opinion is a candidate for a question when it cites one of the question's
sections. Citations are found loosely, in any case: a section number preceded
(within 120 characters) or followed (within 50) by a name of its code, full or
Bluebook ("Penal Code", "TEX. FAM. CODE ANN.", "Gov't Code", "Code of Criminal
Procedure"), and constitution citations as "Tex. Const. art. I, § 10". Candidates
are ranked by court (Supreme Court and Court of Criminal Appeals first), by how
many of the question's words occur near the citation, by published status, and
by how often later opinions cite them.
"""
import bz2
import csv
import gzip
import heapq
import io
import json
import math
import multiprocessing as mp
import pathlib
import re
import subprocess
import sys

csv.field_size_limit(sys.maxsize)
BULK = {"escapechar": "\\"}

NAMES = {
    "AG": ["agriculture code", "agric. code"],
    "AL": ["alcoholic beverage code", "alco. bev. code", "alcoholic bev. code"],
    "BC": ["business & commerce code", "business and commerce code", "bus. & com. code", "bus. & comm. code"],
    "BO": ["business organizations code", "bus. orgs. code", "bus. org. code"],
    "CP": ["civil practice and remedies code", "civil practice & remedies code", "civ. prac. & rem. code"],
    "CR": ["code of criminal procedure", "crim. proc. code", "code crim. proc.", "crim. proc.", "c.c.p."],
    "ED": ["education code", "educ. code"],
    "EL": ["election code", "elec. code"],
    "ES": ["estates code", "est. code"],
    "FA": ["family code", "fam. code"],
    "FI": ["finance code", "fin. code"],
    "GV": ["government code", "gov't code", "govt. code", "gov. code"],
    "HS": ["health and safety code", "health & safety code", "health & safety code"],
    "HR": ["human resources code", "hum. res. code"],
    "IN": ["insurance code", "ins. code"],
    "LA": ["labor code", "lab. code"],
    "LG": ["local government code", "loc. gov't code", "loc. govt. code"],
    "NR": ["natural resources code", "nat. res. code"],
    "OC": ["occupations code", "occ. code"],
    "PW": ["parks and wildlife code", "parks & wildlife code", "parks & wild. code"],
    "PE": ["penal code"],
    "PR": ["property code", "prop. code"],
    "SD": ["special district local laws code", "spec. dist. code", "special districts code"],
    "TX": ["tax code"],
    "TN": ["transportation code", "transp. code"],
    "UT": ["utilities code", "util. code"],
    "WA": ["water code"],
}
VARIANTS = sorted(((n, c) for c, ns in NAMES.items() for n in ns), key=lambda t: -len(t[0]))
NAME_RE = re.compile("|".join(re.escape(n) for n, _ in VARIANTS))
NAME_CODE = dict(VARIANTS)
NUM = re.compile(r"(?<![\w.])(\d+[a-z]?\.\d+[a-z]?)(?![\w])")
CONST = re.compile(r"tex\.\s*const\.\s*art\.\s*([ivxl]+),?\s*§\s*(\d+[a-z]?(?:-[a-z]+)?)")
ROMAN = {"i": 1, "v": 5, "x": 10, "l": 50}
STOP = set("""a an and are as at be been by can could does do each either for from has have if in into
is it its may must not of on or other over same section sections such than that the their them then
there these this those to under upon was what when where whether which while who whom will with
would subsection subdivision text code read reading only one two any all""".split())
WINDOW = 1200


def roman(s):
    total = 0
    for a, b in zip(s, s[1:] + " "):
        v = ROMAN[a]
        total += -v if b in ROMAN and ROMAN[b] > v else v
    return total


def norm(t):
    return t.lower().replace("’", "'").replace(" ", " ")


def words(s):
    return {w for w in re.findall(r"[a-z][a-z'-]{3,}", norm(s)) if w not in STOP}


G = {}  # set in each worker: wanted sections, per-section questions, question words


def init(wanted, by_section, qwords):
    G["wanted_nums"] = {s for _, s in wanted}
    G["wanted"] = wanted
    G["by_section"] = by_section
    G["qwords"] = qwords


def cites(t):
    """(code, section, position) for every citation in normalized text t of a wanted section."""
    out = []
    nums = G["wanted_nums"]
    for m in NUM.finditer(t):
        num = m.group(1).upper()
        if num not in nums:
            continue
        back = t[max(0, m.start() - 120):m.start()]
        code, best = None, -1
        for nm in NAME_RE.finditer(back):
            if nm.end() >= best:
                code, best = NAME_CODE[nm.group(0)], nm.end()
        if code is None or (code, num) not in G["wanted"]:
            ahead = t[m.end():m.end() + 50]
            nm = NAME_RE.search(ahead)
            if nm:
                code = NAME_CODE[nm.group(0)]
        if code and (code, num) in G["wanted"]:
            out.append((code, num, m.start()))
    for m in CONST.finditer(t):
        key = ("CN", f"{roman(m.group(1))}.{m.group(2)}".upper())
        if key in G["wanted"]:
            out.append((*key, m.start()))
    return out


def scan(line):
    op = json.loads(line)
    t = norm(op["text"])
    found = cites(t)
    if not found:
        return None
    per_q = {}
    for code, sec, pos in found:
        for qi in G["by_section"].get((code, sec), ()):
            per_q.setdefault(qi, []).append(pos)
    res = []
    for qi, poss in per_q.items():
        qw = G["qwords"][qi]
        wins = []
        for p in poss[:40]:
            a, b = max(0, p - WINDOW), p + WINDOW
            hit = words(t[a:b]) & qw
            wins.append((len(hit), a, b))
        wins.sort(reverse=True)
        chosen, spans = [], []
        for n, a, b in wins:
            if any(a < y and x < b for x, y in spans):
                continue
            spans.append((a, b))
            chosen.append((n, op["text"][a:b]))
            if len(chosen) == 3:
                break
        res.append((qi, chosen[0][0], len(poss), [c[1] for c in chosen]))
    return op["id"], op["cluster_id"], op.get("type"), res


COURT_WEIGHT = {"tex": 3.0, "texcrimapp": 3.0, "texbizct": 1.0, "texag": 0.6, "texcommnapp": 2.0}


def main(qpath, tdir, cit_bz2, out, jobs=10, top=15):
    qs = json.load(open(qpath))
    wanted, by_section, qwords = set(), {}, []
    for i, q in enumerate(qs):
        for c, s in q["sections"]:
            key = (c.rsplit(".", 1)[-1], s.upper())
            wanted.add(key)
            by_section.setdefault(key, []).append(i)
        qwords.append(words(q["question"]) | words(q["assumed"]))
    print(f"{len(qs)} questions, {len(wanted)} sections", flush=True)

    courts = {r["id"]: r["full_name"] for r in csv.DictReader(open(tdir / "texas-courts.csv"))}
    dockets = {r["id"]: r["court_id"] for r in csv.DictReader(open(tdir / "texas-dockets.csv"))}
    clusters = {}
    for r in csv.DictReader(open(tdir / "texas-clusters.csv")):
        clusters[r["id"]] = {"case_name": r["case_name"], "date_filed": r["date_filed"],
                             "status": r["precedential_status"], "cited_by": int(r["citation_count"] or 0),
                             "court": dockets.get(r["docket_id"], "")}

    heaps = [[] for _ in qs]  # (score, opinion id, record)
    n = 0
    proc = subprocess.Popen(["gzip", "-dc", str(tdir / "texas-opinions.jsonl.gz")], stdout=subprocess.PIPE)
    lines = io.TextIOWrapper(proc.stdout, encoding="utf-8")
    with mp.Pool(jobs, init, (wanted, by_section, qwords)) as pool:
        for r in pool.imap_unordered(scan, lines, chunksize=64):
            n += 1
            if n % 50_000 == 0:
                print(f"  {n:,} opinions scanned", flush=True)
            if r is None:
                continue
            oid, cid, typ, res = r
            cl = clusters.get(cid, {})
            court = cl.get("court", "")
            w = COURT_WEIGHT.get(court, 1.0)
            pub = 1.0 if cl.get("status") == "Published" else 0.6
            for qi, near, ncite, passages in res:
                score = w * pub * (1 + near) * (1 + math.log1p(cl.get("cited_by", 0)) / 3) * (1 + math.log1p(ncite) / 4)
                rec = {"opinion": oid, "cluster": cid, "type": typ, "court": court,
                       "court_name": courts.get(court, ""), **{k: cl.get(k) for k in ("case_name", "date_filed", "status", "cited_by")},
                       "citations_of_sections": ncite, "question_words_near": near, "score": round(score, 2),
                       "passages": passages}
                h = heaps[qi]
                item = (score, oid, rec)
                if len(h) < top:
                    heapq.heappush(h, item)
                elif score > h[0][0]:
                    heapq.heapreplace(h, item)
    proc.wait()
    print(f"{n:,} opinions scanned", flush=True)

    keep_clusters = {rec["cluster"] for h in heaps for _, _, rec in h}
    reporters = {}
    p2 = subprocess.Popen(["bzip2", "-dc", str(cit_bz2)], stdout=subprocess.PIPE)
    for r in csv.DictReader(io.TextIOWrapper(p2.stdout, encoding="utf-8", newline=""), **BULK):
        if r["cluster_id"] in keep_clusters:
            reporters.setdefault(r["cluster_id"], []).append(f'{r["volume"]} {r["reporter"]} {r["page"]}')
    p2.wait()

    result = []
    for q, h in zip(qs, heaps):
        cands = [rec for _, _, rec in sorted(h, key=lambda t: -t[0])]
        for rec in cands:
            rec["reporter_citations"] = reporters.get(rec["cluster"], [])
        result.append({**q, "candidates": cands})
    out.mkdir(parents=True, exist_ok=True)
    (out / "candidates.json").write_text(json.dumps(result, indent=1) + "\n")

    want = {rec["opinion"] for h in heaps for _, _, rec in h}
    od = out / "opinions"
    od.mkdir(exist_ok=True)
    for line in gzip.open(tdir / "texas-opinions.jsonl.gz", "rt"):
        i = line.find('"id": "')
        oid = line[i + 7:line.find('"', i + 7)]
        if oid in want:
            op = json.loads(line)
            (od / f"{oid}.txt").write_text(op["text"])
    with_cands = sum(1 for r in result if r["candidates"])
    print(json.dumps({"questions": len(qs), "with_candidates": with_cands, "opinions": len(want)}), flush=True)


if __name__ == "__main__":
    a = sys.argv[1:]
    opts = {"--jobs": 10, "--top": 15}
    for k in list(opts):
        if k in a:
            i = a.index(k)
            opts[k] = int(a[i + 1])
            del a[i:i + 2]
    if len(a) != 4:
        raise SystemExit(__doc__)
    main(pathlib.Path(a[0]), pathlib.Path(a[1]), pathlib.Path(a[2]), pathlib.Path(a[3]),
         opts["--jobs"], opts["--top"])
