# Why berries are hardly picked

People arrive on the first day that berries are ripe, yet the figures said that a grown person picks for 6 to 16 minutes a day and digs roots for 150 to 215. This looks for the cause in the choices themselves.

- **How it was looked at:** `food_minutes` (an example of valley-cli) now counts what people pick by the plant. For everybody who chose to dig in the first 11 days of seeds 1 to 4 (23,498 choices), the best place of each kind was worked out and printed: kcal an hour, stock, walk, how many places they know and how many they have looked at.
- **What it showed:**
  1. **Much of the picking was not counted.** Whoever gathers for the family says "gathering food for the family", whatever they pick.
  2. **The rest is mostly sensible.** The season starts on the day they arrive, so the bushes are nearly bare: 5 to 14 kcal on a bush on day 1, 50 on day 11. Burdock stands full all summer.
  3. **One fault.** Some people dig all day where nothing is left (see below).
- **Mechanism & Why:** People go by what they were told of a place until they have seen it later than the teller. That was only checked for berries and hazel. Whoever was told of roots kept believing it with their hands in the empty ground, and dug on, one minute at a time, until dusk. Now their own look counts for every kind of plant.
- **Agent Boundary (`LocalView`):** Nothing new. They go by what they saw themselves.
- **Config & Anchoring:** No number changes. What the sources say of them is below and in CALIBRATION.
- **Clock & Streams:** None.
- **Conservation & Invariants:** None.
- **Pattern Checks:** Nobody digs on at a place they have found empty. Minutes a day for each food, stores and deaths on seeds 1 to 4 over 25 days, before and after.
- **Explicitly Left Out:** Any bonus for berries, and a wish for variety: no such rule exists for any food.

## As built

What digging and picking were worth to those who chose to dig (middle values; kcal an hour with the walk there, and for roots with roasting them):

| Seed and year for berries | Day | Berries | Kcal on a bush | Roots | Berry places looked at |
|---|---|---|---|---|---|
| 1, poor | 1 | 85 | 5 | 741 | 6 |
| 1, poor | 5 | 335 | 22 | 824 | 19 |
| 1, poor | 11 | 499 | 33 | 718 | 49 |
| 2, normal | 1 | 157 | 10 | 729 | 6 |
| 2, normal | 5 | 582 | 36 | 639 | 11 |
| 2, normal | 11 | 723 | 51 | 881 | 37 |
| 3, good | 1 | 221 | 14 | 790 | 6 |
| 3, good | 11 | 863 | 54 | 890 | 66 |
| 4, normal | 1 | 154 | 10 | 814 | 7 |
| 4, normal | 11 | 706 | 50 | 889 | 56 |

- **They do know the bushes.** From day 3 nearly everybody who dug knew of a berry place they could go to, a walk of 1 to 5 minutes away. In no case where roots were chosen were berries worth more to that person (10,670 choices of seeds 2 and 4 in the first six days, compared by their own reckoning).
- **Why roots win at first:** a bush with a fifth of its berries takes about five times as long to pick for the same food, while a burdock root is as big on day 1 as on day 20. From day 4 or 5 people pick 40 to 80 minutes a day in normal and good years. In a poor year (seed 1) the bushes never fill, and hardly anybody picks.
- **Eating while picking** is counted: what they eat there does not have to fit in their hands.
- **The fault:** in 30 of 748 days of a person the same choice was made more than 60 times, up to 831 times, half of all the choices looked at. Those that were traced all dug at a place with nothing left, and stayed hungry.

Minutes a day of a grown person on days 1 to 11, and what was there after 25 days:

| Seed | Berries before | after | Roots before | after | Fish before | after | In store before, Mcal | after | Alive before | after |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 6 | 6 | 98 | 98 | 60 | 60 | 5,017 | 5,017 | 40 | 40 |
| 2 | 52 | 39 | 106 | 90 | 44 | 106 | 4,374 | 4,928 | 40 | 40 |
| 3 | 55 | 51 | 71 | 63 | 16 | 48 | 6,740 | 7,002 | 39 | 39 |
| 4 | 37 | 34 | 74 | 70 | 179 | 187 | 5,594 | 4,974 | 40 | 40 |

- Less is dug for about as much food. Berries did not rise, and nothing was meant to make them. The rest differs as any two runs differ.
- **Numbers against sources:** picking berries at 1,200 kcal an hour from full bushes is at the generous end, so it does not hold berries back. The rate for burdock with a stick is borrowed from another root and has never been measured for burdock; people who dig it call it slow work. If it is too high, roots win too often. Nor does the hour include cleaning the roots. With no measurement to go by, both were left as they are.
- **Not judged:** whether burdock feeds as much as its table value. Much of it is inulin, of which the body gets about 1.5 kcal a gram, not 4.
