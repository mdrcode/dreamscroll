#!/usr/bin/env python3
"""Render prompt-v1 → prompt-v2 per-capture review pages."""

import json
import pathlib
import re
import urllib.parse

ROOT = pathlib.Path(__file__).resolve().parents[1]
EXP = ROOT / "experiments"

VERDICTS = {
    100: ("borderline", "Keep the Simone and afterlife cards, but restore the official Cousteau Society page; drop JSTOR or one overview."),
    138: ("borderline", "Keep v2’s source mix, but swap the Wikipedia Sutskever card for the actual Attention paper."),
    169: ("clear improvement", "Keep v2."),
    199: ("improvement", "Keep v2 over v1, though it is still person-heavy; do not force a per-capture fix yet."),
    276: ("clear improvement", "Keep v2."),
    306: ("clear improvement", "Keep v2."),
    350: ("borderline", "Prefer a photo/video that actually shows the lobby; otherwise keep a narrative source and state the visual gap."),
    374: ("clear improvement", "Keep v2."),
    402: ("regression", "Drop the cover-year archive and restore John Pistelli’s review."),
    460: ("clear improvement", "Keep v2."),
    475: ("clear improvement", "Keep v2."),
    490: ("clear improvement", "Keep v2."),
    498: ("clear improvement", "Keep v2."),
    504: ("clear improvement", "Keep v2."),
    538: ("clear improvement", "Keep v2."),
    541: ("clear improvement", "Keep v2; the exact image record plus origin/debate essays is the right stack."),
    683: ("borderline", "Keep the trailer and NFSA; replace Guardian or Metrograph with the DGA oral history or BFI New Wave context."),
    714: ("regression", "Restore the Home Economics Substack and Sunderji interview; drop Atlas and the generic Whole Foods background."),
    728: ("borderline", "Keep NPG or Art Fund, not both; prefer an actual portrait gallery if available."),
    730: ("clear improvement", "Keep v2; free paper plus gravity-model context and optional narrative."),
    742: ("improvement", "Keep v2; it explains the urban/archaeological contrast better than the single-monument stack."),
    743: ("clear improvement", "Keep v2; edition history explains the accidental 39/48, and Piano Street adds a specific guide."),
    747: ("equivalent", "v2 leaves a strong v1 stack intact: lineage, recollection, footage, playable copy, provenance."),
    758: ("clear improvement", "Keep v2; it focuses on the specific Schridde campaign and artist instead of general Googie explainers."),
    762: ("equivalent", "v2 preserves a strong v1 stack: full text, reception, translation, theology, plot."),
    764: ("clear improvement", "Keep v2; channel plus first-party guide, neutral overview, and RHS caveats beat a single video."),
    766: ("regression", "Restore the specific Bernhardt talk and Pragmatic Engineer; drop Black Duck and the site homepage."),
    767: ("equivalent", "v2 preserves a strong v1 stack: tag engineering, phone detection, research gap, demo, project hub."),
    768: ("improvement", "v2 is more coherent on dream-work and insomnia, but the painting is still unidentified and the blog is weak."),
    769: ("clear improvement", "Keep v2; it matches the 8th Division and the disembarkation image far more precisely."),
    770: ("clear improvement", "Keep v2; the Chaitin anecdote directly supports the capture, and Encyclopedia.com was redundant."),
    774: ("clear improvement", "Keep v2; cover sequence and Wraith War context make the single-issue cover legible."),
    775: ("clear improvement", "Keep v2; same-corner photo, local streetscape essay, and the advertised concert footage close the loop."),
    778: ("clear improvement", "Keep v2; first-party edge post replaces a third-party run guide, and the model/API conflation is avoided."),
    779: ("clear improvement", "Keep v2; the Teich dating guide lets a reader handle the object itself."),
    780: ("clear improvement", "Keep v2; it names the people, gives the founding account, and adds original TV footage."),
    781: ("improvement", "v2 is more teachable, though it loses the UChicago Law Review article."),
    784: ("clear improvement", "Keep v2; it anchors the stack in the surviving profile page and Anderson's own account."),
    788: ("clear improvement", "Keep v2; engineering, dive report, Trieste lineage, vehicle tour, and Cameron's motive."),
    789: ("clear improvement", "Keep v2; primary claim, measured reporting, Lean walkthrough, and verified narrower bound."),
    790: ("clear improvement", "Keep v2; artist page, Butte-specific film review, and Hopper context bridge photo and cinema."),
    792: ("clear improvement", "Keep v2; thesis legend and later assessment complete the full-text and philosophical core."),
    794: ("improvement", "v2 swaps a second Ferrara interview for a critic's filmography tour, balancing creator and critic."),
    795: ("improvement", "v2 swaps a Vimeo upload for Kinolab's archived close-viewing clip of the same scene."),
    796: ("clear improvement", "Keep v2; illustrator, archive, critical reading, tradition, and original-canvas provenance."),
    797: ("clear improvement", "Keep v2; full letter, friendship frame, press critique, and a skeptical reading of the notebooks."),
    798: ("equivalent", "v2 preserves a balanced v1 stack: record, moment, review, performance, cast memory."),
    800: ("improvement", "v2 adds letter-writing context and biography; drops a tangential Google joke."),
    811: ("clear improvement", "Keep v2; the non-player fact and credited scan archive are exactly what the capture needs."),
    815: ("regression", "Restore the NVIDIA Newsroom mock and frame it as mock/speculative; v2 adopts the contested event as fact."),
}


def norm(url):
    p = urllib.parse.urlparse(url)
    host = p.netloc.lower().removeprefix("www.")
    path = p.path.rstrip("/") or "/"
    q = [(k, v) for k, v in urllib.parse.parse_qsl(p.query) if not k.startswith("utm_") and k not in {"fbclid", "gclid"}]
    return host + path + (("?" + urllib.parse.urlencode(q)) if q else "")


def clean(text, limit=480):
    text = re.sub(r"\s+", " ", text or "").strip()
    return text if len(text) <= limit else text[: limit - 1].rstrip() + "…"


def load(path):
    return json.loads(pathlib.Path(path).read_text())


def card_lines(card):
    domain = urllib.parse.urlparse(card["url"]).netloc.removeprefix("www.")
    pay = " · **paywalled**" if card.get("paywalled") else ""
    return [
        f"### [{clean(card['title'], 120)}]({card['url']})",
        "",
        f"`{domain}` · {card.get('role', '?')}{pay}",
        "",
        f"> {clean(card.get('snippet'), 420)}",
        "",
        f"**Why:** {clean(card.get('why_this'), 300)}",
        "",
    ]


def main():
    out_dir = EXP / "review"
    out_dir.mkdir(exist_ok=True)
    rows = []
    for f in sorted((EXP / "runs/prompt-v2").glob("capture-*.json")):
        cid = int(f.stem.split("-")[1])
        v2 = load(f)
        v1p = EXP / f"runs/prompt-v1/capture-{cid}.json"
        v1 = load(v1p) if v1p.exists() else {"cards": []}
        inp = load(EXP / f"inputs/capture-{cid}.json")
        capture = inp["capture"]
        v1map = {norm(c["url"]): c for c in v1["cards"]}
        v2map = {norm(c["url"]): c for c in v2["cards"]}
        added = [v2map[u] for u in v2map if u not in v1map]
        removed = [v1map[u] for u in v1map if u not in v2map]
        kept = [v2map[u] for u in v2map if u in v1map]

        lines = [
            f"# Capture {cid} — prompt v1 → v2",
            "",
            f"**Summary:** {clean(capture.get('summary'), 600)}",
            "",
            f"**v2 synthesis:** {clean(v2.get('synthesis'), 500)}",
            "",
        ]
        if v2.get("warnings"):
            lines += ["## Warnings", ""]
            lines += [f"- {warning}" for warning in v2["warnings"]]
            lines += [""]
        lines += [
            "## Diff",
            "",
            f"- **Kept:** {len(kept)}",
            f"- **Added:** {len(added)}",
            f"- **Removed:** {len(removed)}",
            "",
        ]
        if added:
            lines += ["**Added in v2**", ""]
            for c in added:
                lines.append(f"- + {clean(c['title'], 110)} (`{urllib.parse.urlparse(c['url']).netloc.removeprefix('www.')}`)")
            lines.append("")
        if removed:
            lines += ["**Removed from v1**", ""]
            for c in removed:
                lines.append(f"- − {clean(c['title'], 110)} (`{urllib.parse.urlparse(c['url']).netloc.removeprefix('www.')}`)")
            lines.append("")
        lines += ["## v2 stack", ""]
        for card in v2["cards"]:
            lines += card_lines(card)
        lines += ["## v1 stack (compact)", ""]
        for c in v1["cards"]:
            lines.append(f"- {clean(c['title'], 110)} (`{urllib.parse.urlparse(c['url']).netloc.removeprefix('www.')}`)")
        lines += ["", "## Verdict", ""]
        verdict = VERDICTS.get(cid)
        if verdict:
            label, recommendation = verdict
            lines += [f"**{label}.** {recommendation}", ""]
        else:
            lines += ["Not yet reviewed.", ""]
        lines += [f"Raw: `runs/prompt-v2/capture-{cid}.json`, `runs/prompt-v1/capture-{cid}.json`.", ""]
        (out_dir / f"capture-{cid}.md").write_text("\n".join(lines))
        rows.append((cid, len(added), len(removed), len(kept), len(v2.get("warnings", []))))

    index = [
        "# Prompt v1 → v2 review",
        "",
        "One page per capture. Each page shows the v2 stack, the added/removed cards, and the editorial rationale.",
        "",
        "| capture | added | removed | kept | warnings | verdict |",
        "| ---: | ---: | ---: | ---: | ---: | --- |",
    ]
    index += [
        f"| [{cid}](capture-{cid}.md) | {a} | {r} | {k} | {w} | {VERDICTS.get(cid, ('not reviewed', ''))[0]} |"
        for cid, a, r, k, w in rows
    ]
    (out_dir / "index.md").write_text("\n".join(index) + "\n")
    print(f"wrote {len(rows)} review pages + index")


if __name__ == "__main__":
    main()
