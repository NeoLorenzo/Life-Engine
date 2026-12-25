# Step: Animals from outside (proposed 2026-12-25, waiting for the owner's approval)

People may hunt anything until none is left. Animals cross the valley's edges both ways, as they would if the same land went on outside. No rule looks at how many are left in the valley.

**Today** (code in `join-weather`). The valley is closed.

| Animal | How it spreads now | If none are left |
| --- | --- | --- |
| Red and roe deer | Young stags leave their mother at two, roe at about one, and settle within 4 and 2.5 km, always inside (`deer_year.rs`, `new_home`) | Gone for good. If both kinds are gone, their food also stops growing back |
| Hares | Young ones look one run further on about once a week and go where fewer hares live (`hares.rs`) | Gone for good |
| Ducks | Each spring, ducks without a free stretch of shore leave and are counted as dead (`ducks.rs`, `take_stretches`) | Gone for good |
| Fish | Each lake's stock regrows from what is left (`fish.rs`) | Almost impossible: the last fish are hardly ever caught |

- **Mechanism & Why:** Without it, hunting out an animal is final, and an emptied valley beside full land stays empty.
  - **Deer leave.** At the age and season when young deer already leave their mothers, some now go far: 53% of young stags, 14% of young hinds and 34% of young roe of either sex. Each draws a direction and a distance. If that ends outside, it walks to the edge and is gone. The others settle by today's rules.
  - **Deer come.** The same draw is made for the young deer of the land outside. Those whose journey ends in the valley come in where their line crosses the edge, at the nearest dry spot joined to feeding grounds. They walk in alone, settle near where they were going, by food and crowding, and later join groups by today's rules. None appears in the middle of the valley.
  - **Season.** Roe in spring, at about one year; red deer from early summer, at about two.
  - **Hares.** Today's rule simply no longer stops at the edge: a young hare beside it may go out, and one from outside may come in, whichever side has fewer hares.
  - **Ducks.** The surplus still leaves each spring. As many arrive as a full valley without people would send away, and take only stretches that are free.
  - **Fish stay in their lakes.** They are never quite gone, and I found no usable figure for fish moving between lakes.
  - **Balance.** With as many deer inside as outside, equal numbers leave and come, by the same rule. An emptied valley gains because few are left to leave, not because more come. Hares differ: each young one looks for room itself, so more come where there are few.
  - **How many.** Rough sums by hand for a full valley: 2 or 3 young stags, 5 roe, and one hind in about three years come in each year. That may slow a loss like valley 3's without stopping it. Red deer, once gone, could take many years to return, since calves need a hind and a grown stag.
- **Agent Boundary (`LocalView`):** Nothing new. People meet newcomers as they meet any animal and know nothing of the land outside.
- **Config & Anchoring:** All are real-life numbers on `Anchor::Year`: a year of any length brings one year's arrivals.

| Setting (min, max, default) | Source | Quality |
| --- | --- | --- |
| Red deer outside, per km² (0, 10, **3.6**) | 2.8 to 4.4 in Białowieża after 1977 [1] | Measured; the middle is my choice |
| Roe outside, per km² (0, 10, **2.3**) | 2.0 to 2.6 there since the 1980s [1] | Same. Our valleys without people held 2.7 to 3.9, so they should lose a few |
| Hares outside, per km² (0, 50, **16**) | 15.9 in the English Peak District in 2017, 6.7 in 2024 [2] | Measured, but on moorland; no woodland figure could be read. The valley starts with 25, the owner's number |
| Red deer that go far: stags 53%, hinds 14% | Belgium, 111 marked fawns; the 14% includes younger animals of both sexes [3] | Measured, abstract |
| How far red deer go, on average: stags 4.8 km, hinds 1.8 km | Same study [3]. The abstract does not say whether this counts those that stayed | Measured; my reading |
| Roe that go far: 34%, on average 12.3 km, no difference between sexes | 60 collared young in south-west France [4] | Measured, abstract |
| Spread of distances: many short, few long, from a fixed table | In [3] and [4] the spread is nearly as large as the average | Estimate of the shape |
| Leaving age and season | Roe: first spring [5]. Red: the age now in the code | Roe from an abstract; red an estimate |
| Young deer a year for each deer outside; ducks arriving each spring | Counted once in valleys without people, then fixed | From our model, not a source |

- **Clock & Streams:** Part of the present midnight work, only in the season of each animal. One new named stream, `Outside { day }`, for every draw about leaving and coming. Whole numbers only.
- **Conservation & Invariants:** For each animal, born + came in = living + died + killed + left (hares also count those trapped, ducks those caught). Ducks that leave stop counting as dead. Every newcomer starts at an edge spot on dry land.
- **Tests:**
  - The same seed gives the same history.
  - Remove every deer: exactly as many come in as with full herds, so nothing is helping.
  - Equal numbers inside and outside: over many draws, leaving and coming match within chance.
  - Nobody comes in with the outside set to 0, or through a lake or cliff on the edge.
  - Newcomers enter in season, walk without jumps, and settle where they can feed.
  - Without deer, their food still grows back.
  - A year of 90 days and one of 365 bring equally many on average.
- **Pattern Checks:** Three valleys for ten years, with and without people, before and after. Report density, arrivals, departures and kills by kind and sex, and how long each animal was absent. No density is a target. The step is wrong if a valley without people gains more from outside than the difference in density explains.
- **Explicitly Left Out:** Grown animals crossing, such as stags in the rut. Animals passing straight through. Hard winters or hunters outside. Fish between lakes. Beliefs about hunting.

## Decisions for the owner

1. **Does the land outside stay full, however much people hunt?** Recommended: yes. Nobody lives there in the simulation, and young deer come from many kilometres away. The price is that hunters can never exhaust it.
2. **May an animal be missing for years?** Recommended: yes. Red deer hinds seldom go far, so a quick return would need a made-up number.
3. **Only the animals we already have?** Recommended: yes. Boar, elk, aurochs and wolves each need a life of their own first, so each would be its own step.

## Sources

1. Jędrzejewska and others, 1997, the passages on red and roe deer. https://rcin.org.pl//Content/12705/PDF/BI002_26987_Cz-40-2_Acta-T42-nr36-398-451_o.pdf
2. Bedson and others, 2025, abstract. https://doi.org/10.1002/ece3.71131 (read through Europe PMC)
3. Prévot and Licoppe, 2013, abstract. https://agris.fao.org/search/en/providers/122535/records/65de161e4c5aef494fd9cbe9
4. Debeffe and others, 2012, abstract. https://doi.org/10.1111/j.1365-2656.2012.02014.x (read through Europe PMC)
5. Debeffe and others, 2013, abstract. https://agris.fao.org/search/en/providers/122535/records/65dfeb174c5aef494fe6ab79

Our valleys' own figures are in `CALIBRATION.md`, step 19.14.
