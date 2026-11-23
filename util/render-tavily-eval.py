#!/usr/bin/env python3
"""Render a Tavily eval JSONL as one Markdown sheet per capture.

Reads one or more JSONL files written by `util/eval-tavily-search.py`, joins
each capture to its latest illumination in the local dev DB, and writes:

    eval/tavily/capture-<id>.md
    eval/tavily/index.md

Generated files contain local capture content. Keep them local.
"""

import argparse
import collections
import json
import os
import pathlib
import re
import subprocess
import sys
import urllib.parse

ROOT = pathlib.Path(__file__).resolve().parent.parent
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


def load_captures(ids):
    id_list = ",".join(str(int(i)) for i in sorted(ids))
    sql = f"""
    with latest as (
      select distinct on (c.id)
        c.id, c.created_at, i.summary, i.details, i.suggested_searches
      from captures c
      join illuminations i on i.capture_id = c.id
      where c.id in ({id_list})
      order by c.id, i.id desc
    )
    select json_agg(x) from (
      select * from latest order by id
    ) x;
    """
    return json.loads(psql(sql) or "[]")


def domain(url):
    try:
        return urllib.parse.urlparse(url).netloc.removeprefix("www.")
    except Exception:
        return ""


def cell(value, limit=None):
    text = re.sub(r"\s+", " ", str(value or "")).strip()
    if limit and len(text) > limit:
        text = text[: limit - 1].rstrip() + "…"
    return text.replace("|", "\\|")


def link(title, url):
    title = cell(title or url, 100)
    return f"[{title}]({url})"


def capture_file(capture, rows):
    sources = sorted({row.get("_source") for row in rows if row.get("_source")})
    lines = [
        f"# Capture {capture['id']}",
        "",
        f"**Created:** {capture.get('created_at') or '?'}  ",
        f"**Queries:** {len(rows)}  ",
        f"**Source:** {', '.join(f'`{source}`' for source in sources)}",
        "",
    ]
    excluded = sorted({d for row in rows for d in row.get("exclude_domains", [])})
    if excluded:
        lines += [f"**Excluded domains:** {', '.join(f'`{d}`' for d in excluded)}", ""]
    lines += [
        "## Illumination",
        "",
        "### Summary",
        "",
        capture.get("summary") or "_(none)_",
        "",
        "### Details",
        "",
        capture.get("details") or "_(none)_",
        "",
        "### Suggested searches",
        "",
    ]
    ran = {row["query"] for row in rows}
    suggested = capture.get("suggested_searches") or []
    if suggested:
        for query in suggested:
            lines.append(f"- `{query}` — {'run' if query in ran else 'not run'}")
    else:
        lines.append("_(none)_")
    lines += [
        "",
        "## Queries",
        "",
        "Rate each result `1`–`5` for this capture: `1` = irrelevant, `3` = plausible, "
        "`5` = I would save it. Add `S` to save, `D` to dismiss, `?` if unsure.",
        "",
    ]

    for i, row in enumerate(rows, 1):
        lines += [f"### {i}. `{row['query']}`", ""]
        data = row.get("response") or {}
        if row.get("error"):
            lines += [f"_Error: {row['error']}_", ""]
            continue
        seconds = data.get("response_time")
        if seconds:
            lines += [f"**Response time:** {seconds:.2f} s", ""]
        results = data.get("results") or []
        if not results:
            lines += ["_No results._", ""]
            continue
        lines += [
            "| # | Title | Domain | Score | Snippet | Rating |",
            "| ---: | --- | --- | ---: | --- | --- |",
        ]
        for n, result in enumerate(results, 1):
            url = result.get("url") or ""
            lines.append(
                f"| {n} | {link(result.get('title'), url)} | `{domain(url)}` | "
                f"{result.get('score', 0):.2f} | "
                f"{cell(result.get('content') or result.get('snippet'), 320)} |  |"
            )
        lines += ["", "**Verdict:** keep / mixed / bad — notes:", ""]

    return "\n".join(lines).rstrip() + "\n"


def index_file(captures, rows_by_capture, findings_link):
    sources = sorted(
        {
            row.get("_source")
            for rows in rows_by_capture.values()
            for row in rows
            if row.get("_source")
        }
    )
    excluded = sorted(
        {
            d
            for rows in rows_by_capture.values()
            for row in rows
            for d in row.get("exclude_domains", [])
        }
    )
    lines = [
        "# Tavily eval — per-capture sheets",
        "",
        "One file per capture. Every query run for that capture is in the same file.",
        "",
    ]
    if excluded:
        lines += [f"**Excluded domains:** {', '.join(f'`{d}`' for d in excluded)}", ""]
    lines += [
        "## How to read",
        "",
        "- Open a capture file; the illumination is at the top, then each query and its results.",
        "- Rate each result `1`–`5`; add `S` (save), `D` (dismiss), `?` (unsure).",
        "- Write a verdict after each query. The goal is your judgement, not a benchmark.",
        "",
        f"Findings: [`plan/eval/tavily-quality-20261121.md`]({findings_link}).",
        "",
        "## Captures",
        "",
        "| capture | created | queries | summary | file |",
        "| ---: | --- | ---: | --- | --- |",
    ]
    for capture in captures:
        cid = capture["id"]
        rows = rows_by_capture.get(cid, [])
        summary = cell(capture.get("summary"), 120)
        lines.append(
            f"| {cid} | {str(capture.get('created_at') or '?')[:10]} | {len(rows)} | "
            f"{summary} | [open](capture-{cid}.md) |"
        )
    lines += ["", "Generated from " + ", ".join(f"`{source}`" for source in sources) + ".", ""]
    return "\n".join(lines).rstrip() + "\n"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--jsonl",
        required=True,
        nargs="+",
        help="one or more JSONL files written by eval-tavily-search.py",
    )
    parser.add_argument("--out-dir", default="eval/tavily")
    parser.add_argument(
        "--exclude-captures",
        default="",
        help="comma-separated capture ids to omit from the rendered eval set",
    )
    args = parser.parse_args()

    excluded_captures = {
        int(part) for part in args.exclude_captures.split(",") if part.strip()
    }
    sources = [pathlib.Path(path) for path in args.jsonl]
    rows = []
    for source in sources:
        for line in source.read_text().split("\n"):
            if line.strip():
                row = json.loads(line)
                if int(row["capture_id"]) in excluded_captures:
                    continue
                row["_source"] = str(source)
                rows.append(row)
    if not rows:
        sys.exit("no rows in " + ", ".join(str(source) for source in sources))

    rows_by_capture = collections.defaultdict(list)
    for row in rows:
        rows_by_capture[int(row["capture_id"])].append(row)

    captures = {capture["id"]: capture for capture in load_captures(rows_by_capture)}
    ordered = sorted(
        (
            captures.get(cid, {"id": cid, "summary": "", "details": "", "created_at": ""})
            for cid in rows_by_capture
        ),
        key=lambda capture: (str(capture.get("created_at") or ""), capture["id"]),
        reverse=True,
    )

    out_dir = pathlib.Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    expected = {f"capture-{capture['id']}.md" for capture in ordered}
    for stale in out_dir.glob("capture-*.md"):
        if stale.name not in expected:
            stale.unlink()

    findings_link = pathlib.Path(
        os.path.relpath(ROOT / "plan/eval/tavily-quality-20261121.md", out_dir)
    ).as_posix()
    for capture in ordered:
        cid = capture["id"]
        path = out_dir / f"capture-{cid}.md"
        path.write_text(capture_file(capture, rows_by_capture[cid]))
    (out_dir / "index.md").write_text(index_file(ordered, rows_by_capture, findings_link))
    print(f"wrote {len(ordered)} capture sheets and index.md to {out_dir}")


if __name__ == "__main__":
    main()
