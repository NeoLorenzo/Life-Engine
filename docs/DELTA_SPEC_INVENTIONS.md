# Inventions: rarely found, readily copied

The owner, 26 December 2026: on day 0 many things are invented, each by 10 to 28 of the 40 people on their own. One or two should find each thing, spread over the first few years, and the rest learn it from them. This has to come from how ideas arise and spread, never from a cap, a schedule or a check whether somebody else has it already.

## Mechanism & Why

An idea is a draw on every occasion that suggests it (`lore::wonder`): a load of sticks, a meeting with deer, an hour at a fire. The rates were set by how plain a thing seems on one occasion, without counting the occasions. Three things multiplied up:

1. **Every occasion draws again.** In a year of 90 days a grown person peels bark or lies badly some 300 to 400 times, comes home with full hands some 80 to 130 times and passes ducks, oaks or deer over 100 times.
2. **A short year.** `in_a_day` multiplies each chance by 365 / 90, about 4. Meeting deer gave the idea of hunting them at 81% a time, the run of a hare that of a trap at 8%.
3. **Openness** makes it 0 to 3 times as much. Its mean is 1, so it decides who finds a thing, not how fast it comes.

Together the bark hut was all but certain for each person within weeks. Before anybody could show anybody, a third of them had found it alone.

What changes is only the rates. They now start from the person: **how many people have to live through a year of all that suggests a thing before one of them thinks of it**. That chance is divided by how often the occasion comes in a year of the valley, and by 365 / 90. Need still makes people think: whoever has rotting food, cold or full hands has the occasion, and nobody else has it.

- **Plain things**, one step from what people do already: one person in 40 a year.
- **Harder things**, where several steps have to come together (axe, house on posts, bow, net, needle, tunic): one in 100.
- **Arrows** (one in 18 or so) are plainer to whoever knows the bow, which is of no use without them.

| Skill | Was, per million | Now | Occasions a person a year, about |
|---|---|---|---|
| Tray | 10,000 | 75 | 80 |
| Strap | 10,000 | 140 | 45 |
| Rack | 20,000 | 4,000 | 1.5 |
| Store floor | 20,000 | 350 | 18 |
| Walled store | 20,000 | 830 | 7 |
| Bark hut | 50,000 | 14 | 440 |
| Hunting | 200,000 | 60 | 100 |
| Leaching acorns | 1,000 | 50 | 125 |
| Fish baskets | 3,000 | 70 | 90 |
| Duck nooses | 1,000 | 45 | 140 |
| Hare traps | 20,000 | 150 | 40, most of them in the first days |
| Awl | 50,000 | 1,500 | 4 |
| Sinew | 100,000 | 5,700 | 1 |
| Leggings, shoes | 5,000 | 40, 60 | 155, 100 |
| Flaked axe | 1,000 | 35 | 70 |
| House on posts | 100,000 | 100 | 25 |
| Bow | 10,000 | 35 | 70 |
| Arrows | 100,000 | 200 | 70 |
| Nets | 3,000 | 200 | 12 |
| Needle | 10,000 | 1,800 | 1.4 |
| Tunic | 2,000 | 45 | 55 |

The occasions were counted in four valleys over two years with the old rates and again with rates near the new ones. They depend on how people live, so they are good to about a factor of two. The floor and the acorns were set lower after a second look: their occasions are counted only for those who do not know them yet, which had made them look rarer than they are.

Unchanged: what is seen and shown, telling mushrooms apart (few eat any), the better axes (they come from work on axes), and what founders bring (since 2026-12-28 also hunting, whose rate in the table now matters only to those born here and to founders without it). Shooting is practice, not an idea: whoever has a bow and arrows gets the hang of it.

## What is known

- **Finding is rare.** Of 1,173 adults asked in Britain, 6.1% had made or changed any product for their own use in three years, so about 2% a year. 17% of what they made spread to others ([von Hippel, de Jong and Flowers 2012](https://dspace.mit.edu/handle/1721.1/76350)).
- **Copying is easy.** Shown a pipe cleaner and a bucket in a tube, about 8% of children of 4 to 5 and 30% of those of 6 to 7 thought of bending a hook. Nearly all could do it once they had been shown ([review citing Cutting et al. 2011](https://pmc.ncbi.nlm.nih.gov/articles/PMC4027417)).
- **One origin, then fast spread.** The bow turns up across western North America within a short time about 1,400 years ago, which its authors read as one rare invention that was passed on ([2026 study, news release](https://www.eurekalert.org/news-releases/1119821), read as a search summary). In the east some groups may have found it for themselves ([1999 study](https://www.cambridge.org/core/journals/american-antiquity/article/abs/adoption-of-the-bow-and-arrow-in-eastern-north-america-a-view-from-central-arkansas/F79B31D2E3B4361DBB0E9D58F71B54E0), read as a search summary).
- **No source gives a rate for foragers.** A review of how they learn has no figure either ([Lew-Levy and others](https://pmc.ncbi.nlm.nih.gov/articles/PMC10427478/), first half read).

**One in 40 and one in 100 are estimates.** With about ten things open at once they come to some 0.25 finds a person a year, over ten times the British figure. That is in part because these people live by what they make, but mostly because the owner wants the tree to unfold over a few years. At the British rate it would take decades.

## Agent Boundary (`LocalView`)

Nothing new. Nobody's chance depends on what others know.

## Config & Anchoring

`skill_rules` as above. `trap_idea_per_mille` becomes `trap_idea_per_million` (0 to 1,000,000, 150), because a thousandth is too coarse. All count as learning, as before.

## Clock & Streams, Conservation & Invariants

Nothing new.

## Pattern Checks

`tests/inventions.rs`: in ten days no more than two people find the same thing alone, and no more than five things are found; what one person can do reaches at least four others within thirty days when nobody can have the idea.
`cargo run --release -p valley-cli --example inventions -- <days> <seed> ...` shows it for any valley.

## Explicitly Left Out

- **The skills founders bring** keep their old, high rates. They matter only to people born here and to valleys whose founders know fire alone.
- **Needs that strike everybody in the same week** (acorns from day 17, the damp in the stores) still give several people the idea before the first has shown it. That is left as it is.

## As built

Eight valleys (seeds 20260813 and 1 to 7), 180 days, two years. Mean of one valley, without shooting:

| | Before | After |
|---|---|---|
| Finds alone on day 0 | 70 | 0.9 |
| Finds alone in the first year / in two | 188 / 199 | 12 / 17 |
| Different things found in two years, of 22 | 21.5 | 10.1 |
| Things found by one or two people | 17% | 84% |
| Most who found one thing alone | 36 | 7 (acorns, seed 3) |
| Learned from others | 485 | 237 |
| Hare traps a person on day 45 | 13.3 | 4.6 (none in two valleys, 12 in one) |
| Alive on day 45 / 90 / 180 | 39 / 39 / 44 | 38 / 33 / 35 |
| Kcal in store each on day 45 / 90 / 180 | 71,000 / 9,600 / 20,000 | 51,000 / 5,600 / 12,000 |
| Deaths of cold, all eight valleys | 29 | 89 |

**It spreads.** Each thing found reached about 24 others in the two years, in several hearths. Traps found on day 0 were known to 24 of 36 grown people by day 45 in seed 1, but to 14 of 39 in seed 3. The flaked axe spreads worst (5 others), as it takes attempts. In seed 20260813 nobody found the trap in two years.

**Trays and straps are known and hardly ever made**: of some 20 who know each, 0 to 4 ever had one. Hunting is known to many, and few were ever seen cutting up a deer.

**Many of the deaths of cold are senseless, by a fault that was there before.** Of 59 people who froze in four valleys within 95 days (rates near the final ones), 43 spent their last hours sitting up at home in the dark, nearly all beside a burning fire with wood. By day a chilled person with a fire at home warms up (`warming::away_from_the_weather`). At night only `back_to_bed` is asked, and it wants a bed of half the usual cover or more. Whoever has less sits on the thin bed (`RestingAtHome`), which counts as away from the camp fire, until they freeze. Without traps and hunting there are fewer skins for beds and clothes, so more people get into this. It belongs to the weather work and is not changed here. (Mended since in the weather work: 28 deaths of cold in the same eight valleys. See DELTA_SPEC_STAYING_DRY.md.)
