# Stones at home

People fetched a stone for flakes one at a time, whenever they needed one. Now they bring what they will use, and a small pile lies at home.

- **Mechanism & Why:**
  1. **How many they take.** A stone that will be used is worth its weight: carrying it home makes the walk a few thousandths longer, and going for it again is the whole way there and back. So whoever is at an outcrop takes as many as their household uses in ten days and does not have yet, but no more than they can carry with everything else, and at least the one they came for. People go by what they used in the last ten days; at first that is nothing, so the first trips bring one stone.
  2. **In passing.** Whoever is on the way home, with room to carry and nothing pressing, goes round by stones their household will use, where that is less of a way than a trip from home.
  3. **The pile.** They lay the stones down at their hearth. Everybody of the household strikes flakes, makes axes and practises with them there. They go home for one when that is nearer than an outcrop.
  4. **When they move.** They take the stones they will use, as far as they have room beside their children and food, and leave the rest. Whoever stays behind keeps the pile.
  5. **What is left.** Stones where nobody lives any more, or beside somebody who died, stay there. Whoever needs one and sees them nearer than an outcrop takes them. Whoever comes to live there finds them.
- **Agent Boundary (`LocalView`):** The household's pile and what it used, outcrops they know, and the nearest left stones in sight.
- **Config & Anchoring:** `stone_kg` 2 kg, a cobble 11 cm across. Picking one up takes a minute, as before.
- **Clock & Streams:** The days of use turn at midnight. No draws.
- **Conservation & Invariants:** Stones in the land, in hands, in piles, left behind and used up add up. No pile below nothing. Piles and left stones are in the fingerprint.
- **Pattern Checks:** Fewer trips for stones, for about the same number of flakes.
- **Explicitly Left Out:** Good and bad stone, remembering left stones that are out of sight, and asking others for a stone.

## As built

25 days of 40 people, before and after (`cargo run --release -p valley-cli --example stone_trips -- 25 1 2 3 4`):

| Seed | Trips for stones before | after | In passing, after | Stones used before | after | Minutes walked on trips before | after | Walked home round by stones, after |
|---|---|---|---|---|---|---|---|---|
| 1 | 163 | 118 | 24 | 163 | 131 | 307 | 96 | 51 |
| 2 | 129 | 105 | 33 | 129 | 124 | 56 | 552 | 112 |
| 3 | 179 | 150 | 46 | 177 | 184 | 681 | 203 | 148 |
| 4 | 122 | 113 | 73 | 120 | 147 | 75 | 79 | 226 |
| All | 593 | 486 | 176 | 589 | 586 | 1,119 | 930 | 537 |

- **Trips fell by a fifth, not by more.** Stones lie close by: a trip is a minute or two. And a person uses about four stones in 25 days, so ten days of use are one or two stones for most households. Counting both kinds, stones were picked up more often than before (662 times against 593), and four times in five it was still one stone. The last column is the whole walk home, most of which they would have walked anyway.
- **Stooping counts in passing.** It takes a minute a stone, and they may never use it. Without it people took stones up on nearly every walk home: twice as many as they used, and after 25 days 120 to 138 stones lay about where people had lived. With it, 9 to 26.
- **Piles are small:** up to 5 stones on the days looked at.
- **Minutes a day** of a person for stones are under one, before and after. Food did not change beyond what any two runs differ by: 40, 40, 39 and 40 alive both times, stores of 5.0, 4.9, 7.0 and 5.0 million kcal before and 6.2, 4.4, 6.6 and 5.0 after.
- **Drawn:** a heap by the store, and stones lying where people left them (`SHOTS=stones,stones-left`, `camp_pictures`). In the hand one stone is drawn, however many they carry.
- **A fault that was there before:** now and then somebody walks to and fro for hours between a stone and a nut tree and gets neither. It accounts for 457 of the minutes before and 571 of those after. It looks as if building a shelter pays from one of the two places and not from the other, because the way for wood is counted from where they stand. That was read in the code, not traced, and not changed.
