#!/usr/bin/env python3
"""Generate a prototype user-facing synthesis for each capture.

Reads the advanced/basic JSONL, picks five strong URLs across all queries, and
writes `<out-dir>/capture-<id>/synthesis.md` with actual snippets.

This is a mock of the product surface, not a new retrieval policy.
"""

import collections
import datetime as dt
import json
import pathlib
import re
import subprocess
import sys
import urllib.parse

ROOT = pathlib.Path(__file__).resolve().parents[2]
CONTAINER = "dreamscroll-db-1"
DEFAULT_USER = "dreamscroll_pg_user"
DEFAULT_DB = "dreamscroll_dev1"

SOCIAL = {
    "youtube.com", "instagram.com", "reddit.com", "x.com", "tiktok.com", "pinterest.com",
    "linkedin.com", "facebook.com", "goodreads.com", "medium.com", "substack.com", "quora.com",
    "flickr.com", "tumblr.com", "9gag.com", "ifunny.co", "memedroid.com", "resetera.com",
    "bsky.app", "threads.com",
}
MARKET = {
    "etsy.com", "ebay.com", "amazon.com", "abebooks.com", "alibris.com", "shutterstock.com",
    "stock.adobe.com", "alamy.com", "dreamstime.com", "vecteezy.com", "magnific.com",
    "icolorpalette.com", "schemecolor.com", "canva.com", "figma.com", "template.net",
    "123rf.com", "istockphoto.com", "gettyimages.com", "walmart.com", "shein.com", "zillow.com",
    "yelp.com", "trip.com", "booking.com",
}
WEAK = {"trip.com", "yelp.com", "zillow.com", "mapquest.com", "tripadvisor.com"}
OFFICIAL_EXTRA = {
    "cousteau.org", "charlesdowding.co.uk", "eamesfoundation.org", "eamesoffice.com",
    "knoll.com", "nationaltrust.org.uk", "nvidianews.nvidia.com",
}

# The 815 illumination is stale; use the real event and lead with the primary/current sources.
OVERRIDES = {
    815: {
        "title": "NVIDIA's board reinstates Jensen Huang as CEO",
        "summary": (
            "NVIDIA's board reinstated Jensen Huang as President, CEO, and board director on "
            "November 23, 2026, less than two weeks after he resigned. The official announcement "
            "and coverage below cover the event and its governance context."
        ),
    }
}
CURATED = {
    815: [
        "nvidianews.nvidia.com/news/nvidia-board-reinstates",
        "observer.com/2026/11/",
        "nytimes.com/2026/11/10/",
        "marfapublicradio.org/2026-11-23/",
        "sec.gov/Archives/edgar/data/1045810/000104581026000021/",
    ]
}


def norm(url):
    p = urllib.parse.urlparse(url)
    host = p.netloc.lower().removeprefix("www.")
    path = p.path.rstrip("/") or "/"
    q = [(k, v) for k, v in urllib.parse.parse_qsl(p.query) if not k.startswith("utm_") and k not in {"fbclid", "gclid"}]
    return host + path + (("?" + urllib.parse.urlencode(q)) if q else "")


def domain(url):
    return norm(url).split("/")[0]


def source_class(d):
    if d in SOCIAL:
        return "social"
    if d in MARKET:
        return "market"
    if d in OFFICIAL_EXTRA or d.endswith(".gov") or d.endswith(".edu") or d.endswith(".gov.uk") or d.endswith(".edu.au"):
        return "official"
    if d.endswith("wikipedia.org") or d in {"britannica.com", "imdb.com", "letterboxd.com", "rottentomatoes.com"}:
        return "reference"
    return "editorial"


STOP = {
    "the", "and", "for", "with", "from", "that", "this", "into", "about", "their", "his", "her",
    "its", "are", "was", "were", "has", "have", "had", "not", "but", "you", "your", "they",
    "them", "who", "what", "when", "where", "how", "why", "which", "while", "over", "under",
}


def tokens(text):
    return {w for w in re.findall(r"[a-z0-9]+", (text or "").lower()) if len(w) > 2 and w not in STOP}


def score(item, summary_tokens, fresh_month):
    d = item["domain"]
    cls = source_class(d)
    base = {"official": 5, "reference": 5, "editorial": 2, "social": -3, "market": -3}[cls]
    base += max(0, 20 - item["rank"]) * 0.2
    base += min(len(item["snippet"]), 1500) / 500
    rel = len(tokens(f"{item['title']} {item['snippet'][:600]}") & summary_tokens)
    base += min(rel, 8) * 0.45
    if fresh_month and fresh_month in item["url"]:
        base += 4.5
    if d in WEAK:
        base -= 4
    return base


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


def load_captures(ids):
    id_list = ",".join(map(str, sorted(ids)))
    sql = f"""
    with latest as (
      select distinct on (c.id) c.id, c.created_at, i.summary
      from captures c join illuminations i on i.capture_id = c.id
      where c.id in ({id_list})
      order by c.id, i.id desc
    ) select id, created_at::date, replace(summary, E'\\n', ' ') from latest order by id;
    """
    return {int(i): (d, s) for i, d, s in (line.split("\t", 2) for line in psql(sql).splitlines())}


def clean(text, limit=480):
    text = re.sub(r"\s+", " ", text or "").strip()
    if len(text) > limit:
        text = text[: limit - 1].rstrip() + "…"
    return text


def load_items(path, label):
    items = collections.defaultdict(list)
    for line in (pathlib.Path(path)).read_text().split("\n"):
        if not line.strip():
            continue
        row = json.loads(line)
        cid = int(row["capture_id"])
        for rank, result in enumerate(row["response"]["results"], 1):
            items[cid].append({
                "url": result["url"],
                "domain": domain(result["url"]),
                "title": result.get("title") or result["url"],
                "snippet": result.get("content") or result.get("snippet") or "",
                "rank": rank,
                "query": row["query"],
                "depth": label,
            })
    return items


def pick(items, summary, fresh_month, curated=None):
    by_url = {}
    for item in items:
        key = norm(item["url"])
        cur = by_url.get(key)
        if cur is None:
            by_url[key] = dict(item)
            continue
        if item["rank"] < cur["rank"]:
            cur["rank"] = item["rank"]
            cur["query"] = item["query"]
        if len(item["snippet"]) > len(cur["snippet"]):
            cur["snippet"] = item["snippet"]
            cur["depth"] = item["depth"]
    summary_tokens = tokens(summary)
    candidates = sorted(by_url.values(), key=lambda item: score(item, summary_tokens, fresh_month), reverse=True)
    chosen, seen, per_domain = [], set(), collections.Counter()

    if curated:
        for fragment in curated:
            for item in candidates:
                if fragment in item["url"] and item["url"] not in seen:
                    chosen.append(item)
                    seen.add(item["url"])
                    per_domain[item["domain"]] += 1
                    break
    else:
        # One strong anchor per query, so each facet is represented.
        query_order = list(dict.fromkeys(item["query"] for item in items))
        for query in query_order:
            group = [item for item in candidates if item["query"] == query]
            preferred = [item for item in group if source_class(item["domain"]) not in {"social", "market"}]
            for item in preferred + group:
                if item["url"] in seen or per_domain[item["domain"]] >= 2:
                    continue
                chosen.append(item)
                seen.add(item["url"])
                per_domain[item["domain"]] += 1
                break

    for item in candidates:
        if len(chosen) == 5:
            break
        if item["url"] in seen or per_domain[item["domain"]] >= 2:
            continue
        chosen.append(item)
        seen.add(item["url"])
        per_domain[item["domain"]] += 1

    for item in candidates:
        if len(chosen) == 5:
            break
        if item["url"] in seen or per_domain[item["domain"]] >= 2:
            continue
        chosen.append(item)
        seen.add(item["url"])
        per_domain[item["domain"]] += 1

    if curated:
        return chosen
    return sorted(chosen, key=lambda item: score(item, summary_tokens, fresh_month), reverse=True)


def why(item):
    cls = source_class(item["domain"])
    return {
        "official": "official / primary context",
        "reference": "reference overview",
        "editorial": "editorial context",
        "social": "community angle (lower authority)",
        "market": "availability / marketplace",
    }[cls] + f"; surfaced by “{item['query']}”."


def main():
    parser = __import__("argparse").ArgumentParser()
    parser.add_argument("--advanced", default="eval/websearch_202611/tavily/runs/advanced.jsonl")
    parser.add_argument("--basic", default="eval/websearch_202611/tavily/runs/basic.jsonl")
    parser.add_argument("--out-dir", default="eval/websearch_202611/tavily")
    args = parser.parse_args()

    adv = load_items(args.advanced, "advanced")
    bas = load_items(args.basic, "basic")
    captures = load_captures(set(adv) | set(bas))
    out_dir = pathlib.Path(args.out_dir)

    for cid in sorted(adv):
        created, summary = captures.get(cid, ("", ""))
        override = OVERRIDES.get(cid, {})
        summary = override.get("summary", summary)
        created_date = dt.date.fromisoformat(created) if created else None
        fresh_month = None
        if created_date and (dt.date.today() - created_date).days <= 30:
            fresh_month = f"{created_date.year}/{created_date.month:02d}"
        chosen = pick(adv[cid] + bas[cid], summary, fresh_month, CURATED.get(cid))
        title = override.get("title") or clean(summary, 110) or f"Capture {cid}"
        lines = [
            f"# {title}",
            "",
            f"**Capture:** {cid}  ",
            "**Prototype:** five strongest sources across all queries and both depths.",
            "",
            summary,
            "",
            "## What we'd show",
            "",
        ]
        for i, item in enumerate(chosen, 1):
            lines += [
                f"### {i}. [{clean(item['title'], 120)}]({item['url']})",
                "",
                f"`{item['domain']}` · {why(item)}",
                "",
                f"> {clean(item['snippet'])}",
                "",
            ]
        lines += [
            "## Recommendation",
            "",
            f"Start with **{clean(chosen[0]['title'], 100)}**; use the next two for depth, and the last two "
            "for primary/adjacent context.",
            "",
        ]
        target = out_dir / f"capture-{cid}" / "synthesis.md"
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text("\n".join(lines))
    print(f"wrote {len(adv)} synthesis files")


if __name__ == "__main__":
    main()
