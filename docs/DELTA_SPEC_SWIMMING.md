# Swimming for fun

- **Mechanism & Why:** On warm days people have nothing to do in the water but drink, fish and cross it. Real people bathe and swim for pleasure. Now somebody with time to spare weighs a swim against sitting in the shade, as they weigh an evening at another fire.
- **What it is worth:** How hot it is (air and sun together, nothing below 20 °C, all of it from 30 °C) times how mild the water is (nothing below 14 °C, all of it from 22 °C), more with people in it whose company they like, times how they feel that day and how outgoing they are, times how long ago the last swim was. The walk there, undressing and the shade they give up come off. No day, hour or number of swims is set anywhere.
- **How long:** Ten minutes at a time. They feel less like it the longer they are in, and come out at once when the inside of their body has cooled half a degree. The cold of water comes from `heat.rs`: water carries away all the warmth that the still air and clothes would keep.
- **Afterwards:** Their skin is wet and dries by the rules for rain, which takes heat, and heat they owe is made up with food. No bonus is given to ties or health.
- **Where:** In lakes only, whose warmth the engine knows, at a bank they know with water off it that they can swim in. In the engine they stand on the bank, as fishers do, and come out where they went in, so it is no way across.
- **Children:** Those who can walk go in where somebody grown is awake and near, and come out when the last of them leaves.
- **Agent Boundary (`LocalView`):** `tempting`: the lakes they know and how warm those are, and who is in the water within earshot. No forecast.
- **Config & Anchoring:** Constants in `swimming.rs` and `heat.rs`, sources in `docs/CALIBRATION.md`.
- **Clock & Streams:** `StreamKind::Swim` for the mood of a person on a day. Whoever goes in calls to those who sit about.
- **Conservation & Invariants:** Swimmers are at a lake, can walk, and their `Swims` agrees with their task. `Swims` is in the fingerprint.
- **Pattern Checks:** Swims by season and by the warmth of the air; shorter stays in cooler water; more with friends there.
- **Explicitly Left Out:** Learning to swim, drowning, swimming across, diving for things, washing.

## As built, 2026-12-27

- Built as above. The first pictures showed somebody "swimming" where the lake was 3 to 6 cm deep for 18 m. So people now go in only where the water within 10 m of the bank gets as deep as 40% of their height. That is worked out once for each bank when the land is made (`NavMap::off_banks`).
- Forty people for the first eight days after an arrival at different times of the year, on two seeds:

  | Arrival, per mille of the year | Warmest lake | Swims a person a day | Minutes each |
  | --- | --- | --- | --- |
  | 80 | 11.6, 10.3 °C | 0, 0 | |
  | 230 | 17.9, 16.9 °C | 0.07, 0 | 19 |
  | 330 | 19.3, 18.7 °C | 0.32, 0.19 | 21, 21 |
  | 430 | 17.4, 17.7 °C | 0.00 (one swim), 0.03 | 22, 18 |
  | 580 | 9.6, 9.8 °C | 0, 0 | |
  | 830 | 2.2, 1.6 °C | 0, 0 | |

  Of 198 swims, 1 was in air below 20 °C. The most were in air of 22 to 26 °C.
- Only 14 of the 198 swims were with others. People are seldom free at the same time by the same water in their first days. That friends draw people in is tested on its own.
- Founders bring no children, so none swam in these runs. Children are covered by a test alone.
- In the engine swimmers stand on the bank. Where they are in the water, and whether they swim or stand about at a given moment, is worked out by the viewer from the real depth of the lake. What they had on them is not drawn while they are in.
- Pictures: `target/films/near-swim.png` (`films_of_movements`) and `target/films/lake-*.png` (`swimming_pictures`).
