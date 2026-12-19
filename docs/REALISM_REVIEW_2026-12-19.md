# Realism review, 19 December 2026

An independent review of `valley-core` at `a37e50c`, run on unmodified code in a scratch copy: 3 seeds for one year and 4 seeds for ten years (90-day years). Nothing here has been changed in the simulation. Each fix needs its own delta spec and approval, and will change the pinned fingerprints.

**Main result: the valley dies out.** After 10 years, 40 founders were down to 3, 5, 2 and 12 people (seeds 20260813, 1, 2, 3). The first version of this review blamed decisions alone. The [follow-up](#follow-up-how-people-decide) shows two causes: poor decisions, and too many people for a 4 km valley.

"Tested" means a patched scratch copy was run. "General knowledge" means the real-world figure was not looked up.

## Findings, most important first

| # | What happens | Cause | Fix | State |
|---|---|---|---|---|
| 1 | People starve beside their own full store: 16 of 29 first-year starvation deaths. Person 16 died on day 55 with 66,075 kcal at their hearth. | A hungry person goes for wood to swap for food, aiming for more spare wood than they can carry. The surplus goes on the campfire, so the target is never met (`forager.rs`, trade branch on `person.hungry`; `wake.rs`, `feed_fire`). | Skip the wood trade while the person's own store has food. | **Fixed** |
| 2 | Cautious people never try fishing and starve resting in camp: 11 of 29. | The catch expected in water never fished is scaled by openness (`expected_stock_per_mille`). For low openness it falls below the effort cost, so fishing is never considered. | Assume the full rate for untried water, at least when hungry. | **Fixed**, with puddles ruled out |
| 3 | Every child who reached age 3 died within about four months (18 of 18), 12 of them with a living mother. | A three-year-old cannot gather enough, and parents give only food they are carrying (`ties.rs`, spare food). | Let children eat from a parent's store. | See follow-up: parents keep separate stores |
| 4 | In a Poor hazel year people walk 10–12 h a day from thicket to thicket and lose half their reserves (days 194–202, canonical seed). | Every unchecked thicket is expected to hold a normal crop, however many poor ones were just seen. Remembered stock also never decays out of season. | Lower the expectation after a few poor thickets; decay remembered stock. | Ended the chase, but did not improve 10-year survival |
| 5 | Almost no trees: 2.25 harvestable trees per hectare, against hundreds in real lowland forest (general knowledge). | Stands are resource sites, not woodland. | Make every tree real. | [Proposed](DELTA_SPEC_REAL_LAND.md); the viewer's scenery is temporary |
| 6 | One hut per adult, couples included: 39–40 huts for 29–36 people. | `wants_logs` (`huts.rs`) counts only a person's own and their parents' huts. | Count a partner's hut. | Not tested |
| 7 | 25–31% of the map is water, in about 3,000 lakes with a median size near 125 m² and depth near 0.1 m. | Every filled hollow becomes a lake (`water.rs`). | Treat pools under about 1,000 m² as damp ground, then recheck drinking distances. | Not tested |
| 8 | Nearly everyone sleeps from dusk to dawn, 12 hours, all year. Foragers sleep about 6–7 h (Yetish et al. 2015, from memory). | Night always means sleep. | A few hours of rest by the fire after dusk. | Not tested |

With 1, 2 and the memory decay of 4 patched, no adult starved in year 1 in any of 3 seeds (41–43 alive, against 29–36). Those runs still collapsed later (1–15 alive at year 10), so these fixes alone do not give a stable population.

## Deferred on purpose, but visible

- **No giving from stores** (step 23). In 24 of 29 starvation deaths a campmate held more than 10 days' food. Worth bringing forward.
- **Camps almost never move** (step 20).
- **No hunting** (step 21), so lean seasons rest on fish and nuts.
- Daylight is fixed at 12 hours; there is no winter cold or clothing.

## Recording gap

`DaySummary.logs_cut`, `axes_worn_out` and `campfire_burned_wood` are always 0, so the viewer cannot chart them.

## Looks right

Water intake, energy use, average walking, slopes, adult weights, how skills drift, infants staying with their mothers.

## Not checked

Old age (nobody passed 44), 365-day years, grouped starts, other map sizes, sizes of social circles.

## Follow-up: how people decide

Same four seeds, 10 years, after fixing 1 and 2.

- **Fixed:** year 1 ends with 41-44 people alive instead of 29-36. People no longer haul wood to buy food while their own store holds some, and cautious people try fishing when nothing better is known.
- **Found and fixed on the way:** people tested puddles for fish one by one. Those who starved had tried a median of 1,888 waters, though only 341-391 in the valley are big enough to hold fish. They now judge a pool by its size.
- **Still collapses around year 4 or 5**, when a Poor nut year meets lakes already fished down to 40-60%.
- **Poor years are partly misjudged.** About 7 million kcal of nuts stand on the land and people gather 0.3 to 0.5 million, walking past modest thickets towards imagined better ones.
- **Families do not share.** Each adult has a private store and hut. Children starve with food in a parent's store.
- **Hunger is on or off.** Nothing distinguishes a missed meal from the last days of life.
- **Campmates' stores cannot be asked for.** In 20 of 149 starvation deaths a campmate held 25,000 kcal or more.
- **Crowding:** 2.5 people per km2, against 0.1 to 1 in the calibration document. With 7 km, founders spread out, family sharing and crop learning, 40 to 49 people are alive at year 10. Neither the larger valley nor spreading out was enough alone.

### Does personality show?

Correlation between trait and share of daylight in year 1 (160 people, before the puddle fix):

| Trait | Shows in | Verdict |
|---|---|---|
| Openness | Exploring +0.49 | Works |
| Conscientiousness | Practice +0.60, storing +0.28 | Works |
| Agreeableness | Prices and gifts (not measured here) | Not judged |
| Extraversion | Only acts before joining a camp | Too narrow |
| Neuroticism | Only sets how early people head home; storing -0.31 | Too narrow; anxious people should store more |

Proposed fixes: [judgement and family](DELTA_SPEC_JUDGEMENT_AND_FAMILY.md), [real land](DELTA_SPEC_REAL_LAND.md).
