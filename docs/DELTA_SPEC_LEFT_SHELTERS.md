# Shelters nobody throws away

The owner watched Forager 4 build a shelter to 79%, meet Forager 24, found a camp with them 30 m away and begin again. "Either they build the camp right next to their current shelter, or they will try to take it apart without ruining it completely and rebuild it at the new campsite."

## What was lost, and why

Seeds 1 to 4, 90 days, `cargo run --release -p valley-cli --example left_shelters -- 90 1 2 3 4`, before any change. 517 shelters begun, 424 left and empty at the end.

| Why they left | Left | Work in them | Bark | Went (median) | Under 100 m |
|---|---|---|---|---|---|
| Chose to join a camp in the evening | 156 | 572 h | 21.6 km | 812 m | 2 |
| Chose to settle somewhere else | 101 | 280 h | 9.8 km | 516 m | 0 |
| Founded a camp with someone they met | 98 | 166 h | 3.6 km | 349 m | 28 |
| Joined the camp of someone they met | 64 | 206 h | 8.0 km | 634 m | 2 |
| Partner, guest or a shared roof | 26 | 57 h | 1.7 km | 9 m | 24 |
| The whole camp moved | 16 | 45 h | 1.7 km | 536 m | 0 |
| Died | 1 | 5 h | 0.3 km | | |

- 145 were left in the first three days, 160 within a day of their first pole.
- Most leaving is a choice to live with others or by better water, hundreds of metres off, and weighs the lost roof already. What it did not weigh is that the sheets of a bark hut can go along.
- What the owner saw is the third row: whoever founds a camp puts the fire half way between two people, whatever stands beside it.

## Plan

- **Mechanism & Why:**
  1. *Where the fire goes.* Two people who found a camp weigh the spot where they met against a spot by the shelter each of them has, standing or begun. For each spot and each of the two: the walk there, the daily way to food over the days they look ahead, and the work lost in a shelter that the fire would be too far from. The least of the sum wins.
  2. *A frame is a home.* A shelter that is begun counts like one that stands when someone chooses where to live by a fire, their own first.
  3. *Taking apart.* Whoever moves on from their shelter, or needs poles or bark while they know of one nobody uses (in sight, or begun by themselves), takes out what they can carry and use, when that costs less than gathering it anew. The way, the work of getting sheets off whole and the weight on the way all count. Some of it breaks, the ties are cut, the leaves slide off, and what they leave lies there for others.
  4. *Moving camp.* The same for those who move by plan. Weighing a move counts the frame they would lose and the bark they would save.
- **Agent Boundary (`LocalView`):** `old_shelter` replaces `old_poles`: the nearest unused shelter in sight, or one they began themselves, with the load they could take. They remember where they built.
- **Config & Anchoring:** `hut_unlash_per_mille` (0 to 1000, 250) of the work on a bark hut to take its sheets off whole; `hut_break_per_mille` (0 to 900, 100) of what is taken out breaks. Shares, so neither has an anchor.
- **Clock & Streams:** A `Build` task with the reason `TakingApartAShelter`. No new randomness.
- **Conservation & Invariants:** Poles go to the person's wood, broken ones to `left_wood`. Sheets go to the person's bark, broken ones to `strips_lost`. Cut ties go to `ties_gone`, leaves to `rotted_leaves`. Sheets brought home before there is a shelter lie in a heap where it will stand, which is a `Hut` that never stood, so the stock checks and the fingerprint already count it.
- **Pattern Checks:** Makers of bark lodges around the Great Lakes rolled up the sheets, carried them to the next camp and left the poles standing (sources in [CALIBRATION](CALIBRATION.md)).
- **Explicitly Left Out:** Untying bast for another use, carrying leaves, taking logs out of a house on posts, and a camp that already burns moving to a newcomer's shelter.

## As built

Built as planned, in `taking_apart.rs`, with one rule more (last point below). Same seeds and days, before and after:

| | Before | After |
|---|---|---|
| Shelters begun | 517 | 518 |
| Left and empty at the end | 424 (82%) | 418 (81%) |
| Left in the first three days | 145 | 129 |
| Left within a day of the first pole | 160 | 146 |
| Left by founding a camp | 98 | 76 |
| ... less than 100 m away | 28 | 1 |
| Work in the shelters when they were left | 1,331 h | 1,491 h |
| Poles taken out of old shelters | not counted | 3,144 kg |
| Bark taken out of old shelters | none | 19,942 m, and 2,212 m broken |
| Died | 3 | 3 |

- **What the owner saw is gone, but the share left hardly falls.** Most who leave go hundreds of metres to live with others or by better water, and that is still worth more to them than the hut. What changed for them is that about a third of the bark in the huts that are left is used again. One person carries about 12 kg of the 29 kg of a bark roof, and the rest lies there for others.
- **Founding a camp:** the fire goes beside the shelter of one of the two. The other one's is still lost when it stands too far off, usually hundreds of metres.
- **Beginning at once:** on the first day nearly everyone builds a lean-to straight away, done by about minute 340, and meets somebody within minutes to hours. Someone alone and not settled could wait until it has to be begun to be done by dusk. That is not built: it is a choice for the owner, and they would stand without a roof when rain comes early.
- **Whoever leaves is not held back.** Someone who left a camp of two to live elsewhere was met in the same minute by the one they left, and the two founded the same camp again, some pairs every morning. That was so before (20 of the 80 camps founded), and founding at a shelter made it more (35 of 98). Now nobody founds a camp with someone who is on the way to a home of their choice, and it no longer happens.
- **Seen:** a heap that is bark alone was not drawn at all. It is now, and what people took out of a shelter within the year no longer makes the rest look mossy.
- The sources in CALIBRATION were read as search summaries, not in full.
