# Sitting by the fire, and looking after the camp

## What real camps were like

| Finding | Source | Used for |
|---|---|---|
| Camps lie round an open middle, some 10 to 30 m across, with the shelters round it | [Ju/'hoansi profile](https://dice.missouri.edu/assets/docs/click-languages/Ju'hoansi.pdf) (search extract) | The shared ground is round the shared fire |
| Efe foragers clear the undergrowth when they make a camp; the uncleared plants stand like an edge round it. Camps have huts, outdoor fires, rubbish heaps and an open middle | [Fisher and Strickland 1989](https://www.scribd.com/document/533479711/ajpa-1330780403) (extract and description) | Clearing plants, a heap at the edge |
| A 1955 photograph shows grass being cleared from a Kalahari camp with a fork or rake | [Peabody Museum](https://collections.peabody.harvard.edu/objects/details/781920) (caption, from a search extract) | The same |
| In stays of days up to a week or two, rubbish stays where it fell. In longer ones people sweep and make waste areas | [ethnoarchaeology of site maintenance](https://cris.haifa.ac.il/en/publications/mobility-site-maintenance-and-archaeological-formation-processes-/) (search extract; the page refused us) | People mind the mess more over their first 14 days |
| People at a hearth work within about a metre of it, drop small things there and toss bigger ones behind them | [Binford's drop and toss zones, at the Darl site](https://www.texasbeyondhistory.net/mckinney/darl.html) | Rubbish lies round the fire |
| Grass was laid on the floor round the hearth of a hut 23,000 years ago, for beds | [Ohalo II](https://pmc.ncbi.nlm.nih.gov/articles/PMC404215) (search extract; the page refused us) | People knew to keep off the bare ground |

Not found: who does the tidying (women, men or anybody), how long it takes, and what foragers sat on by an
open fire. So anybody may do it, and the seat is **our choice**: a thick dead limb rolled up to the
fire. It needs no tool and comes out of their firewood. Hearth stones are left out: many hearths had none, and
the stones of the valley lie at a few outcrops.

## Mechanism and why

1. **Sitting up.** Members of a camp who sat up at their own beds were said to sit by the fire, and were warmed by it,
   from 5 to 18 m away. Now only someone at a fire that burns sits by it. Whoever stays by their bed rests at home
   and gets none of its warmth. So the cold of the evening draws people to the shared fire, besides the company.
   Each has a place in the ring round it, beside those they like and beside their children or parents.
2. **The ground of a camp** (`camp_care.rs`): 50 m² round each fire that people live by. Plants cover it at first. Feet
   wear them down and they grow back in the season of leaves. What people eat at home leaves shells and bones. What is
   cleared goes on a heap, which rots.
3. **Who does it.** The mess people put up with is that of `tidy.rs`, by conscientiousness, and counts loose
   sticks, rubbish and plants together. How much they put up with falls with the days the camp has stood: twice as much on day 7 as from day 14 on,
   and nobody starts on the first day, or before they have made a bed there. In a shared camp their own
   share counts whole, and that of the others by their agreeableness.
4. **A log to sit on.** It pays once the food and comfort that those lose who sat on the bare ground there are worth more than the
   work, counted over as many evenings again as they have sat there. Again others count by agreeableness.
5. **What it gives.** Bare ground takes heat from those who sit on it, half of what it takes from sleepers. Comfort
   moves by the leaves part of a bed. Those who see the work owe the worker their share of its minutes, as for a gift.
6. **It stays behind.** Nobody carries logs along. Abandoned ground grows over and the logs rot.

## The rest of the template

- **`LocalView`:** what lies on the ground of their own camp while they are there, and who sat on the bare ground. Both are in sight.
- **Clock and streams:** a daily step at midnight. No draws.
- **Conservation:** wood in the logs counts as built wood, and as left wood once rotten.
- **Checked against:** more care in longer stays and by the conscientious.
- **Left out:** hearth stones, mats and skins to sit on, ash, dogs, sleepers in a camp being warmed by its fire from afar (that is part of
  the shelters).

## As built, 2026-12-26

Ten days of seeds 1 to 4, before other branches were merged (`cargo run --release -p valley-cli --example camp_care -- 10 1 2 3 4`):

| Seed | Care, minutes a day for each grown person | Least, middle and most conscientious third | By a fire after dark, minutes | Of those on a log | At home after dark, minutes |
|---|---|---|---|---|---|
| 1 | 1.6 | 0.0 / 0.0 / 4.7 | 26 | 5 | 68 |
| 2 | 2.1 | 0.0 / 0.5 / 5.9 | 37 | 8 | 52 |
| 3 | 0.8 | 0.1 / 0.6 / 1.8 | 37 | 6 | 56 |
| 4 | 1.6 | 0.1 / 0.0 / 5.0 | 33 | 5 | 47 |

- After ten days camps were from 0 to 98% cleared, with no log or one, and up to 17 kg of rubbish.
- People still spend more of the evening at home than by a fire. The evenings before this change were not measured the
  same way, so there is no comparison.
- Rubbish falls where people eat what they carry in the camp, not where they take it out of the store.
- Seen in pictures: rings of people round the fire, and a cleared camp next to an overgrown one, from near by and
  from 45 m. Somebody clearing the ground or laying a log was not seen.
- The tests of this feature were written after its code.

Forty days of the same seeds, joined with the left shelters: camps that people stay in are mostly 75 to 100% cleared, with one to five
logs. After dark people spend 113 to 128 minutes a day by a fire on seeds 3 and 4, and 117 to 139 at home. About half of the time at
home is before dawn, when nobody else is up; in the evening itself a fire has about twice as much of their time as home.
