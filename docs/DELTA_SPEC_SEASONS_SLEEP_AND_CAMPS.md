# Step 19.3: Seasonal days, real sleep, and camps people choose (approved 2026-12-20, built)

Built in this order, each part tested and measured before the next.

- **Mechanism & Why:**
  1. **Daylight follows the season.** Sunrise and sunset come from the day of the year at 56° north (southern Scandinavia): about 17½ hours of light at midsummer, 7 at midwinter, 12 at the equinoxes. Today it is 06:00 to 18:00 all year.
  2. **People sleep because their bodies need to** (`sleep.rs`), by the two-process model of sleep research:
     - *Sleep pressure* is the adenosine that builds up while awake and drains during sleep. It builds faster in children, so they sleep longer and nap.
     - *The body clock* follows daylight. It releases melatonin through the biological night, which lowers the pressure needed to fall asleep, and holds sleep off by day. The biological night is longer in winter and runs late in youth, early in childhood and old age.
     - A person drops off when pressure passes what the clock holds back, and wakes when it has drained. Hunger and thirst keep people going by day. No hour of the day is named.
     - People still go home by dusk. They spend dark waking hours at the fire: eating, making axes and sitting together, which builds ties.
  3. **Households choose where to live** (`homes.rs`). A household is a grown-up, their partner and the children they look after. On an evening at home it weighs staying, joining a camp it knows, or settling at another water, all in minutes a day:
     - the time it takes to feed the household from there, counting everyone who already lives off that water, and weighing more when they are hungry;
     - company: friends, kin and acquaintances each fill part of what is left of a person's leisure, by extraversion, so the twentieth friend adds almost nothing;
     - their partner, or for someone single the hope of finding one;
     - help received and refusals suffered;
     - their share of gathering wood for the fire;
     - what leaving costs: packing, the walk, stored nuts they cannot carry, and colder nights until they have a hut again.
  4. **Camps move, split and merge.** A household that would do better elsewhere says so at the fire. Each other household makes the same weighing, knowing what the proposer knows of the water there and who is going, until nobody else wants to come. Those who agree set off together in the morning. If all go to new ground the camp has moved, if some go it has split, and if the last ones join another camp the two have merged. Nobody is in charge.
- **Agent Boundary (`LocalView`):** the person's own memory of shores, catches and crops; camps they have seen, counting only people they have met as company. Those who set off together tell each other of the water around the new camp. A water nobody has fished is judged by its size, as seen from the bank. People who did not come along must find a camp that moved by themselves. Two exceptions: a person is taken to know which camp each acquaintance lives in now, and how many people live in a camp they know of.
- **Config & Anchoring:** `daylight_swing_per_mille` (1,000 is 56° north, 0 makes every day 12 hours) and `home_outlook_days` (15, `Anchor::Day`). Sleep constants are in `sleep.rs`. Nothing sets a wanted camp size or rewards a camp for its size.
- **Clock & Streams:** sunrise and sunset replace the fixed dawn and dusk. No new random stream.
- **Conservation & Invariants:** food and wood carried, left and lost in a move balance exactly (`left_wood`); a household is never split by a move; everyone belongs to at most one camp. All pinned fingerprints change and are pinned again once the checks pass.
- **Pattern Checks (reported, never tuned to):**
  - sleep of 5.7 to 7.1 hours within a sleep period of 6.9 to 8.5, starting about 3.3 hours after sunset [1];
  - camps leave before food runs out completely [2];
  - most people in a camp are not close kin [3];
  - camp size against real bands: mean experienced size 28 adults in 32 societies [3];
  - starvation in seeds 1 to 4 and the default valley, against today's 0, 0, 0, 16 and 8 children of three or over in 10 years.
- **Explicitly Left Out:** winter cold, hunting (step 21), leaders (step 20), a bonus for large camps, fear of predators (there are none).

## Before

Default settings, 10 years of 90 days.

| Seed | Adult sleep, hours a day | People who ever changed camp | Grown-ups per camp in year 10 |
|---|---|---|---|
| 1 | 12.0 | 1 of 79 | 2 to 5 |
| 2 | 12.0 | 1 of 66 | 2 to 4 |
| 3 | 12.0 | 1 of 84 | 1 to 5 |
| Default | 11.9 | 2 of 79 | 2 to 5 |

Camps reach most of their size in grown-ups in year 1 and then grow mainly by births. Seed 3 also has three couples living in different camps in year 10, because neither partner can move.

## After

Same settings. Grown-ups sleep 7.4 hours a day in spring and summer and 7.9 in autumn and winter (seed 1), from about 22:00 to 05:00.

| Seed | Camps in year 10, people (grown-ups) | Couples living apart | Children of three or over who starved in 10 years: at first / with daylight and sleep / with camps too | Alive after 10 years: same three |
|---|---|---|---|---|
| 1 | 37 (19), 9 (5), 6 (4) | 0 | 0 / 0 / 18 | 63 / 64 / 53 |
| 2 | 22 (11), 21 (12), 9 (4), 4 (2) | 0 | 0 / 6 / 8 | 51 / 48 / 57 |
| 3 | 19 (9), 13 (6), 12 (4), 11 (6), 7 (4) | 0 | 0 / 0 / 0 | 55 / 54 / 63 |
| 4 | 16 (10), 7 (4) | 0 | 16 / 15 / 17 | 29 / 20 / 23 |
| Default | 10 (6), 8 (6) | 0 | 8 / 19 / 23 | 45 / 22 / 19 |

In most years up to 30 households or people join another camp, 0 to 4 camps move whole and 0 to 15 split. In famine years it is several times as many.

Starvation is worse than before. In the winters when it happens (traced in seed 1 and the default valley) every water is fished down to about the same 55 to 60%, so no camp has better water to go to. Seven hours of light leave a grown-up about five to fish, which brings in some 1,800 to 2,200 kcal, less than a family needs. It follows poor hazel years, when there is no winter store. The valley holds more people than its food can carry through such a winter.

## Why real camps are larger

- **Pooling luck.** Large game comes rarely and in pieces too big for one family, so sharing evens out bad days. Here a fishing spot gives a steady, predictable catch, so there is little luck to share. This is probably the strongest missing reason, and it arrives with hunting (step 21).
- **Free movement.** Families move between camps and gather where kin, friends and food are. Part 3 adds this.
- **Help and company.** Others share food, watch children and provide partners. Parts 2 to 4 let this count.

## Sources

1. Yetish et al. (2015), *Current Biology*. https://pubmed.ncbi.nlm.nih.gov/26480842/
2. Venkataraman et al. (2017), *PNAS*. https://pmc.ncbi.nlm.nih.gov/articles/PMC5373393
3. Hill et al. (2011), *Science*. https://pubmed.ncbi.nlm.nih.gov/21393537/
4. Borbély's two-process model, with the parameters used here. https://pmc.ncbi.nlm.nih.gov/articles/PMC4780325
5. Sleep pressure building faster before puberty. https://pmc.ncbi.nlm.nih.gov/articles/PMC2980811
6. Melatonin follows natural light and lasts longer in winter (Wright, Stothard). https://www.colorado.edu/today/2017/02/01/cant-get-sleep-wilderness-weekend-can-help

Most papers were read only as search summaries, not in full.
