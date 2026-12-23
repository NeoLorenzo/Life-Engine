# Step 19.9: A store that people build bigger

Asked for by the owner: "when someone's starting out, their stockpile can look small, but the more items they want to add to a stockpile, the bigger the stockpile has to be. So people can upgrade their stockpiles with extra sticks." Written on 2026-12-22 before the work, which goes ahead without waiting for approval. It builds on [one stock for each household](DELTA_SPEC_HOUSEHOLD_STOCK.md).

- **Mechanism & Why:** A store held any amount, and a floor of sticks only slowed the losses. Now a store has a size. To keep more than fits, a household has to build, and somebody has to have thought of how.
  1. **Heap.** Food poured on the swept ground by the bed. It needs no work and no idea. It holds what stays in a heap 72 cm across.
  2. **Floor.** The present floor of sticks, 0.9 by 1.3 m. It holds four times as much and loses less to damp and mice.
  3. **Crib.** The floor with four low walls: sticks laid on each other round its edge, between stakes. It holds two and a half times what the floor does. It is open at the top and mice climb it, so it loses as much as the floor.
  - Size is counted in litres, as dried fish takes more room than nuts of the same food value.
  - What does not fit is not stored. Nuts stay in the hands that brought them, dry fish stays on the rack, and nobody goes out for more than there is room for.
- **Deciding:** as `floor_pays` did. The hours a step costs, in sticks, ties and building, are weighed against the food it saves from damp and mice, plus the food they want and have no room for. That second part counts only once the next load would not fit.
- **Knowledge:** nobody knows a floor or a crib at first. A grown-up may think of a floor on a night when the damp has taken some of their food or their heap is full, and of a crib once their floor is full. Openness makes it likelier, as with traps. Whoever stands at a hearth that has one knows it from then on, so it spreads through a camp and by visits. Both are skills in the [tree of discoveries](DELTA_SPEC_DISCOVERIES.md): a floor takes cutting flakes and bark to tie it, and a crib takes a floor. Seeing a store teaches only while somebody of its household knows how it is built.
- **Agent Boundary (`LocalView`):** what they know themselves, and their own household's store.
- **Config & Anchoring:** `heap_litres` 25, `floor_litres` 100, `crib_litres` 250, `crib_wood` 25 kg, `crib_build_minutes` 40 (day), `crib_ties_cm` 800, `nut_kg_per_m3` 450, `dried_kg_per_m3` 300, the ideas in `SKILL_RULES` 20 in a thousand a night. Sources are in [CALIBRATION.md](CALIBRATION.md).
- **Clock & Streams:** the midnight wake-up of the world; the ideas draw from the substream `Idea` of the discoveries.
- **Conservation & Invariants:** sticks and ties of every step are in the books. New check: no household's store holds more than its size.
- **Joining, parting, moving:** the bigger of two stores stands and the other falls in. If the joined food does not fit, those at home take what they can in their hands and the rest is lost on the ground and counted as spoiled. A share taken to a new hearth lies there in a heap.
- **Pattern Checks:** a new camp has small heaps; bigger stores appear with bigger stocks; survival before and after. No number is tuned to improve it.
- **Explicitly Left Out:** crates, pits, granaries on posts, and anything else closed that keeps food longer. Each would be one more `StoreTier` with its own size and loss. Firewood stays a stack beside the store.
