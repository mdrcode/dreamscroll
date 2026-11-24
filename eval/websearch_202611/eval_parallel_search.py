#!/usr/bin/env python3
"""Parallel Search quality eval over the same capture set as the Tavily eval.

One request per capture: a deterministic objective from the capture summary,
the illumination suggested searches as 1-3 keyword queries, and a fixed mode.
Writes Markdown sheets plus raw JSONL.

Usage:
    ./eval/websearch_202611/eval_parallel_search.py --capture-ids 538,792 --modes fast,basic
    ./eval/websearch_202611/eval_parallel_search.py --dry-run --capture-ids 538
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
ENDPOINT = "https://api.parallel.ai/v1/search"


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


def load_captures(ids):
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
    select json_agg(x) from (select * from latest order by id) x;
    """
    return json.loads(psql(sql) or "[]")


def queries_for(capture, per_capture):
    suggested = [q.strip() for q in (capture.get("suggested_searches") or []) if q.strip()]
    return suggested[:per_capture]


def parallel_search(api_key, objective, queries, mode, max_results, max_chars_total, client_model, exclude_domains):
    payload = {
        "objective": objective,
        "search_queries": queries,
        "mode": mode,
        "client_model": client_model,
        "max_chars_total": max_chars_total,
        "advanced_settings": {"max_results": max_results},
    }
    if exclude_domains:
        payload["advanced_settings"]["source_policy"] = {
            "exclude_domains": exclude_domains
        }
    request = urllib.request.Request(
        ENDPOINT,
        data=json.dumps(payload).encode(),
        headers={"x-api-key": api_key, "Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(request, timeout=120) as response:
        return json.load(response)


def domain(url):
    try:
        return urllib.parse.urlparse(url).netloc.removeprefix("www.")
    except Exception:
        return ""


def one_line(value, limit=260):
    text = re.sub(r"\s+", " ", str(value or "")).strip()
    if len(text) > limit:
        text = text[: limit - 1].rstrip() + "…"
    return text.replace("|", "\\|")


def excerpt_text(result):
    excerpts = result.get("excerpts") or []
    if isinstance(excerpts, str):
        return excerpts
    return "\n\n".join(str(part) for part in excerpts if part)


def write_capture_sheet(path, capture, mode, row):
    lines = [
        f"# Capture {capture['id']} — Parallel `{mode}`",
        "",
        f"**Summary:** {one_line(capture.get('summary'), 500)}",
        "",
        f"**Objective:** {one_line(row.get('objective'), 500)}",
        "",
        "**Queries:**",
        "",
    ]
    for query in row.get("queries", []):
        lines.append(f"- `{query}`")
    lines += ["", "## Results", ""]
    results = (row.get("response") or {}).get("results") or []
    if row.get("error"):
        lines += [f"**Error:** {row['error']}", ""]
    for index, result in enumerate(results, 1):
        lines += [
            f"### {index}. {one_line(result.get('title'), 140)}",
            "",
            f"`{domain(result.get('url'))}`",
            "",
            f"<{result.get('url')}>",
            "",
            excerpt_text(result),
            "",
        ]
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(lines))


def write_progress(path, payload):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, indent=2) + "\n")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--capture-ids", required=True)
    parser.add_argument("--queries-per-capture", type=int, default=3)
    parser.add_argument("--modes", default="fast,basic,advanced")
    parser.add_argument("--max-results", type=int, default=20)
    parser.add_argument("--max-chars-total", type=int, default=50000)
    parser.add_argument("--client-model", default="gemini-3.8-flash")
    parser.add_argument("--exclude-domains", default="facebook.com")
    parser.add_argument("--out-dir", default=str(ROOT / "eval/websearch_202611/parallel"))
    parser.add_argument("--jsonl-dir", default=str(ROOT / "eval/websearch_202611/parallel/runs"))
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()

    modes = [mode.strip() for mode in args.modes.split(",") if mode.strip()]
    ids = [int(part) for part in args.capture_ids.split(",") if part.strip()]
    excludes = [item.strip() for item in args.exclude_domains.split(",") if item.strip()]
    captures = load_captures(ids)
    if len(captures) != len(ids):
        missing = sorted(set(ids) - {capture["id"] for capture in captures})
        sys.exit(f"missing captures: {missing}")

    api_key = env_file().get("PARALLEL_API_KEY") or __import__("os").environ.get("PARALLEL_API_KEY")
    if not api_key and not args.dry_run:
        sys.exit("PARALLEL_API_KEY missing from .env or environment")

    out_dir = pathlib.Path(args.out_dir)
    jsonl_dir = pathlib.Path(args.jsonl_dir)
    jsonl_dir.mkdir(parents=True, exist_ok=True)

    for mode in modes:
        rows = []
        progress_path = jsonl_dir / f"{mode}-progress.json"
        print(f"\n=== mode {mode} ===")
        for capture in captures:
            cid = capture["id"]
            queries = queries_for(capture, args.queries_per_capture)
            objective = (
                "Find substantive, high-quality sources that help a curious reader explore "
                f"this capture: {capture.get('summary') or ''}"
            )
            row = {
                "capture_id": cid,
                "mode": mode,
                "objective": objective,
                "queries": queries,
                "max_results": args.max_results,
                "max_chars_total": args.max_chars_total,
                "client_model": args.client_model,
            }
            started = time.monotonic()
            if args.dry_run:
                row["error"] = "dry run"
            else:
                try:
                    row["response"] = parallel_search(
                        api_key,
                        objective,
                        queries,
                        mode,
                        args.max_results,
                        args.max_chars_total,
                        args.client_model,
                        excludes,
                    )
                except urllib.error.HTTPError as error:
                    row["error"] = f"HTTP {error.code}: {error.read().decode()[:1000]}"
                except Exception as error:
                    row["error"] = str(error)
                time.sleep(0.2)
            row["response_time"] = round(time.monotonic() - started, 3)
            rows.append(row)
            results = (row.get("response") or {}).get("results") or []
            print(f"{cid}: {len(results)} results" + (" ERROR" if row.get("error") else ""))
            write_capture_sheet(out_dir / f"capture-{cid}" / f"{mode}.md", capture, mode, row)
            write_progress(
                progress_path,
                {
                    "mode": mode,
                    "completed": len(rows),
                    "total": len(captures),
                    "last_capture_id": cid,
                    "errors": sum(1 for item in rows if item.get("error")),
                    "done": len(rows) == len(captures),
                },
            )

        raw = jsonl_dir / f"{mode}.jsonl"
        raw.write_text("\n".join(json.dumps(row, ensure_ascii=False) for row in rows) + "\n")
        results = sum(len((row.get("response") or {}).get("results") or []) for row in rows)
        errors = sum(1 for row in rows if row.get("error"))
        latencies = [row["response_time"] for row in rows]
        print(
            f"{mode}: {len(rows)} requests, {results} results, {errors} errors, "
            f"median {sorted(latencies)[len(latencies)//2]:.2f}s"
        )
        write_progress(
            progress_path,
            {
                "mode": mode,
                "completed": len(rows),
                "total": len(captures),
                "results": results,
                "errors": errors,
                "median_response_time": sorted(latencies)[len(latencies) // 2],
                "done": True,
            },
        )

    print(f"\nwrote {out_dir} and {jsonl_dir}")


if __name__ == "__main__":
    main()
