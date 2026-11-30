#!/usr/bin/env python3
"""Run one synthesis prompt over one frozen candidate pool.

One model call per capture. The run directory gets a manifest with the prompt/pool
hashes, git commit, model, and valid/invalid/failed captures.
"""

import argparse
import concurrent.futures
import hashlib
import json
import pathlib
import subprocess
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
DEFAULT_PROMPT = ROOT / "prompts/discovery_synthesis_v4.md"
DEFAULT_MODEL = "gemini-3.8-flash"
DEFAULT_PROJECT = "mdrcode"
DEFAULT_LOCATION = "global"


def sha256_file(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def display_path(path):
    try:
        return str(path.resolve().relative_to(ROOT))
    except ValueError:
        return str(path)


def sha256_pool(pool):
    digest = hashlib.sha256()
    for path in sorted(pool.glob("capture-*.json")):
        digest.update(path.name.encode())
        digest.update(path.read_bytes())
    return digest.hexdigest()


def git_commit():
    try:
        return subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True, stderr=subprocess.DEVNULL
        ).strip()
    except (OSError, subprocess.CalledProcessError):
        return None


def clean_snippet(text):
    return (
        text.replace("\u00ad", "")
        .replace("\u200b", "")
        .replace("\u200c", "")
        .replace("\u200d", "")
        .replace("\ufeff", "")
    )


def prepare_payload(payload):
    capture = payload.get("capture", {})
    if "id" in capture:
        capture["capture_id"] = capture.pop("id")
    for index, candidate in enumerate(payload["candidates"], 1):
        candidate.pop("id", None)
        candidate["link_id"] = index
        candidate["snippet"] = clean_snippet(candidate["snippet"])
    return payload


def canonicalize_cards(result, payload):
    by_id = {candidate["link_id"]: candidate for candidate in payload["candidates"]}
    for card in result.get("cards", []):
        candidate = by_id.get(card.get("link_id"))
        if candidate:
            card["url"] = candidate["url"]
            card["title"] = candidate["title"]
            card["snippet"] = candidate["snippet"][:400]
    return result


def validate(result, pool, expected_cards):
    errors = []
    cards = result.get("cards")
    if not isinstance(cards, list) or len(cards) != expected_cards:
        got = len(cards) if isinstance(cards, list) else type(cards)
        return [f"expected {expected_cards} cards, got {got}"]
    by_id = {candidate["link_id"]: candidate for candidate in pool["candidates"]}
    domains = []
    paywalled = []
    for index, card in enumerate(cards, 1):
        candidate = by_id.get(card.get("link_id"))
        if candidate is None:
            errors.append(f"card {index}: link_id not in pool: {card.get('link_id')}")
            continue
        domains.append(candidate["domain"])
        if card.get("paywalled"):
            paywalled.append(index)
    if len(set(domains)) != len(domains):
        errors.append(f"duplicate domains: {domains}")
    if len(paywalled) > 1:
        errors.append(f"multiple paywalled cards: {paywalled}")
    if paywalled and paywalled[0] == 1:
        errors.append("first card is paywalled")
    return errors


def strip_fences(text):
    text = text.strip()
    if text.startswith("```"):
        text = text.split("\n", 1)[1] if "\n" in text else ""
        if text.rstrip().endswith("```"):
            text = text.rstrip()[:-3]
    return text.strip()


def parse_json(text):
    text = strip_fences(text)
    start = text.find("{")
    end = text.rfind("}")
    if start != -1 and end > start:
        text = text[start : end + 1]
    return json.loads(text)


def access_token():
    return subprocess.check_output(
        ["gcloud", "auth", "application-default", "print-access-token"], text=True
    ).strip()


def call_model(text, args, token):
    url = (
        f"https://aiplatform.googleapis.com/v1beta1/projects/{args.project}"
        f"/locations/{args.location}/interactions"
    )
    body = json.dumps(
        {
            "model": args.model,
            "input": [{"type": "user_input", "content": [{"type": "text", "text": text}]}],
            "store": False,
            "generation_config": {
                "max_output_tokens": args.max_output_tokens,
                "temperature": args.temperature,
            },
        }
    ).encode()
    for attempt in range(1, 6):
        request = urllib.request.Request(
            url,
            data=body,
            headers={"Authorization": f"Bearer {token}", "Content-Type": "application/json"},
            method="POST",
        )
        try:
            with urllib.request.urlopen(request, timeout=240) as response:
                raw = json.loads(response.read())
            break
        except urllib.error.HTTPError as error:
            if error.code not in {429, 500, 502, 503, 504} or attempt == 5:
                raise
        except (urllib.error.URLError, TimeoutError, ConnectionError):
            if attempt == 5:
                raise
        time.sleep(2**attempt)
    else:
        raise RuntimeError("model request failed")

    for step in reversed(raw.get("steps") or []):
        if step.get("type") == "model_output":
            output = "".join(
                part.get("text", "")
                for part in step.get("content", [])
                if part.get("type") == "text"
            )
            if output:
                return output
    raise RuntimeError(f"no model output: {json.dumps(raw)[:1000]}")


def run_one(input_path, prompt, out_dir, args, token):
    payload = prepare_payload(json.loads(input_path.read_text()))
    text = prompt + "\n\n## Input\n\n" + json.dumps(payload, ensure_ascii=False, indent=2)
    raw = call_model(text, args, token)
    try:
        result = parse_json(raw)
    except json.JSONDecodeError as error:
        (out_dir / f"{input_path.stem}.raw.txt").write_text(raw)
        return input_path.stem, None, [f"invalid JSON: {error}"]
    result = canonicalize_cards(result, payload)
    errors = validate(result, payload, args.cards)
    if errors:
        (out_dir / f"{input_path.stem}.raw.txt").write_text(raw)
        return input_path.stem, None, errors
    (out_dir / input_path.name).write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n")
    return input_path.stem, result, []


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prompt", type=pathlib.Path, default=DEFAULT_PROMPT)
    parser.add_argument("--pool", type=pathlib.Path, required=True)
    parser.add_argument("--out", type=pathlib.Path, required=True)
    parser.add_argument("--model", default=DEFAULT_MODEL)
    parser.add_argument("--project", default=DEFAULT_PROJECT)
    parser.add_argument("--location", default=DEFAULT_LOCATION)
    parser.add_argument("--temperature", type=float, default=0.0)
    parser.add_argument("--max-output-tokens", type=int, default=32768)
    parser.add_argument("--cards", type=int, default=5)
    parser.add_argument("--concurrency", type=int, default=4)
    parser.add_argument("--capture-ids", default="", help="comma-separated ids; default all")
    parser.add_argument("--dry-run", action="store_true", help="write the manifest without calling the model")
    args = parser.parse_args()

    prompt = args.prompt.read_text()
    inputs = sorted(args.pool.glob("capture-*.json"), key=lambda p: int(p.stem.split("-")[1]))
    if args.capture_ids.strip():
        ids = {int(part) for part in args.capture_ids.split(",") if part.strip()}
        inputs = [path for path in inputs if int(path.stem.split("-")[1]) in ids]
    if not inputs:
        parser.error(f"no capture-*.json files in {args.pool}")

    args.out.mkdir(parents=True, exist_ok=True)
    manifest = {
        "schema": 1,
        "created_at": datetime.now(timezone.utc).isoformat(),
        "git_commit": git_commit(),
        "prompt": {"path": display_path(args.prompt), "sha256": sha256_file(args.prompt)},
        "pool": {"path": display_path(args.pool), "sha256": sha256_pool(args.pool)},
        "model": args.model,
        "temperature": args.temperature,
        "max_output_tokens": args.max_output_tokens,
        "cards_per_capture": args.cards,
        "input_cleanup": ["soft-hyphen", "zero-width"],
        "link_ids": "1-based per capture",
        "samples_per_capture": 1,
        "captures": {
            "requested": [int(path.stem.split("-")[1]) for path in inputs],
            "valid": [],
            "invalid": {},
            "failed": {},
        },
    }
    if args.dry_run:
        (args.out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
        print(f"dry run: {len(inputs)} captures -> {args.out}")
        return

    token = access_token()
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.concurrency) as executor:
        futures = {
            executor.submit(run_one, path, prompt, args.out, args, token): path for path in inputs
        }
        for future in concurrent.futures.as_completed(futures):
            path = futures[future]
            capture_id = int(path.stem.split("-")[1])
            try:
                stem, result, errors = future.result()
                if errors:
                    manifest["captures"]["invalid"][stem] = errors
                    print(f"{stem}: INVALID: {'; '.join(errors)}", flush=True)
                else:
                    manifest["captures"]["valid"].append(capture_id)
                    print(f"{stem}: {len(result.get('cards', []))} cards", flush=True)
            except Exception as error:
                manifest["captures"]["failed"][path.stem] = str(error)
                print(f"{path.stem}: FAILED: {error}", flush=True)

    (args.out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(
        f"{len(manifest['captures']['valid'])}/{len(inputs)} valid, "
        f"{len(manifest['captures']['invalid'])} invalid, "
        f"{len(manifest['captures']['failed'])} failed"
    )
    if manifest["captures"]["invalid"] or manifest["captures"]["failed"]:
        sys.exit(1)


if __name__ == "__main__":
    main()
