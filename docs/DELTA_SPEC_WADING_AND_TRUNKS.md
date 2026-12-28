# Step 19.11: Wading, and walking round trees (built 2026-12-22)

The owner asked for both on 2026-12-22, with one rule for water: if people can walk through it, and it makes the trip clearly shorter or faster, they should take it.

- **Mechanism & Why:**
  1. **People wade.** Until now every stretch of water was a wall, although every river here is 50 cm deep. People walked 1.45 times the straight distance over 90 days, much of it round streams. Now each piece of water is open or closed by its real depth: the water's surface less the bed under it, at its deepest point.
     - Up to 50 cm, anyone who can wade does. Up to 100 cm, only grown-ups do. Deeper water stays closed: nobody swims.
     - A child under about six (height times weight below 25 m·kg) never wades alone. Children who are carried cross with whoever carries them.
     - **People take the quickest way.** If water adds no more than a twentieth to the time of walking straight on, they walk straight on: no other way could be clearly quicker. Otherwise they look for the quickest way over land and wadeable water together, where a metre of water counts as the land it takes as long to walk, and take it if it beats straight on. Both are timed over their real length, slope and ground. There is no bonus and no fee for crossing, only the slower step.
     - Water is only for crossing. All work, camps, traps, meetings and sleep stay on dry land, and someone stopped halfway across first walks to the bank. Someone on the very line where a ford turns too deep counts as standing on the side they can wade; without that rule seven people in 12 valleys stood there until they died of thirst.
  2. **People walk round trunks.** The land knows the exact place of every tree, but routes ran straight through them. A walk now bends round each standing tree it would touch, with the walker's middle 60 cm from the tree's. A walk to a tree stops beside it, and someone working from tree to tree stands beside each one. Before, they stood in the middle of the trunk. Where water or unknown land leaves no room on either side, the walk squeezes past. No tree grows where it would leave nobody room to stand and drink or fish.

- **The choice for trunks.** The bend is made in the simulation, when someone sets off, not in the picture. So the drawn place is still the simulated place, and the extra steps cost real time. The other way, a sidestep added by the viewer, would have been cheaper but would draw people where they are not. Trees are not weighed when a way is chosen: a bend adds a few centimetres.
- **Agent Boundary (`LocalView`):** nothing new. People wade only through water they have seen, and judge its depth from what they saw. Depth is fixed, so no one learns it by trying.
- **Config & Anchoring:** all timeless.

  | Setting | Min, max, default | Basis |
  |---|---|---|
  | `wade_child_depth_cm` | 0, 100, 50 | Greatest safe depth for people of 25 to 50 m·kg [78] |
  | `wade_depth_cm` | 0, 150, 100 | Greatest depth for soldiers on foot with their loads [79]. Unloaded adults hold to 120 cm [78]; people here usually carry something |
  | `wade_shallow_percent` | 100, 1,000, 200 | 0.62 m/s at the knee [80] against 1.25 m/s here; half speed at 50 cm in a flood study [81] |
  | `wade_deep_percent` | 100, 1,000, 230 | 0.54 m/s at the hip [80] |
  | `trunk_clearance_cm` | 0, 150, 60 | Estimate: a trunk of up to 36 cm from its middle, and half a person |

  An hour of wading costs the same energy as an hour on the flat, so a metre costs about twice as much. At the pace people choose for themselves wading costs little more than walking; it doubles only when they are held to a land pace [82, 83].
- **Clock & Streams:** no new wake-ups and no random numbers.
- **Conservation & Invariants:** remembered ways may cross water the person can wade, and no other. Nobody begins anything but a walk while standing in water. All pinned fingerprints change.
- **Pattern Checks (reported, never tuned to):** crossings, distance walked against the straight distance, and running time over 90 days on seeds 20260813 and 3; about 5% more running time at most.
- **Explicitly Left Out:** current (streams have no speed here), cold and wet clothes, ice, swimming, boats, stepping stones and log bridges; choosing a way by its climb; hares crossing water; bushes and stones on the way; trees that grow right at a bank where people fish.
