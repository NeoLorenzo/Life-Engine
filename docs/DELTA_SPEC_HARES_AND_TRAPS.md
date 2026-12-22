# Step 19.5: Hares, traps and hides (approved by the owner 2026-12-22, with 25 hares per km²)

The owner asked for a small prey animal that is drawn and moves about, caught only in traps, never chased, and that gives meat and hides, in winter too.

- **Mechanism & Why:**
  1. **Mountain hares live in the valley.** They were in northern Europe in the Mesolithic [1]; brown hares and rabbits came later. Each hare is a real animal with a place, an age and a sex, never a decoration.
     - **Simple brain.** It rests by day in a hollow under cover, comes out from dusk to dawn, feeds at a few spots in its own home range, and goes back. It runs from people who come close. It uses the same few runs between its spots, as hares do.
     - It eats grass and low plants in summer, twigs and bark in winter. The land sets how many it can feed; single plants do not disappear.
     - Young hares settle where there is most room, and move on to emptier land until they are grown (added while building: without it, land emptied by traps never filled again).
     - Hares breed in spring and summer, faster when there are few of them, and die of age and hunger. If people trap too many, they really run out.
  2. **People make wooden deadfall traps.** A heavy bundle of wood is propped up on a trigger of three sticks, on a run where they have seen hares or their droppings. No rope is needed. Noose traps can follow once people can make cord (being planned in another session).
     - A hare is caught only when it really walks under a set trap and trips it. Most are killed at once. Some are only pinned, and the person who comes kills them with a stone.
     - A trap works all night by itself. In winter, when daylight is too short to fish enough, this is food that costs few daylight hours.
     - Traps have to be visited. A catch left too long goes bad, and a tripped trap has to be set again.
     - Nobody is told to trap. People weigh it against fishing and gathering, by what traps have brought them so far. The curious try it first, others learn by seeing it, and the conscientious check their traps on time.
  3. **A caught hare is skinned, cooked or dried.** Skinning needs a sharp stone edge: since step 19.6 a flake, which trappers strike before they go round their traps. Without a stone they leave the hare. Nobody goes round with their hands full. Meat is cooked over the fire or dried on the racks that exist, and goes in the family's store.
  4. **Hides are kept.** A fresh skin rots in days. Scraped and dried it keeps, but is stiff. Rubbed with the animal's brain and smoked over the fire it turns soft and lasts for years.
     - People do this only if a hide is worth something to them. Until clothes exist, its use is **bedding**: soft skins keep a sleeper off the cold ground and are not crushed like leaves. Clothes can then use the same skins.

- **Agent Boundary (`LocalView`):** hares in sight; droppings and runs in patches they have walked through; their own traps, and what is in a trap only when they stand at it. Nobody knows how many hares there are.
- **Config & Anchoring:** first values, each with a minimum and maximum in `config.rs`.

  | Setting | Default | Anchor | Basis |
  |---|---|---|---|
  | Hares the land can feed | 25 per km² of land, about 800 in the valley | none | Measured on a Baltic island; forests with foxes have 1 to 6 [2, 3]. **Chosen by the owner** |
  | Weight of a grown hare | 3.3 kg | none | 2 to 5.3 kg [1] |
  | Food from one hare | 2,000 kcal | none | About half its weight as meat (estimate), about 1,300 kcal a kg [4] |
  | Young per female | 5 per 365 days, grown by the day | Year | Estimate |
  | Home range | 20 ha | none | Estimate; 206 ha on average in poor Finnish forest [5] |
  | Trap | 15 kg of wood, 30 minutes to build, 5 to set again | none | Estimate |
  | Killed at once / only pinned | 75% / 25% | none | Estimate |
  | Raw meat keeps, warm / cold half of the year | 1 / 4 days | Day | Estimate |
  | Skinning and gutting | 15 minutes | none | Estimate |
  | Scraping / drying / softening and smoking a skin | 30 minutes / 2 days / 1 hour | Day | Estimate |
  | Skins that do the work of a leaf bed | 10 | none | Estimate |

- **Clock & Streams:** a hare wakes a few times a day, only to pick its next spot, so 800 of them should cost little beside the people. New random streams for hares and for traps.
- **Conservation & Invariants:** hares balance from born to alive, trapped or died. Every trapped hare becomes meat and one skin, or rots. Wood in traps balances with the wood picked up. No meat is eaten raw. All pinned fingerprints change.
- **Pattern Checks (reported, never tuned to):** hares caught per 100 trap nights, beside about 1 per 100 for hares caught by chance in British fox snares [6]; hares alive after 10 years; share of winter food from hares; people alive after 10 years on seeds 1 to 4 and the default valley; and under 5% more computing time.
- **Explicitly Left Out:** chasing, spears and bows; foxes and other hunters of hares; deer and boar; clothes, and any cold from being naked; people falling ill from eating only lean meat; single plants eaten by hares.

## The choice: how many hares

Real hares are a small food source. The numbers below are worked out from the table above, for about 33 km² of land and people who need about 2,200 kcal a day.

| Hares per km² | In the valley | Food a year if about 6 in 10 are trapped | People that feeds |
|---|---|---|---|
| 3, a forest with foxes | about 100 | 120,000 kcal | 0.15 |
| **25, a valley without foxes (recommended)** | about 800 | 1 million kcal | 1 to 1.5 |
| 100, as on Scottish moors where foxes are killed [2] | about 3,300 | 4 million kcal | 5 |

The simulation has no foxes, wolves or eagles, so 25 is honest for the valley as it is, and it drops to a forest's number when predators are added. It fills the valley with life, gives several hundred skins a year and helps some families through the hungry weeks. **It will not end the famines.** That needs deer and boar, which weigh 20 to 60 times as much.

## What will be drawn

Every hare at its real place, hopping, feeding, sitting up and running off, brown in summer and white in winter; every trap, set, tripped or holding a hare; skins stretched to dry and stacked in the store; people setting traps, skinning and scraping. Far away and at fast speeds hares are drawn more simply.

## Build order

1. Hares living, breeding and drawn.
2. Traps, catches and meat.
3. Skins and bedding.

Built in its own worktree and merged when finished, so the desktop app never holds half of it. Sharp stone edges and cord come from the task realism work and are used once that is merged; until then a freshly broken stone serves as the edge.

## Sources

Sources 1, 4 and 6 were checked against the page. Sources 2, 3 and 5 were read only as search summaries, because the pages could not be opened, so their numbers are not in `CALIBRATION.md`.

1. Mountain hare. https://en.wikipedia.org/wiki/Mountain_hare (weight, foods). In Mesolithic deposits: https://core.tdar.org/document/451583/adventures-of-the-mountain-hare-an-ancient-dna-study (summary only)
2. Bedson and others (2022): 1 to 6 per km² in most habitats, 50 to 200 on Scottish grouse moors. https://www.ncbi.nlm.nih.gov/pmc/articles/PMC8968167/
3. Wildpro, *Lepus timidus*: 1 per km² in much of Sweden, 2 to 6 in central Finland, 25 on Krunnian island. http://wildpro.twycrosszoo.org/S/0MLagomorph/Leporidae/lepus/Lepus_timidus/Lepus_timidus.htm
4. Norwegian food table, raw hare: about 129 kcal per 100 g. https://matvaretabellen.no/en/hare-raw
5. Kauhala and others (2005), home ranges in Finland. https://bioone.org/journals/wildlife-biology/volume-11/issue-3/0909-6396_2005_11_193_HROMHL_2.0.CO_2/Home-ranges-of-mountain-hares-Lepus-timidus-in-boreal-forests/10.2981/0909-6396(2005)11%5B193:HROMHL%5D2.0.CO;2.full
6. Defra and GWCT snare studies: about 8.5 hares per 1,000 snare nights. https://www.gwct.org.uk/media/199147/defra_and_gwct_snare_studies_compared_by_results_1.pdf
