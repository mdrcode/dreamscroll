# Synthesis review — 50-capture audit

**Audit:** user review of the first prototype (`synthesis1.md`), 2026-11-23.  
**Overall verdict:** **solid**. The main issues are source *role* and redundancy, not the card format.

## Global findings

### Official artifacts vs immediately useful content

The first pass over-rewarded “official” sources: publisher pages, scholarly book records, institutional
faculty pages, and primary filings. They are authoritative, but they are often **lookup** artifacts,
not something a user wants to browse next.

**Rule for the next pass:** official/primary sources get **one slot**, not automatic top billing.
Editorial articles, reviews, archives, YouTube, and well-written blogs should compete on equal
footing when they are the better browsing experience.

### Wikipedia vs Britannica

In this set there is **no clear case where Britannica was better than Wikipedia**. Wikipedia was
generally more comprehensive, better linked, and more current. Britannica is a reasonable concise
overview when Wikipedia is missing, but should not outrank it by default.

**Rule:** `en.wikipedia.org` > Britannica. Demote Britannica when an English Wikipedia article exists.

### Foreign-language Wikipedia

The first pass included non-English Wikipedia in both depths:

| capture | Wikipedia |
| ---: | --- |
| 350 | `es.wikipedia.org` |
| 743 | `war.wikipedia.org` |
| 747 | `de.wikipedia.org` |
| 795 | `fr.wikipedia.org` |

**Provider language metadata:** Tavily’s result objects expose `id`, `url`, `title`, `content`,
`raw_content`, `score` — **no language field**. Parallel’s Search result exposes `url`, `title`,
`publish_date`, `excerpts` — also **no language field**. Language must be inferred from the URL
(`*.wikipedia.org` subdomain) or the text. For synthesis, exclude non-English Wikipedia unless the
capture is explicitly about that language.

### Domain duplication

The first pass included two National Trust pages for 498 and two Wikipedia pages for several
captures. **Rule:** one URL per domain in a five-card stack unless there is a strong reason to
duplicate. Prefer the more interesting page.

### YouTube and forums

YouTube was under-used because the heuristic treated it as “social.” For music, gardening, talks,
and demonstrations, it is often the most useful browseable source. It should be eligible, not
auto-demoted.

### The `.ru` result in 374

`tweedhat.ru` is an English-language product page for a **replica** Jamiesons of Shetland sweater. It
is not malware or obvious spam, but it is commercial and not a good “next read.” Remove it from the
synthesis.

## Per-capture audit

| capture | review | resolution in `synthesis2.md` |
| ---: | --- | --- |
| 199 | Too exploitative of Lynch; not enough films; redundant. | Removed biography/celebrity cards; lead with New Yorker, films essay, Saragossa essay, Letterboxd, favorite-films list. |
| 306 | Slightly exploitative/redundant. | One overview, one close reading, one critical essay, one scholarly note, one reflective piece. |
| 350 | Spanish Wikipedia link is suboptimal. | English Wikipedia, ArtDeco.org, Modern Magazine, Getty CONA, LOC. |
| 374 | Good, but `.ru` link suspicious. | Removed the replica shop; kept Ravelry, Modernist Style, Wrensilva, REKNIT video, LindaMcCartney.com. |
| 402 | Wanted honest critique/review, not only scholarly review. | Added John Pistelli review; kept one scholarly piece plus Grove/Roy Kuhlman context. |
| 490 | Too many official institute links. | One HKS paper page; Wikipedia, Scuttlebutt, Antoine Buteau, 0to1 article. |
| 498 | Two similar National Trust links. | One NT history page; added BBC and Great British Life. |
| 743 | Too referential; wanted listening links. | Added complete Nocturnes video; IMSLP, Pianostreet, MuseScore, Wikipedia. |
| 764 | Wanted YouTube for Dowding. | Added masterclass video; official beginner guide, Joe Gardener, Wikipedia, Northern Gardener. |
| 766 | Not amazing. | Lead with Bernhardt’s Strange Loop talk and Destroy All Software video; IBM/Google/Kernighan context. |
| 768 | Bad / worthless. | Explicitly says no exact match; CUNY Freud/Surrealism, Artsy insomnia, Tate Bourgeois, Art Institute, ArtStory. |
| 775 | Bad. | Tower Records/North Beach focus: OAC, SFPL, Historic Pictoric, OHP PDF, Blasters setlist. |
| 778 | Google blog should rank higher. | Google Developers Blog is card 1; HF paper, DeepMind, alphaXiv, Turing Post. |
| 779 | Wanted the vibe/cultural milieu, not just location. | Post Bulletin history, Broadway-as-movie-set, LOC, Olmsted history, linen-postcard culture. |
| 788 | Wikipedia should rank ahead of Britannica. | Wikipedia James Cameron/Deepsea first; WHOI, Lemelson, National Geographic. |
| 794 | Link 5 useless. | Removed streaming/celebrity pages; Metrograph, Roxy, Crooked Marquee, Something Is Going to Happen. |
| 798 | Link 5 useless; others redundant. | Wikipedia, Decider, Stephen Silver essay, film89 review, TMDB listing. |
| 800 | Some redundancy. | Crime Reads, Gizmodo, Chris Routledge, Literary Review, Wikipedia; removed publisher/retailer. |
| 811 | Wanted the original Flickr source. | Flickr archive card 1; Nintendo Life, Kotaku archive, Cook and Becker, Zelda Dungeon. |
| 815 | Good. | Kept first-pass stack; no `synthesis2.md` generated. |

## Outputs

- `synthesis1.md` — original 50-capture prototype.
- `synthesis2.md` — second pass for the 19 criticised captures above.
- 815 keeps `synthesis1.md`; it was explicitly approved.
