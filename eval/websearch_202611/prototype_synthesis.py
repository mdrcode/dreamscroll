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

# Second pass for captures called out in the human audit.
CURATED2 = {
    199: [
        "newyorker.com/culture/the-front-row/how-david-lynch-became-an-icon-of-cinema",
        "mike-odriscoll.com/post/in-heaven-everything-is-fine-the-films-of-david-lynch",
        "austinpolishfilm.com/apff-blog/2025/10/12/the-saragossa-manuscript",
        "letterboxd.com/film/the-saragossa-manuscript",
        "openculture.com/2013/09/david-lynch-on-his-favorite-directors",
    ],
    306: [
        "sites.udel.edu/britlitwiki/when-i-consider-how-my-light-is-spent",
        "en.wikipedia.org/wiki/When_I_Consider_How_My_Light_Is_Spent",
        "karenswallowprior.substack.com/p/john-milton-sonnet-on-his-blindness",
        "jstor.org/stable/4173762",
        "interestingliterature.com/2020/03/when-consider-light-spent-analysis-milton-sonnet-blindness",
    ],
    350: [
        "en.wikipedia.org/wiki/Bacardi_Building_(Havana)",
        "artdeco.org/cuba-deco",
        "modernmag.com/building-bacardi-architecture-art-identity",
        "getty.edu/cona/CONAFullSubject.aspx?subid=700073074",
        "loc.gov/pictures/item/2022687110",
    ],
    374: [
        "ravelry.com/projects/mary-jane-watson/paul-mccartneys-fair-isletroja",
        "themoderniststyle.com/mccartneys-fair-isle-sweater",
        "wrensilva.com/blogs/world-of-wrensilva/the-photography-of-linda-mccartney-part-two",
        "youtube.com/watch?v=X1N5Wu-BkJM",
        "lindamccartney.com/galleries-familylife",
    ],
    402: [
        "en.wikipedia.org/wiki/Pierre:_or,_The_Ambiguities",
        "johnpistelli.com/2017/06/18/herman-melville-pierre-or-the-ambiguities",
        "cscanada.net/index.php/css/article/download/7074/7611",
        "publishinghistory.com/evergreen-books-grove.html",
        "roykuhlman.com/grove-press/book-covers-1954",
    ],
    490: [
        "en.wikipedia.org/wiki/Richard_Zeckhauser",
        "hks.harvard.edu/publications/investing-unknown-and-unknowable",
        "europeanscuttlebutt.substack.com/p/sidecar-investing",
        "antoinebuteau.com/when-the-odds-cannot-be-calculated",
        "0to1stockmarket.com/p/investing-in-the-unknown-and-unknowable",
    ],
    498: [
        "en.wikipedia.org/wiki/Bateman%27s",
        "nationaltrust.org.uk/visit/sussex/batemans/history-of-batemans",
        "britishheritage.com/history/kipling-batemans-1902",
        "bbc.com/news/articles/c803yjpdl17o",
        "greatbritishlife.co.uk/magazines/sussex/24048031.batemans-sussex-garden-inspired-rudyard-kipling",
    ],
    743: [
        "youtube.com/watch?v=TmUBH7ZgMSk",
        "imslp.org/wiki/Nocturnes,_Op.15_(Chopin,_Fr%C3%A9d%C3%A9ric)",
        "pianostreet.com/chopin-sheet-music/nocturnes/nocturne-op-15-1-f-major.htm",
        "musescore.com/user/33306646/scores/7018516",
        "en.wikipedia.org/wiki/Nocturnes_(Chopin)",
    ],
    764: [
        "youtube.com/watch?v=eKWHMzHhmg4",
        "charlesdowding.co.uk/blogs/no-dig-resources/beginners-guide",
        "joegardener.com/podcast/no-dig-gardening-charles-dowding",
        "en.wikipedia.org/wiki/Charles_Dowding",
        "northerngardener.org/no-dig-gardening-with-charles-dowding",
    ],
    766: [
        "thestrangeloop.com/2015/ideology.html",
        "youtube.com/watch?v=XfPQIJZNMJc",
        "ibm.com/think/topics/vibe-coding",
        "cloud.google.com/discover/what-is-vibe-coding",
        "laws-of-software.com/laws/kernighan",
    ],
    768: [
        "cuny.manifoldapp.org/read/freud-surrealism",
        "artsy.net/article/artsy-editorial-famous-artists-dealt-insomnia",
        "tate.org.uk/art/artists/louise-bourgeois-2351/art-louise-bourgeois",
        "artic.edu/artworks/110507/in-the-sea",
        "theartstory.org/movement/surrealism",
    ],
    775: [
        "oac.cdlib.org/findaid/ark:/13030/c8t72rt0",
        "sflib1.sfpl.org:446/record=b1008419~S0",
        "historicpictoric.com/products/historic-photo-north-beach-place-561-bay-street-1120-columbus-v2",
        "ohp.parks.ca.gov/pages/1067/files/CA_San%20Francisco_North%20Beach%20Historic%20District_DRAFT.pdf",
        "setlist.fm/setlist/the-blasters/1982/san-francisco-civic-auditorium-san-francisco-ca-1bec2550.html",
    ],
    778: [
        "developers.googleblog.com/google-ai-edge-with-embeddinggemma-2",
        "huggingface.co/papers/2610.37364",
        "deepmind.google/research/publications/279443",
        "alphaxiv.org/abs/2610.37364",
        "turingpost.com/p/why-embeddinggemma-2-is-so-interesting",
    ],
    779: [
        "postbulletin.com/community/lens-on-history-the-princess-cafe",
        "postbulletin.com/community/when-broadway-looked-like-an-old-movie-set",
        "loc.gov/pictures/item/2008680521",
        "olmstedhistory.com/docs/Scribe_2021_Spring.pdf",
        "asgardpress.com/vintage-linen-postcards-created-brightness-during-the-depression",
    ],
    788: [
        "en.wikipedia.org/wiki/James_Cameron",
        "en.wikipedia.org/wiki/Deepsea_Challenger",
        "whoi.edu/what-we-do/explore/underwater-vehicles/deepseachallenger",
        "lemelson.mit.edu/resources/james-cameron",
        "education.nationalgeographic.org/resource/bathyscaphe",
    ],
    794: [
        "en.wikipedia.org/wiki/The_Blackout_(1997_film)",
        "metrograph.com/film/9999004554-the-blackout",
        "roxycinemanewyork.com/screenings/the-blackout-35mm",
        "crookedmarquee.com/the-real-life-horrors-of-abel-ferraras-the-blackout",
        "somethingisgoingtohappen.net/2023/04/13/hard-knock-life-on-the-films-of-abel-ferrara-by-michael-a-gonzales",
    ],
    798: [
        "en.wikipedia.org/wiki/The_Hunt_for_Red_October_(film)",
        "decider.com/2018/08/08/the-hunt-for-red-october-forgotten-jack-ryan-alec-baldwin",
        "stephensilver.substack.com/p/35-years-ago-the-hunt-for-red-october",
        "film89.co.uk/the-hunt-for-red-october-1990",
        "themoviedb.org/movie/1669-the-hunt-for-red-october",
    ],
    800: [
        "crimereads.com/when-raymond-chandler-mocked-science-fiction",
        "gizmodo.com/raymond-chandler-mocked-science-fiction-but-he-also-in-1751925000",
        "chrisroutledge.co.uk/2006/06/28/raymond-chandler",
        "literaryreview.co.uk/complete-writer",
        "en.wikipedia.org/wiki/Raymond_Chandler",
    ],
    811: [
        "flickr.com/photos/historyofhyrule/albums/72157634681811319",
        "nintendolife.com/news/2025/02/nintendo-power-artist-hadnt-actually-played-any-zelda-games-before-creating-his-take-on-hyrule",
        "web.archive.org/web/20120408063158/http://www.kotaku.com.au/2012/04/original-badass-zelda-art-by-katsuya-terada",
        "cookandbecker.com/en/article/332/artist-spotlight-katsuya-terada.html",
        "zeldadungeon.net/legendary-artist-katsuya-terada-discusses-his-work-on-the-legend-of-zelda-in-recent-interview",
    ],
}

NOTES2 = {
    199: "Focus shifted from Lynch biography to the films and influences themselves.",
    306: "One overview, one close reading, one critical essay, one scholarly note, one reflective piece.",
    350: "English-language sources only; removed the Spanish Wikipedia duplicate.",
    374: "Removed the Russian replica shop; kept official, knit, and photo sources.",
    402: "Added a reader-facing review and removed the publisher-only slot.",
    490: "One official paper page; the rest interpretive.",
    498: "One National Trust page instead of two; added BBC and Great British Life.",
    743: "Added a listening link; removed Waray Wikipedia.",
    764: "Added the YouTube masterclass and the official beginner guide.",
    766: "Lead with Bernhardt's talk; removed generic explainers.",
    768: "No exact match; closest art-historical context only.",
    775: "Tower Records / North Beach focus; removed the generic band page.",
    778: "Google Developers Blog promoted; removed LinkedIn/Medium.",
    779: "Local history and postcard culture instead of location/real-estate.",
    788: "Wikipedia ahead of Britannica.",
    794: "Removed redundant streaming/celebrity pages.",
    798: "Less redundancy; distinct reviews and a trailer/listing.",
    800: "Removed publisher/retailer; kept reviews and one reference.",
    811: "Restored the original Flickr archive.",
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
    parser.add_argument("--mode", choices=["default", "synthesis2"], default="default")
    args = parser.parse_args()

    adv = load_items(args.advanced, "advanced")
    bas = load_items(args.basic, "basic")
    captures = load_captures(set(adv) | set(bas))
    out_dir = pathlib.Path(args.out_dir)

    second_pass = args.mode == "synthesis2"
    for cid in sorted(adv):
        if second_pass and cid not in CURATED2:
            continue
        created, summary = captures.get(cid, ("", ""))
        override = OVERRIDES.get(cid, {})
        summary = override.get("summary", summary)
        created_date = dt.date.fromisoformat(created) if created else None
        fresh_month = None
        if created_date and (dt.date.today() - created_date).days <= 30:
            fresh_month = f"{created_date.year}/{created_date.month:02d}"
        curated = CURATED2.get(cid) if second_pass else CURATED.get(cid)
        chosen = pick(adv[cid] + bas[cid], summary, fresh_month, curated)
        title = override.get("title") or clean(summary, 110) or f"Capture {cid}"
        lines = [
            f"# {title}",
            "",
            f"**Capture:** {cid}  ",
            "**Prototype:** five strongest sources across all queries and both depths.",
            "",
            summary,
            "",
        ]
        if second_pass and cid in NOTES2:
            lines += [f"**Why this stack:** {NOTES2[cid]}", ""]
        lines += [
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
        filename = "synthesis2.md" if second_pass else "synthesis1.md"
        target = out_dir / f"capture-{cid}" / filename
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text("\n".join(lines))
    print(f"wrote synthesis files ({args.mode})")


if __name__ == "__main__":
    main()
