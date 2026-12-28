# Step 19.4: Cooking, dried fish, leaf beds, and tidy people (approved and built 2026-12-22)

To be built in this order. Each part is tested and measured before the next.

- **Mechanism & Why:**
  1. **Fish is cooked before it is eaten.** Today people eat raw fish on the spot, the moment they catch it.
     - Raw fish stops being food. People take the catch to a burning fire, cook it, and eat it or feed it to their children. Berries and nuts are still eaten as they are.
     - A fire burns by day whenever someone cooks or dries at it, and uses wood while it does. Today fires burn only at night. A person living alone cooks at their own fire.
     - With a stick in the hand, one person cooks a few fish at a time. A **spit** (two forked sticks and a crossbar, from gathered wood) cooks many at once. People build one when the time it saves them is worth more than the time it takes. Nobody is told to.
     - What this makes possible: meals at the fire, a reason to come home by day, and wood that matters in summer too.
  2. **Fish is dried and stored.** Today a catch spoils in a day, so fed people rest through summer and starve in winter.
     - A **drying rack** is built from a pole and gathered sticks. Split fish hangs on it for some days, longer in the cold half of the year. A smoky fire underneath makes it quicker and costs wood.
     - Dried fish is light, needs no cooking, and joins the nuts in the family's store. It lasts through the winter but not for good.
     - The wish to store already exists: enough food to last until the next berries, more for worriers, and more for the conscientious. It covers only nuts now and will cover fish.
     - The rack and its fish belong to whoever built and filled it. Others can ask for food as they do now.
     - A family's store gets a **floor of sticks** (added by the owner on approval). It keeps food off the damp ground, where some is lost each day. People build one when it saves them more food than the work costs, so a handful of nuts stays on the ground and a winter's store gets a floor. On the floor each kind of food has its own pile, as big as what is in it. Firewood and stones are stacked beside it.
  3. **Trees have leaves, and people make beds of them.**
     - Leaves come out in spring, fall in autumn, and lie as litter that rots away over the winter. People take them from low branches or from the ground, and a stripped branch stays bare until spring.
     - A **bed** is a pile of leaves that belongs to one sleeper (a small child shares a parent's). The bare ground draws heat from a sleeper, which costs food. A bed stops most of that. It is slowly crushed and has to be topped up.
     - A **hut** needs leaves over its logs before it keeps the wind out, and new leaves as the old ones rot.
  4. **Some people keep the camp tidy.**
     - Wood brought home lands where it was dropped, as real loose sticks. The same goes for stones. Stacking them takes time. Loose wood gets damp and some is lost each day, and stacked wood keeps.
     - Mess bothers people. How much they put up with before they clear it depends on conscientiousness. The tidiest stack every stick, most people clear a real mess, and the careless leave it lying. They do it in free time, so a hungry camp is an untidy one.
     - The same trait decides how early someone feeds a sinking fire, tops up a bed, mends a hut or takes dry fish off the rack.
     - Nobody holds the job. If two tidy people share a camp, whoever is free and bothered first does it.
  5. **More places where personality shows:**

     | Trait | What you would see |
     |---|---|
     | Conscientious | stacks wood, tends the fire, keeps bed, hut and rack in repair |
     | Anxious | dries more fish for winter, and keeps the fire fed higher at night |
     | Outgoing | cooks and eats when others are at the fire; quiet people eat when it is calmer |
     | Kind | cooks a hungry neighbour's fish along with their own, and offers cooked food before being asked |

     Openness already decides exploring and inventing, so it gets nothing new.

- **Agent Boundary (`LocalView`):** what people can see from where they stand: whether a fire burns, spits and racks and what hangs on them, loose and stacked wood at their own camp, the state of their own bed and hut, and leaves on trees they have seen. The season tells them whether trees are in leaf. Nobody knows how bad the winter will be.
- **Config & Anchoring:** first values, each with a minimum and maximum in `config.rs`, and a line in `CALIBRATION.md` when built.

  | Setting | Default | Anchor | Basis |
  |---|---|---|---|
  | Cooking one batch | 30 minutes | Day | Estimate |
  | Batch by hand / on a spit | 1 kg / 5 kg | none | Estimate |
  | Spit | 3 kg of sticks, 20 minutes | none | Estimate |
  | Rack | 1 pole and 10 kg of sticks, 2 hours, holds 10 kg of fresh fish | none | Estimate |
  | Drying, warm half / cold half / over a fire | 3 / 10 / 1 days | Day | 2 to 5 days in hot dry weather, over 7 in wet [1]; the others are estimates |
  | Weight lost in drying | 75% | none | About 80% of the water goes in stockfish [2] |
  | Dried fish keeps | half a year | Year | Nearly six months [1] |
  | Cooked fish keeps | 48 hours | Day | Estimate |
  | Store floor | 15 kg of sticks, 1 hour | none | Estimate |
  | Stored food lost, bare ground / floor | 0.5% / 0.1% a day | Day | Estimate |
  | Leaves in reach on one tree | 5 kg | Year | Estimate |
  | Bed | 10 kg of leaves, crushed in 30 days | Day | Estimate |
  | Sleeping on bare ground | 10 kcal an hour more | Day | Worked out from heat flow into soil, with and without 5 cm of pressed leaves |
  | Leaves over a hut | 40 kg | none | Estimate |
  | Loose wood lost | 5% a day | Day | Estimate |

  At these values a bed saves about 80 kcal a night, some eight minutes of fishing, for half an hour of work a month. The food value of fish stays as it is: 600 kcal a kg now stands for cooked fish.
- **Clock & Streams:** cooking, building, bed-making and tidying are ordinary tasks. Racks, beds and loose wood change at midnight, fires every hour. No new random stream.
- **Conservation & Invariants:** fish balances from water to raw, cooked, drying, dried, eaten, given or spoiled. Wood balances from ground to loose, stacked, built, burned or rotted. Leaves balance from tree to litter, bed, hut or rotted. No raw fish is ever eaten. No fire burns without wood. All pinned fingerprints change.
- **Pattern Checks (reported, never tuned to):**
  - deaths by hunger and people alive after 10 years, seeds 1 to 4 and the default valley, after each part;
  - fish left in the lakes, because storing gives people a reason to fish harder;
  - food stored at the start of winter, by family;
  - share of tidying done by the most conscientious quarter of grown-ups against the least;
  - speed: under 10% slower than today's 24 seconds for a 90-day year.
- **Explicitly Left Out:** rain, damp weather and animals raiding the store; illness from raw fish; fermenting fish, though people in southern Sweden did it about 9,000 years ago [3]; roasting nuts; pots; fires away from camp; hides for bedding (hunting, step 21).

## What to expect

Drying does not add fish to the lakes. They grow back at most about 10 kg a hectare a year. It lets people use the summer they now spend resting, so fewer should starve in the winter after a poor nut year. Cooking and bare ground cost time, food and wood, so part 1 alone may make hunger worse until part 2 is in. If families store so much that the lakes are fished down, that is a real result and stays.

## What will be drawn

Every item comes from the engine's state: spits with the fish on them, racks filling and emptying, store floors with a separate pile for each food, each bed at its real size, leaves missing from picked branches, loose sticks where they were dropped, and stacks as big as the wood in them.

## What was built differently

- A rack holds 20 kg of fresh fish, not 10, and takes 15 kg of gathered sticks with no separate pole. At 10 kg it seldom paid for its own building.
- The rack stands by the fire, so the night fire smokes the fish. Nobody has to tend a separate smoky fire.
- Splitting and hanging takes time (10 kg an hour).
- A store's floor belongs to one person, like the store on it.
- Nobody dries more than they would eat in the time it keeps.
- The valley has no tree species, so every tree gives leaves.
- A hut gives no warmth until its first leaves are on.
- Stones are not stacked. A person keeps at most one, for an axe, so there is no pile of them to tidy.
- A kind person offers cooked food to hungry people in their camp before being asked. They do not cook a neighbour's raw fish for them: hungry people cook at once themselves.
- Someone fishing to dry stays until they have a rack's worth or a full load, and someone fishing to eat catches enough for the walk home and the cooking too. Before this, some walked back and forth all day with the same fish.
- Outgoing and quiet people who are away from home cannot see who is at the fire, so they get on with their day and cook when they are back.
- People cook a fresh catch while their dried fish still keeps. Once some of it would go off before they could finish it, they eat that first and hang the new catch. Before this, people with a month's food at home cooked every new fish while the dried ones rotted.
- Before moving camp people also count the racks, the floor and the hanging fish they would leave or have to build again.

## Sources

1. FAO, drying of fermented fish in Africa: 2 to 3 days for small fish, 4 to 5 for large, over 7 in the wet season; keeps nearly six months. http://www.fao.org/4/t0685e/T0685E06.htm
2. Stockfish, a tertiary source. https://en.wikipedia.org/wiki/Stockfish
3. Boethius (2016), Norje Sunnansund, read as a news summary. https://www.eurekalert.org/news-releases/703614
