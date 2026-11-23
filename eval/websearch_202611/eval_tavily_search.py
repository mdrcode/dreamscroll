#!/usr/bin/env python3
"""Quick Tavily search-quality eval over local dev captures.

Pulls the latest illumination per capture from the local dev Postgres, takes
`--queries-per-capture` suggested searches for each, calls Tavily Search, and
writes a Markdown sheet for human rating plus raw JSONL.

This is intentionally not a benchmark harness. It is a fast way to answer:
"would I save any of these results for this capture?"

Usage:
    TAVILY_API_KEY=tvly-... ./eval/websearch_202611/eval_tavily_search.py
    ./eval/websearch_202611/eval_tavily_search.py --dry-run --n 5
    ./eval/websearch_202611/eval_tavily_search.py --depth basic --n 20 --queries-per-capture 1

The report contains Tavily results for your own local captures. Keep it local
unless you decide it is safe to commit.
"""

import argparse
import collections
import datetime as dt
import json
import pathlib
import re
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[2]
CONTAINER = "dreamscroll-db-1"
DEFAULT_USER = "dreamscroll_pg_user"
DEFAULT_DB = "dreamscroll_dev1"


def env_file():
    path = ROOT / ".env"
    if not path.exists():
        return {}
    return dict(
        line.split("=", 1)
        for line in path.read_text().splitlines()
        if "=" in line and not line.strip().startswith("#")
    )


def psql(sql):
    env = env_file()
    password = env.get("POSTGRES_PASSWORD")
    if not password:
        sys.exit("POSTGRES_PASSWORD missing from .env")
    result = subprocess.run(
        [
            "docker", "exec", "-e", f"PGPASSWORD={password}",
            CONTAINER, "psql", "-U", env.get("POSTGRES_USER", DEFAULT_USER),
            "-d", env.get("POSTGRES_DB", DEFAULT_DB), "-At", "-c", sql,
        ],
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        sys.exit(f"psql failed: {result.stderr.strip()}")
    return result.stdout


def load_captures(limit, ids=None, latest=False):
    # Latest reading per capture, then one per distinct opening summary, then a
    # random spread. The dedupe avoids a sheet full of near-identical test
    # gradients; it is not a statistical sample. With explicit ids, keep the
    # caller's set so a first pass can be extended with later queries.
    if latest:
        sql = f"""
        with latest as (
          select distinct on (c.id)
            c.id, c.created_at, i.summary, i.details, i.suggested_searches
          from captures c
          join illuminations i on i.capture_id = c.id
          where c.archived_at is null
            and length(trim(i.summary)) > 0
          order by c.id, i.id desc
        )
        select json_agg(x) from (
          select * from latest
          order by created_at desc, id desc
          limit {int(limit)}
        ) x;
        """
        return json.loads(psql(sql) or "[]")

    if ids:
        id_list = ",".join(str(int(i)) for i in ids)
        sql = f"""
        with latest as (
          select distinct on (c.id)
            c.id, c.created_at, i.summary, i.details, i.suggested_searches
          from captures c
          join illuminations i on i.capture_id = c.id
          where c.archived_at is null
            and length(trim(i.summary)) > 0
            and c.id in ({id_list})
          order by c.id, i.id desc
        )
        select json_agg(x) from (
          select * from latest order by id
        ) x;
        """
        return json.loads(psql(sql) or "[]")

    sql = f"""
    with latest as (
      select distinct on (c.id)
        c.id, c.created_at, i.summary, i.details, i.suggested_searches
      from captures c
      join illuminations i on i.capture_id = c.id
      where c.archived_at is null
        and length(trim(i.summary)) > 0
      order by c.id, i.id desc
    ),
    dedup as (
      select distinct on (left(lower(summary), 80)) *
      from latest
      order by left(lower(summary), 80), random()
    )
    select json_agg(x) from (
      select * from dedup order by random() limit {int(limit)}
    ) x;
    """
    return json.loads(psql(sql) or "[]")


def queries_for(capture, per_capture):
    suggested = [q.strip() for q in (capture.get("suggested_searches") or []) if q.strip()]
    if suggested:
        return suggested[:per_capture]
    summary = " ".join((capture.get("summary") or "").split())
    if not summary:
        return []
    return [" ".join(summary.split()[:14])]


def tavily_search(api_key, query, depth, max_results, exclude_domains):
    payload = {
        "query": query,
        "search_depth": depth,
        "max_results": max_results,
        "include_answer": False,
        "include_raw_content": False,
        "topic": "general",
    }
    if exclude_domains:
        payload["exclude_domains"] = exclude_domains
    body = json.dumps(payload).encode()
    request = urllib.request.Request(
        "https://api.tavily.com/search",
        data=body,
        headers={
            "Authorization": f"Bearer {api_key}",
            "Content-Type": "application/json",
        },
        method="POST",
    )
    with urllib.request.urlopen(request, timeout=60) as response:
        return json.load(response)


def domain(url):
    try:
        return urllib.parse.urlparse(url).netloc.removeprefix("www.")
    except Exception:
        return ""


def one_line(value, limit=220):
    text = re.sub(r"\s+", " ", str(value or "")).strip()
    if len(text) > limit:
        text = text[: limit - 1].rstrip() + "…"
    return text.replace("|", "\\|")


def write_report(path, captures, rows, args):
    lines = [
        f"# Tavily search quality — quick eval — {dt.date.today().isoformat()}",
        "",
        f"Sample: {len(captures)} captures, up to {args.queries_per_capture} suggested search(es) "
        f"each, depth `{args.depth}`, max {args.max_results} results.",
        "",
    ]
    if args.exclude_domains:
        lines += [f"Excluded domains: `{args.exclude_domains}`", ""]
    lines += [
        "Rate each result for **this capture**: `1` = irrelevant, `3` = plausible, `5` = I would "
        "save it. Add `S` if you would save, `D` if you would dismiss, `?` if unsure. The point is "
        "to find the save rate, not to be precise.",
        "",
    ]
    if args.dry_run:
        lines += ["_Dry run: no Tavily calls were made._", ""]

    stats = {
        "queries": len(rows),
        "results": 0,
        "empty": 0,
        "errors": sum(1 for row in rows if row.get("error")),
        "domains": collections.Counter(),
        "response_times": [],
        "credits": 0,
        "credits_reported": False,
    }

    for capture in captures:
        cid = capture["id"]
        lines += [
            f"## Capture {cid}",
            "",
            f"**Summary:** {one_line(capture.get('summary'), 400)}",
            "",
        ]
        details = one_line(capture.get("details"), 400)
        if details:
            lines += [f"**Details:** {details}", ""]
        lines += [f"**Suggested searches:** {', '.join(capture.get('suggested_searches') or [])}", ""]

        for row in [r for r in rows if r["capture_id"] == cid]:
            lines += [f"### Query: `{row['query']}`", ""]
            if row.get("error"):
                lines += [f"_Error: {row['error']}_", ""]
                continue
            data = row["response"]
            results = data.get("results") or []
            stats["results"] += len(results)
            stats["response_times"].append(data.get("response_time") or 0)
            usage = data.get("usage") or {}
            if "credits" in usage:
                stats["credits_reported"] = True
                stats["credits"] += usage["credits"] or 0
            if not results:
                if not args.dry_run:
                    stats["empty"] += 1
                lines += ["_No results._", ""]
                continue
            lines += [
                "| # | Title | Domain | URL | Snippet | Score | Rating |",
                "| ---: | --- | --- | --- | --- | ---: | --- |",
            ]
            for i, result in enumerate(results, 1):
                url = result.get("url") or ""
                stats["domains"][domain(url)] += 1
                lines.append(
                    f"| {i} | {one_line(result.get('title'), 90)} | `{domain(url)}` | "
                    f"{url} | {one_line(result.get('content') or result.get('snippet'), 220)} | "
                    f"{result.get('score', 0):.2f} |  |"
                )
            lines += ["", "Verdict for this query: `keep / mixed / bad` — notes:", ""]

    times = sorted(stats["response_times"])
    p50 = times[len(times) // 2] if times else 0
    lines += [
        "---",
        "",
        "## Stats",
        "",
        "| metric | value |",
        "| --- | ---: |",
        f"| queries | {stats['queries']} |",
        f"| results | {stats['results']} |",
        f"| empty queries | {stats['empty']} |",
        f"| errors | {stats['errors']} |",
        f"| unique domains | {len(stats['domains'])} |",
        f"| median response time | {p50:.2f} s |",
        f"| Tavily credits | {stats['credits'] if stats['credits_reported'] else 'not reported'} |",
        "",
        "Top domains: " + ", ".join(f"`{d}` ({n})" for d, n in stats["domains"].most_common(15)),
        "",
    ]
    path.write_text("\n".join(lines))
    return stats


def write_progress(path, state):
    path = pathlib.Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    payload = dict(state)
    payload["updated_at"] = dt.datetime.now(dt.timezone.utc).isoformat()
    tmp = path.with_name(path.name + ".tmp")
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    tmp.replace(path)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--n", type=int, default=15, help="captures to sample (default 15)")
    parser.add_argument(
        "--latest",
        action="store_true",
        help="take the N most recent captures instead of a random sample",
    )
    parser.add_argument(
        "--capture-ids",
        help="comma-separated capture ids; overrides --n and keeps the exact set",
    )
    parser.add_argument("--queries-per-capture", type=int, default=2)
    parser.add_argument("--depth", choices=["basic", "advanced"], default="advanced")
    # Policy: max results without extra per-result charges. Tavily's cap is 20.
    parser.add_argument("--max-results", type=int, default=20)
    parser.add_argument(
        "--exclude-domains",
        default="",
        help="comma-separated domains to exclude (Tavily max 150)",
    )
    parser.add_argument("--dry-run", action="store_true", help="no Tavily calls; write the query sheet")
    parser.add_argument(
        "--out",
        default=f"eval/websearch_202611/tavily/runs/report-{dt.date.today().isoformat()}.md",
    )
    parser.add_argument(
        "--jsonl-out",
        help="raw JSONL path; defaults to --out with a .jsonl suffix",
    )
    parser.add_argument(
        "--progress-file",
        help="optional JSON sidecar updated after every query",
    )
    args = parser.parse_args()
    if not 1 <= args.max_results <= 20:
        sys.exit("--max-results must be between 1 and 20")

    api_key = env_file().get("TAVILY_API_KEY") or __import__("os").environ.get("TAVILY_API_KEY")
    if not args.dry_run and not api_key:
        sys.exit("TAVILY_API_KEY missing (set it in the environment or .env)")

    ids = (
        [int(part) for part in args.capture_ids.split(",") if part.strip()]
        if args.capture_ids
        else None
    )
    exclude_domains = [
        part.strip().lower().removeprefix("www.")
        for part in args.exclude_domains.split(",")
        if part.strip()
    ]
    captures = load_captures(args.n, ids, args.latest)
    if not captures:
        sys.exit("no captures with illuminations found")

    tasks = [
        (capture, query)
        for capture in captures
        for query in queries_for(capture, args.queries_per_capture)
    ]
    progress = {
        "depth": args.depth,
        "started_at": dt.datetime.now(dt.timezone.utc).isoformat(),
        "completed": 0,
        "total": len(tasks),
        "percent": 0.0,
        "results": 0,
        "errors": 0,
        "last_capture_id": None,
        "last_query": None,
        "done": False,
    }
    if args.progress_file:
        write_progress(args.progress_file, progress)

    rows = []
    for capture, query in tasks:
        row = {
            "capture_id": capture["id"],
            "query": query,
            "exclude_domains": exclude_domains,
        }
        if args.dry_run:
            row["response"] = {"results": [], "response_time": 0}
        else:
            try:
                row["response"] = tavily_search(
                    api_key, query, args.depth, args.max_results, exclude_domains
                )
            except urllib.error.HTTPError as error:
                row["error"] = f"HTTP {error.code}: {error.read().decode()[:300]}"
            except Exception as error:
                row["error"] = str(error)
            time.sleep(0.3)
        rows.append(row)
        print(f"{capture['id']}: {query}")

        if args.progress_file:
            progress["completed"] += 1
            progress["percent"] = round(100 * progress["completed"] / progress["total"], 1)
            progress["results"] += len((row.get("response") or {}).get("results") or [])
            if row.get("error"):
                progress["errors"] += 1
            progress["last_capture_id"] = capture["id"]
            progress["last_query"] = query
            write_progress(args.progress_file, progress)

    if args.progress_file:
        progress["done"] = True
        progress["percent"] = 100.0
        write_progress(args.progress_file, progress)

    out = pathlib.Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    stats = write_report(out, captures, rows, args)
    raw = pathlib.Path(args.jsonl_out) if args.jsonl_out else out.with_suffix(".jsonl")
    raw.parent.mkdir(parents=True, exist_ok=True)
    raw.write_text("\n".join(json.dumps(row, ensure_ascii=False) for row in rows) + "\n")
    print(f"\nwrote {out} and {raw}")
    credits = stats["credits"] if stats["credits_reported"] else "not reported"
    print(
        f"{stats['queries']} queries, {stats['results']} results, "
        f"{stats['empty']} empty, {credits} credits"
    )


if __name__ == "__main__":
    main()
