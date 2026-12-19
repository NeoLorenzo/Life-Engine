# Step 19.1: Better judgement and families that share (proposed, not approved)

- **Mechanism & Why:**
  1. **Families share food.** A hungry child, or a partner with an empty store, eats from the stores of their parents or partner in the same camp. Today every adult keeps a private store: in seed 3 a three-year-old starved over 12 days while their father slept in the same camp beside 46,000 kcal of nuts.
  2. **Couples share one hut and hearth.** A partner's hut counts as one's own, so couples stop building two.
  3. **People learn how the crop is this year.** Each thicket found poorer or richer than expected shifts what they expect of the ones not yet seen. Remembered nuts also rot in memory as they do on the ground.
  4. **Hunger has degrees.** Today "hungry" is on or off, so someone days from death decides like someone who skipped a meal. The hungrier a person is, the less they discount unknown food, the longer they work, and the more readily they ask for help.
  5. **The starving may ask for stored food**, not only what someone is carrying. Agreeableness, kinship and past favours still decide the answer. This brings a small part of step 23 forward.
- **Personality:** each trait keeps its job; two gain reach. Extraversion stops mattering once a person has joined a camp, so it should also drive visiting and asking. Neuroticism only sets how early people head home, so it should also drive how much they store against a bad year.
- **Agent Boundary (`LocalView`):** stores of family members at the same camp; a running tally of this season's thickets (found against expected). No crop class or global total is exposed.
- **Config & Anchoring:** hunger levels as shares of the body's reserve (`Anchor::Day`), judged and recorded in `docs/CALIBRATION.md`.
- **Clock & Streams:** existing person wake-ups; no new random stream.
- **Conservation & Invariants:** store-to-person transfers balance to the kcal.
- **Pattern Checks:** child survival to 15 against forager figures; nobody in a family starves beside a family store; nuts gathered in a Poor year.
- **Explicitly Left Out:** hunting, camps moving as one, property.

## Evidence

Scratch trials of parts 1 and 3 only (4 seeds, 10 years of 90 days, founders spread over 7 km). Parts 2, 4 and 5 and the trait changes are untested.

| Version | Alive at year 10 | Children who reached 5 |
|---|---|---|
| Current code | 40, 33, 27, 32 | 0 |
| Crop learning only | 43, 37, 41, 34 | 0 |
| Family sharing only | 36, 32, 28, 42 | 14 |
| Both | 49, 44, 40, 44 | 32 |
