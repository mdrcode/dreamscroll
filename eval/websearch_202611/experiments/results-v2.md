# Prompt v2 — results

**Run:** 50 captures, 10 batches, frozen candidate pools, no retrieval calls.
**Files:** `runs/prompt-v2/capture-<id>.json`.

## Validation

- 50/50 JSON files parse.
- 5 cards, 5 distinct domains per capture.
- Every URL exists in its input pool.
- Every snippet is a verbatim substring of the supplied candidate.
- No non-English Wikipedia.
- No paywall violations (max one, never first).
- 25 captures emitted warnings, mostly “no exact match” or “pool is thin.”

## Comparison

| comparison | exact 5/5 | distribution | mean shared |
| --- | ---: | --- | ---: |
| v2 vs `synthesis2` (19) | **0** | 0:3, 1:7, 2:6, 3:3 | **1.47 / 5** |
| v1 vs `synthesis2` (19) | 0 | 0:2, 1:6, 2:8, 3:3 | 1.63 / 5 |
| v2 vs v1 (50) | **4** | 1:5, 2:14, 3:18, 4:9, 5:4 | — |

URL normalization retains meaningful query strings (`youtube.com/watch?v=...`). An earlier pass
stripped them and under-counted changes.

Exact-set recovery is not the target; the shift is expected. The prompt is making independent
choices, not copying the curated stack.

## Walkthrough verdicts

All 50 captures reviewed.

| verdict | count |
| --- | ---: |
| clear improvement | 30 |
| improvement | 7 |
| equivalent | 4 |
| borderline | 5 |
| regression | 3 |
| excluded — stale illumination | 1 |

Positive (clear improvement + improvement): **37 / 49 valid**. Regressions: **402, 714, 766**.
Borderlines: **100, 138, 350, 683, 728**. **815 is excluded**: its illumination cut off before the
event and called real reporting fabricated, so it is an upstream failure, not a synthesis result.

The synthesis failures cluster into two prompt-level rules:

1. **Specificity inversion** — replacing a specific artifact, talk, or author page with a generic
   background or vendor blog (402, 714, 766).
2. **Redundant authority** — keeping two cards on the same object or claim when one would do
   (683, 728).

## Targeted audit fixes

| capture | v2 result |
| ---: | --- |
| 199 | No Lynch biography; Open Culture, Cineaste, BFI, The Point, Cultural Impact. |
| 306 | No JSTOR; Poetry Foundation/Wikipedia/Interesting Literature/Substack/YouTube. |
| 350 | No Spanish Wikipedia or metadata records; Modern Magazine, Wikipedia, ArtDeco, Visura, YouTube. |
| 374 | No `.ru` replica shop; Linda archive, Modernist Style, Wrensilva, Beatles Bible, REKNIT video. |
| 402 | Improved, but **still includes Roy Kuhlman’s cover archive**. |
| 743 | Includes listening/video and score sources. |
| 764 | Includes Dowding video and official guide. |
| 778 | Google Developers Blog restored; arXiv, Unsloth, YouTube, MindStudio. |
| 800 | Claim dedupe worked: no Crime Reads + Gizmodo duplicate stack; archive and documentary added. |
| 811 | Flickr archive restored; Nintendo Life, Cook and Becker, YouTube. |
| 815 | Excluded: stale illumination called the real event fabricated; conflict recorded in `warnings`. |

## Borderline cases

- **100 Cousteau / Conshelf II** — v2 is richer on Simone and the *Homo aquaticus* frame, but it
  drops the official Cousteau Society page and an accessible NatGeo narrative for a paywalled JSTOR
  article. A real tradeoff, not a clear win. Best per-capture fix: restore Cousteau Society and drop
  either JSTOR or one of the overview cards.
- **138 Sutskever reading list** — v2 removes the duplicate list and adds the Google Transformer
  explainer, original ResNet paper, Wikipedia, and research-taste video. But it overcorrects on
  first-party research: it keeps the Google blog and drops *Attention Is All You Need*, the actual
  paper. Better fix: swap the Wikipedia Sutskever card for the Attention paper.
- **350 Edificio Bacardí** — v2 removes the metadata records and generic Art Deco explainer, but its
  “original visual source” is an exterior photo, while the capture is specifically the interior
  lobby. The warning is honest, but the stack does not satisfy the capture. Prefer a photo/video that
  actually shows the lobby; otherwise keep a narrative source and state the visual gap.
- **683 Wake in Fright** — v2 gains the original trailer and NFSA restoration story, but loses the
  DGA oral history and BFI New Wave context; Guardian and Metrograph overlap on the drinking-culture
  reading. Best fix: keep trailer/NFSA, replace one of the overlapping essays with DGA or BFI.
- **728 Conrad portraits** — v2 adds the NPG record but keeps both NPG and Art Fund on the same
  Epstein bust, while the exact six-panel photo study is missing. Prefer an actual portrait gallery;
  keep only one bust-context card.

## Remaining failure

**402 is a regression.** v2 removed John Pistelli's reader-facing review and replaced it with
`roykuhlman.com`'s 1956 cover-year gallery, which is still not the exact Evergreen jacket. The
warning admits the object is not itemized. v2 gained Post45/PRINT context and a Gutenberg text, but
lost the honest review and kept the opaque archive.

**714 is also a regression.** v2 removes Aziz Sunderji's Home Economics Substack and interview and
replaces them with generic Whole Foods background and an Atlas site-selection post. The author's own
analysis is the point of the capture; restore those two cards.

**766 is also a regression.** v2 replaces the specific "Destroy All Software With Gary Bernhardt"
talk with the site homepage, and the Pragmatic Engineer firsthand account with a Black Duck vendor
blog. For a specific parody, the specific talk and practitioner account are the point.

**815 is excluded, not a synthesis regression.** Its illumination predates the news story and
labels a real, post-cutoff event as fabricated. v2 correctly follows the reporting and records the
conflict. The fix is upstream: illumination prompt `capture_illumination_v2.5` now requires a dated
claim near or after the model's cutoff to be attributed and caveated, not asserted as fact or
called mock. Re-evaluate 815 only after regenerating its illumination.

The missing synthesis rule is exact-object specificity:

> For a specific artwork/cover/image, prefer a page showing that exact object. Do not use a
> year/catalogue/portfolio index unless the capture is about the collection or designer. If the exact
> object is unavailable, say so in `warnings` and use a narrative source.

That is the next single-rule iteration.
