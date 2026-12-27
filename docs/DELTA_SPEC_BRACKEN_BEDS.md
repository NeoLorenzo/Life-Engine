# Bracken for beds

- **Mechanism & Why:** Bracken stands in the thin woods and on their edges as part of the land. People pull it for beds and roofs. Until now ferns were scenery and the only bedding was tree leaves, so nobody could mend a bed between December and the end of April, and a camp far from a tree with leaves had nothing to lie on.
- **The plant:** A new kind of place, `Bracken`, last in the table so that every other number stays. One clump is what grows in one 5 m square. It holds up to 15 kg of dry fronds: none at the spring equinox but last year's dead ones, new ones from late April, full in late July, brown from about 9 November, and 12% lighter by the next April. What is cut is noted by the clump and forgotten when the new fronds come up.
- **Where:** Where no tree, bush, root or stone stands, on soil (not stone), not in water, beside it or in a dried-up pool; more in light woods than in the open or in deep shade, more on the poor soil where pines stand, more on slopes, and gathered in patches.
- **Agent Boundary (`LocalView`):** They know of bracken as they know of every other plant: from having seen its patch. How much was cut they know only from when they were last there. What an uncut clump holds at this time of year is common knowledge, as with leaves.
- **Choice:** Whoever goes for leaves goes where a whole load takes the least time, there and back and the picking, trees or bracken. A kg of bracken is as warm and as soft as a kg of leaves, since no source was found that says otherwise. No skill: anyone can pull a fern.
- **Config & Anchoring:** `config.bracken` (`BrackenRules`), sources in `docs/CALIBRATION.md`. Its seasons are shares of the year.
- **Clock & Streams:** Its own stream `Bracken` for where it stands. It is drawn after everything else and takes nothing from the other streams.
- **Conservation & Invariants:** The load, the bed and the roof each say how much of their leaves is bracken. Pulled = held + rotted, and pulled = grown back + still missing from the clumps. Leaves in all balance as before.
- **Drawing:** Ferns are drawn only where a clump stands, as many as it still holds, green, then brown, then flat.
- **Pattern Checks:** Bracken was cut for bedding from late September through the winter; people in light woods should use more of it in winter than in summer, when leaves hang on every tree.
- **Explicitly Left Out:** That clumps cut every year grow weaker (they halve in about four years of cutting in summer, less when cut in autumn); eating it; its poison and its ticks; deer lying up in it; that it grows over camps nobody uses.

## As built

As planned, with these results:

- Trees are nearly everywhere bracken is, and their leaves are picked a little faster (60 kg an hour against an estimated 50), so in the leaf season bracken is seldom taken. In one year of the default valley (seed 20260813) 911 of the 8,108 kg gathered were bracken, and nearly 800 kg of it between early February and early May, when the trees have little or nothing. Both rates decide this and the bracken one is an estimate.
- Beds and roofs can now be made in late winter and early spring, as dead fronds serve too. Older tests that need a camp with nothing to lie on or cover with take the bracken away in their setup.
- Whoever goes for bracken sets out only for clumps that they expect to hold a whole load.
- The labels in the viewer say "bedding" where they said "leaves".

Time for one year of the default valley, one run each, one after the other: 99.6 s before, 57.4 s after. This is not a gain of the change itself: the history is another one with 15% fewer wake-ups, and the computer was in use by others.

Frame time of the million tree test (1,078,569 plants before, 1,123,690 after). Old and new ran in turn, seven times each, but others used the computer and the same program took 9 ms in one run and 50 ms in another. This is the fastest run of each:

| View from | Old | New |
| --- | --- | --- |
| 22 m | 12.1 ms | 11.6 ms |
| 120 m | 13.7 ms | 12.4 ms |
| 300 m | 13.0 ms | 12.4 ms |
| 900 m | 9.0 ms | 8.2 ms |
| 4,000 m | 9.3 ms | 8.9 ms |
| 9,000 m | 10.0 ms | 9.9 ms |
