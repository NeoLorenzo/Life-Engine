# Step 19.7: Fish one by one, fruit by the handful, and bark that stays off (asked for by the owner, 2026-12-22)

Three things people did were settled only at the end of the job, or undone by the calendar. The owner asked for all three to be real. The choices below were made while building and are named so they can be changed.

- **Mechanism & Why:**
  1. **A fish is landed at its own moment.** A fisher stands and waits, and in any minute a fish may come. How likely that is follows from the same hourly catch as before, so the average catch stays the same, but one hour brings none and another three. From that minute the fish is theirs. If they stop early, they have what they had landed by then.
     - **Every fish has its own weight** (asked for by the owner, 2026-12-23; at first every fish was 1 kg). Most are small roach and perch, and now and then there is a big pike. The spread is that of 1,861 fish netted in four Swedish lakes, without those under 50 g, and with a few pike as big as the bones at a Danish lakeside camp of the time. See [CALIBRATION](CALIBRATION.md#sizes-of-fish).
     - **The catch an hour does not change with the sizes.** Whatever rate a fisher has, fish come as often as it takes for fish of the average weight, 247 g, to add up to it. That is one every fifteen minutes at 1 kg an hour.
     - **A fish stays one fish** from the water to the mouth. It leaves the water, is carried, cooked, hung, dried and stored at its own weight, and only a meal or the end of a job cuts it in two.
     - People stop when the last fish they want, or can carry, comes out of the water, or when the time they had meant to give it is up. Then they think again.
     - Nobody goes fishing without room for a fish of average weight. **Chosen: a fish too big for the room that is left is still brought home**, and they stop there.
  2. **Berries and nuts leave the bush as they are picked.** What is in the hand and what is left on that bush can be worked out for any minute from when they began, how fast they pick and what the bush held, so nobody has to be woken for each berry.
     - **Chosen: a picker settles on their fruit when they begin.** They take the nearest bushes and the amount they will have time for. Someone who comes later sees what still hangs and takes the nearest fruit that nobody is about to pick. Where that is not enough for all, everyone there shares what still hangs by how fast they pick, and all are done sooner. Without this, two people would each be shown picking the same berries.
     - **Chosen: one movement of the hand takes a few berries** (about 1.7 g, both hands in turn) **or a cluster of three nuts** (about 7 g).
     - The hands go to a bunch that is still on the bush, and it is gone when its fruit is picked. A bush is drawn with at most 16 bunches of berries or 24 nuts, so each one drawn stands for a sixteenth or a twenty-fourth of what a full bush holds. They are picked one side after another, and the picker moves round with them.
     - Bunches of berries hang on the outside of the leaves and hazelnuts on shoots bent down to 1.5 m, where people reach them. Before, leaves hid the berries and the nuts hung out of reach.
     - A fisher thrusts the spear only when a fish comes out. The thrust every 90 seconds was made up.
  3. **Peeled bark stays off.** A tree gives its third of the way round once. The scar stays and that tree gives nothing more until the wound has closed.
     - **Chosen: 60 years.** A third of the way round is about 50 cm wide. Beech closes 0.6 to 1 cm a year, 10 cm in 10 to 15 years, so 50 cm takes 50 to 80 [1].
     - Trees peeled three quarters of the way round lived, and three in four of those peeled all the way round died within two years [2]. People here stop at a third, so no tree dies of it.
     - A felled tree that has grown again from its stump has new bark.
- **Agent Boundary (`LocalView`):** nothing new is told to people. What someone sees at a place is what still hangs there at that minute. People remember a peeled tree for as long as it stays peeled. Nobody knows when a fish will come: the moment only wakes them.
- **Config & Anchoring:**

  | Setting | Range and default | Anchor | Basis |
  |---|---|---|---|
  | `fish_sizes` (was `fish_grams`) | Eight classes from 50 g to 12.8 kg, each twice as heavy as the one before; 354, 191, 106, 45, 30, 3, 3 and 1 fish of each | none | Counted in four lakes; the last two classes are a choice, see [CALIBRATION](CALIBRATION.md#sizes-of-fish) |
  | `bark_cm_per_tree` (was `bark_cm_per_year`) | 100 to 20,000; 2,000 | none | Ten strips of 2 m, a third of the way round. Same amount as before, now once |
  | `bark_regrowth_years` | 1 to 200; 60 | Year | [1], see above |

- **Clock & Streams:** nobody is woken for a berry or a fish. The one new wake is for a picker whose fruit runs out sooner because somebody joined them. Two new named streams: `Fish { minute, forager_id }` says whether a fish comes in a minute someone fishes, and `FishSize { minute, forager_id }` how much it weighs.
- **Conservation & Invariants:** fish leave the water in whole fish. Fruit in the hand and on the bush always adds up to what was there. Nobody settles on more than a bush holds. Bark cut equals bark on scars and bark regrown. All pinned fingerprints change.
- **Pattern Checks (reported, never tuned to):** the average catch an hour, as before; people alive after ten years on at least two seeds; whether people run out of ties; computing time, within 5%.
- **Explicitly Left Out:** fish of different kinds; sizes that differ with the water, the season or the way of fishing; fish that grow (a water still holds a weight of fish, not single ones); fish that get away; eating berries straight from the bush minute by minute (what people eat is still counted when they stop); a scar that narrows from year to year (it is drawn whole until it closes); bark that rots or lets fungus in; peeling a tree that is about to be felled anyway.
- **Results:** the average catch an hour is as before and ties do not run short, but fewer people live through the famines of years 9 and 10 (204 against 261 over twelve valleys), because a catch is now luck. Mixed sizes hardly change that: with every fish at 1 kg it was 193. Tables in [CALIBRATION](CALIBRATION.md#step-196-cord-flakes-and-something-to-carry-in-2026-12-22). Computing time is about 3% longer.

Sources:

1. T. Jelonek and others, "The Effect of Beech (*Fagus sylvatica* L.) Bark Stripping by Deer on Depreciation of Wood", Forests 13 (2022) 1531. https://www.mdpi.com/1999-4907/13/10/1531/html . It cites the closing rate from an earlier study.
2. C. Delvaux and others, "Impact of season, stem diameter and intensity of debarking on survival and bark re-growth pattern of medicinal tree species, Benin, West Africa", Biological Conservation 143 (2010) 2664 to 2671. https://www.africamuseum.be/publication_docs/Delvaux%20et%20al%202010_Biological%20Conservation.pdf . Tropical trees, 925 of them, followed for two years.
