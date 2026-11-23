# Tavily advanced vs basic — URL and domain meta-analysis

**Data:** 50 captures × 3 queries = 150 paired queries per depth, 20 results per query.
Advanced: 2,910 results; basic: 2,994. URLs normalized (lowercase host, `www` stripped, trailing
slash removed, tracking params dropped). Counts include duplicate URLs across queries; per-query
comparisons use deduped sets.

## Headline

At **20 results**, the two depths are mostly the same retriever:

| metric | value |
| --- | ---: |
| mean per-query URL Jaccard | **0.853** |
| mean coverage of the smaller set | **0.905** |
| mean intersection | **17.60** URLs |
| identical full result sets | **112 / 150** (74.7%) |
| queries with zero overlap | **0** |
| mean top-5 overlap | **4.43 / 5** |
| mean top-10 overlap | **8.94 / 10** |
| mean absolute rank shift (shared URLs) | **0.41** positions |

Top-k exact overlap:

| k | shared | total | rate |
| ---: | ---: | ---: | ---: |
| 1 | 126 | 150 | 84.0% |
| 3 | 398 | 450 | 88.4% |
| 5 | 664 | 750 | 88.5% |
| 10 | 1,341 | 1,500 | 89.4% |

The earlier 25-capture, 5-result comparison made the depths look much more different. That was
mostly a truncation artifact: once both return 20, the top of the list converges.

## Domains

| metric | advanced | basic |
| --- | ---: | ---: |
| unique URLs | 2,658 | 2,754 |
| unique domains | 1,352 | 1,434 |
| shared global URLs | 2,438 | 2,438 |
| mean per-query domain Jaccard | — | **0.868** |
| identical domain sets | — | **112 / 150** |
| domains only in this depth | 99 | 181 |

Top domains (result counts, not unique queries):

| domain | advanced | basic |
| --- | ---: | ---: |
| youtube.com | 169 | 161 |
| en.wikipedia.org | 147 | 143 |
| reddit.com | 118 | 112 |
| instagram.com | 98 | 94 |
| linkedin.com | 76 | 78 |
| x.com | 47 | 50 |
| ebay.com | 32 | 29 |
| imdb.com | 25 | 23 |
| pinterest.com | 25 | 27 |
| amazon.com | 24 | 26 |
| goodreads.com | 22 | 21 |
| britannica.com | 20 | 20 |
| researchgate.net | 19 | 18 |
| rottentomatoes.com | 17 | 16 |

Same source hierarchy, same ordering: advanced does not surface a materially different class of
source. The differences are tail-level.

## Where they diverge

Advanced returned fewer than 20 results for **36 queries**; basic did so for **3**. In the **35
queries where advanced was shorter**, basic added **320 rows**. The extra basic rows were led by:

| domain | extra basic rows |
| --- | ---: |
| youtube.com | 13 |
| instagram.com | 8 |
| reddit.com | 7 |
| charlesdowding.co.uk | 5 |
| academia.edu | 4 |
| scribd.com | 4 |
| en.wikipedia.org | 4 |
| pinterest.com | 4 |
| medium.com | 3 |

So basic mostly fills the quota with more social/UGC tail. That is not automatically worse: the
basic-only tail also includes some official/primary pages (`dva.gov.au`, `booksrun`, `saveur`), and
advanced-only domains include both `gardenmuseum.org.uk` and `homework.study.com`.

Most divergent captures by mean Jaccard:

| capture | Jaccard | mean intersection |
| ---: | ---: | ---: |
| 764 Charles Dowding gardening | 0.357 | 8.67 |
| 811 Katsuya Terada / Zelda | 0.519 | 12.33 |
| 768 surrealist painting | 0.561 | 12.67 |
| 779 Princess Cafe | 0.579 | 13.67 |
| 498 Kipling at Bateman's | 0.602 | 13.67 |
| 138 Sutskever reading list | 0.615 | 13.67 |
| 762 Klossowski / Baphomet | 0.617 | 14.33 |
| 774 Rom / Marvel | 0.645 | 14.67 |

Fully convergent captures — all three queries have identical result sets (**23**):

`100`, `199`, `306`, `460`, `475`, `490`, `538`, `714`, `728`, `742`, `743`, `747`, `758`, `766`,
`767`, `770`, `775`, `781`, `789`, `790`, `798`, `800`, `815`.

## Interpretation

1. **Advanced is not finding different things.** It finds the same top results and prunes more of
   the tail. The benefit is precision at the bottom, not recall at the top.
2. **Basic fills the 20-result quota.** That gives more candidates for a cheap gate, but also more
   YouTube/Reddit/Pinterest tail.
3. **The 2× credit premium is hard to justify for broad discovery.** Use basic at 20 for the first
   candidate pool; reserve advanced for ambiguous/hard queries or final verification.
4. **If the feed must be exactly 20 items, basic is fine only with a strong tail filter.** Advanced
   is cleaner at the tail but costs twice as much for ~85% the same URLs.

## Caveats

- One run on one day; not a temporal stability study.
- No per-URL quality ratings yet; domain counts are volume, not keeper rate.
- `max_results=20` changes the comparison materially; do not reuse the earlier 5-result conclusions.
