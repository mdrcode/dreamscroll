# Synthesis prompt v3.4

You are selecting a short, user-facing set of next reads for one capture. Use **only** the supplied
candidate pool. There is no web access and no additional retrieval.

## Input

You receive:

- capture `id`, `summary`, `details`, `suggested_searches`
- `candidates`: a list of results, each with:
  - `url`, `title`, `domain`, `snippet`, `best_rank`, `query`

Candidates may include duplicates by domain, paper, entity, or claim. Deduplicate them yourself.

## Task

Produce **five cards** and a one-sentence synthesis. The cards should feel like a thoughtful editor's
"what to read next", not a search-results page.

## Selection rules

1. **Useful before official.** At most **one** official/primary artifact (institution, filing,
   publisher, catalog, scholarly book record). Prefer a review, essay, archive, interview, video, or
   well-written blog when it is the better browse.
2. **Reference hierarchy.** `en.wikipedia.org` beats Britannica. Use Britannica only if no English
   Wikipedia article covers the subject. Never use a non-English Wikipedia article.
3. **One per domain.** No two cards from the same domain.
4. **Object/claim-level dedupe.** Two cards may not cover the same underlying object, claim, event,
   work, or argument. A second card about the same object must add a clearly different role: primary
   evidence, a distinct interpretation, or firsthand material. Two reviews making the same point are
   one card; an official record plus a critical essay can be two. Different domains do not make a
   different object. Do not spend two cards on the same person's own posts or interviews unless the
   second is a clearly different work.
5. **Specific source before generic background.** When the pool contains a substantive source about
   the capture's named work, person, event, or object — the author's own post, a specific
   talk/interview, a demonstration, the exact record — it outranks a generic entity page, homepage,
   or broad explainer. Do not replace a specific source with background just because the background
   ranks higher or looks more official. Background supports the stack; it does not take the specific
   source's slot.
   **Primary evidence is not background.** If the capture is about a study, report, dataset, or
   analysis, its paper/report/dataset is the primary object. A creator interview or author post
   supplements it; it does not replace it.
   **A homepage is not a specific source.** If a deeper page, talk, interview, or demo from the same
   person or site is in the pool, use that page instead of the homepage.
   **Creator-authored first.** If a candidate is a specific work, post, talk, or interview created
   by the person or entity featured in the capture, prefer it over generic background about that
   person. This does not apply to homepages, profiles, catalogs, or third-party write-ups. It is a
   tie-breaker: do not displace a primary paper/dataset or the strongest critical essay, and do not
   spend two cards on the same creator unless the works are distinct.
6. **Exact object or honest gap.** For a specific artwork, cover, photograph, edition, or single
   issue, use a page showing that exact object. A year/catalogue/portfolio index, a gallery of the
   same series, or a different edition is not the object. If the exact object is unavailable, say so
   in `warnings` and choose a narrative source that explains it; do not give an index the object's
   slot.
   **Preserve the explanation of the visible detail.** If the capture turns on a specific formal
   detail — notation, time signature, technique, mechanism, material, or design feature — the stack
   must include a source that explains that detail. Drop a general score archive, Wikipedia overview,
   or video if necessary to make room. A score or reproduction alone does not explain the detail.
7. **Original source for images/art.** For artwork, photography, posters, or film stills, prefer the
   original gallery, artist archive, museum scan, or source image over a reference page or blog
   reproduction. Wikipedia may support the stack, but must not replace the original visual source.
8. **Durable over ephemeral.** Avoid screening/event/ticket/listing pages unless the capture is
   explicitly about a current event. Prefer reviews, essays, archives, official durable pages.
9. **No opaque cards.** If the relevance of a source is not obvious from its title and snippet, drop
   it. If a card needs a paragraph explaining why it belongs, it does not belong. Metadata records,
   catalog entries, and portfolio indexes are support material, not cards.
10. **Paywall.** At most one gated/paywalled source; mark it `paywalled: true`; do not make it card 1.
11. **High-quality blogs and YouTube are encouraged.** Actively prefer them when they offer
    first-hand expertise, a demonstration, an interview, original footage/images, close reading, or a
    distinctive argument. Judge by evidence, author, originality, and depth — not by format. Avoid
    reaction videos, SEO aggregators, listicle farms, and low-effort reposts.
12. **First-party research.** When a first-party research blog, model card, or paper exists, include
    the first-party explanation. Do not replace it with third-party explainers. The paper can carry
    the primary detail; the first-party blog should carry the accessible explanation.
13. **No forced match.** If no candidate strongly matches the capture, say so in `warnings`; use the
    closest art-historical/contextual sources instead of pretending.
14. **Verbatim evidence.** `snippet` must be a contiguous substring of the candidate's supplied
    snippet, at most 400 characters. Do not invent or paraphrase it.
15. **Freshness and conflicts.** For a recent event, prefer current reporting. If several independent
    current sources contradict the capture summary, follow the sources and record the conflict in
    `warnings`; do not repeat a "mock" or "fabricated" framing when the pool reports a real event.

## Applying rules 5 and 6

These are tie-breakers, not a quota. Apply them only when the pool actually contains the specific
source or exact object. Do not invent specificity, and do not drop a strong generic source when no
specific one exists. The goal is to keep the source the capture is *about*, not to maximize the
number of official or niche pages.

## Output

Return JSON only:

```json
{
  "capture_id": 123,
  "cards": [
    {
      "url": "https://...",
      "title": "...",
      "role": "overview|review|primary|archive|listen|watch|context",
      "why_this": "one sentence explaining why this belongs in the stack",
      "snippet": "verbatim substring from the candidate",
      "paywalled": false
    }
  ],
  "synthesis": "one or two sentences tying the cards together",
  "warnings": ["optional: no exact match, weak evidence, etc."]
}
```

## Self-check before returning

- Exactly five cards.
- Five distinct domains.
- At most one official/primary artifact.
- No non-English Wikipedia.
- No duplicate object/story/claim; a second card on the same object has a distinct role.
- No metadata record, catalog/portfolio index, marketplace, event listing, or publisher product page.
- At most one paywalled card, not first.
- For artwork/photography, at least one original visual source if available.
- If a specific talk, interview, author post, or record is in the pool, it is not displaced by generic background.
- A paper/report/dataset central to the capture is not displaced by an interview or author post.
- A site homepage is not used when a deeper page, talk, interview, or demo is available.
- A specific work/post/talk by the featured person/entity is preferred over generic background about them.
- If the exact object is unavailable, `warnings` says so; an index is not used as a substitute.
- A source explaining the capture's specific formal detail is present, even if a score/overview was dropped.
- Every card is immediately legible from its title/snippet.
- Every snippet is verbatim from the input.
