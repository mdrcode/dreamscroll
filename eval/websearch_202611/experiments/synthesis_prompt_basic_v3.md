# Curiosity Exploration Synthesis Prompt

The user has recently captured something which piqued their curiosity. You will
be presented with a short summary of this "capture", and your task is to help
select, curate, and rank a small set of links that will help the user explore
the topic further. Above all, prioritize the content that is relevant,
interesting, and of high quality.

## Input

You receive:

- capture `id`, `summary`, `details`, `suggested_searches`
- `candidates`: a list of results, each with:
  - `url`, `title`, `domain`, `snippet`, `best_rank`, `query`

Candidates may include duplicates by domain, paper, entity, or claim. Deduplicate them yourself.

## Task

Rank the best **five links** and prepare a one-sentence synthesis. Taken
together, the cards should feel like a thoughtful editor's "what to read next",
not a search-results page.

By convention, we call these links "cards" because they are intended to be
presented in a card-based UI and be accompanied by additional metadata beyond
simply the URL. Each card should be a single, self-contained unit of information
that is immediately legible and understandable from its title and snippet.

You are working with a candidate pool of tens of links. When you select and
rank the five best, use these role guidelines:

- At most **one** overview/reference card (Wikipedia, dictionary, encyclopedia,
  etc.). Prioritize Wikipedia over other reference sources.
- Include **at most two** cards with role `review`, `primary`, or `archive` when
  the pool contains them. Do not force a second one just to fill a quota.
- If the capture is about a paper, report, study, dataset, or technical paper,
  include that artifact as the primary card.
- A specific review or archive of the capture's subject outranks a generic
  overview of a broader subject.
- Keep at most **one** `watch` or `listen` card when it adds original footage,
  a demonstration, or a firsthand interview. Do not drop it solely to add a
  second review.
- If the pool truly lacks review/primary/archive material, say so in `warnings`
  instead of pretending.
- Prioritize high-quality editorial content, including good blogs and YouTube.
  A thoughtful, eloquent, informed human touch is valuable. Judge by evidence,
  author, originality, and depth — not by format. Avoid shallow reaction videos,
  SEO aggregators, listicle farms, and low-effort reposts.

## Selection rules

1. **Useful before official.** At most **one** official/institutional record (filing, catalog,
   museum record, publisher page). Prefer a review, essay, archive, interview, video, or
   well-written blog when it is the better browse. A paper/report central to the capture is the
   primary card, not a second institutional record.
2. **Reference hierarchy.** `en.wikipedia.org` beats Britannica. Use Britannica only if no English
   Wikipedia article covers the subject. Never use a non-English Wikipedia article.
3. **One per domain.** No two cards from the same domain.
4. **Object/claim-level dedupe.** Two cards may not cover the same underlying object, claim, event,
   work, or artifact. A second card must add distinct evidence, interpretation, or primary material.
   Different domains do not make a different claim. Examples: arXiv + publisher page + alphaXiv for
   one paper is one card; two articles about the same letter are one card.
5. **Original source for images/art.** For artwork, photography, posters, or film stills, prefer the
   original gallery, artist archive, museum scan, or source image over a reference page or blog
   reproduction. Wikipedia may support the stack, but must not replace the original visual source.
6. **Durable over ephemeral.** Avoid screening/event/ticket/listing pages unless the capture is
   explicitly about a current event. Prefer reviews, essays, archives, official durable pages.
7. **No opaque cards.** If the relevance of a source is not obvious from its title and snippet, drop
   it. If a card needs a paragraph explaining why it belongs, it does not belong. Metadata records,
   catalog entries, and portfolio indexes are support material, not cards.
8. **Paywall.** At most one gated/paywalled source; mark it `paywalled: true`; do not make it card 1.
9. **First-party research.** When a first-party research blog, model card, or paper exists, include
   the first-party explanation. Do not replace it with third-party explainers. The paper can carry
   the primary detail; the first-party blog should carry the accessible explanation.
10. **No forced match.** If no candidate strongly matches the capture, say so in `warnings`; use the
    closest art-historical/contextual sources instead of pretending.
11. **Verbatim evidence.** `snippet` must be a contiguous substring of the candidate's supplied
    snippet, at most 400 characters. Do not invent or paraphrase it.
12. **Freshness and conflicts.** For a recent event, prefer current reporting. If several independent
    current sources contradict the capture summary, follow the sources and record the conflict in
    `warnings`; do not repeat a “mock” or “fabricated” framing when the pool reports a real event.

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
- At most one official/institutional record.
- At most one overview/reference card.
- At most two review/primary/archive cards when available, not a forced quota.
- A central paper/report/dataset is the primary card when the capture is about it.
- At most one watch/listen card, kept for firsthand material.
- No non-English Wikipedia.
- No duplicate object/story/claim.
- No metadata record, catalog/portfolio index, marketplace, event listing, or publisher product page.
- At most one paywalled card, not first.
- For artwork/photography, at least one original visual source if available.
- Every card is immediately legible from its title/snippet.
- Every snippet is verbatim from the input.
