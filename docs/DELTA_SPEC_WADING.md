# Wading no deeper than the legs

- **Mechanism & Why:** People walked straight through water up to 100 cm deep, whatever their height, and paid only for the slower walking. In a small woman that is well over the waist. Real people avoid getting wet when a dry way is not much longer, and do not go in above the legs without need. Now a grown-up wades to 50% of their own height, and every centimetre of depth costs them a detour of 2 m that they would rather walk.
- **Who has which limit:** The limit goes by each person's own height, in centimetres. The knowledge of the land, its connected parts and the ways found through it are kept for each person already, so nothing that people share splits into classes. Children of 25 to 50 m·kg keep their 50 cm, smaller ones do not wade.
- **Agent Boundary (`LocalView`):** Nothing new. People still know the depth of the water they have seen.
- **Config & Anchoring:** `wade_depth_cm` and `wade_child_depth_cm` go. The limits are constants of the body in `wading.rs` (`LEGS_PERCENT` 50, `DEEP` 100, `SHALLOW` 50), and so is `DETOUR_CM` (200 cm for each cm of depth). Sources in `docs/CALIBRATION.md`.
- **Clock & Streams:** None.
- **Conservation & Invariants:** As before, nobody does anything but walk or be carried in the water. The detour is a preference: it is not walked time and costs no energy.
- **Not cut off:** Someone who finds themselves in water deeper than they wade, for whatever reason, gets out by the nearest way through any water that can be stood in. Fishers and people who drink stand on the bank in the engine, so the limit does not touch them.
- **Pattern Checks:** A dry way a little longer than the ford wins; a ford wins when the way round is hundreds of metres longer; the shallow place of a stream is chosen. Minutes in water by depth, distance walked and speed before and after, on three seeds over ten days.
- **Explicitly Left Out:** Current (streams here have none), clothes that get wet, cold feet, swimming across.

## As built, 2026-12-27

- Built as above. A search for a way is no slower to the eye: 20 days took 7.51 and 7.57 s, before it 7.18 and 7.45 s, with 2% more wake-ups.
- Ten days from the arrival, before and after:

  | Seed | Minutes a day in water | of them deeper than 30% of the height | Deepest, of the height | km a day | Walked for each km straight |
  | --- | --- | --- | --- | --- | --- |
  | 20260813 | 4.69 → 1.63 | 0.68 → 0.01 | 60% → 36% | 10.0 → 11.5 | 1.10 → 1.11 |
  | 3 | 4.35 → 1.60 | 0.86 → 0.15 | 61% → 42% | 10.8 → 9.3 | 1.12 → 1.13 |
  | 7 | 3.77 → 1.38 | 0.43 → 0.01 | 62% → 50% | 9.5 → 9.8 | 1.09 → 1.12 |

  The kilometres a day differ because other things happen in the two histories; the way round itself is in the last column.
- The depth of a piece of water is looked at every two metres, as before. In a stream five metres wide with sloping sides that can miss a fifth of the depth in the middle.
- Rivers are 50 cm deep everywhere, so only lakes are ever too deep. Short people can no longer reach a few islands in them that tall people reach. That is 0.1 to 0.2% of the land, and on seed 7 one of 1,760 stretches of water. No home is among them (tested on three seeds).
- The viewer no longer stops sinking people at 70% of their height: they stand on the bed, at the depth that is there.
