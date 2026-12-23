# Step 19.13: Three tiers of shelter, comfort and beds

The owner asked for this on 22 December 2026: three tiers of shelter that people learn, a feeling of comfort, and better beds. It builds on the [starter shelters](DELTA_SPEC_STARTER_SHELTERS.md). The choices made are named below.

- **Mechanism & Why:** Everybody could build the same lean-to from the first day, and nobody had a reason to want more. Now each tier has to be thought of or seen, each better tier costs real material and work, and people who sleep badly look for something better.

## The three tiers

| Tier | What it is | Made of | Tool | Stands |
| --- | --- | --- | --- | --- |
| 1 Lean-to | One sloping side, open to the fire | Poles, ties, leaves | Flake | 180 days |
| 2 Bark hut | The lean-to closed in front, bark over the leaves | More poles, more ties, sheets of bark | Flake, in the season when bark peels | 360 days |
| 3 Post house | Posts and beams set in the ground, room to stand | Logs, and the poles and bark of the hut before it | Axe | 900 days |

- All three come for one to four sleepers.
- **Better tiers are built on the one before.** The sleepers keep their old roof until the last piece is in. Poles, bark and leaves move on to the new shelter, so nothing is counted twice.
- **Tier 2** needs bark for the slope, the front and both ends. Leaves under bark stay dry, so they stop rotting. It is closed, so without a fire it is warmer than the lean-to.
- **Tier 3** gives room, height and years. It is **not** warmer than tier 2 for the same sleepers: the same bark keeps out the same wind, and there is no hearth inside.
- Materials come first, then the work. Whoever sleeps there can bring some of either, and what is brought stays with the shelter.

## Knowing how

- Three skills in [the tree](DELTA_SPEC_DISCOVERIES.md), which nobody has at the start. The lean-to needs flakes and bark first, and each better shelter the one before.
- **Lean-to:** an easy idea. It comes after a night in the open, more often to open minds.
- **Bark hut:** the idea comes to someone who knows the lean-to while they peel bark, or after an uncomfortable night under one, more often the worse it was.
- **Post house:** the idea comes to someone who knows the bark hut while they work with an axe or on one.
- **Seeing:** who walks past one, or lives by one, may see how it is made. **Showing:** who works on one together with someone, or shares their fire, is shown.
- Children learn nothing of this until they can do a grown person's work.
- Heaping leaves and lying on a hide need no learning.

## Comfort

A feeling from 0 to 1,000 for each person, from where they slept.

| Part | Most | From |
| --- | --- | --- |
| Shelter | 350 | A third for each tier: rain off, closed to the wind, room to stand |
| Warmth | 300 | The food they burnt against the cold, as the engine already counts it |
| Bed | 250 | Leaves 150, soft hides 100, each by how much of a whole bed there is |
| Room | 100 | Floor for each sleeper, up to 2.5 m² |

- Clothes will add to the warmth part. They are not built: there is one named place for them, and it is 0.
- The feeling is an average over the last three nights, so one bad night does not turn it over.
- **What it does:** a better shelter or bed is worth the food it saves plus the comfort it brings. The second part grows with how uncomfortable someone is now. It is weighed in minutes of work: someone without any comfort would work 60 minutes a day to have all of it. Leaving a shelter costs the comfort it gave, for one night if they can build the same again, or else only what a plainer one lacks.
- **Personality:** people high in neuroticism feel discomfort more strongly. No other trait is used.
- **No effect on the body.** Studies agree that cold sleepers wake more, but none gives a size for sleepers like these, so sleep is left alone. The food burnt in the cold is already counted.
- **The weights and the worth in minutes are judgments,** marked as such in `CALIBRATION.md`.

## Beds

Bare ground, leaves, a hide, and a hide over leaves. Leaves are heaped as now. Hides are the soft hare skins people really have: ten make a bed. A hide under a sleeper keeps out the cold of the ground as it does now, so leaves under hides are fetched for comfort alone. Leaves go to cold beds first, then over the roof, and last under hides. Each of the four is drawn, and the person panel names it.

- **Agent Boundary (`LocalView`):** what stands at one's own hearth, what one knows, what one's own nights were like.
- **Config & Anchoring:** new settings begin with `bark_hut_` and `post_house_`; how often people think of each shelter stands with the other skills in `SKILL_RULES`. The weights of comfort are named constants at the top of `comfort.rs`, because they are judgments that nothing else uses. All are `Anchor::Day`: wood rots, bark peels and people work in real days.
- **Clock & Streams:** no new wake-ups. One new named stream, `ShelterSeen { minute, forager_id }`; ideas are drawn as for every skill.
- **Conservation & Invariants:** bark and logs in a shelter are counted; when it falls they go to what is lost. Nobody builds a tier they do not know.
- **Pattern Checks:** founders have no roof on the first night; most have one within days; bark huts appear in or after the first spring; post houses come last. More tiers go with more comfort. (Expected before building: post houses stay few. They do not: see [what was measured](CALIBRATION.md#step-1913-three-tiers-of-shelter-comfort-and-beds-2026-12-22).)
- **Explicitly Left Out:** clothes, a hearth inside, dug-in floors, turf, thatch, rain as such, big hides, mending piece by piece.
