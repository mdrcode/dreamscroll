#!/usr/bin/env python3
"""Run a synthesis prompt over frozen candidate pools.

This is the experiment harness behind `runs/prompt-vN/`. It sends each prompt
plus its capture pool to Gemini, parses the JSON response, and writes one result
file per capture. Validation failures are reported but do not stop the run.
"""

import argparse
import concurrent.futures
import json
import pathlib
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[3]
EXP = ROOT / "eval/websearch_202611/experiments"
ENDPOINT = "https://aiplatform.googleapis.com/v1beta1/projects/mdrcode/locations/global/interactions"
MODEL = "gemini-3.8-flash"


def access_token():
    return subprocess.check_output(
        ["gcloud", "auth", "application-default", "print-access-token"], text=True
    ).strip()


def normalize(url):
    parsed = urllib.parse.urlparse(url)
    host = parsed.netloc.lower().removeprefix("www.")
    path = parsed.path.rstrip("/") or "/"
    return host + path


def strip_fences(text):
    text = text.strip()
    if text.startswith("```"):
        text = text.split("\n", 1)[1] if "\n" in text else ""
        if text.rstrip().endswith("```"):
            text = text.rstrip()[:-3]
    return text.strip()


def validate(result, pool):
    errors = []
    cards = result.get("cards")
    if not isinstance(cards, list) or len(cards) != 5:
        errors.append(f"expected 5 cards, got {len(cards) if isinstance(cards, list) else type(cards)}")
        return errors
    by_url = {candidate["url"]: candidate for candidate in pool["candidates"]}
    domains = []
    paywalled = []
    for index, card in enumerate(cards, 1):
        url = card.get("url")
        candidate = by_url.get(url)
        if candidate is None:
            errors.append(f"card {index}: URL not in pool: {url}")
            continue
        domains.append(candidate["domain"])
        snippet = card.get("snippet", "")
        if snippet not in candidate["snippet"]:
            errors.append(f"card {index}: snippet is not verbatim")
        if card.get("paywalled"):
            paywalled.append(index)
    if len(set(domains)) != len(domains):
        errors.append(f"duplicate domains: {domains}")
    if len(paywalled) > 1:
        errors.append(f"multiple paywalled cards: {paywalled}")
    if paywalled and paywalled[0] == 1:
        errors.append("first card is paywalled")
    return errors


def run_one(prompt, input_path, out_dir, token, max_output_tokens, temperature):
    payload = json.loads(input_path.read_text())
    text = prompt + "\n\n## Input\n\n" + json.dumps(payload, ensure_ascii=False, indent=2)
    body = {
        "model": MODEL,
        "input": [{"type": "user_input", "content": [{"type": "text", "text": text}]}],
        "store": False,
        "generation_config": {
            "max_output_tokens": max_output_tokens,
            "temperature": temperature,
        },
    }
    request_body = json.dumps(body).encode()
    last_error = None
    for attempt in range(1, 6):
        request = urllib.request.Request(
            ENDPOINT,
            data=request_body,
            headers={"Authorization": f"Bearer {token}", "Content-Type": "application/json"},
            method="POST",
        )
        try:
            with urllib.request.urlopen(request, timeout=240) as response:
                raw = json.loads(response.read())
        except urllib.error.HTTPError as error:
            last_error = error
            if error.code not in {429, 500, 502, 503, 504} or attempt == 5:
                raise
            time.sleep(2**attempt)
            continue
        except Exception as error:
            last_error = error
            if attempt == 5:
                raise
            time.sleep(2**attempt)
            continue

        steps = raw.get("steps") or []
        text_out = None
        for step in reversed(steps):
            if step.get("type") == "model_output":
                text_out = "".join(
                    part.get("text", "")
                    for part in step.get("content", [])
                    if part.get("type") == "text"
                )
                break
        if not text_out:
            last_error = RuntimeError(f"no model output: {json.dumps(raw)[:1000]}")
            time.sleep(2**attempt)
            continue

        candidate = strip_fences(text_out)
        start = candidate.find("{")
        end = candidate.rfind("}")
        if start != -1 and end > start:
            candidate = candidate[start : end + 1]
        try:
            result = json.loads(candidate)
        except json.JSONDecodeError as error:
            last_error = error
            (out_dir / f"{input_path.stem}.raw.txt").write_text(text_out)
            time.sleep(2**attempt)
            continue

        errors = validate(result, payload)
        if errors and attempt < 5:
            last_error = RuntimeError("; ".join(errors))
            (out_dir / f"{input_path.stem}.raw.txt").write_text(text_out)
            time.sleep(2**attempt)
            continue
        break
    else:
        raise last_error

    errors = validate(result, payload)
    out_path = out_dir / input_path.name
    out_path.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n")
    return input_path.stem, errors, result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--prompt", required=True)
    parser.add_argument("--input-dir", default=str(EXP / "inputs"))
    parser.add_argument("--out-dir", required=True)
    parser.add_argument("--capture-ids", default="", help="comma-separated ids; default all")
    parser.add_argument("--concurrency", type=int, default=4)
    parser.add_argument("--max-output-tokens", type=int, default=8192)
    parser.add_argument("--temperature", type=float, default=0.0)
    args = parser.parse_args()

    prompt = pathlib.Path(args.prompt).read_text()
    input_dir = pathlib.Path(args.input_dir)
    out_dir = pathlib.Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    if args.capture_ids.strip():
        ids = {int(part) for part in args.capture_ids.split(",") if part.strip()}
        inputs = [input_dir / f"capture-{capture_id}.json" for capture_id in sorted(ids)]
    else:
        inputs = sorted(input_dir.glob("capture-*.json"), key=lambda path: int(path.stem.split("-")[1]))

    token = access_token()
    failures = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.concurrency) as executor:
        futures = {
            executor.submit(
                run_one,
                prompt,
                path,
                out_dir,
                token,
                args.max_output_tokens,
                args.temperature,
            ): path
            for path in inputs
        }
        for future in concurrent.futures.as_completed(futures):
            path = futures[future]
            try:
                capture_id, errors, result = future.result()
                print(f"{capture_id}: {len(result.get('cards', []))} cards", flush=True)
                if errors:
                    print(f"  INVALID: {'; '.join(errors)}", flush=True)
                    failures.append(capture_id)
            except Exception as error:
                print(f"{path.stem}: FAILED: {error}", flush=True)
                failures.append(path.stem)

    print(f"{len(inputs) - len(failures)}/{len(inputs)} valid")
    if failures:
        print("failures:", ", ".join(sorted(failures)))
        sys.exit(1)


if __name__ == "__main__":
    main()
