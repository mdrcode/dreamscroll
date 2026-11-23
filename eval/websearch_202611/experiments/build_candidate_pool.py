#!/usr/bin/env python3
"""Build frozen per-capture candidate pools for the synthesis prompt experiment."""

import collections
import json
import pathlib
import subprocess
import urllib.parse

ROOT = pathlib.Path(__file__).resolve().parents[3]
CONTAINER = "dreamscroll-db-1"
DEFAULT_USER = "dreamscroll_pg_user"
DEFAULT_DB = "dreamscroll_dev1"


def norm(url):
    p = urllib.parse.urlparse(url)
    host = p.netloc.lower().removeprefix("www.")
    path = p.path.rstrip("/") or "/"
    q = [(k, v) for k, v in urllib.parse.parse_qsl(p.query) if not k.startswith("utm_") and k not in {"fbclid", "gclid"}]
    return host + path + (("?" + urllib.parse.urlencode(q)) if q else "")


def env_file():
    text = (ROOT / ".env").read_text()
    return dict(line.split("=", 1) for line in text.splitlines() if "=" in line and not line.strip().startswith("#"))


def psql(sql):
    env = env_file()
    out = subprocess.run(
        ["docker", "exec", "-e", f"PGPASSWORD={env['POSTGRES_PASSWORD']}", CONTAINER, "psql",
         "-U", env.get("POSTGRES_USER", DEFAULT_USER), "-d", env.get("POSTGRES_DB", DEFAULT_DB),
         "-At", "-F", "\t", "-c", sql],
        capture_output=True, text=True, check=True,
    )
    return out.stdout


def captures(ids):
    id_list = ",".join(map(str, sorted(ids)))
    sql = f"""
    with latest as (
      select distinct on (c.id) c.id, c.created_at::date, i.summary, i.details, i.suggested_searches
      from captures c join illuminations i on i.capture_id = c.id
      where c.id in ({id_list})
      order by c.id, i.id desc
    )
    select id, created_at, replace(summary, E'\\n', ' '), replace(coalesce(details,''), E'\\n', ' '),
           coalesce(to_json(suggested_searches)::text,'[]')
    from latest order by id;
    """
    return {
        int(i): {"id": int(i), "created_at": d, "summary": s, "details": det, "suggested_searches": json.loads(searches)}
        for i, d, s, det, searches in (line.split("\t", 4) for line in psql(sql).splitlines())
    }


def load(path):
    by_capture = collections.defaultdict(lambda: collections.defaultdict(list))
    for line in pathlib.Path(path).read_text().split("\n"):
        if not line.strip():
            continue
        row = json.loads(line)
        cid = int(row["capture_id"])
        for rank, item in enumerate(row["response"]["results"], 1):
            by_capture[cid][norm(item["url"])].append({
                "url": item["url"],
                "title": item.get("title") or item["url"],
                "snippet": item.get("content") or item.get("snippet") or "",
                "rank": rank,
                "query": row["query"],
            })
    return by_capture


def main():
    out_dir = pathlib.Path(__file__).resolve().parent / "inputs"
    out_dir.mkdir(exist_ok=True)
    advanced = load(ROOT / "eval/websearch_202611/tavily/runs/advanced.jsonl")
    basic = load(ROOT / "eval/websearch_202611/tavily/runs/basic.jsonl")
    meta = captures(set(advanced) | set(basic))

    for cid in sorted(meta):
        merged = collections.defaultdict(list)
        for source in (advanced, basic):
            for key, items in source.get(cid, {}).items():
                merged[key].extend(items)
        candidates = []
        for key, items in merged.items():
            best = min(items, key=lambda item: item["rank"])
            longest = max(items, key=lambda item: len(item["snippet"]))
            candidates.append({
                "url": best["url"],
                "title": best["title"],
                "domain": key.split("/")[0],
                "snippet": longest["snippet"][:900],
                "best_rank": best["rank"],
                "query": best["query"],
            })
        candidates.sort(key=lambda item: (item["best_rank"], item["domain"]))
        payload = {"capture": meta[cid], "candidates": candidates}
        (out_dir / f"capture-{cid}.json").write_text(json.dumps(payload, indent=2))
    print(f"wrote {len(meta)} candidate pools to {out_dir}")


if __name__ == "__main__":
    main()
