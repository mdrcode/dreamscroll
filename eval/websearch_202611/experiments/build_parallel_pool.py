#!/usr/bin/env python3
"""Build frozen candidate pools from Parallel Search JSONL for synthesis."""

import collections
import json
import pathlib
import sys

ROOT = pathlib.Path("/Users/mdr/code/dreamscroll")
EXP = ROOT / "eval/websearch_202611/experiments"
RUNS = ROOT / "eval/websearch_202611/parallel/runs"
sys.path.insert(0, str(EXP))
import build_candidate_pool as tavily_builder


def load(mode):
    path = RUNS / f"{mode}.jsonl"
    text = path.read_text()
    decoder = json.JSONDecoder()
    index = 0
    rows = []
    while index < len(text):
        while index < len(text) and text[index] in " \t\r\n":
            index += 1
        if index >= len(text):
            break
        row, index = decoder.raw_decode(text, index)
        rows.append(row)

    by_capture = collections.defaultdict(list)
    for row in rows:
        cid = int(row["capture_id"])
        for rank, result in enumerate((row.get("response") or {}).get("results") or [], 1):
            excerpts = result.get("excerpts") or []
            snippet = "\n\n".join(str(part) for part in excerpts if part)
            by_capture[cid].append(
                {
                    "url": result["url"],
                    "title": result.get("title") or result["url"],
                    "domain": tavily_builder.norm(result["url"]).split("/")[0],
                    "snippet": snippet[:4000],
                    "best_rank": rank,
                    "query": f"parallel:{mode}",
                }
            )
    return by_capture


def main():
    for mode in ["fast", "basic", "advanced"]:
        by_capture = load(mode)
        meta = tavily_builder.captures(set(by_capture))
        out_dir = EXP / f"inputs-parallel-{mode}"
        out_dir.mkdir(exist_ok=True)
        for cid in sorted(meta):
            candidates = []
            seen = set()
            for item in by_capture.get(cid, []):
                key = tavily_builder.norm(item["url"])
                if key in seen:
                    continue
                seen.add(key)
                candidates.append(item)
            candidates.sort(key=lambda item: (item["best_rank"], item["domain"]))
            (out_dir / f"capture-{cid}.json").write_text(
                json.dumps({"capture": meta[cid], "candidates": candidates}, indent=2)
            )
        print(f"{mode}: wrote {len(meta)} pools to {out_dir}")


if __name__ == "__main__":
    main()
