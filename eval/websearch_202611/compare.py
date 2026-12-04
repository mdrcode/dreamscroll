#!/usr/bin/env python3
"""Compare two run directories and write a Markdown review set.

No verdicts and no hardcoded captures: the output is a neutral diff of the five
cards plus synthesis and warnings, with a blank reviewer-notes section.
"""

import argparse
import json
import pathlib
import re
import urllib.parse


def normalize(url):
    parsed = urllib.parse.urlparse(url)
    host = parsed.netloc.lower().removeprefix("www.")
    path = parsed.path.rstrip("/") or "/"
    return host + path


def load_capture(run_dir, capture_id):
    path = run_dir / f"capture-{capture_id}.json"
    return json.loads(path.read_text()) if path.exists() else None


def load_manifest(run_dir):
    path = run_dir / "manifest.json"
    return json.loads(path.read_text()) if path.exists() else {}


def clean(text, limit=500):
    text = re.sub(r"\s+", " ", str(text or "")).strip()
    return text if len(text) <= limit else text[: limit - 1].rstrip() + "…"


def card_line(card):
    domain = urllib.parse.urlparse(card["url"]).netloc.removeprefix("www.")
    why = clean(card.get("why_this"), 220)
    return f"- [{clean(card['title'], 110)}]({card['url']}) — `{domain}` — {why}"


def stack(cards):
    return "\n".join(card_line(card) for card in cards) if cards else "_None._"


def capture_ids(run_dir):
    ids = []
    for path in run_dir.glob("capture-*.json"):
        try:
            ids.append(int(path.stem.split("-")[1]))
        except (IndexError, ValueError):
            continue
    return sorted(ids)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base", type=pathlib.Path)
    parser.add_argument("candidate", type=pathlib.Path)
    parser.add_argument("--out", type=pathlib.Path, default=pathlib.Path("review"))
    args = parser.parse_args()

    base_manifest = load_manifest(args.base)
    candidate_manifest = load_manifest(args.candidate)
    ids = sorted(set(capture_ids(args.base)) | set(capture_ids(args.candidate)))
    if not ids:
        parser.error("no capture-*.json files found")

    args.out.mkdir(parents=True, exist_ok=True)
    rows = []
    for capture_id in ids:
        base = load_capture(args.base, capture_id)
        candidate = load_capture(args.candidate, capture_id)
        base_cards = base.get("cards", []) if base else []
        candidate_cards = candidate.get("cards", []) if candidate else []
        base_map = {normalize(card["url"]): card for card in base_cards}
        candidate_map = {normalize(card["url"]): card for card in candidate_cards}
        added = [candidate_map[key] for key in candidate_map if key not in base_map]
        removed = [base_map[key] for key in base_map if key not in candidate_map]
        kept = [candidate_map[key] for key in candidate_map if key in base_map]
        rows.append((capture_id, len(added), len(removed), len(kept), base, candidate))

        lines = [
            f"# Capture {capture_id}",
            "",
            f"**Base:** `{args.base}`",
            "",
            f"**Candidate:** `{args.candidate}`",
            "",
        ]
        if base:
            lines += [f"**Base synthesis:** {clean(base.get('synthesis'), 700)}", ""]
        if candidate:
            lines += [f"**Candidate synthesis:** {clean(candidate.get('synthesis'), 700)}", ""]
        for label, result in (("Base", base), ("Candidate", candidate)):
            warnings = (result or {}).get("warnings") or []
            if warnings:
                lines += [f"**{label} warnings:**", ""]
                lines += [f"- {clean(warning)}" for warning in warnings]
                lines += [""]
        lines += ["## Added in candidate", "", stack(added), ""]
        lines += ["## Removed from base", "", stack(removed), ""]
        lines += ["## Kept", "", stack(kept), ""]
        lines += ["## Base stack", "", stack(base_cards), ""]
        lines += ["## Candidate stack", "", stack(candidate_cards), ""]
        lines += ["## Reviewer notes", "", "_Manual._", ""]
        (args.out / f"capture-{capture_id}.md").write_text("\n".join(lines))

    index = [
        "# Discovery synthesis comparison",
        "",
        f"- **Base:** `{args.base}`",
        f"- **Candidate:** `{args.candidate}`",
        f"- **Base prompt:** `{base_manifest.get('prompt', {}).get('path', '?')}` "
        f"`{base_manifest.get('prompt', {}).get('sha256', '?')[:12]}`",
        f"- **Candidate prompt:** `{candidate_manifest.get('prompt', {}).get('path', '?')}` "
        f"`{candidate_manifest.get('prompt', {}).get('sha256', '?')[:12]}`",
        "",
        "| capture | added | removed | kept |",
        "| ---: | ---: | ---: | ---: |",
    ]
    index += [
        f"| [{capture_id}](capture-{capture_id}.md) | {added} | {removed} | {kept} |"
        for capture_id, added, removed, kept, _, _ in rows
    ]
    (args.out / "index.md").write_text("\n".join(index) + "\n")
    print(f"wrote {len(rows)} comparison pages + index to {args.out}")


if __name__ == "__main__":
    main()
