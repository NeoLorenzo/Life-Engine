# Realism review, 19 December 2026

An independent review of `valley-core` at `a37e50c`, run on unmodified code in a scratch copy: 3 seeds for one year and 4 seeds for ten years (90-day years). Nothing here has been changed in the simulation. Each fix needs its own delta spec and approval, and will change the pinned fingerprints.

**Main result: the valley dies out because of how people decide, not because food is short.** After 10 years, 40 founders are down to 3, 5, 2 and 12 people (seeds 20260813, 1, 2, 3).

"Tested" means a patched scratch copy was run. "General knowledge" means the real-world figure was not looked up.

## Findings, most important first

| # | What happens | Cause | Fix | State |
|---|---|---|---|---|
| 1 | People starve beside their own full store: 16 of 29 first-year starvation deaths. Person 16 died on day 55 with 66,075 kcal at their hearth. | A hungry person goes for wood to swap for food, aiming for more spare wood than they can carry. The surplus goes on the campfire, so the target is never met (`forager.rs`, trade branch on `person.hungry`; `wake.rs`, `feed_fire`). | Skip the wood trade while the person's own store has food. | Tested: these deaths went to 0 |
| 2 | Cautious people never try fishing and starve resting in camp: 11 of 29. | The catch expected in water never fished is scaled by openness (`expected_stock_per_mille`). For low openness it falls below the effort cost, so fishing is never considered. | Assume the full rate for untried water, at least when hungry. | Tested: these deaths went to 0 |
| 3 | Every child who reached age 3 died within about four months (18 of 18), 12 of them with a living mother. | A three-year-old cannot gather enough, and parents give only food they are carrying (`ties.rs`, spare food). | Let children eat from a parent's store. | Cause found; no working fix tested |
| 4 | In a Poor hazel year people walk 10–12 h a day from thicket to thicket and lose half their reserves (days 194–202, canonical seed). | Every unchecked thicket is expected to hold a normal crop, however many poor ones were just seen. Remembered stock also never decays out of season. | Lower the expectation after a few poor thickets; decay remembered stock. | Ended the chase, but did not improve 10-year survival |
| 5 | Almost no trees: 2.25 harvestable trees per hectare, against hundreds in real lowland forest (general knowledge). | Stands are resource sites, not woodland. | Draw woodland in the viewer. | Done in `valley-app` as scenery |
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
