# Step 19.2: Every plant and stone is real (proposed, not approved)

- **Mechanism & Why:** trees, hazels, berry patches, fallen wood and loose stones spread over the whole land instead of gathered in round sites. Everything drawn can be used, and using it changes it. People can then clear the land round a camp and have to walk further, which round sites 50 m apart hide.
- **How it works:** every plant has its own position and stock. The ground is divided into 50 m patches, and people see, remember and choose between patches, then walk to one particular plant in it. The decision unit stays the size of a thicket while the thicket itself disappears. Density follows soil, slope and wetness, so woods thin out instead of ending at a circle.
- **Amounts:** food per hectare stays what it is now, so spreading plants does not add food. Trees rise from 2.25 a hectare to a sourced figure for such woodland (the scenery uses about 200). Densities of trees, fallen wood and loose stone must be sourced in `docs/CALIBRATION.md` before coding.
- **Valley size:** default 7 km instead of 4 km, founders spread across it. 40 people on 16 km² is 2.5 per km²; the calibration document gives 0.1 to 1 for Mesolithic Europe. At 7 km it is 0.8.
- **Agent Boundary (`LocalView`):** patches replace places; same sight and memory rules.
- **Config & Anchoring:** site counts and radii give way to densities per hectare; yields and regrowth keep their anchors.
- **Clock & Streams:** daily regrowth as now; one new stream for plant positions.
- **Conservation & Invariants:** each patch's totals equal the sum of its plants.
- **Pattern Checks:** berry and nut yield per hectare unchanged; trees per hectare against the sourced figure.
- **Viewer:** the scenery woodland and the `Woods` button go. People work at the plant they are actually using, so positions are no longer invented.
- **Explicitly Left Out:** tree species with different uses, seedlings and spreading, fire.

## Options considered

| Option | For | Against |
|---|---|---|
| More thickets and stands | Small change | Still blobs; "real" trees would still be invented inside each circle |
| Each plant a place of its own | Simplest idea | About 250,000 places at 4 km; each of 40 people remembers and compares all of them |
| **Real plants, decided by patch** (recommended) | No blobs, nothing fake | Largest change; every pinned fingerprint moves |

This changes Principle 3 ("a thicket, not a bush") to "decide by patch; keep the plants in it real".

## Cost

A 90-day run took 4.7 s at 4 km, 10.6 s at 7 km and 19.0 s at 10 km with today's round sites. 7 km would hold about 19,600 patches against 6,100 sites, so expect it to be slower than 10.6 s; not yet measured.
