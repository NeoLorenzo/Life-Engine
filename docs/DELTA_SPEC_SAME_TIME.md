# One clock for everything: how each timing fits a short year

The owner asked for this fix on 2026-12-23: "Everything should scale the same with time." It is
approved in that sense; what is left for the owner to choose stands under [Choices](#choices).

## The problem

A year in the valley has 90 days instead of 365. People still eat, sleep and work by the real day,
because nobody can live a day in a quarter of the time. So a year holds a quarter of the meals and a
quarter of the work of a real year. Whatever else happens in the valley has to be fitted to one of
the two, the day or the year, and until now it was not always the right one. Lakes filled up again at
a quarter of the speed at which children grew up. A hare took two game years to grow up. A basket of
nuts kept for four.

## The principle

Judge every timing by the ratio it has in real life to the things it meets, and keep that ratio.
Every timing belongs to one of five groups.

| Group | What belongs to it | What it keeps to | Ratio that stays right |
|---|---|---|---|
| **Body and work** | Meals, sleep, walking, making things, wear by use, fresh food going off, favours, getting to know someone | The day | Food and work a person needs in a day |
| **Nature's clock** | Growing, breeding, ageing, rotting and losses over a season, how long shelters and nuts last | The year | Generations of hares in a childhood, winters a hut stands, share of the autumn store left in spring |
| **Yearly amounts used up by the day** | Berries, hazelnuts, fish, fallen wood | The amount of a real year × days per year / 365, both what grows and what stands there, with the yearly rate of growth unchanged | Food for each person and day; years to fish a lake down and years until it is full again |
| **Learning** | Experience, ideas, lessons | An hour counts for 365 / days-per-year hours | What somebody of a given age has learned |
| **Animals and plants met one by one** | Trees, bushes, deer, hares | Numbers never thinned; they live by the year | Food for an hour's hunting; generations and recovery |

**How it is written down.** A setting always holds the real-life number with its real-life source: a
bark hut lasts 360 real days, a hare lives 1,825. One module turns real days into days of the valley,
and holds the only 365. Nobody needs to know the length of the year to give a setting its value.

A game day stands for 365 / 90, or about four, *natural days* of the year's clock. Daily losses and
growth of nature's kind are applied once for each natural day, so that they compound just as over a
real year.

### Which ratio matters, and what keeps it

| Ratio | Real life | Before, 90-day year | After | Kept by |
|---|---|---|---|---|
| Crop for each person and day | a year's crop / 365 days of eating | right | right | amount |
| Fish that lakes can give for ever, for each day | growth of a year / 365 | right | right | amount |
| Years to fish a lake down | stock / catch of a year | 4 times too long | right | amount, standing stock too |
| Years for a lake to recover from a tenth to a half (40% a year) | 5.5 | 22 | 5.5 | yearly rate |
| Hare: years until grown | 0.49 | 2 | 0.49 | year |
| Hare generations in a childhood of 15 years | about 30 at the shortest | 7.5 | about 30 | year |
| Hare young for a mother in a year | 5 | 1.2 | 5 | year |
| Share of a heap of nuts left after half a year | 40% (5‰ a day) | 80% | 40% | natural days |
| Nuts on the ground left when the harvest ends | 4.8% lost each real day | a quarter of the loss | right | natural days |
| How long nuts keep | 1 year | 4 years | 1 year | year |
| Years a lean-to, a bark hut, a post house stand | 0.5, 1, 2.5 | 2, 4, 10 | 0.5, 1, 2.5 | year |
| Hours of practice by a given age | set by the skill | right | right | × 365 / D |
| Ideas and lessons by a given age | set by the skill | a quarter | right | × 365 / D |
| Days and hours together until two people are a couple | weeks, 100 to 200 hours | 10 to 15 days, about 170 hours | the same | day |

## Do children arrive four times too fast for the food?

This was said while the problem was being found, and it is only partly true.

- **For berries and nuts it is not true.** A woman has a child about every three years, and a child
  takes 15 years to grow up, in both kinds of year. In a 90-day year that child eats 1,350 days'
  food while growing instead of 5,475, a quarter. The bushes bear a quarter as well. Mouths, crops
  and years fit each other, and did before.
- **For lakes and hares it was true.** The most that a lake adds in a year was 10% of its fish at
  full growth (40% × 90 / 365) instead of 40%, and a hare had a quarter of its young. Set against
  the speed at which families grow, those two were four times too slow.
- What a lake gives **for each day of eating** was right even so. A quarter of the growth, spread
  over a quarter of the days, is the same meal. So a full year's growth on a full lake, as in the test
  of 2026-12-22 that left 73 people alive instead of 12, would feed four times too many.

The mistake was in time and not in food: the lakes held four times too much *standing* fish for the
length of the year. It carried people through the first years and then ran out.

## Choices

### Lakes

| Choice | Food a day | Years to run down and recover | Balance level | |
|---|---|---|---|---|
| a. As before: full lake, a quarter of the growth | right | 4 times too long | right | |
| b. Full lake, full growth | 4 times too much | right | too high | People live better because the food is not real |
| **c. A quarter of the fish, full growth** | **right** | **right** | **right** | **Built** |
| d. A year of 365 days | right | right | right | Everything is right, and a generation takes four times as long to watch |

With c the lake holds as many *years* of eating as a real one. It holds a quarter of the *days* of
eating, as the bushes always have. How fast people catch fish hangs on how full the lake is, so an
hour of fishing brings the same as before. **This is not a kindness to the people of the valley:**
the big first stock was what fed them for years, so lakes should run down sooner than before.

To go back to a, set `fish_growth_percent_per_year` to 10 and `fish_kg_per_hectare` to 406.

### Deer and hares

Their numbers stay as they are in real life, for otherwise a hunter would walk four times as far to
meet one. They breed and die by the year. The price: an animal is one meal whatever the year, so for
each *day of eating* the land bears up to four times the meat of a real one. It matters only if people
kill a large share of the young; the measurements below say whether they do. `hares_per_km2`,
`red_deer_per_km2` and `roe_deer_per_km2` can be lowered to a quarter for the other choice.

### What no choice keeps

A body, a hand and a tree have one size. In a short year these stay out of proportion, and only a
longer year mends them:

- **Fat on the body.** A full reserve is 28 days of food. That is most of a 45-day winter half and a
  sixth of a real one. Hungry winters are easier to survive here than in life.
- **A store.** A crib holds about 112 days of nuts for one person, more than a whole 90-day year.
  What people can gather in the season is right; the room to keep it is generous.
- **Work on shelters and tools.** Putting up a lean-to takes the hours it takes. If it lasts half a
  year, then in a short year it takes four times the share of people's working days. The same goes
  for mending: in a 90-day year a shelter wears four times as much between two days of work on it.
- **What one tree gives.** Logs, bark and leaves of a tree are not thinned, so for each day of work
  the woods bear four times as much of them as in life. None of them runs short.

The way out is the setting `days_per_year`, which was there before. Everything in this table is right
at 365, less wrong at 180, and history takes longer to watch.

## What changed

Five years of 90 days in seeds 1, 2 and 3: the desktop version of 2026-12-24 against a build of this
branch from before it was joined with the latest `living-valley-visuals`.

| | Before | After |
|---|---|---|
| Alive after five years, of about 40 | 60, 52, 51 | 0, 0, 3 |
| Starved in five years | 1, 1, 2 | 47, 41, 39 |
| Hares born in five years | 913, 805, 842 | 2,815, 1,703, 2,294 |
| Hares trapped, of those born | 66%, 94%, 77% | 25%, 49%, 33% |
| Fish left after two years, of what the lakes hold | 92%, 90%, 94% | 52%, 55%, 57% |

Animals now breed in step with people, and lakes are used up in as many years as they would be over real
years. The famine is not new: the desktop version has it in years 9 and 10 (43 starved in seed 1, 29 in
seed 2, none in seed 3 in ten years). It comes in years 2 to 5 now.

## Why people starve

Measured on 2026-12-24 in seeds 1, 2 and 3 over four years of 90 days, with `examples/seasons_food.rs`
and a probe that looked every ten minutes at what each grown person did in the nut season. No
behaviour was changed for it.

**The land grows enough; picking it is too slow.** A normal year grows about 90,000 Mcal of hazelnuts,
and 45 people need about 9,700 Mcal of food in all. They pick 2,400 to 2,600 Mcal of the nuts, about 3%. They spend
7 to 9 hours a day at it and bring in 430 to 780 kcal an hour, though they could pick 3,500 at a full
bush. Most of that is eaten at once, so 540 to 680 Mcal lie in store when the season ends: 5 to 7 days
of food.

| Seed 3 | Year 1, good | Year 2, normal | Year 3, poor |
|---|---|---|---|
| Nuts grown, Mcal | 144,800 | 90,400 | 27,100 |
| Still on the bushes when the season ends | 48,700 | 30,300 | 9,300 |
| Kcal an hour, late in the season | 1,050 | 680 | 250 |
| Picked, until 60‰ of a year after the season | 3,210 | 2,370 | 220 |
| In store at the season's end | 1,090 | 550 | 0 |
| Starved from this autumn to the next | 0 | 17 | 19 |

Famine follows normal years too: in seeds 1 and 2 nothing worse than a normal year came before it.

**Why picking is slow.** The rate falls with how full a bush is, and full means the whole crop of a good
year hanging at once (`thicket_capacity`). That never happens. The crop ripens evenly over 47 real days
while 4.8% of what is there is lost on each of them, so the most a bush ever holds, on the last
day of the season, is 42% of a good crop in a good year, 26% in a normal one and 8% in a poor one. Nobody can ever pick at the 3,500 kcal an
hour that [the sources](CALIBRATION.md) give for a full bush; the best there is, is about 900 in a
normal year. Berries work the same way.

**What this fix did to it.** Before, the same 4.8% was lost each game day, 12 times in a season instead of
47, so a bush held up to about 77% of its crop. The loss is right by the year now, and that made picking
about 2.3 times slower. A year of 365 days has always been like this, which is why people die out there
too. The mistake is in what the rate is measured against, not in the loss.

**What it is not:**

- *Not known, or too far:* somebody knows of every hazel; a fifth to a half of the nuts lie within a
  kilometre of a camp, and people pick 400 to 1,300 m from home.
- *No room:* stores are full for 0 to 1 of the 11 hours awake by day in a normal year, but for up
  to 3.9 in a good one. Nobody built a crib. Room would be the next limit if picking were faster.
- *No wish to store:* nobody had as much as they wanted.
- *Busy with the day's food:* partly. Early in the season people are hungry for 2.5 to 12 of 13 hours.
- *Lakes fished out near the camps:* no. Great and small lakes alike mostly stand at 40 to 60% by the
  third year. Fishing then brings about half as much an hour, and all lakes together can grow at most
  about 2,200 Mcal a year, food for ten people. In the short days people catch less than they burn.

### Picking measured against a laden bush

Corrected on 2026-12-24. The rate is now measured against the most that ever hangs on a bush at once, at
the peak of a good year (`laden_bush`). It is worked out from the crop, the season and the daily loss, so
there is no new number, and it holds at every length of the year. The rates, crops and losses of the
sources are as they were. At the peak a normal year gives 62% of the full rate and a poor one 19%, as
their crops do, and a picked-over bush is still slow. A test checks this at 90, 180 and 365 days.

Fish never had this mistake: lakes begin full, so their full rate is one people do meet. Nothing else is
gathered at a rate that falls with what is left.

Five years of 90 days, before and after this correction, with `examples/seasons_food.rs`.
Measured before shelters wore out bit by bit; not run again since:

| | Seed 1 | Seed 2 | Seed 3 |
|---|---|---|---|
| Nut years | normal ×3, poor, normal | normal ×2, good ×2, poor | good, normal, poor, normal ×2 |
| Nuts picked in the season, first two years, Mcal | 4,200 → 7,700 | 4,300 → 7,700 | 4,800 → 8,300 |
| Days of food in store at the season's end, each year | 6, 6, 1, 0, – → 14, 24, 14, 0, 60 | 7, 6, 8, 7, 0 → 17, 22, 38, 42, 0 | 12, 6, 0, 2, 13 → 23, 23, 2, 17, 16 |
| Starved by the spring before the first poor nut year | 34 → 26 | 28 → 0 | 10 → 0 |
| Starved in all | 45 → 49 | 40 → 42 | 36 → 33 |
| Alive at the end, of about 40 | 0 → 1 | 2 → 2 | 8 → 11 |

The 60 days in seed 1 are those of the one person left. In seeds 2 and 3 famine now begins with a
poor nut year (in seed 2 the first 4 starve in the summer before those nuts are ripe), as in the desktop
version, whose famines are in years 9 and 10, poor nut years too. It does not end there: in seed 3 another
6 of 19 starve two years later, after a normal season. In seed 1 it still begins after a normal one. A poor year still kills most people: there are then 27,000 Mcal of nuts for
40 to 50 people, but at 19% of the full rate nobody can pick much more than they eat, the stores hold 0 to
2 days, and the lakes are down to a third or half. The stores of the best year held 42 days.

**Room is the next limit, but not the only one.** When the first season ends 11 to 13 of about 30
household stores are full, later 2 to 12 of 20 to 30, and in good and normal seasons some 500 to 1,800
kcal spoil for each person and day while more than 20 people live there. Left alone
here: bigger stores are a step of their own.

## All timings

"Day" is body and work, "year" is nature's clock, "amount", "learning" as above. *D* is days per year.
A row says "kept" where nothing changes.

### Body and work: the day

| Setting or code | Was | Now | Why |
|---|---|---|---|
| `sleep_`, `fire_sleep_`, `hut_sleep_`, `closed_sleep_`, `cold_sleep_`, `bare_ground_`, `rest_`, `walk_`, `pick_`, `gather_`, `chop_`, `make_kcal_per_hour`, `pregnancy_kcal_per_day`, `store_kcal_per_day` | day | kept | What a body burns |
| `metabolism_by_age`, `water_base_ml_per_day`, `drink_ml_per_second` | day | kept | The same |
| `berry_`, `nut_`, `fish_`, `hand_fish_`, `store_kcal_per_hour`, `wood_per_hour`, `leaf_kg_per_hour`, `leaf_lay_kg_per_hour`, `hang_kg_per_hour`, `stack_kg_per_hour`, `strip_cm_per_minute`, `cord_cm_per_hour` | day | kept | What a pair of hands does in an hour |
| `walk_cm_per_second`, `climb_minutes_per_metre`, `way_recheck_minutes`, `dusk_margin_minutes` | day | kept | Walking and daylight |
| All `*_build_minutes`, `*_minutes_per_m2`, `cook_`, `flake_`, `flake_cut_`, `nettle_`, `log_chop_`, `skin_hare_`, `scrape_`, `soften_`, `trap_reset_`, `spear_make_`, `pole_`, `spear_`, `stave_`, `bow_`, `shaft_`, `arrow_minutes` | day | kept | Time to make something |
| `practice_minutes_per_day` | day | kept | Spare time in a day; what is learned from it is under learning |
| `berry_shelf_life_hours` 48, `fish_` 24, `cooked_fish_` 48, `hare_keeps_*`, `skin_keeps_*_hours` | day | kept | Fresh food is eaten or lost within days |
| `dry_days_warm`, `_cold`, `_fire`, `skin_dry_days` | day | kept | Work in progress on a rack |
| `fire_wood_per_hour`, `campfire_wood_per_hour`, `wood_stock_nights`, `damp_loss_per_mille` | day | kept | Firewood is burned by the night and stacked for the next two |
| `strip_days` 20, `tray_days` 60, `strap_days` 90, `spear_lasts_minutes`, `bow_lasts_shots`, `bed_kg_days`, crushed beds | day | kept | Worn out by use, and things are used by the day |
| `trap_stands_days` 30, `SIGN_DAYS` 30, `NIGHTS_REMEMBERED` 40, `trap_catch_per_mille`, `PINNED_MINUTES` | day | kept | Rounds of the traps, hares passing each night |
| `leisure_walk_days` 7, `visit_days` 10, `store_gift_days` 3, `store_keep_days` 10, `FAMILY_STORE_DAYS`, `VISIT_MINUTES`, `WORK_IN_A_DAY` | day | kept | Days of food and of company |
| `terms_memory_hours`, `kin_goodwill_minutes`, `refusal_grievance_minutes`; fading of credit and grievance | day | kept | Favours are goods and work; both are paid by the day. In a short year a favour is remembered for more years |
| `NIGHTS` of comfort 3, sleep pressure `DRAIN`, `BUILD` | day | kept | Sleep |
| Wounds: bleeding, `NURSES_SECONDS`, `HEALS_MINUTES` 10 days; deer wariness 5 days; tracks, sight, waiting (`hunting.rs`); lost spears 5 days | day | kept | A hunt and what follows it take days |

### Nature's clock: the year

| Setting or code | Was | Now | Why |
|---|---|---|---|
| `berry_season`, `nut_season`, `leaf_season`, `bark_season`, `nettle_season`, `arrival_per_mille`, season spans, daylight | year | kept | Seasons |
| `pregnancy_`, `weaning_`, `amenorrhea_`, `solid_food_milli_years`, `pair_from_years`, `last_birth_years`, growth, work, walking and range by age, `learns_from_age_milli`, `death_per_million_by_age`, `fecund_per_mille_per_cycle` | year | kept | A life |
| `tree_regrowth_years`, `bark_regrowth_years`, new leaves, nettles and leaves each spring | year | kept | Growth |
| `dried_fish_shelf_life_per_mille` | half a year | kept | Kept through a winter |
| Deer: growth, rut, calves, deaths, fat, food eaten and grown | year | kept | Already in step |
| `nut_shelf_life_hours` 8,760 | hours: 4 game years | real days: 1 year | "Keep about a year" in the source |
| `ground_loss_per_mille` 5, `floor_loss_per_mille` 1 | a game day | a natural day | Share of the autumn store left in spring |
| `berry_loss_per_mille_per_day` 48, `nut_loss_per_mille_per_day` 48, and what people expect to find | a game day | a natural day | Half gone in 14 days of a season of 47 |
| `hare_young_per_year` 5 | 1 draw in 365 each day | as many each year | Generations |
| `hare_grown_days` 180, `hare_life_days` 1,825, `YOUNG_LOOK_ROUND_DAYS` 7 | game days | real days | The same |
| `hut_days` 180, `bark_hut_days` 360, `post_house_days` 900, `hut_cover_days` 200 | game days | real days | Rain, frost and rot; winters a roof lasts |
| Wear of a shelter, and of the heap it leaves (`wear.rs`) | — | real days | Counted from the lifetimes above, so an unmended shelter still falls on its last day, and its heap is gone after as long again |
| `hut_mend_minutes` 30 | — | kept | Work goes by the day |
| `home_outlook_days` 15 | game days, "a sixth of the 90-day year" | 61 real days, a sixth of any year | The next season; still 15 at D = 90 |

### Yearly amounts used up by the day

| Setting or code | Was | Now | Why |
|---|---|---|---|
| `berry_kcal_per_year`, `hazel_kcal_per_year` and what a bush holds | × D / 365 | kept | Food for each day |
| `fish_growth_percent_per_year` 40 | × D / 365 | the whole rate each year | Years to recover |
| `fish_kg_per_hectare` 100 | full | × D / 365 | Years to run down |
| `tree_deadfall_kg_per_year` 2, `tree_wood_kg` 16 | full | × D / 365 | Fires burn by the night; what lies there is eight years of fall, as before |
| `leaf_kg_per_year`, `logs_per_tree`, `bark_cm_per_tree`, `nettles_per_bush`, `fell_wood` | full | kept | What one tree offers whoever comes to it; see [What no choice keeps](#what-no-choice-keeps) |

### Learning, and getting to know someone

| Setting or code | Was | Now | Why |
|---|---|---|---|
| `forage_`, `wood_`, `craft_half_hours`, `experience_half_years`, `founder_*_hours` | × 365 / D | kept | Mastery at the same age |
| `invent_per_million_per_hour` | × 365 / D | kept | |
| `skill_rules`: ideas (`idea_per_million`) | an hour, night or occasion | × 365 / D | As with the line above |
| `skill_rules`: seen and shown (`seen_`, `shown_per_mille`), `trap_idea_per_million`, `shelter_seen_per_mille` | an hour or occasion | × 365 / D | Known by the same age |
| Familiarity: minutes together, and `tie_fade_per_million_per_day` | a day | kept | Decided by the owner on 2026-12-24. People live their hours together by the day. A casual friend takes about 50 hours together and a close one 200 (Hall 2018), and the owner sees those days pass. Counted by the year, couples formed after two or three days and 44 hours. What fades must keep to the same clock as what grows, or two people who spend an hour a day together would end up a quarter as close |
| `pair_familiarity_minutes` 168 h, `welcome_minutes` | minutes | kept | Marks on that scale |
| `help_watch_days`, `help_again_days`, `guest_days` | day | kept | Going hungry and being fed go by the day |

### Neither

`days_per_year` itself.

## Checks

- The ratios of the first table are tested at 90, 180 and 365 days a year (`tests/same_time.rs`).
- A test fails if a setting that looks like a timing has no line in `TIMING_SPECS`, if a constant that
  looks like one is not listed with its clock, or if a 365 stands anywhere but in the shared module.

## Not part of this

Fingerprints change and are recorded again when the branches are joined. No number is chosen here
because more people live with it.
