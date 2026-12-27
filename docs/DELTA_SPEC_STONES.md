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
- **A fault that was there before, now fixed:** somebody walked to and fro for hours between a stone and a nut tree and got neither. See below.

## Walking to and fro

People choose anew at the end of every walk. Where a choice was reckoned or seen differently from the two ends of a way, they turned round at each. Four such faults were traced and fixed at their cause; nobody is made to stick to a choice.

| Who | What flipped | Now |
|---|---|---|
| Seed 2, day 12, person 18 | By a trap it paid to go round the traps, so they went for a stone to skin with. At the stone the traps were too far to pay. The way to the stone had not been counted | It is counted before they set out |
| Seed 1, day 9, person 20 | At home they saw their loose sticks and went to clear the ground round the camp's fire. At the fire they saw none of those sticks and went home | The sticks are seen from the camp's fire as well |
| Seed 2, day 13, person 8 | They found somebody else's nooses at their spot and struck it off. On the way back they saw ducks there and thought of it again | They remember for 30 days that it is taken, or until they see that it is free |
| Seed 1, day 16, person 6, and three more | Mending the shelter paid at a nut tree and not at home, as every way for wood was counted from where they stood: 4 minutes from the tree, 15 from home | It is counted from home, where the wood goes, for building a shelter too |

Counted with `examples/turning_back.rs`, 25 days on seeds 1 to 4: minutes walked for an errand that was dropped for another and then taken up again, with nothing got in between.

| Seed | 1 | 2 | 3 | 4 | All |
|---|---|---|---|---|---|
| Before | 12,102 | 17,532 | 8,641 | 11,255 | 49,530 |
| After | 1,320 | 1,662 | 1,758 | 1,960 | 6,700 |

As many people are alive after 25 days as before (40, 40, 39, 40), with stores of 5.5, 5.2, 7.3 and 4.5 million kcal.

What is left is mostly hunters who follow deer that move, which is as it should be. One case is not: in seed 4 on day 13 person 3 went for firewood with their hands full of raw meat and was sent home with it 107 times, 392 minutes in all. It was not changed.

Another fault came to light and is still open. In the valley of `eight_canonical_founders_survive_thirty_days_with_conservation_invariants` persons 0 and 1 now become a couple on day 28. Person 1 moves to person 0's hearth, where the shelter has room for one, sits beside it in the rain all evening and freezes to death at 21:00, with three neighbours' shelters and their own old one close by. That test fails until it is mended.
