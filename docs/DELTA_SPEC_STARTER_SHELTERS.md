# Step 19.12: Starter shelters

The heavy log hut goes. In its place come small shelters of poles, ties and leaves for one, two, three or four sleepers. The owner asked for this on 22 December 2026, so it is built without a separate approval; the choices made are named below.

- **Mechanism & Why:** A roof cost 23 logs, an axe and days of work, and stood last in the order of work, behind the winter store and only for people in camps. So nobody had one in the first month, and people with full stores slept in the open. A shelter now takes a few hours with bare hands and a flake, and people weigh it as they weigh a trap.

## The shelter

| Sleepers | Floor | Poles | Ties | Work on the frame | Full cover of leaves |
| --- | --- | --- | --- | --- | --- |
| 1 | 2.4 m² | 14 kg | 4.8 m | 48 min | 24 kg |
| 2 | 3.6 m² | 21 kg | 7.2 m | 72 min | 36 kg |
| 3 | 4.8 m² | 28 kg | 9.6 m | 96 min | 48 kg |
| 4 | 6.0 m² | 36 kg | 12 m | 120 min | 60 kg |

- Only the floor differs: 1.2 m² to get in and turn round, and 1.2 m² a sleeper. Everything else follows from the floor, at one rate a square metre. Aka huts are 4.8 m² for about three sleepers, Hadza huts 5 to 7 m².
- Poles are the fallen wood people already pick up. No axe.
- The frame goes up only as fast as its poles arrive, so anyone can add poles or an hour of work and the shelter keeps both.
- It keeps the wind off its sleepers in proportion to the leaves on it, as the log hut did.
- Its cover rots at the old rate (all of it in 200 days). The frame falls after 180 days and has to be built anew.

## Who sleeps under it

- A shelter has as many places as it is made for. Everyone who can walk needs a place of their own; a child who cannot walk yet sleeps against a parent and takes none.
- People who share a hearth share its shelters. The builder has the first place, then the youngest.
- **A growing family** adds to the shelter it has, up to four places, and pays only for the difference. The old places stay in use meanwhile. A fifth sleeper needs a second shelter beside the first.

## Why people build

- **Worth:** what the sleepers at their hearth who lack a place burn more in a night, over the nights the shelter will stand. The careful value it more, as with beds and traps.
- **Cost:** minutes for the ties, the poles, the frame, the leaves and the walks for them, at the food they could find in that time.
- They build when the worth is more than the cost. There is no bonus and no date by which people must have one.
- **Order of work:** after hunger, thirst, tonight's wood, the family's food and leaves for the beds; before traps, trays and the winter store. The same for people who live alone.
- Without leaves on or under the trees (early spring) a frame would keep out nothing, so nobody begins one.

## Together or side by side

- Two households in a camp move under one roof when neither has a place yet, or one has places free; when they fit in four; when each would do the other's share of the work for nothing (the same test of goodwill as for gifts); and when that takes less work than two shelters, counting any rack or floor they would have to build again.
- People who keep away from a busy fire keep their own roof, unless it is their partner's.
- Everyone else in a camp builds at their own hearth, which is next to the others'.

## When people settle by a new fire

- They keep their own shelter if it stands within 4.5 to 21 m of the fire, or else move into an empty one there that has the most of the places they need. Otherwise they settle on clear ground.
- Nobody settles on top of a shelter that stands, and no fire is lit within 4.5 m of one.
- Weighing a move, they count the work of building again and one night without a roof, not a cold night for ever. When there are no leaves to build with, they count every night.

## Help

- Someone at work on a shelter asks those of their camp within talking distance who have no more pressing work. A helper works on the same frame.
- Who owes them, trusts them or is kin helps for nothing, and it is remembered as every favour is. Anyone else asks for the food they would have found in that time, and gets the job only if that is less than the builder's own time is worth and the builder has the food at hand.
- The food is handed over as the work is done, minute for minute.

- **Agent Boundary (`LocalView`):** One new field, `roof`: the shelters at one's own hearth, who there has no place, what is still missing, and whether someone there is already fetching the ties; and the shelter one has promised to help with. All of it stands or lies in front of them.
- **Config & Anchoring:** `hut_base_dm2` 120, `hut_place_dm2` 120, `hut_wood_per_10_m2` 60 kg, `hut_ties_per_m2` 200 cm, `hut_minutes_per_m2` 20, `hut_leaves_per_m2` 10 kg, `hut_days` 180 and `hut_cover_days` 200 (both `Anchor::Day`: wood and leaves rot in real days). Sources in `CALIBRATION.md`. Gone: `hut_logs`, `hut_log_days`, `hut_leaf_days`, `hut_ties_cm`, `hut_tie_minutes`, `hut_leaves`.
- **Clock & Streams:** No new wake-ups and no new randomness.
- **Conservation & Invariants:** Poles count as built wood, ties as tied, leaves as leaves on huts; when a frame falls they go to the wood, ties and leaves lost. No shelter has more sleepers than places, and nobody has a place away from their hearth.
- **Pattern Checks:** A one-person shelter takes a couple of hours from the first pole, as survival schools give; most people in foraging camps sleep under a roof within days of settling.
- **Explicitly Left Out:** Better kinds of house, grass, bark and hide covers, rain, mending a frame pole by pole. **Axes:** the log hut was the only thing an axe was for, so nobody needs one any more. People still make them for practice, and what they know of them stays.
