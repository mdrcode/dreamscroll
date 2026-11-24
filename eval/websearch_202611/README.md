# Tavily search quality — quick eval, 2026-11-21

**Status:** Measured; recommendation below. Quick and directional, not a benchmark. Local dev
captures are the user's own content; raw result sheets are local artifacts, not committed.

**Question:** is Tavily good enough to be the v1 search provider for per-user discovery? Specifically:
does it return results worth saving, not just results that mention the subject?

## Current run — 2026-11-23

50 curated captures, 3 suggested queries each, both depths, `max_results=20`:

| depth | queries | results | empty | errors | Facebook URLs | queries <20 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| advanced | 150 | 2,910 | 0 | 0 | 0 | 36 |
| basic | 150 | 2,994 | 0 | 0 | 0 | 3 |

See [`analysis.md`](analysis.md) for the URL/domain comparison and
[`quality-review.md`](quality-review.md) for the capture-by-capture quality review and
[`incremental-queries.md`](incremental-queries.md) for the value of Q2/Q3. The findings below are
from earlier smaller passes; this 50-capture run is the current data set.

## Decision record

The canonical decisions live in
[`plan/discovery-agent.md` §0](../plan/discovery-agent.md#0-decisions-from-the-first-eval-2026-11-23).
This section keeps the evidence behind them.

- **Tavily is good enough for “learn more” discovery.** It is a relevance engine, not the planner;
  the planner still supplies multiple angles and the verifier still filters source quality.
- **Use `basic` depth by default.** Advanced mainly changes ranking, snippets, and context; it rarely
  adds a high-value candidate that basic lacks. In the card-provenance audit, only **8 of 245**
  combined-pool cards were absent from the basic pool; **105 of 113** dropped cards were available
  and simply not selected.
- **Use all three illumination-sourced queries.** Q1 alone supports ~49% of the final cards;
  Q1+Q2 ~80%; all three 100%. Q3 contributes ~20% unique cards, including reviews and primary
  sources.
- **Basic-only synthesis is viable.** The basic-only prompt is roughly **59% cheaper per capture**
  than advanced+basic; the remaining gap is secondary research/essay depth, not primary objects.
  See [`experiments/README.md`](experiments/README.md) for the prompt state.

## Layout

```text
eval/websearch_202611/
  README.md                 this file
  selection.txt             the 50 curated capture ids
  selection.md              why the additions were chosen
  analysis.md               advanced-vs-basic URL/domain meta-analysis
  quality-review.md         capture-by-capture quality ratings
  incremental-queries.md    value of Q2 and Q3 per depth
  synthesis-review.md       human audit + second-pass resolutions
  experiments/              prompt-only synthesis experiment
  eval_tavily_search.py     retrieval / JSONL
  render_capture.py         per-capture Markdown
  prototype_synthesis.py    five-card user-facing mock per capture
  tavily/
    index.md                generated
    runs/                   raw JSONL (ignored)
    capture-<id>/
      advanced.md
      basic.md
  parallel/
    README.md               no runs yet
```

## Selection

`selection.txt` is the 50-capture curated set; `selection.md` records the selection rationale. Use it
directly:

```bash
./eval/websearch_202611/eval_tavily_search.py \
  --capture-ids "$(paste -sd, eval/websearch_202611/selection.txt)" \
  --queries-per-capture 3 --depth advanced --max-results 20 \
  --exclude-domains facebook.com
```

## Full run

50 captures, 3 queries each, advanced + basic, 20 results per query:

```bash
CAPTURES=$(paste -sd, eval/websearch_202611/selection.txt)

./eval/websearch_202611/eval_tavily_search.py \
  --capture-ids "$CAPTURES" --queries-per-capture 3 --depth advanced --max-results 20 \
  --exclude-domains facebook.com \
  --out /tmp/websearch-advanced.md \
  --jsonl-out eval/websearch_202611/tavily/runs/advanced.jsonl \
  --progress-file eval/websearch_202611/tavily/runs/advanced-progress.json

./eval/websearch_202611/eval_tavily_search.py \
  --capture-ids "$CAPTURES" --queries-per-capture 3 --depth basic --max-results 20 \
  --exclude-domains facebook.com \
  --out /tmp/websearch-basic.md \
  --jsonl-out eval/websearch_202611/tavily/runs/basic.jsonl \
  --progress-file eval/websearch_202611/tavily/runs/basic-progress.json

./eval/websearch_202611/render_capture.py \
  --run advanced=eval/websearch_202611/tavily/runs/advanced.jsonl \
  --run basic=eval/websearch_202611/tavily/runs/basic.jsonl \
  --exclude-captures 799,801,802,803,804,805,806,807,808,809,810 \
  --out-dir eval/websearch_202611/tavily
```

300 requests total, 450 Tavily credits (~$3.60 PAYG), up to 6,000 result rows.

Each depth writes a progress sidecar (`completed`, `total`, `percent`, `results`, `errors`,
`last_capture_id`, `last_query`, `done`) after every query. Read it without tailing the log:

```bash
jq . eval/websearch_202611/tavily/runs/advanced-progress.json
```

## Prototype user view

Each capture folder has `synthesis1.md`: the first user-facing card stack prototype, selecting five
strong sources across all queries and both depths. `synthesis2.md` exists for the 19 captures called
out in the human audit; see [`synthesis-review.md`](synthesis-review.md).

```bash
./eval/websearch_202611/prototype_synthesis.py
./eval/websearch_202611/prototype_synthesis.py --mode synthesis2
```

The generated files are local and gitignored.

## Method

| | |
| --- | --- |
| source | latest illumination per capture in local Postgres (`dreamscroll_dev1`) |
| sample | 10 captures, deduped by opening summary, then random |
| queries | illumination `suggested_searches`: pass 1 = first query only; pass 2 = first 3 queries on the same captures |
| API | Tavily Search, `search_depth=advanced`, `max_results=20`, no raw content, no answer |
| note | first pass used 5 results/query; the 2026-11-23 rerun uses Tavily's maximum 20 |
| domain filter | `facebook.com` excluded at retrieval for every provider run |
| rating | assistant judgement, per query: `KEEP` = at least one result worth saving/reading; `MIXED` = relevant but canonical/UGC/weak; `BAD` = none worth saving |
| cost/latency | script records median `response_time`; Tavily did not report credits in the response |
| caveat | not a random statistical sample; queries are illumination suggestions, not the discovery planner; ratings are one reader's judgement |

## Result-count policy

Request the **maximum results the provider allows without incurring extra charges**. The number is
provider-specific; it is not a universal 20.

For Tavily, that maximum is **20** (`max_results` default is 10). Search credits are charged **per
request**, not per result: basic is 1 credit and advanced is 2 credits regardless of whether the
request returns 5, 10, or 20 results. So Tavily's 20 causes no overage; it only increases the
JSONL/snippet payload and downstream triage work. Search is called with
`include_raw_content=false` and `include_answer=false`; Extract is a separate step.

For any new provider, look up the result cap and billing unit before setting the default. If the
provider charges per result, cap at the included allowance instead.

Sources: [Tavily Search API](https://docs.tavily.com/documentation/api-reference/endpoint/search),
[Tavily credits](https://docs.tavily.com/documentation/api-credits).

Reproduce:

```bash
./eval/websearch_202611/eval_tavily_search.py --n 10 --queries-per-capture 1 --depth advanced \
  --out /tmp/tavily-first-2026-11-21.md \
  --jsonl-out eval/websearch_202611/tavily/runs/advanced-first.jsonl
./eval/websearch_202611/eval_tavily_search.py --capture-ids 541,683,374,504,199,498,538,306,779,460 \
  --queries-per-capture 3 --depth advanced \
  --out /tmp/tavily-multiquery-2026-11-21.md \
  --jsonl-out eval/websearch_202611/tavily/runs/advanced-multiquery.jsonl
./eval/websearch_202611/eval_tavily_search.py --capture-ids 793,794,795,796,797,798,799,800,801,802,803,804,805,806,807,808,809,810,811,812 \
  --queries-per-capture 3 --depth advanced \
  --out /tmp/tavily-recent-20.md \
  --jsonl-out eval/websearch_202611/tavily/runs/advanced-recent-20.jsonl
./eval/websearch_202611/render_capture.py \
  --run advanced=eval/websearch_202611/tavily/runs/advanced-multiquery.jsonl \
  --run advanced=eval/websearch_202611/tavily/runs/advanced-recent-20.jsonl \
  --run advanced=eval/websearch_202611/tavily/runs/advanced-selected.jsonl \
  --run basic=eval/websearch_202611/tavily/runs/basic.jsonl \
  --exclude-captures 799,801,802,803,804,805,806,807,808,809,810 \
  --out-dir eval/websearch_202611/tavily
```

## Results

| pass | queries | results | KEEP | MIXED | BAD | KEEP rate | empty | median |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| first query only | 10 | 50 | 2 | 5 | 3 | **20%** | 0 | 2.15 s |
| first 3 queries | 30 | 150 | 13 | 10 | 7 | **43%** | 0 | 2.16 s |

At capture level, **10/10 captures had at least one KEEP across the three queries**; only 2/10 did on
the first query alone. The first suggested search was often the most literal.

### What "adjacent" meant — and didn't

The second pass did **not** generate a separate class of "adjacent" queries. It took the first three
entries in `illuminations.suggested_searches`, which the illuminator had already produced, and ran
them. I called entries 2–3 "adjacent" in the first draft because they read like neighboring angles
(related film, craft technique, art movement). That was my descriptive label, not an experimental
condition. The eval supports "use more than the first suggested query"; it does **not** isolate
adjacency as the cause. The product plan's `novelty: adjacent` is a separate design concept.

| capture | subject | first query | best of 3 queries | what changed |
| ---: | --- | --- | --- | --- |
| 199 | David Lynch influences | MIXED | KEEP | New Yorker essay, Austin Polish Film Festival essay on *The Saragossa Manuscript* |
| 306 | Milton, Sonnet 19 | BAD | KEEP | Karen Swallow Prior Substack, All Nine Muses essay, Grace in the Valley reflection |
| 374 | Linda McCartney, Scotland | MIXED | KEEP | amirisu essay on the Fair Isle sweater, Ravelry pattern, Paul McCartney Project location history |
| 460 | *The Island of Books* | MIXED | KEEP | La Presse review, Babelio, 2 Seas rights catalog |
| 498 | Kipling at Bateman's | MIXED | KEEP | British Heritage essay on the works written there |
| 504 | Cirque of the Towers map | MIXED | KEEP | Natural Earth shaded-relief manual, Equal Earth bio, cartography article |
| 538 | Nietzsche, aphorism 274 | BAD | KEEP | Artforum and Hatje Cantz on New Objectivity; the literal query only returned PDFs/Quora |
| 541 | Wifejak meme | KEEP | KEEP | First Things essay; later meme queries were mostly X/Reddit/9GAG |
| 683 | *Wake in Fright* | BAD | KEEP | Salon essay on the rediscovered film, BFI Australian New Wave list |
| 779 | Princess Cafe, Rochester | KEEP | KEEP | Post Bulletin local history; later postcard queries were auctions/eBay |

## What the results look like

**Good:** New Yorker, BFI, Artforum, Salon, National Trust, British Heritage, La Presse, Babelio,
Austin Polish Film Festival, amirisu, Paul McCartney Project, Natural Earth, Hatje Cantz.

**Relevant but not discovery:** Wikipedia (14/150 results), IMDb, Letterboxd, Google Books,
PoemAnalysis/LitCharts study guides. These answer "what is this?" not "what should I read next?"

**Pollution:** Facebook (12/150), Instagram (5), Reddit (5), X (3), YouTube (6), 9GAG, iFunny,
Etsy, eBay, Quora, Goodreads, an AI meme generator (`ai.createa.meme`). For memes, local history, and
celebrity photos, social/UGC dominates. For crafts and local history, that is sometimes the right
source; for discovery it is usually not.

**No failures:** 0 empty queries, 0 HTTP errors, no obvious dead links or homepage fallbacks in the
sample. Median latency ~2.2 s.

## Findings

1. **Tavily is a relevance engine, not a discovery engine.** Ask it the literal subject and it returns
   the canonical page: Wikipedia, IMDb, the publisher, the National Trust. That is useful context but
   not a new experience.
2. **More than one query is the lever.** The later suggested searches — related films, craft
   technique, cartography method, art movement, local history, translation — produced most of the
   KEEPs. The discovery planner should generate 3–5 angles per thread, not one literal query. This
   eval does not prove *which* angles work; it proves the first query alone is a bad test.
3. **Source quality is a real problem.** Social/UGC and SEO/affiliate results are a large share.
   The verifier needs a domain-reputation filter and a preference for editorial sources; otherwise the
   feed will look like a search results page.
4. **Canonical/reference results need dedup.** Wikipedia/IMDb/Letterboxd are relevant but should not
   be the discovery; suppress or demote pages whose entity is already in the graph/capture.
5. **Recall is fine.** No empty queries and broad domain coverage (94 unique domains / 150 results).
   The problem is precision of *novelty*, not retrieval.
6. **The economics are fine.** Advanced search is cheap relative to the model; the bottleneck is
   query quality and source filtering, not Tavily cost.

## Follow-up: excluding Facebook

Reran the same 30 queries with Tavily `exclude_domains: ["facebook.com"]` (30 queries, 150 results,
0 empty). Facebook result URLs went from **12/150 to 0/150**.

| domain | before | after |
| --- | ---: | ---: |
| facebook.com | 12 | **0** |
| en.wikipedia.org | 14 | 12 |
| youtube.com | 6 | 8 |
| instagram.com | 5 | 7 |
| reddit.com | 5 | 5 |
| knowyourmeme.com | 0 | 3 |
| olmstedhistory.com | 0 | 2 |
| loc.gov | 0 | 1 |

The replacements were mixed. Wifejak improved: Know Your Meme became the top result. Princess Cafe
improved at the top: Post Bulletin moved to #1, and the Library of Congress replaced a Facebook
postcard result. But the empty slots also filled with Yelp, MapQuest, Zillow, eBay, and a real-estate
listing. `exclude_domains` changes who gets the five slots; it is not a quality ranker.

**Use it for a stable blocklist, not as the verifier.** Add `facebook.com` now; add more only when a
domain is consistently bad across queries. The dynamic source-quality score still has to reject the
Yelp/Zillow/eBay tail.

## Recent-20 pass

Same method on the 20 most recent illuminated captures (IDs 793–812), Facebook excluded:
**60 queries, 300 results, 0 empty, 0 Facebook URLs.** All sheets are in
`eval/tavily/advanced/`.

The sample splits cleanly:

- **7 of 20 are near-identical maroon gradient tests** (801–806, 810). Their 21 queries return
  Figma color pages, Pinterest palettes, Shutterstock/Adobe stock, wallpapers, and Etsy. There is no
  searchable entity, so Tavily gives commodity results. This is a capture/planner problem, not a
  Tavily problem.
- **The 13 named-entity captures are much better.** Chandler's 1953 letter surfaced Gizmodo, Orion's
  Belt, Criminal Element, and a dedicated Chandler blog. Jefferson's letter surfaced Founders
  Archives and the Adams–Jefferson correspondence. Leyendecker surfaced the Saturday Evening Post,
  Illustration History, and Artvee. *The Umbrellas of Cherbourg*, *The Blackout*, *Violent City*, and
  Terada's Zelda art all produced usable film/art context.
- **Pure-photo captures are mixed.** Mount Fuji, Enoden, and the coastal twilight produced local
  tourism, stock, and Instagram; the Enoden sign query was the exception. The Ash Page / Vaughn, NM
  capture was weak: X, Yelp, and a paywalled project MUSE result.

Top domains: Wikipedia 18, Pinterest 12, Figma 10, X 9, Instagram 9, YouTube 8, TikTok 6,
Shutterstock 6. The recent set is more social/stock-heavy than the curated 10 because of the
gradients and pure photos.

**Implication:** Tavily is strong when the capture names a film, book, artist, place, or primary
source. It is weak when the capture is an abstract visual with no entity. The planner should detect
that case and route to visual similarity or skip discovery, rather than force a text query.

## Selected six

Six specific captures (768, 775, 778, 781, 789, 790): **18 queries, 90 results, 0 empty, 0 Facebook
URLs.** All six sheets are in `eval/tavily/advanced/`.

- **778 EmbeddingGemma:** strong. arXiv, Hugging Face, DeepMind publication, Google developers blog.
- **781 Posner:** strong. University of Chicago, Yale Law Journal, California Law Review, Stanford
  Encyclopedia.
- **790 Wim Wenders:** strong. Gallery/artbook pages, the official Wenders site, Guardian, IMDb/Sony
  Classics. Instagram is the main noise.
- **775 Tower Records:** mixed. OAC archive, California historic-district PDF, Concert Archives,
  setlist.fm; but also eBay and a Steve Hoffman forum thread.
- **789 Riemann/Claude claim:** mixed. Anthropic's research page and Ground News are useful; the
  literal `alpo.ge remark.pdf` query returned LinkedIn, ResetEra, and Reddit.
- **768 Surrealism beds:** weak. Etsy, Flickr, Instagram, Skillshare, Medium; the salvage is CUNY's
  Freud/Surrealism material, Artsy on insomnia, and Tate on Bourgeois.

The pattern holds: named paper/artist/legal source → strong; a generic visual idea → commodity
marketplace/social results.

### Basic probe on 768

Ran capture 768 at `basic` depth with the same three queries: **3 credits, 15 results, 2.25 s total**.
All **15/15 URLs were identical** to the advanced run. Basic is the right probe: same candidate set,
half the credits, lower latency.

But it does **not** produce an empty-result signal. The probe still returns plausible generic
material: an Etsy print for the literal “bed in the sea,” Flickr/Instagram, CUNY’s Freud/Surrealism
page, Skillshare, Artsy on insomnia, and Tate on Bourgeois. The failure is specificity, not absence.

So the skip rule cannot be “no results” or “max score below X” — Artsy scored 0.73. It has to ask:
does any result name *this* artwork/artist, or is it only topic-level? If the best hits are
marketplace/social or generic art-history pages, skip. Basic is the cheap way to get that evidence;
advanced only improves the snippets, not the candidate set.

### Advanced vs basic mirror

> Historical: this comparison used **5 results/query**. At 20 results the depths converge
> substantially; use [`analysis.md`](analysis.md) for the current 50-capture comparison.

> Current rendered eval set excludes gradients 801–806 and 810, and Japanese landscape/photo
> captures 799, 807, 808, and 809. That leaves **25 captures**. The comparison below is from the
> full 36-capture run; raw JSONL still contains all rows.

Ran all 36 captures at both depths: **108 queries each, 540 results each, 0 empty, 0 Facebook URLs.**
The query sets are identical 36/36. The **result sets are not**.

- only **2/108** queries had the same 5/5 URLs;
- **16/108** had **0/5** overlap;
- median overlap: **2/5**.

So 768 was an outlier. Basic is not a cheaper rendering of advanced; it is a different ranking.
Source mix shifted too: basic had more Pinterest (29 vs 12), LinkedIn (11 vs 1), and Magnific
(12 vs 4); advanced had more Wikipedia (31 vs 20) and Reddit (12 vs 5).

Quality is not monotonic. Capture 789 basic surfaced MIT/IHES/UWaterloo papers, Nature, and
Scientific American; advanced surfaced LinkedIn/ResetEra/Reddit and Anthropic/Ground News. For that
capture, basic was better. For others, advanced is better. Treat them as two retrievers, not
quality tiers.

Implication for the loop: basic is a cheap **probe**, not a guaranteed subset. If it returns generic
or marketplace/social material, skip; if it returns specific named sources, keep. But don’t assume
advanced would have found the same things better.

### Variance check: 796

Ran capture 796 three times at each depth. Within a depth, the results were stable: **15/15 URLs
identical across all three basic runs, and 15/15 identical across all three advanced runs.**

| depth | Wikipedia URLs per run | run-to-run |
| --- | ---: | --- |
| advanced | **3, 3, 3** | identical |
| basic | **0, 0, 0** | identical |

So the Wikipedia shift is **systematic depth behavior, not variance**. Advanced consistently surfaces
`J. C. Leyendecker` and `NFL on Thanksgiving Day`; basic never does. Basic is cheaper, but it is not
a reliable probe for what advanced would retrieve. If Wikipedia-grade sources are the target, the
depth choice has to be part of the source policy, not just a cost knob.

### Static blocklist test

Ran all 36 captures at advanced depth with 18 domains excluded: Facebook, Pinterest, LinkedIn,
marketplaces (Etsy/eBay/Amazon), stock (Shutterstock/Adobe/Alamy/Dreamstime/Vecteezy/Magnific),
palette sites (icolorpalette/schemecolor), and local/SEO junk (Yelp/MapQuest/Zillow/Trip).
**0 blocked-domain leaks**, 65/540 results removed, 108 queries, 0 empty.

But it is not surgical. On the curated 25 captures (75 queries), **4/75 queries had zero overlap**
with baseline and only **7/75 kept the same five URLs**; median overlap was 3/5. Queries with no
blocked URL still changed — Milton’s `John Milton On His Blindness` went from Substack/Storgy/
PoemAnalysis/Scribd/LitCharts to IndiaFreeNotes/Mayo Clinic Proceedings/SlideShare/SCBCC. The
exclusion list perturbs retrieval, it does not just delete rows.

Source mix on the curated set: Instagram 17→10, Reddit 11→6, Wikipedia 30→26; YouTube 14→16, X 6→8,
IMDb 6→8. Some wins:

- 789 `alpo.ge`: LinkedIn/ResetEra/Reddit/Instagram → MIT/IHES/philarchive/Threads/Instagram.
- 796 Thanksgiving football: repeated US Sports History → Smithsonian/CNN/History.com.
- 811 Ganon art: Pinterest → Game-Art-HQ.

Some losses:

- 306 Milton: Substack/Storgy/PoemAnalysis → IndiaFreeNotes/SlideShare/SCBCC.
- 460 Fortier: La Presse/Alto/QWF → Goodreads/Amazon.
- 374 High Park: Pinterest → VirtualGlobetrotting/Woman’s World.

**Verdict:** keep the static blocklist small: Facebook and LinkedIn (the latter for wrong-person
profiles). Pinterest is negligible after the gradient cleanup and doesn’t justify a global rule.
Don’t use a broad marketplace/stock blocklist as a quality ranker; it changes unrelated rankings and
often refills with YouTube/X/IMDb or other SEO pages. Do the quality filtering after retrieval,
where you can compare candidates.

### Narrow blocklist: Facebook, Pinterest, LinkedIn

On the curated 25 captures (75 advanced queries), excluding only those three removed all Pinterest
and LinkedIn hits, but was still not surgical: **5/75 queries had zero overlap** with baseline, only
**6/75 kept the same five URLs**, and median overlap was 3/5. A query with no blocked domain
(Rudyard Kipling, 498) still changed completely.

Source mix: Reddit 11→5, Wikipedia 30→27, YouTube 14→13; X 6→10. Wins: 789 theorem query gained
Scientific American/The Conversation/Quanta/NYT; 811 Ganon gained Game-Art-HQ. Losses: 498 Kipling
became OreateAI/World of Books; 794 *The Blackout* became Prime Video; 779 Princess Cafe became
eBay/Amazon.

LinkedIn is worth excluding for the basic probe because its 11 basic hits were almost entirely
wrong-person profiles (`John Milton`, `Rudyard Kipling`, `Wim Wenders`, `Katsuya Terada`). Pinterest
isn’t worth a global rule anymore: 0 advanced, 4 basic after dropping the gradients. Don’t stack a
large blocklist; it perturbs ranking more than it cleans sources.

## Verdict

**Tavily is good enough as the v1 retrieval layer, but not as the discovery policy.** Use it with:

- a planner that generates 3–5 alternate/niche queries per thread, not one literal query;
- a source-quality filter that demotes social/UGC, SEO/affiliate, and canonical reference pages;
- a known-entity/URL dedup against the user's graph and prior discoveries;
- a verifier that checks the result actually supports the `why_this`.

If those are in place, the quick eval suggests a realistic KEEP rate in the 30–50% range for queries,
with most captures producing at least one good item. That is enough to justify a larger bake-off.

Do **not** conclude Tavily is weak from the first-query pass alone. The first query is the product's
worst case: the obvious thing the user already knows.

## Next

1. Use [`analysis.md`](analysis.md) to choose the default depth for the candidate pool; advanced is
   mostly tail pruning at 20 results.
2. Run the same 50 captures against Parallel via MCP, blind, and compare the same metrics.
3. Add a domain-reputation filter and known-entity dedup; measure the social/UGC drop.
4. If the KEEP rate holds at 30%+ with the real planner, Tavily is a credible v1.

## Local artifacts

- `tavily/index.md` — provider index; links every capture folder.
- `tavily/capture-<id>/{advanced,basic}.md` — illumination + all suggested searches + every
  query/result.
- `tavily/runs/advanced.jsonl` — 50-capture advanced raw rows.
- `tavily/runs/basic.jsonl` — 50-capture basic raw rows.
- Re-render without new API calls:
  `./eval/websearch_202611/render_capture.py --run advanced=eval/websearch_202611/tavily/runs/advanced.jsonl --run basic=eval/websearch_202611/tavily/runs/basic.jsonl --exclude-captures 799,801,802,803,804,805,806,807,808,809,810 --out-dir eval/websearch_202611/tavily`
- Generated from local dev captures; `tavily/capture-*`, `tavily/runs/`, and `tavily/index.md` are
  gitignored.

*Method and ratings are directional. The next eval should use a blind provider comparison and a
second human rater.*
