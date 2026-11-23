# Incremental value of query 2 and query 3

**Data:** 50 captures, 3 suggested searches in order, 20 results/query, Tavily advanced and basic
separately. URLs normalized and deduped per query. “New” means not present in any earlier query for
the same capture.

## Quantitative summary

### Advanced

| stage | unique URLs | marginal new | new domains | new top-5 URLs |
| --- | ---: | ---: | ---: | ---: |
| Q1 | 19.34 | — | — | — |
| Q1+Q2 | 36.18 | **+16.84** | +14.52 | 4.32 / 5 |
| Q1+Q2+Q3 | 53.16 | **+16.98** | +14.64 | 4.36 / 5 |

- Q2 contributes **31.7%** of the final unique-URL union; Q3 contributes **31.9%**.
- Every capture gains URLs from Q2 and Q3; zero captures have zero new URLs.
- Q2 adds 846 new URLs / 502 new domains; Q3 adds 853 / 541.
- Q3 adds slightly more than Q2, and both replace almost the entire top-5.

### Basic

| stage | unique URLs | marginal new | new domains | new top-5 URLs |
| --- | ---: | ---: | ---: | ---: |
| Q1 | 19.90 | — | — | — |
| Q1+Q2 | 37.72 | **+17.82** | +15.48 | 4.36 / 5 |
| Q1+Q2+Q3 | 55.08 | **+17.36** | +15.24 | 4.34 / 5 |

- Q2 contributes **32.4%** of the final union; Q3 contributes **31.5%**.
- Zero captures have zero new URLs.
- Q2 adds 894 new URLs / 540 new domains; Q3 adds 872 / 564.
- Basic gets slightly more new URLs than advanced, but the extra is mostly tail/social (see below).

## Query facets

Query text is not redundant:

| pair | mean token Jaccard |
| --- | ---: |
| Q1 vs Q2 | 0.111 |
| Q2 vs Q3 | 0.071 |
| Q1 vs Q3 | 0.114 |

The subsequent queries are genuinely different facets, not paraphrases. That explains why the new
top-5 is almost always entirely new.

## Qualitative: when the new URLs are useful

### Strong increments

- **100 Cousteau:** Q1 habitat → Q2 *World Without Sun* documentary → Q3 Simone Melchior. Each adds a
  distinct, relevant layer.
- **169 mid-century design:** Q1 Barcelona chair → Q2 Tapiovaara lamp → Q3 Eames chair. Q3 adds
  official Eames Foundation/Office and manufacturer pages.
- **781 Posner:** Q1 paper → Q2 Hand formula → Q3 economic tort theory. Q3 adds more law reviews;
  strong throughout.
- **730 Bronze Age cities:** Q1 gravity model → Q2 Kültepe tablets → Q3 the actual QJE paper. Q3
  supplies the primary paper and author page.
- **498 Kipling:** Q2 is mostly visitor/tourism logistics; Q3 adds BBC and British Heritage coverage
  of the works written at Bateman's.

### Weak/tangential increments

- **714 retail economics:** Q3 “commercial retail site selection” drifts into site-selection
  software, not evidence about home values.
- **743 Chopin:** Q2 is the Klindworth edition (good); Q3 is a time-signature meme (different intent,
  low relevance).
- **306 Milton:** Q2 is largely duplicate study-guide material (11 new URLs); Q3 adds only 6 but those
  are higher quality (JSTOR, Wiley, Grace in the Valley).
- **792 Kissinger:** Q3 adds archives/State Department but also Instagram; mixed.
- **498 Kipling:** Q2 is mostly ticketing/visitor info; Q3 is the stronger increment.

## Advanced vs basic

- Both expand coverage by roughly the same amount: Q2 +16.8/+17.8, Q3 +17.0/+17.4.
- Basic has slightly more unique URLs overall (55.1 vs 53.2) but more social/tail additions.
- Advanced’s advantage is **chunk quality on the new URLs**, not new-URL count. In several captures
  (169, 350, 402, 498, 730, 762, 764, 780, 797, 138) advanced’s new results carry materially richer
  snippets; basic’s new tail is often short.
- The subsequent queries are not redundant at the top: they replace ~4.3 of the top 5. But relevance
  is uneven: the third query is the most likely to drift into a different intent.

## High-level read

1. **Three queries are justified quantitatively.** Q2 and Q3 each add ~17 new URLs and ~15 new
   domains per capture; the first query alone is only ~36% of the final unique-URL union.
2. **The second query is the safer expansion.** It is more consistently adjacent to the capture;
   the third query has the highest variance and is where tangential results appear.
3. **Quality is not proportional to new-URL count.** Some captures add 20 new URLs of low value;
   others add 6–9 new URLs that are excellent (306 Q3, 498 Q3).
4. **Depth does not change the incremental pattern.** Advanced and basic expand similarly; advanced
   mainly gives richer snippets, not a different marginal URL set. Use basic for breadth, advanced
   for the chunks that survive triage.
