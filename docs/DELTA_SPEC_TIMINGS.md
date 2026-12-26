# Work takes as long as in life

The owner saw people take ten minutes over three sticks, and a quarter of an hour and more over a trap. This goes through
every time of handwork, building, preparing food and carrying, and sets those that are not true to life. It follows the
audits of 2026-12-22 and of step 19.6, which left most building times as estimates.

- **Mechanism & Why:** No new mechanism. A time is judged as finding the material, preparing it and putting it up, by the
  sticks and ties that are really drawn for the thing. Three faults are looked for: finding the wood counted again although
  it is fetched as work of its own, times of somebody who is still learning, and times without the material they need. What
  is too fast becomes slower by the same rule.
- **Agent Boundary (`LocalView`):** Unchanged.
- **Config & Anchoring:** New defaults only, all `Anchor::Day`; the table with reasons and sources is in
  `docs/CALIBRATION.md`. A trap is built by making it and then setting it, so setting one the first time takes as long as
  setting it again (`trap_build_minutes`, `trap_reset_minutes`).
- **Clock & Streams:** Unchanged; histories change because tasks end sooner or later.
- **Conservation & Invariants:** Unchanged. No material amount changes.
- **Pattern Checks:** Minutes for each stick and tie that is drawn; minutes a day by activity in four valleys before and
  after. Nothing is tuned to what it does to people.
- **Explicitly Left Out:** How fast people invent things, the drawn movements, and the logic of any task.

## As built

- Fifteen times became shorter and one, picking leaves, twice as long. The table is in
  [CALIBRATION.md](CALIBRATION.md#true-times-of-handwork-2026-12-26). A trap takes 10 minutes from the first stick to the set trap,
  a spit 3, a rack 25, a lean-to for one 28.
- No fault was found in how tasks are ended or begun again that made building slow. Two pieces of work are lost whole when they are broken
  off: skinning a hare that was shot, and setting or emptying something in the water. They were left as they are.
- Shorter times make some things worth it sooner. A spit now pays for a tenth of a kilogram of fish instead of a third.
- Most building times are still estimates. Nobody was found who timed a deadfall, a rack or a tray with flint tools.
- Small camps (14 people, 200 days in years of 8 days, no weather, 8 seeds) fare no worse: 193 people alive at the end against 170 before,
  13 starved against 19. The test of family trees starts with 20 people instead of 14, because its one camp of 14 had only two
  generations.
