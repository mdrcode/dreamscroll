# Web access for the discovery agent

**Status:** Research — active (2026-11-23; Tavily basic-depth decision measured). Input to
[discovery-agent.md](discovery-agent.md).

**Question:** how should the agent search, read, and verify the web — which APIs, at what cost, with
what security posture?

**Short answer:** use **Tavily Search/Extract** as the default retrieval layer and **Parallel Search
via MCP** as the second provider for broad/hard threads and index diversity. Add no third provider
in v1. Do not build a browser agent in v1. Every recommended URL must resolve from a stored tool
result, and every quote must be found in a fetched page.

---

## 1. The jobs to be done

The agent needs four distinct web capabilities, and they are not interchangeable:

| Job | Question | Best shape | Examples |
| --- | --- | --- | --- |
| **Search** | what exists about this thread? | ranked results + dense excerpts | Tavily Search, Parallel Search |
| **Similarity** | what is like this page/idea? | semantic query over the same index | Tavily semantic query |
| **Read** | what does this page actually say? | clean markdown/highlights, canonical URL | Tavily Extract, Parallel Extract |
| **Entity** | what is this thing, canonically? | structured record + aliases + related | Wikidata, Wikipedia, domain APIs |
| **Browse** | what does this JS-heavy page show? | headless browser | not in v1 |

Most discovery runs need search, similarity, read, and entity. Browse is a rare fallback. Treating
"web access" as one API is how systems end up with a browser for pages that a text extractor could
read.

---

## 2. The landscape

Prices are list, per 1,000 requests unless noted, as of 2026-11-21. Always verify on the provider's
current price sheet. **v1 uses Tavily and Parallel via MCP; the rest of this landscape is background,
not a commitment.**

### 2.1 Search and similarity

| Provider | Price | Index/approach | Result shape | Notes |
| --- | --- | --- | --- | --- |
| **Exa** | Lite $4; Auto $7; Deep $12; Deep-reasoning $15 | neural/embeddings over its own index | ranked URLs + highlights/text/summary | `findSimilar` is unique; contents included up to 10 results |
| **Parallel** | Turbo/Fast $1; Basic/Advanced $5 | own web-scale index | objective + keyword queries → excerpts | strongest hard-search accuracy; token-efficient |
| **Brave** | Search $5; Answers $4 + tokens | independent 30B+ page index | web results / LLM context | independent index; good source support |
| **Tavily** | $8 per 1k credits (basic 1, advanced 2) | RAG-oriented | results + extracted content + answer | easy, widely integrated; weaker on hard multi-hop |
| **Perplexity** | Search $5; Fast $1 | own index | ranked results + page text snippets | fast/cheap; 20 results; search-only |
| **Linkup** | $5 standard; $6 sourced answer; $50 deep | premium data partners | sources/snippets, sourced answer, structured | deep mode for hard research; fetch $1/1k |
| **Google grounding** | 5k free/month, then $14/1k | Google Search, model-integrated | synthesized answer + inline citations + search calls | convenient; limited raw-result control |

### 2.2 Read/extract

| Provider | Price | What it does | Notes |
| --- | --- | --- | --- |
| **Exa Contents** | $1/1k pages per content type | text, highlights, summary; JS/PDF handling | same call as search; `maxAgeHours` for freshness |
| **Firecrawl** | 1 credit/page; JSON +4; injection check +4 | scrape/crawl/map/search/interact | $99/100k credits ≈ $1/1k pages; good fallback |
| **Jina Reader** | metered; free/low-volume tier | URL → markdown; browser engine, selectors, OCR | `r.jina.ai`; good for quick extraction |
| **Parallel Extract** | included in search tiers / extract API | page excerpts/full content | pairs with Parallel Search |
| **Browserbase** | $0.10–0.12/browser-hour; fetch $0.5–1/1k | headless browsers, captcha, stealth | overkill unless JS-gated |

### 2.3 Browsing

| Provider | Price | When |
| --- | --- | --- |
| **Browserbase** | $0.10–0.12/browser-hour + proxies | JS-heavy, interactive, captcha |
| **Firecrawl `/interact`** | 2 credits/browser minute | light interaction, screenshots |
| **Steel / Browser Use** | usage-based | open-source/self-host alternatives |
| **Playwright on Cloud Run** | infra cost | only if we must own it; not v1 |

A browser is a **fallback for a specific URL**, not the agent's primary interface. It is slower,
more expensive, harder to secure, and harder to cite than an extractor.

---

## 3. Accuracy and cost evidence

Search API benchmarks disagree because they use different agents, questions, and judges. The useful
signal is the spread and the cost per successful task, not a single winner.

### 3.1 Parallel's vendor benchmark (biased, but detailed)

On a 50-question BrowseComp sample, September 2026, same agent, varying only the search API
([Parallel, 2026](https://parallel.ai/articles/best-ai-search-for-agents)):

| Tool | Frontier tier | Low-cost tier |
| --- | ---: | ---: |
| Parallel Advanced / Fast | **74%** | 44% at $11.8 per 1k questions |
| Perplexity Search | **74%** at $275 per 1k questions | 46% at $37.1 |
| Exa Auto | 70% at $971 per 1k questions | 36% |
| Tavily | 66% | 32% |

Parallel is the author, so read it as a vendor claim. The interesting part is the cost spread: the
same agent scores very differently depending on the retrieval tool, and the most expensive run is
not the most accurate.

### 3.2 Independent indices

- **Artificial Analysis Search Index** (November 2026, fixed GPT-5.6 Luna agent): Parallel Advanced
  #1 at 83; Parallel Fast 82; Exa Auto and Perplexity Medium 80; Brave LLM Context 75. Parallel used
  ~82k model tokens per task vs Exa ~155k — token efficiency is part of the cost.
- **AIMultiple Agentic Search API Benchmark** (November 2026): Parallel Advanced 87.0% answer
  accuracy, Exa Fast 82.6%, Brave 77.9%; Perplexity fastest/cheapest per correct answer; Brave had
  the highest share of source-supported excerpts (96.8%).
- **Vals AI Web Search Index** (2026-11-17): Claude Opus 5.5 + Parallel Fast 57.5% at $2.27/task;
  Anthropic native search 53.7% at $3.48.

The convergence that matters for v1: **Parallel is strongest on hard, multi-hop factual search;
Tavily is the simpler RAG-oriented retrieval layer.** Discovery needs both: Tavily as the default,
Parallel for broad/hard threads and a second view of the web.

### 3.3 What benchmarks miss for discovery

BrowseComp asks "find this fact." Discovery asks "what would this person find interesting next?"
A provider can win BrowseComp and still return the same five SEO listicles for every query. The
discovery eval must measure:

- novelty relative to the user's existing captures;
- source diversity;
- excerpt usefulness (can the model write a grounded `why_this`?);
- URL validity and canonicalization;
- cost per **useful candidate**, not per request.

---

## 4. Recommendation

### 4.1 v1 stack

| Job | Provider | Why |
| --- | --- | --- |
| Search, default | **Tavily Search, `basic`, 20 results** | measured default; advanced mostly changes ranking/snippets/context, not unique high-value candidates; one-third the credits |
| Search, second | **Parallel Search via MCP** | broad/hard threads and index diversity |
| Search, escalate | **Tavily `advanced`** | only for ambiguous/hard queries or when snippet depth must support `why_this` |
| Read | **Tavily Extract**; Parallel Extract fallback | same vendors; no extra reader dependency |
| Similarity | **Tavily semantic query** | no separate similarity vendor in v1 |
| Entity | **Wikidata/Wikipedia** | canonical ids, aliases, related entities; free |

### 4.2 Add after the bake-off

- **No third search provider in v1.** Add one only if the two-provider eval shows a recall or
  diversity ceiling.
- **No browser in v1.** Add browser tooling only for a named set of JS-gated domains; never as the
  default reader.

### 4.3 Why two providers

A single index gives a single view of the web. Tavily is the default for per-user discovery;
Parallel via MCP is the second view for broad/hard threads. The tool layer normalizes results so the
model does not care which provider answered. Two is enough for v1; breadth beyond that is a
distraction until the eval proves a ceiling.

### 4.4 Measured Tavily decision (2026-11-23)

The 50-capture eval supports **basic as the default**:

- Advanced rarely adds a high-value candidate basic lacks: **8 of 245** combined-pool synthesis
  cards were absent from the basic pool; **105 of 113** dropped cards were available and simply not
  selected.
- Use **all three** illumination-sourced queries. Q1 alone supports ~49% of final cards; Q1+Q2 ~80%;
  all three 100%. Q3 contributes ~20% unique cards.
- Basic-only synthesis is roughly **59% cheaper per capture**. The remaining quality gap is
  secondary research/essay depth, not primary objects.
- Tavily remains a relevance engine; the planner still supplies alternate angles and the verifier
  still filters source quality.

Evidence: [eval/websearch_202611/README.md](../eval/websearch_202611/README.md).

### 4.5 Parallel measured (2026-11-23)

Full 50-capture runs exist for Parallel `basic` and `advanced`:

- 100 requests, 2,000 results, 0 search errors.
- One request per capture: 3 illumination queries, 20 results, `max_chars_total=50000`,
  `client_model=gemini-3.8-flash`.
- Search cost: **$0.015/capture** for `basic`/`advanced`, vs **$0.024** for Tavily basic.
- Pilot: `basic` preserved exact objects best; `advanced` won on research depth; `fast` was rejected
  as the default because it collapsed the two-topic 538 capture to one facet.

Runs: raw provider JSONL is local under `eval/websearch_202611/providers/`; frozen inputs are under
`eval/websearch_202611/inputs/parallel-basic/` and `.../parallel-advanced/`.

### 4.6 Capture-level walkthrough notes

Table notation: `[P1]`–`[P5]` / `[T1]`–`[T5]` is the link's rank in the other provider's top five.
`[P+]` / `[T+]` means present elsewhere in that provider's candidate set; `[—]` means absent.
Canonicalize duplicate variants (`/comments`, trailing slash, tracking params) before matching;
otherwise a rank-1 comments page can hide behind a rank-4 article URL.

### Walkthrough tally

Across the 50 captures below: **29 Parallel, 13 neutral, 8 Tavily**. Counts come from the first
provider named in each verdict; `neutral` means no clear edge. This is a subjective synthesis audit
over frozen pools, not a retrieval benchmark or a provider decision.

**Capture 100 — Cousteau / Conshelf II: Tavily basic.** Tavily preserved the YouTube documentary
and a film-specific page. Parallel basic's only film result was a Film at Lincoln Center Blu-ray
purchase page at rank 20; Parallel advanced returned no film/video page despite the query
`Jacques Cousteau World Without Sun documentary`. The YouTube miss is a real retrieval gap, not a
purchase-link substitution. Parallel's Lapham's/Scuba Hall context was stronger, but the capture is
a still from *World Without Sun*, so the primary artifact wins. Full subjective synthesis audit is
still pending; this is evidence, not a provider switch.

**Capture 138 — Sutskever 30-paper reading list: Tavily basic.** Parallel returned listicles and
repos (Aman, maxpool, a GitHub markdown list) but missed ResNet and the Transformer. Tavily included
the arXiv ResNet paper and Google's Transformer post. Parallel's annotated list is good context, but
the capture is about the papers themselves, so Tavily wins.

**Capture 169 — Mies / Barcelona-chair interior: Parallel basic.** Parallel identified the exact
Tapiovaara **Maija 30** lamp at Santa & Cole and supplied manufacturer pages for the Barcelona and
Eames chairs. Tavily kept the Lilly Reich co-design credit and the Eames Foundation archive, but its
Tapiovaara results were generic and never identified the lamp. Parallel wins on object coverage;
Tavily wins on attribution.

**Capture 199 — David Lynch’s sixteen favorite films: Parallel basic.** Both found the Open Culture
list. Parallel replaced Tavily's Wikipedia/Substack filler with BFI, Senses of Cinema, Something
Curated, and Far Out, all tied to Lynch's influences. Tavily's BFI list was about *Twin Peaks*, not
the sixteen-film montage. Clear Parallel win.

**Capture 276 — “How Complex Systems Fail”: Parallel basic, narrow.** Both led with the canonical
paper. Tavily kept John Allspaw's Kitchen Soap WebOps analysis and Cook's career memoir. Parallel
leaned into failure mechanics and the systems literature: the morning paper, Uptime Institute,
Psych Safety, and an Oxford resilience chapter. Tavily wins on Cook the person; Parallel wins on the
systems literature.

**Capture 306 — Milton, “Sonnet 19”: neutral.** Both led with the Poetry Foundation text. Tavily
kept Wikipedia, a general analysis, a Connotations essay, and a full-text copy. Parallel dropped
Wikipedia for a Cambridge close reading, the Poetry For All episode, and a Mayo Clinic Proceedings
article on Milton's blindness. Parallel was more varied; Tavily was conventional. Neither stack is
clearly better.

**Capture 350 — Edificio Bacardí lobby: neutral.** Neither stack found an exact lobby image or
warned about it. Tavily was more legible: Modern Magazine, ArtDeco.org, a direct PIII article,
Wikipedia, and a general 1930s Cuba video. Parallel was more specific to the interior: the SAH field
report describes the lobby firsthand, Prensa Latina has photos, and the JAE PDF is scholarly.
Parallel's Yachana card is opaque — the source is a legitimate peer-reviewed article, but the model
surfaced the journal name instead of the article title. Tavily's YouTube card is weak. No clear edge.

**Capture 374 — Paul McCartney at High Park Farm: Parallel basic, narrow.** Parallel had the
strongest single match — Far Out's candid images of Paul with his camera taken by Linda — plus the
official High Park Farm Q&A and the exact Ravelry sweater. Tavily kept Linda's own "Paul, Scotland,
1970" essay and the sweater/farm trail, but was more about Linda's photography than the specific
Paul-with-camera image.

**Capture 402 — Melville, *Pierre* (Evergreen paperback): Tavily basic.** Neither stack had the
exact Evergreen jacket, and neither warned. Tavily was clearly better on the cover: Roy Kuhlman's
design page, PRINT's Kuhlman essay, and Post45's Grove Press avant-garde cover history, plus the
Gutenberg text and a strong Pistelli review. Parallel had the Evergreen series list and a good LRB
review, but fell back to Wikisource and melville.org.

**Capture 460 — *The Island of Books* cover: Tavily basic.** Both stacks reviewed the novel and
placed Fortier. Tavily added the Mont-Saint-Michel cartulary and a manuscript-discovery story,
connecting to the novel's 15th-century thread. Parallel added translation coverage and a CBC event
page, but no Mont-Saint-Michel history. Tavily was the better book-plus-place stack.

**Capture 475 — Plutarch timeline: Parallel basic, narrow.** Both warned that the exact timeline
graphic was absent; four cards were shared. Tavily's differentiator was the Claremont literary
essay; Parallel's was the Bryn Mawr review of *Plutarch's Lives: Parallelism and Purpose*. The BMCR
review is more directly about chronological/thematic networks, but the margin is small.

**Capture 490 — Zeckhauser, “Investing in the Unknown and Unknowable”: Parallel basic, narrow.**
Both led with the paper. Parallel was more investor-theory specific: Pascal Unger's venture/AI
recommendation, Greenbackd's maxims, and Larry Summers's SSRN comment. Tavily kept the paper, a
summary, a sidecar-investing application, the Farnam Street interview, and Wikipedia. Parallel had
the sharper analytical set; Tavily was easier to enter. Verification note: Parallel's P1
(`scholar.harvard.edu/.../investing_in_unknown_and_unknowable.pdf`) returns **403 Access Denied**;
Tavily's T1 CFA PDF is the working copy (200, `application/pdf`, 1.7 MB).

**Capture 498 — Kipling's study at Bateman's: Parallel basic, slight lean.** Both led with the
National Trust. Parallel added the Kipling Society and Homes & Antiques, giving the house real
literary and architectural context. Tavily kept Wikipedia and a YouTube house visit. Parallel had
the stronger editorial stack; Tavily's YouTube was genuinely useful, so this is a YouTube test case
and only a slight Parallel lean.

**Capture 504 — Cirque of the Towers relief map: Parallel basic.** Parallel found the exact
shadedrelief 3D map; Tavily's primary was a maps.com product page. Both kept the Tom
Patterson/cartographic-method context, but Tavily lacked the actual map. Clear Parallel win on the
object.

**Capture 538 — Nietzsche / New Objectivity graphic: Parallel basic, slight lean.** Both warned that
the exact painting was unidentified. Parallel had the full text plus LACMA, Wikipedia, and Art in
Context, giving broader art coverage directly tied to the image. Tavily had strong Artforum and
Daily Philosophy cards, but its Ketterer definition was weak. Parallel's duplicate *Beyond Good and
Evil* copy keeps the edge slight.

**Capture 541 — “Wifejak” illuminated-manuscript parody: Parallel basic.** Parallel found the exact
Know Your Meme image and added medieval-meme context from Tulane and Lampoon. Tavily had the original
X post and a YouTube explainer but no exact image. Parallel was the better artifact-first stack;
Tavily's YouTube card was the weakest.

**Capture 683 — *Wake in Fright*: Parallel basic.** Parallel replaced Tavily's Wikipedia/generic
cards with NFSA, Senses of Cinema, The Conversation, and Ebert — a much stronger film-critical stack.
Tavily kept the trailer and BFI list. Parallel was better for criticism; Tavily was better for
primary footage.

**Capture 714 — Retail/dining chains vs home values: Parallel basic.** Both missed Sunderji's
original analysis, and neither warned. Tavily's first card was coverage of Sunderji's exact study,
but it is a secondary summary; Parallel had the stronger research set (MDPI, SSRN, ScienceDirect)
and better captured the economic-analysis frame.

**Capture 728 — Joseph Conrad photographic study: Parallel basic.** Parallel got the Culture.pl
portrait gallery and the Art Fund bust; Tavily drifted toward Conrad's literary biography and *Heart
of Darkness*. Parallel was better on the portraiture object. Both warned that the exact six-panel
study was missing.

**Capture 730 — QJE Bronze Age trade paper: Tavily basic, narrow.** Both included the paper.
Tavily had the free author PDF; Parallel had the QJE version and correctly flagged it paywalled.
Parallel paired it with Sciences Po, Archaeology, and Livius; Tavily added the Walters tablet, WaPo
narrative, and Wikipedia. Tavily was better on access to the exact paper; Parallel was better on the
archaeological context. Parallel's QJE page was candidate rank 1; the free author PDF sat at
candidate rank 17 unselected, and the synthesis put the Maximum Progress summary first.

**Capture 742 — Cairo/Giza urban contrast: Parallel basic.** Parallel was dramatically better on the
urbanism: Meridian, Archis, UNESCO, MERIP, and a satellite study. Tavily was more visual/tourism: a
satellite image, National Geographic, Designboom, a tourism-development paper, and Wikipedia.
Neither had the exact photo, but Parallel actually addressed the city/pyramid contrast.

**Capture 743 — Chopin Nocturne Op. 15 No. 1: neutral.** Both failed the 39/48 joke: neither included
the StackExchange/meter explanation. Parallel's cards were more specific to Op. 15 No. 1; Tavily's
were broader. Tavily warned that the joke was missing; Parallel silently substituted generic
Nocturne material. Neither stack clearly wins.

**Capture 747 — *Tank Wars*: neutral.** Tavily kept a playable DOS copy and a gameplay video;
Parallel had a playable ClassicReload copy plus Giant Bomb and a VCF forum thread. Tavily's fourth
card is a fan/developer blog about the game, **not** Kenneth Morse's own account — the post
explicitly asks how to contact Morse. With that correction, neither stack has a clear edge.

**Capture 758 — Schridde Motorola “House of the Future”: neutral.** Tavily kept Flashbak's campaign
image set and the Smithsonian/Googie context. Parallel substituted broader mid-century essays but
still covered the visual culture. Tavily is more specific; Parallel is broader. No clear edge.

**Capture 762 — Klossowski, *The Baphomet*: Parallel basic, slight.** Parallel traded Tavily's
Artforum/Minerva art-theology frame for Publishers Weekly, Dalkey, and PhilPapers. That was a better
literary/philosophical stack; Tavily was better on art. Parallel was slightly stronger for the novel.

**Capture 764 — Charles Dowding YouTube channel: Parallel basic.** Parallel added RHS's independent
advice and dropped Saveur/Wikipedia; Tavily kept the official guide and a video. Parallel was the
better balanced no-dig stack, with creator, overview, and institutional context.

**Capture 766 — Gary Bernhardt, Kernighan's Law / vibe coding: Tavily basic.** Both missed
Bernhardt's specific post. Tavily warned and selected Destroy All Software; Parallel returned
Destroy All Software at candidate rank 20 but did not select it or warn. That is a selection/warning
failure, not a retrieval miss; Tavily still wins on author context.

**Capture 767 — Solar-powered monarch transmitters: neutral.** Parallel replaced Tavily's news/video
slots with Audubon and Vermont Public, strengthening the research frame; Tavily kept the tagging demo
and Global News. Parallel was better on context, Tavily on the demonstration. No clear edge.

**Capture 768 — Surrealist painting / insomnia: Parallel basic.** Both warned the exact painting was
unidentified. Parallel used stronger institutional art sources (Royal Academy, Tate, Arts Society);
Tavily had more specific insomnia/dream essays. Parallel was better authority; neither solved
identification.

**Capture 769 — Australian 8th Division, Singapore 1941: neutral.** Parallel got the primary PDF and
AWM/Anzac archives but duplicated nma.gov.au and only had four domains; it warned honestly. Tavily
was broader and more accessible. Parallel was better on archival depth; Tavily was better UX.
Neither stack clearly wins.

**Capture 770 — Gödel and empiricism: Parallel basic, lean.** Parallel had the stronger philosophical
frame: Chaitin interview transcript, Edge, Prospect, and SEP. Tavily kept NDPR, arXiv, Marginalian,
and Wikipedia. Only Tavily warned that Lev Dusseljee's cited paper was absent; Parallel did not, but
its Chaitin transcript supplies the primary anecdote. Source quality carries the lean to Parallel.

**Capture 774 — *Rom* #48 cover: Parallel basic.** Parallel had GCD's exact #48 record, Bucky's issue
review, ComicsAlliance history, and a reading order. Tavily was mostly fan blogs and Wikipedia.
Parallel clearly won on the specific issue.

**Capture 775 — San Francisco North Beach, 1982: Parallel basic, lean.** Tavily's Flickr result is a
different 1976 photo of the same Tower Records, not the capture image. It does have the exact
December 11, 1982 Blasters setlist. Parallel has 1970s/80s North Beach photos, the English Beat 1982
page, Tower Records history, and skyline context. With the false exact-photo claim removed, Parallel
has the better context stack.

**Capture 778 — EmbeddingGemma 2: Parallel basic.** Parallel used DeepMind and Google AI first-party
sources; Tavily used the Google Developers Blog and a YouTube explainer. Parallel was more
authoritative; Tavily was more accessible. Both kept arXiv and Hugging Face.

**Capture 779 — Princess Cafe linen postcard: Parallel basic.** Parallel got Postcardy, the local Post
Bulletin story, Teich, and the Newberry archive; Tavily had the family obituary and Collectors
Weekly. Parallel was better on the postcard/archive object; Tavily was better on local family
history.

**Capture 780 — MIT Media Lab wearable computing: neutral.** Parallel built a stronger history of
WearComp/WearCam with Mann, Toronto, Tech Review, and CHM; Tavily kept the MIT project roster and
Starner/Wikipedia. Tavily was better on the exact people; Parallel was better on context. No clear
edge.

**Capture 781 — Posner, “A Theory of Negligence”: Parallel basic.** Parallel was more academic: LSU
primer, UChicago Law Review, Wright, and UBalt risk-utility; Tavily was more accessible with
Wikipedia and a memoir. Parallel was stronger for the paper's legal debate.

**Capture 784 — Myspace Tom profile picture: neutral.** Both got the exact Myspace profile. Parallel
added Wired's oral history; Tavily added Architectural Digest's photographer profile. Neither stack
has a clear edge.

**Capture 788 — James Cameron, Challenger Deep: Tavily basic, lean.** Tavily kept the official
systems page, WHOI, the maritime museum, and a YouTube tour; Parallel added National Geographic,
USNI, and a ScienceDirect depth study. Parallel was stronger on research; Tavily was stronger on
the submersible itself and visual access. Lean Tavily.

**Capture 789 — “remark.pdf” Riemann Hypothesis claim: Parallel basic.** Parallel was more technical
and verification-focused (Lean 4, IHES, Quanta, Waterloo); Tavily was more mainstream (Nature,
Anthropic, press). Parallel better addressed whether the proof was real; Tavily had more context.

**Capture 790 — Wim Wenders, Butte, Montana 2003: neutral.** Parallel put four of five cards on the
same *Places, Strange and Quiet* exhibition/series: Aesthetica, Design Observer, AnOther, and
Wenders' official gallery. They add different roles — review, curator interview, primary gallery —
but over-concentrate one object. Tavily was more film-context heavy (Sony, Vantage, LA Times) and
less photo-specific. Redundancy offsets Parallel's specificity.

**Capture 792 — Kissinger, “The Meaning of History”: neutral.** Both used the thesis reader, Crimson,
and Kissinger Rule. Parallel added Hoover and Foreign Affairs; Tavily added Providence and SAIS.
Parallel was stronger on retrospective assessment; Tavily on the thesis institution. No clear edge.
Format note: Parallel's P1 linked the raw `.md` source; Tavily's T1 linked the rendered HTML, which
is the better card. Neutral overall, but the format issue is queued.

**Capture 794 — Abel Ferrara, *The Blackout*: neutral.** Parallel was review-heavy (Screen Slate,
Adrian Martin, Senses, AV Club); Tavily had Metrograph and Ferrara's own interview. Tavily was better
on the director/primary voice; Parallel was better on criticism. Neither stack clearly wins.

**Capture 795 — *The Umbrellas of Cherbourg*: Parallel basic.** Parallel got Film Comment,
Rosenbaum, Reelstreets, and Criterion; Tavily had the exact Vimeo clip and Criterion. Parallel was
better on Demy/colour/locations; Tavily was better on the exact scene.

**Capture 796 — Leyendecker Thanksgiving illustration: Tavily basic, narrow.** Parallel brought
Rockwell Center, JSTOR Daily, NBC, and LOC to the Thanksgiving-football context; Tavily kept
Artforum, Art Blart, and the Post archive. Parallel was more historical; Tavily was more art-critical
and closer to the exact cover.

**Capture 797 — Jefferson to Adams, 1812: Parallel basic.** Parallel found the Founders primary
letter, Lapham, Monticello libraries, and Encyclopedia Virginia; Tavily had the NH Center letter,
Constitution Center, and YouTube. Parallel was better on the primary source and reading life.

**Capture 798 — *The Hunt for Red October*: Parallel basic.** Parallel added USNI, National Interest,
and FlickFilosopher; Tavily kept Rolling Stone and the trailer. Parallel was stronger on film
criticism/naval context; Tavily on cast memory and primary footage.

**Capture 800 — Raymond Chandler, 1953 letter: Parallel basic.** Parallel found Letters of Note and
The New Yorker, plus Crime Reads and Quote Investigator; Tavily had the archive, Criminal Element,
and Wikipedia. Parallel was better on the primary letter and literary context.

**Capture 811 — Katsuya Terada, Link illustration: Parallel basic.** Parallel added the Time
Extension interview, Zelda Dungeon's original-art page, and Zelda Wiki; Tavily kept Nintendo Life and
Wikipedia. Parallel was better on the artist's own voice and the original art.

**Capture 815 — NVIDIA reinstates Jensen Huang: neutral.** Parallel's warning called the event
"future-dated narrative reporting," which was misleading; Tavily had NYT/BBC/YouTube. Parallel had a
stronger timeline (ABC, NBC) but weaker trade sources and a stale caveat. Neither stack clearly wins.

---

## 5. Tool contracts

The agent sees a small, stable interface; providers are implementation details.

### 5.1 `discovery_search`

```json
{
  "objective": "Find recent long-form writing about Japanese joinery and repair aesthetics",
  "queries": ["japanese joinery repair", "kintsugi woodwork", "wabi sabi furniture"],
  "recency_days": 365,
  "domains": ["example.com"],
  "num_results": 10
}
```

Returns:

```json
{
  "results": [
    {
      "result_id": "exa:abc123",
      "title": "...",
      "url": "https://...",
      "canonical_url": "https://...",
      "source": "example.com",
      "published_at": "2026-03-04",
      "excerpt": "...",
      "provider": "exa",
      "score": 0.82
    }
  ],
  "provider": "exa",
  "cost_usd": 0.007
}
```

Rules:

- Normalize `canonical_url` and strip tracking parameters before returning.
- Include `result_id`; the model must use it in `url_ref`, not the raw URL.
- Truncate excerpts to a token budget; include a hint if more is available.
- Return provider/cost for the run ledger.

### 5.2 `discovery_similar`

```json
{"seed_url": "https://...", "seed_text": "...", "num_results": 10, "recency_days": 730}
```

No dedicated `findSimilar` in v1. For a seed page, extract its text and run Tavily semantic search;
for seed text, pass it as the query. The result shape is the same as `discovery_search`.

### 5.3 `discovery_read`

```json
{"url": "https://...", "focus": "the argument about repair and sustainability", "max_chars": 12000}
```

Returns:

```json
{
  "page_id": "page:def456",
  "url": "https://...",
  "canonical_url": "https://...",
  "title": "...",
  "published_at": "2026-03-04",
  "content_markdown": "...",
  "highlights": ["..."],
  "content_hash": "sha256:...",
  "fetched_at": "...",
  "status": "ok"
}
```

Rules:

- Prefer highlights for the focus; fall back to bounded markdown.
- If the page redirects to a homepage or a soft-404, return `status: "soft_404"` and do not let the
  model recommend it.
- Cache by URL + content hash; respect `maxAgeHours`.
- Block private IPs, metadata endpoints, `file://`, and non-HTTP schemes (SSRF).
- Cap content size and content types; do not execute scripts.

### 5.4 `discovery_entity`

```json
{"name": "Japanese joinery", "type": "concept", "language": "en"}
```

Returns canonical id, label, description, aliases, type, related entities, and source URLs. Start
with Wikidata/Wikipedia; add domain APIs (TMDB, OpenLibrary, MusicBrainz, Spotify) when the entity
type warrants it.

### 5.5 `discovery_seen`

```json
{"url": "https://...", "entity_id": "wikidata:Q..."}
```

Returns `seen`, `saved`, `dismissed`, `captured`, with capture ids and timestamps. This is the
cheapest way to enforce novelty and avoid repeat exposure.

### 5.6 `discovery_propose`

The only write-shaped tool: a typed array of items with `url_ref`, `evidence_refs`, `entity_refs`,
`why_this`, and a confidence. It does not write to the database directly; it returns a proposal to
the pipeline, which verifies and persists.

---

## 6. URL verification pipeline

This is the part that turns a search result into a trustworthy discovery.

```mermaid
flowchart LR
  R[raw result] --> C[canonicalize]
  C --> D{seen / dup?}
  D -- yes --> X[drop]
  D -- no --> L[liveness]
  L --> S{soft-404 / homepage?}
  S -- yes --> X
  S -- no --> Q{domain reputation}
  Q -- bad --> X
  Q -- ok --> G[quote grounding]
  G --> E[entity check]
  E --> F[freshness / safety]
  F --> P[persist ready]
```

Checks:

| Check | Implementation | Failure |
| --- | --- | --- |
| Canonicalization | lowercase host, strip `utm_*`/`fbclid`/`gclid`, resolve redirects, normalize slash | use canonical for dedup |
| Liveness | GET with timeout, follow ≤5 redirects | `dead`, `timeout` |
| Soft-404 | final URL is root, title/body matches site root, known patterns | `soft_404` |
| Domain reputation | allow/deny lists, TLD heuristics, parked-page patterns, malware feed | `blocked` |
| Ad/popup density | count ad-tech markers (AdThrive/Raptive, DoubleClick), sticky ad units, subscribe modals in fetched HTML; cache by domain | `ad_heavy`; downrank, never card 1 |
| Quote grounding | normalize whitespace, find span in fetched text | `ungrounded` |
| Entity | resolve to canonical id; reject ambiguous | `ambiguous` |
| Seen | URL/canonical/entity in captures/items/feedback | `seen` |
| Freshness | published_at within thread window | `stale` |
| Safety | classifier for unsafe content; allowlist for sensitive topics | `unsafe` |
| Paywall/auth | detect login wall; do not bypass | `unreadable` |

Retain rejected items with a reason. They are the eval's negative examples and the debugging trail.

Provider result fields do not carry an ad/popup signal: Tavily's `score` is relevance (the
Interesting Literature result scored 0.73), and Parallel exposes rank only. Ad density must come
from a fetch-time check or a cached domain-quality record, not from the search response.

**Status: deferred, not actionable now.** Current synthesis is search-only and neither provider
returns page-quality metadata. Revisit when the verification pipeline fetches pages or we add a
cached domain-quality record.

---

## 7. Security and privacy

### 7.1 Prompt injection

Every fetched page is untrusted. The defenses are structural:

- **No write tools.** The agent cannot save, follow, send, or mutate.
- **Fixed verbs.** Only search/similar/read/entity/seen/propose.
- **Data, not instructions.** Label fetched content as evidence; never concatenate it into the
  system prompt as instructions.
- **Structured output.** The final proposal is a schema; free text is bounded.
- **URL provenance.** The model cannot emit an arbitrary URL; it references a tool result.
- **Quarantine reader.** Prefer highlights/extracts; strip scripts, hidden text, and HTML comments;
  cap length.
- **Domain reputation + allowlist.** Block known spam, malware, parked domains, and URL shorteners
  that hide the destination.

The residual risk is **selection**: injected content can try to make itself rank higher or crowd out
other sources. Mitigations: provider diversity, deterministic scoring, source caps per domain, and
user feedback. The security literature is explicit that design patterns lock the action but not the
argument ([ARMO, 2026](https://www.armosec.io/blog/design-patterns-for-securing-llm-agents)).

### 7.2 SSRF and fetch safety

- Allow only `http`/`https`.
- Resolve DNS and block private/link-local/loopback/metadata IP ranges; re-check after redirects.
- Cap redirects, response size, and content types.
- Do not forward cookies or auth headers to arbitrary domains.
- Use a dedicated egress identity/proxy for fetches.
- Rate-limit per domain and globally.

### 7.3 Privacy

- Do not send raw captures, annotations, or user identifiers to search providers.
- Abstract queries where possible; keep the specific context in the model, not the query.
- Log ids/hashes, not full prompts, in production.
- Give the user a way to inspect/delete their taste profile and discovery history.
- Respect `robots.txt`; identify the bot where required.
- Link out; do not republish full content. Keep an allow/deny list per domain.

---

## 8. The web-access bake-off

### 8.1 Design

- **Queries:** 20–30 synthetic discovery threads derived from real snapshots, stratified by domain
  (media, place, product, idea, person).
- **Providers:** Tavily Basic/Advanced and Parallel Fast/Advanced via MCP.
- **Fixed:** the agent, model, prompt, and verifier. Only the search tool changes.
- **Measure:** relevance@10, novelty@10, source diversity, excerpt sufficiency (can a model write a
  grounded why?), URL validity, latency p50/p95, cost per request, cost per useful candidate.
- **Runs:** 2–3 per query; report medians and ranges.
- **Human check:** 50–100 results rated by two people; calibrate an LLM judge against them.

### 8.2 Decision rule

Pick the provider with the best **cost per useful candidate**, not the best raw accuracy. A provider
that returns 10 valid, diverse, excerpt-rich results for $0.007 beats one that returns 10 marginally
better results for $0.05.

### 8.3 What would change the answer

- If Tavily misses too much of the long tail, weight Parallel more.
- If excerpts are too thin for `why_this`, add a read step or use the other provider's extractor.
- If latency dominates, use Tavily Basic or Parallel Fast.
- If cost dominates, cache aggressively and reduce searches before changing providers.
- If JS-gated pages are essential, add a browser fallback for a named domain list.

---

## 9. Recommendation summary

1. **Tavily Search/Extract** as the default discovery provider.
2. **Parallel Search via MCP** as the second provider for broad/hard threads.
3. **Wikidata/Wikipedia** for entities.
4. **No third provider** in v1; add one only if the eval shows a ceiling.
5. **No browser** in v1; add it only for a named, valuable domain set.
6. **No free-form URLs**; every item references a tool result.
7. **Verify before persist**; rejected items are eval data.
8. **Cache provider responses per user**; no cross-user discovery pool.
9. **Respect privacy and `robots.txt`**; link out, don't republish.

---

## 10. Open idea — YouTube-specific search verb

**Status:** Proposed; not designed, approved, or scheduled.

Evidence from capture **100** (Cousteau / Conshelf II): the query set included
`Jacques Cousteau World Without Sun documentary`. Tavily found the YouTube documentary. Parallel
`basic` returned only the Film at Lincoln Center Blu-ray purchase page at rank 20; Parallel
`advanced` returned neither the video nor a film page. That is a retrieval/ranking gap, not a prompt
or query gap.

Second test case: capture **498** (Kipling's study at Bateman's). Tavily's YouTube house visit was
genuinely useful; Parallel had the stronger editorial stack but no video. The capture is not about a
film, so this tests whether a video-specific verb should trigger on place/space visits too.

Idea: when a capture clearly concerns a film, performance, demo, music video, lecture, or other
audiovisual artifact, have the planner emit a dedicated video query and execute a
**YouTube-specific search verb** instead of hoping a general web search ranks YouTube.

Possible shapes:

| shape | description | tradeoff |
| --- | --- | --- |
| `discovery_youtube_search(query, max_results)` | dedicated tool using the YouTube Data API or another video index | strongest video intent; new dependency, quota, auth |
| source-filtered search | Tavily/Parallel with `include_domains: ["youtube.com"]` | no new provider; still inherits the provider's video ranking |
| general search + video verifier | run normal search, then verify/select video results | cheapest; current approach just missed the video |

Open questions:

- Is YouTube search worth a separate tool, or is a domain-filtered provider call enough?
- YouTube Data API quota/cost vs Tavily/Parallel domain filtering.
- Do we need transcripts? If yes, that is a separate Extract/transcript step.
- How does the planner decide audiovisual intent without over-triggering on every capture?
- Verification: reject reaction videos, SEO aggregators, trailers when the capture is about the film
  itself, and region-locked/unavailable videos.

Do not add a YouTube API dependency or key without explicit approval.

---

## 11. Follow-ups — prompt, format, and access

Keep discovery follow-ups here; do not distribute them into `plan/backlog.md` while this feature is
in flight.

- [ ] **Language preference in the synthesis prompt (v3.6 experiment).** Current prompt only bans
  non-English Wikipedia; Parallel exposes no language filter (`advanced_settings.location` is a
  country, not a language). Add a rule that prefers English when quality is comparable, allows a
  non-English primary/stronger source when its relevance is legible, and never uses non-English
  Wikipedia. Evidence: 460's Parallel stack includes a French *À bâbord* review; 350's Yachana card
  is a Spanish PDF. Gate on captures 350 and 460, then the 50-capture set.
- [ ] **Resolve raw PDFs to landing pages/DOIs.** Parallel returns `url`, `title`, `publish_date`,
  and `excerpts` only — no content type or language. Detect PDFs with HEAD/GET (`Content-Type:
  application/pdf`, `Content-Disposition`), resolve OJS `/article/download/<id>/<file>` to
  `/article/view/<id>` or the DOI, and drop generic-title PDFs such as the `YACHANA` card.
- [ ] **Prefer rendered HTML over raw source files.** When the candidate set contains the same
  document in multiple formats, prefer the rendered/readable version for the card; raw `.md`, `.txt`,
  and `.tex` files are often unreadable in browsers. Evidence: 792 Parallel P1 linked
  `.../docs/kissinger_thesis.md`; Tavily T1 linked the rendered `.../kissinger_thesis.html`. Treat
  raw source as a fallback, not the primary card.
- [ ] **Named creator/source absence.** If the capture names a specific creator and artifact, and the
  exact source is absent, require a warning; do not let generic topical articles satisfy the stack.
  If the creator's homepage is present but its title/snippet is generic, resolve it to the specific
  post or treat it as context, not a card. Evidence: 766 Parallel had `destroyallsoftware.com` at
  candidate rank 20 with a generic screencast snippet; it selected five generic vibe-coding
  analyses and warned about nothing. Actionability unclear; likely needs both a prompt rule and
  candidate metadata.
- [ ] **Originality/access rule for papers and editions.** When the candidate set contains multiple
  copies of the same work, collapse them to one card: prefer the direct artifact over a summary, and
  the free full text over a paywalled publisher page; use the canonical/publisher page only when no
  free copy exists. Evidence: 730 Parallel ranked the Maximum Progress summary #1 and the paywalled
  QJE page #2, while the free author PDF sat at candidate rank 17 unselected; Tavily led with the
  free PDF. Test 730 and 490 (CFA vs Harvard PDF).
- [ ] **Synthesis prompt: say “candidate set,” and make object absence explicit.** The prompt says
  “candidate pool” four times; replace it with “candidates” / “candidate set” so the input is
  concrete. In the same edit, replace the exact-object bullet with “exact object or explicit
  absence”: category pages (publisher series, catalog, designer homepage) are context, not the
  object; if the exact cover/edition/artifact is absent, warn and rank evidence about it. Test 402
  and 350; expect warnings and no proxy-first stacks.

---

## Sources

- Tavily, *Search API* and *Extract API*, accessed 2026-11-21.
  https://docs.tavily.com/documentation/api-reference/endpoint/search
- Tavily, *Credits & pricing*, accessed 2026-11-21.
  https://docs.tavily.com/documentation/api-credits
- Parallel, *Search API quickstart*, accessed 2026-11-21.
  https://docs.parallel.ai/search/search-quickstart
- Parallel, *API pricing*, accessed 2026-11-21.
  https://docs.parallel.ai/getting-started/pricing
- ARMO, *Design Patterns for Securing LLM Agents Against Prompt Injection: What Every Pattern Leaves
  Open*, 2026-08-20.
  https://www.armosec.io/blog/design-patterns-for-securing-llm-agents
- OpenAI, *Building agents — safety*. https://developers.openai.com/api/docs/guides/agent-builder-safety

*Research provenance: primary provider docs fetched with `read`. Prices change; verify before
purchase.*
