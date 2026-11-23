# Capture-by-capture quality review

**Scope:** 50 captures, 3 queries each, 20 results per query, Tavily advanced + basic.
**Ratings:** 5 = excellent, 4 = strong, 3 = mixed, 2 = weak, 1 = poor.
**Depth nuance:** `none` = materially identical; `tail` = same top results, minor tail/rank;
`chunks` = same/near top URLs but advanced snippets much richer; `moderate` = some top/source
changes; `major` = materially different top results or source quality.
**Chunks:** advanced / basic.

## Overall

- **Quality distribution:** 10 × 5, 21 × 4, 14 × 3, 5 × 2. Mean ≈ **3.7 / 5**.
- **Depth nuance:** 23 none, 12 tail, 5 chunks, 7 moderate, 3 major.
- **Chunks:** advanced median **1,747 chars**, basic **1,401**. Advanced has >1,500 chars in
  **58.7%** of results vs **46.6%** basic; basic has <400 chars in **31.3%** vs **27.5%** advanced.
  Mean chunks/result: 2.25 advanced vs 2.19 basic.
- The biggest chunk gains are 169, 350, 402, 498, 730, 762, 764, 780, 797 and 138. The top result
  is often identical; advanced mostly enriches the lower results.

## Capture table

| capture | overall | depth nuance | chunks A/B | note |
| ---: | ---: | --- | --- | --- |
| 100 Cousteau | 4 | none | 4/4 | Official/expedition sources; some X/Instagram. |
| 138 Sutskever list | 4 | moderate | 4/3 | arXiv/NeurIPS strong; basic snippets shorter. |
| 169 mid-century interior | 4 | chunks | 4/2 | Knoll/MoMA/Eames; basic median chunk ~160 chars. |
| 199 Lynch | 4 | none | 4/4 | New Yorker/Britannica/Letterboxd; solid. |
| 276 complex systems | 4 | tail | 4/4 | Primary paper/resilience sources; HN noise. |
| 306 Milton | 3 | none | 4/4 | Study guides/Substack/Scribd; usable but not authoritative. |
| 350 Bacardí | 3 | chunks | 4/2 | Wikipedia/Art Deco; basic median chunk ~170 chars. |
| 374 Linda McCartney | 3 | tail | 3/3 | Official/AD plus Instagram/Ravelry/Etsy. |
| 402 Melville/Pierre | 4 | chunks | 4/2 | Publishing history/Roy Kuhlman; basic chunks ~273 chars. |
| 460 Island of Books | 4 | none | 4/4 | Publisher/La Presse/Wikipedia; Goodreads/Amazon noise. |
| 475 Plutarch | 3 | none | 4/4 | Cost of Glory/Britannica/UChicago; LinkedIn noise. |
| 490 Zeckhauser | 4 | none | 4/4 | CFA/HKS/SSRN; strong. |
| 498 Kipling | 3 | moderate | 4/3 | National Trust/BBC plus Trip.com/Instagram/blogs. |
| 504 Cirque of the Towers | 4 | tail | 4/4 | Cartography/NASA/hiking guides; strong. |
| 538 Nietzsche | 4 | none | 5/5 | Marxists/Hatje Cantz/Artforum; rich chunks. |
| 541 Wifejak | 2 | chunks | 3/2 | KYM/Reddit/X; low authority, basic chunks thinner. |
| 683 Wake in Fright | 5 | tail | 4/4 | IMDb/Wikipedia/BFI/Film Forum. |
| 714 retail/home values | 3 | none | 4/4 | Realtor/Yahoo/UC Irvine plus LinkedIn/Zillow. |
| 728 Conrad | 4 | none | 4/4 | Art Fund/Christie's/NPG/LOC; good. |
| 730 Bronze Age cities | 4 | moderate | 4/3 | NBER/JASSS/Walters; basic chunks ~652 chars. |
| 742 Cairo/Giza | 3 | none | 3/3 | Stock/social heavy; some Springer/T&F. |
| 743 Chopin | 3 | none | 4/4 | Sheet music/IMSLP plus Instagram/Pinterest. |
| 747 Tank Wars | 3 | none | 3/3 | Wikipedia/YouTube/classicreload; niche but useful. |
| 758 Schridde/Motorola | 4 | none | 4/4 | Museum/Smithsonian/Wikipedia; good. |
| 762 Klossowski | 3 | moderate | 3/2 | Monoskop/Artforum/philarchive; both thin, basic thinner. |
| 764 Charles Dowding | 3 | major | 4/3 | Official/garden sources; biggest divergence, basic returns more social. |
| 766 Gary Bernhardt | 4 | none | 3/3 | Strange Loop/IBM/Google; good. |
| 767 monarch tracking | 5 | none | 4/4 | Official/conservation/NGO sources; strong. |
| 768 surrealist beds | 2 | moderate | 4/3 | Blog/Flickr/Etsy/Reddit; CUNY/Artsy/Tate are the salvage. |
| 769 Fall of Singapore | 5 | tail | 4/4 | Official/archives/museums; strong. |
| 770 Gödel | 4 | none | 4/4 | Brill/NYU/UChicago/Oxford; good. |
| 774 Rom/Marvel | 2 | moderate | 2/2 | Comics blogs/eBay; very thin chunks both depths. |
| 775 Tower Records | 4 | none | 4/4 | OAC/SFPL/setlist/archives; good. |
| 778 EmbeddingGemma | 5 | tail | 4/4 | HF/arXiv/DeepMind/Google; strong. |
| 779 Princess Cafe | 3 | major | 3/2 | Post Bulletin/LOC/Olmsted plus Zillow/Instagram. |
| 780 MIT wearables | 4 | moderate | 4/3 | MIT/Google Arts/IEEE; basic chunks shorter. |
| 781 Posner | 5 | none | 5/5 | Law reviews/SSRN/UChicago; excellent. |
| 784 Myspace | 3 | tail | 4/4 | ABC/AD/Verge plus Quizlet/Scribd; mixed. |
| 788 Cameron/Deepsea | 5 | tail | 4/4 | WHOI/Wikipedia/official/NatGeo; strong. |
| 789 Riemann/Claude | 2 | none | 4/4 | Dubious claim; low-authority sources despite long chunks. |
| 790 Wenders | 5 | none | 4/4 | Sony Classics/Montana/IMDb/LensCulture; strong. |
| 792 Kissinger thesis | 3 | tail | 3/3 | Wikipedia/SAIS/Crimson plus Instagram/Reddit. |
| 794 The Blackout | 4 | tail | 4/4 | Wikipedia/RT/Metrograph/MoMA; good. |
| 795 Umbrellas of Cherbourg | 5 | tail | 4/4 | Wikipedia/IMDb/Cornell/Artforum/Criterion; strong. |
| 796 Leyendecker | 5 | tail | 5/5 | Wikipedia/IllustrationHistory/Saturday Evening Post; excellent. |
| 797 Jefferson | 4 | chunks | 5/3 | Founders/archive/Monticello; basic chunks much thinner. |
| 798 Red October | 4 | none | 4/4 | IMDb/Wikipedia/Decider; good. |
| 800 Chandler | 4 | none | 4/4 | Crimereads/Gizmodo/Columbia; good. |
| 811 Terada/Zelda | 2 | major | 3/2 | Instagram/X/Fandom/Tumblr; weak authority. |
| 815 NVIDIA reinstatement | 5 | none | 5/5 | Forbes/SEC/Observer/NVIDIA; excellent freshness. |

## Reading

1. **Overall:** the set is usable, not uniformly excellent. Strongest on named papers, films, law,
   history, and official/primary sources. Weakest on abstract visual/meme cases and local-history
   photos where the web is thin.
2. **Basic vs advanced:** critical difference is rare. Only 3 major divergences (764, 779, 811);
   7 moderate; 23 effectively identical. Most of the time advanced is the same retriever with a
   cleaner tail. Don’t pay 2× for broad discovery; use basic at 20 with a tail filter.
3. **Chunks:** advanced is meaningfully richer in about a dozen cases, but the gain is mostly in
   lower-ranked results, not the top hit. Basic’s weak spot is the short tail: ~31% of basic results
   are under 400 chars, and some captures have a median around 150–275 chars. That is too thin for a
   grounded `why_this` without a read step.
