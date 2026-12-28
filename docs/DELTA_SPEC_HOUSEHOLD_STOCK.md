# Step 19.8: One stock for each household

Asked for by the owner after seeing a pregnant couple with two full stockpiles side by side. A couple and their children at one hearth keep one stock. Built on 2026-12-22. Written before the work, which went ahead without waiting for approval; the choices made are listed at the end, and [CALIBRATION.md](CALIBRATION.md#step-198-one-stock-for-each-household-2026-12-22) has what it did.

- **Mechanism & Why:** Until now everybody had a store, firewood, racks and a floor of their own, even a couple in one hut. They could eat from each other's food, but each of them kept a winter store of their own, and each counted all the children in it. So a couple's children were stored for twice, and a couple built two floors and racks and stacked two woodpiles. Families keep house together. With one stock they plan once, build once, and see on the ground what they really have.
  1. **What is shared:** nuts and dried food put by, firewood at home (stacked or loose), the drying racks with what hangs on them, and the floor.
  2. **What stays personal:** whatever is in someone's arms, axes, flakes, cord, tray and strap, skins and bed. A tray and a strap are for carrying, and both partners go out at once, so each needs one.
  3. **Whose household:** partners who live at one hearth, and the people at that hearth who live with a parent there and have no partner there themselves. Orphans at one hearth stay together with the eldest, or with whoever at their hearth took them in. Everyone else is a household of one.
  4. **Joining:** when two people come to live at one hearth, their stocks become one. If both had a floor, the second falls in and its sticks are left lying. Racks are kept, as each still holds fish.
  5. **Parting:** when a grown child leaves with a partner, or a couple parts, food and firewood are divided by what those who go and those who stay eat in a day. Racks and floor stay at the hearth they stand at.
  6. **Death:** the stock was never the dead person's alone, so those who live on keep all of it, the firewood included. If nobody of the household is left, the nearest heir at that hearth has it, as now, and otherwise it rots.
  7. **Moving camp:** the household carries what its grown-ups can carry between them. If some of the household stay, those who go take no more than their share, no firewood, and leave what they cannot carry with those who stay.
  8. **One target:** each grown-up plans by their own character, as now, for their own food and an equal part of what the children and an unborn child need. The household's target is the sum, and all of them work until the one store holds it. For firewood it is the most any grown-up of theirs wants at home, as one fire warms them all.
- **Agent Boundary (`LocalView`):** the household's stock in place of the person's own, and whether somebody else of the household is already busy with a floor or a rack. Both are things people who share a hearth tell each other. As before, someone out in the woods knows what is at home without going to look.
- **Config & Anchoring:** none. No new number.
- **Clock & Streams:** none. Households are settled at the end of a person's wake-up.
- **Structure:** no new store. The stock lies in the fields it already has on one person, and `Forager::household` says who that is: the partner with the lower number, or the parent's household. Whoever wakes up has the stock in hand while they decide and work, and puts it back when they are done. So nobody loses access when the other is away, asleep or dead, and the code for eating, building, burning and spoiling is unchanged. Everything about joining and dividing is in `household.rs`.
- **Conservation & Invariants:** food, wood and ties balance through every join and division (existing checks). New check: nobody holds stock at home except the one who keeps it for their household, and everybody of a household lives at one hearth.
- **Pattern Checks:** a couple's store is for the two of them and counts each child once; no family has two floors; nobody of a family goes hungry beside a full store. Survival over ten years before and after. No number is tuned to improve it.
- **Explicitly Left Out:** a stock for the whole camp; huts; partners who fall out and part (nothing in the valley causes that yet, but the stock is divided if it happens); knowing what is at home only by having seen it.

## Choices made

- The unpaired grown child of a couple lives from the family's stock until they pair or leave.
- A new couple living at the hearth of one's parents is a household of its own there.
- Shares go by need, not by who gathered it. The valley keeps no record of who brought what.
- The woodpile grows to what the more careful partner wants, and the other respects that. At first each judged it by their own idea of enough, and then the one who wanted less burned as spare what the other had just fetched: up to a quarter more wood gathered, and tonnes of it by the camp fires.
- The books and the charts count the stored food as an even share for each of the household, so that the chart of who holds the food does not call a child or a partner poor.
- On screen the tools of a couple lie by their one store. The inspector names everybody the stock belongs to.
