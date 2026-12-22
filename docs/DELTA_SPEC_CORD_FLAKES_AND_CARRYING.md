# Step 19.6: Cord, cutting flakes, and something to carry in (built)

Asked for by the owner: "surely they would need something like rope", and "a knife or something like that with sharpened stone". Approved on 2026-12-22 with "yes" to all three questions at the end, and built. What was measured is in [CALIBRATION.md](CALIBRATION.md#step-196-cord-flakes-and-something-to-carry-in-2026-12-22).

- **Mechanism & Why:**
  1. **Cutting flakes.** A blow on a stone knocks off a flake with an edge like a razor. It takes about a minute, and one axe stone gives several. A flake cuts bark, stems, fish and later hide, and goes blunt with use. This is the knife people had most: a hafted knife is only a flake in a handle, so it is left for later.
  2. **Cord.** Ordinary tree leaves are too short and weak to make rope. What works in a northern wood is the **inner bark (bast)** of lime or willow, and the **stems of nettles**. There are two grades, and most building needs only the first:
     - **Bast strips:** cut a young branch, peel it and use the strip at once as a tie. Quick, but it only peels well while the sap rises, from spring into summer.
     - **Twisted cord:** strips rolled and twisted by hand into two-ply cord. Slow, much stronger, and it keeps. Needed where something pulls hard, such as an axe head, a carrying strap or a snare.
  3. **Things need gear.** Building takes ties, and cutting them takes a flake. Someone who lacks them makes them first, asks for them or barters, as they do now for axes. Nobody is told to keep a stock.
  4. **Something to carry in.** Until now people carried up to 30 kg of nuts, berries or fish with nothing to put them in. That is not realistic, and it is the largest fault the audit of task times left standing.
     - A **bark tray**, folded from one sheet of bark and tied at the corners, holds berries, nuts and fish.
     - A **carrying strap** ties sticks into a bundle on the back, so a strong load of 30 kg replaces an armful of 12.
     - Without either, a person carries what fits in two hands and arms.
  - What this makes possible: skilled cord makers, a reason to gather bark in spring for the rest of the year, trade in something other than axes, and snares, traps and hides (built by the hare step from the same cord and flakes).

- **What each job would need:**

  | Job | Ties or cord | Cutting | Why |
  |---|---|---|---|
  | Spit | none | none | Two forked sticks hold the crossbar |
  | Store floor | 4 m of strips | flake | Sticks tied to two bearers |
  | Drying rack | 12 m of strips | flake | About 12 joints, a metre each |
  | Hut | 20 m of strips | axe, flake | Ridge pole and rafters tied. The leaf cover rests on them |
  | Axe | 2 m of twisted cord | flake | Binding the head to the handle |
  | Bark tray | 1 m of twisted cord | flake | Sewing or tying four corners |
  | Carrying strap | 4 m of twisted cord | flake | Twice round a bundle and over the shoulders |
  | Splitting fish to dry | none | flake | It cannot be opened cleanly with the fingers |
  | Skinning a hare | none | flake | 15 minutes of its edge; struck before going round the traps |
  | Bed, hearth, stacking | none | none | |

- **Agent Boundary (`LocalView`):** the person's own flakes, strips, cord, tray and strap; what campmates show they have; trees and nettles already seen and whether bark peels at this season. No knowledge of what will be needed later beyond their own plans.
- **Config & Anchoring:** all of these are first values. Only the ones marked so have a source.

  | Setting | Default (min to max) | Anchor | Basis |
  |---|---|---|---|
  | Knock off a flake | 1 minute (1 to 10) | none | Estimate |
  | Flakes from one axe stone | 8 (1 to 50) | none | Estimate |
  | Work a flake does before it is blunt | 60 minutes of cutting (5 to 600) | none | Estimate |
  | Bast strips from one tree | 20 m a year (1 to 200) | Year | Estimate; taking more would kill the tree |
  | Cutting and peeling strips | 2 m a minute (0.2 to 10) | none | Estimate |
  | Season when bark peels | 115 to 240 of 365 days | Year | Bark comes off easily in spring when the sap rises, and makers harvest lime in May [3]; the end date is an estimate |
  | Twisting two-ply cord | 3 m an hour (0.5 to 30) | none | About ten feet an hour by hand, one maker's figure [4]; faster with skill |
  | Nettles instead of bast | about 4 minutes of work and 1 g of fibre a stem | none | One maker's own figures [1] |
  | Strips dry out and are useless | after 20 days (1 to 365) | Day | Estimate; soaking brings them back, not modelled |
  | Twisted cord wears out | 90 days in use (10 to 1,000) | Day | Estimate |
  | Bark tray | 30 minutes, holds 8 kg, lasts 60 days | none, Day | Estimate |
  | Carrying strap | 4 m of cord, allows the full 30 kg load | none | Headloads of 24 and 33 kg are in `CALIBRATION.md` |
  | Food carried with no container | 2 kg (0.5 to 5) | none | Estimate: two cupped hands and the crook of an arm |

- **Clock & Streams:** new tasks `Knap`, `Strip` and `Twist`, each with an end minute like any other. No new cadence and no new random stream. Twisting can be done sitting at the fire after dark.
- **Conservation & Invariants:** stones turned into flakes; metres of bark taken from each tree and grown back each year; metres of strip and cord made, used, lost and held; no tray, strap, rack or hut without the cord that went into it.
- **Pattern Checks:** twisted cord of lime bast and of nettle was found at the lake settlement of La Draga in Spain, about 5300 BC [2], so both materials suit this period. The same study found oak bast too brittle. A rack should cost a morning at most, ties included. Survival over 900 days for seeds 1 to 4 and the default valley is reported before and after, and no number is tuned to improve it.
- **For the hare step:** flakes and cord are plain amounts on a person (a count and metres), used through one function each, so that snares, traps and skinning can take them without new rules.
- **Explicitly Left Out:** hafted knives, sinew and hide cord (they come with the hares), baskets woven from willow, pottery, retting bast in water, resin glue, and different tree kinds in the engine unless the owner wants them (see below).

## Decided by the owner: yes to all three

1. **Containers:** build trays and straps in the same step? Recommended: yes. The other choice leaves people carrying 30 kg of nuts in bare arms.
2. **Which trees give bark:** the engine's trees are all alike, and the viewer picks what kind each looks like. Recommended: give each tree a real kind in the engine, and take bast from broad-leaved trees only. The cheap alternative is bast from every tree, which would show people peeling pines.
3. **How hard to enforce it:** recommended: no rack, floor or hut without its ties. In winter, when bark does not peel, people would then need cord put by or nettle stems.

1. Sally Pointer, a maker of prehistoric textiles. https://sallypointer.blogspot.com/2021
2. Cordage and basketry at La Draga. https://ddd.uab.cat/pub/artpub/2023/7df72699be6e/1-s2.0-S2352409X23002675-main.pdf
3. Review of Pointer and Harward on harvesting lime bast, EXARC Journal (2026). https://www.exarc.net/sites/default/files/2026-08/Book%20Review_%20Lime%20Bast%20Harvest%2C%20Preparation%20%26%20Use%20by%20Sally%20Pointer%20and%20Chiz%20Harward%20_%20The%20EXARC%20Journal.pdf
4. Making cordage by hand. https://primitiveways.com/cordage.html
