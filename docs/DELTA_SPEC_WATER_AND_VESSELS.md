# Step 19.19: Water carried home, and things to eat and drink from (proposed 2026-12-26, waiting for the owner's approval)

People fold buckets of birch bark, fill them at the water and set them down by the fire, where the household drinks. Bowls, ladles and heated water come later. Plates and cutlery as we know them do not come at all.

Files are in `crates/valley-core/src`, with line numbers of commit `1f749ac`. Numbers in square brackets are the sources at the end. Every number says whether it was **measured**, **reported** by somebody who saw it, or is an **estimate** with no source.

## What happens today

- **Everybody goes to the water.** A thirsty person walks to one of the three nearest shores they know and drinks there (`water_goal`, `forager.rs:1157`). Nothing in the valley can hold water.
- **Small children drink only at the shore.** A child who cannot walk drinks if a shore is within reach; otherwise it lies and waits (`non_walker_task`, `forager.rs:3950`). It can eat at the hearth, because the food store is there.
- **Someone must carry the child.** A carer usually takes small children along. For one without a living mother there is a special errand: go to the child, then take it to the water (`child_errand`, `engine.rs:1274`).
- **The ill walk too.** By day they get up and walk to the shore (`ill_task`, `forager.rs:3994`).
- **At night nobody drinks** until thirst is urgent (`night_task`, `forager.rs:4019`).

A 10 kg child gets thirsty after losing 100 ml and dies after losing 1 litre, which takes about three days at rest (arithmetic from `config.rs:1406-1412`).

**What goes wrong.** Nobody but small children has died of thirst in the runs written up so far (`CALIBRATION.md`, steps 19.10, 19.16 and 19.18). After orphans could be taken in, no child over six months died of thirst while the father lived. But of the 69 who lost both parents and died, 46 died of thirst.

**What a bucket will not solve.** In a trace made before the last fixes of that step, most of those 46 lay away from camp with nobody near. Water at the hearth does not reach them. It helps children, the ill and the old who are at home, and it saves walks. I expect fewer deaths by thirst, but cannot say how many.

## How people without metal really did it

**Birch bark was the bucket of the north.**

- *Finds.* An almost whole container about 8,950 radiocarbon years old lay at the bottom of a waterhole at Friesack in northern Germany. It was folded from one sheet of about 32 × 18 cm, with no seam to leak, and measured 16 × 6 cm and about 6 cm high (measured) [1]. That is half a litre at most (arithmetic): a dipper. The excavators' reading is that it was for scooping water. Bark containers are also known from Poland and Russia, but such finds are rare because bark rots [2].
- *Making one.* Ojibwe families gathered bark in late June and July, when it peels best, made trays or buckets on the spot in the woods, and bent the bark with heat [3]. Only cuts and seams need sealing, with pitch and fat [4]. A bucket can be one folded box with a hoop round the rim and a handle passing under the bottom [5].
- *Fire.* Bark holding water does not burn below the waterline, so people heated water in it [3, 5].

**Wood** was for bowls, troughs, scoops and ladles. Possible Mesolithic wooden vessels are known from Star Carr and Friesack [2]. An alder bowl, an elm scoop and an oak spoon survive from Neolithic Denmark [6]. The way to do it without steel is to burn the hollow out with embers and scrape away the char with flint or shell. I found no reliable timing for that, and no page I could open that measured it.

**Skins and stomachs** hold water too. Modern trials used deer hide and pig stomach with 1 to 2 litres; a hide over embers brought water to 88.6 °C (measured) [7]. They compete with capes for the same hides.

**Stone** was not needed. **Clay pots** came to the hunter-gatherers of southern Scandinavia only late, with the Ertebølle culture (about 5400 to 3950 BC) [8]. Gourds and ostrich eggs are for other climates.

**Water at home.** The Inuit of the Central Arctic drank much water and kept it in vessels standing near the lamps (reported) [9]. That is what this step builds.

**Plates, cups and cutlery.** In the same report the soup cup goes round and each takes a sip, and meat is passed round and cut off at the lips; a ladle and a meat fork exist, but no place settings [9]. Northern foragers also had shallow bark dishes and wooden bowls and ladles [10]. So:

| Asked for | What is realistic |
| --- | --- |
| Bucket, big vase for water | A folded birch-bark bucket |
| Cup | A small bark dipper that everybody shares |
| Plate | A shared bark dish. The bark tray people already fold (`Structure::Tray`) is one |
| Bowl | A wooden bowl, burnt out and scraped. Worth having once there is broth |
| Spoon | A wooden ladle for the pot |
| Knife | The flint flake they already have |
| Fork | Fingers, or a pointed stick for hot meat |

## The plan

**First step: the bucket only.** It gives nearly all the benefit, and most of it can copy the bark tray. Then, each as its own step and only if wanted:

1. **Heating water and broth** in bark or with hot stones. This needs a real use first, such as fat out of cracked bones.
2. **Wooden bowl and ladle**, once there is broth to eat from them. Before that they would be decoration.
3. **Skin bags** for long journeys. **Clay pots** much later.

### Mechanism & Why

1. **Making it.** Someone peels a sheet of birch bark, about 40 × 40 cm, cuts it with a flake, folds the sides up 10 cm and ties the corners and rim with cord. That box holds 4 litres (arithmetic). The dipper is a scrap of the same sheet; it is part of the bucket and not counted by itself.
   - *Missing today:* only broadleaf trees give bark (`bark_left`, `cord.rs:380`), although birches stand in the valley. Birches must give sheets too, kept apart from the strips used for cord. Bark taken stays off the tree, as now.
   - Bark comes off only in its season (`bark_peels`, `cord.rs:347`). A bucket that wears out in winter cannot be replaced until spring. That is real and stays.
2. **Is it worth it?** As with the tray (`tray_pays`, `cord.rs:596`), people weigh minutes against minutes. Each grown-up remembers how many minutes they walked for water from home and back on the last full day, for themselves or with a child. If that, over the life of a bucket, is more than the time to make one, they make one. No bonus for safety or for children. Households beside the water may never bother, which is right.
3. **One bucket to a household**, kept where its food is kept (`Stock`, `household.rs:23`).
4. **Who fetches.** Nobody has the job. It follows from three things people already decide:
   - *Thirsty at home, bucket empty:* whoever sets out for the water from home takes the bucket, drinks, fills it and walks straight home with it, as people do with a log today (`forager.rs:4341`).
   - *A child at home is thirsty:* its carer first gives it water from the bucket. If the bucket is empty, the carer fetches water instead of carrying the child. Without a bucket, everything stays as today.
   - *Leaving a child behind:* before a carer goes out by day, they look at the small children who will stay. If the bucket holds less than those children will lose before dark, they fill it first. The amount follows from the children's bodies, not from a target.

   People who go out for food do not take the bucket. They drink where they are, as now.
5. **Carrying.** Four litres weigh 4 kg and count as load, so they slow the walker by the present rule. Someone who already carries a child fills only what they can still lift.
6. **Drinking at home.** A thirsty person at the hearth drinks from the bucket before thinking of the shore: healthy or ill, by day or by night. A child who cannot walk drinks from its own household's bucket, just as it eats from the store there today. From somebody else's bucket a grown-up has to give it. Babies who live on milk get none.
7. **Others in camp** may drink too (decision 2). The household keeps back what its own small children will lose before somebody can next fetch: until dusk by day, until dawn by night.
8. **Wear.** A bucket lasts 60 days, like the tray. A folded bucket has no seam under water, so it does not drip through its life. On its last day it fails, and the water in it is lost.
9. **Winter.** Water by a burning fire stays liquid. If no fire has burned at that hearth and the air has stayed at or below freezing for a whole day, it is ice and nobody can drink it until a fire burns or it thaws. One day is an estimate: 4 litres losing about 20 watts at ten degrees of frost take some 18 hours to freeze through. People still drink from a frozen lake as if it were open. That fault exists already and is not mended here.
10. **Moving camp.** The water is poured out and the empty bucket goes along. When a household splits, the bucket stays with whoever keeps the store. When two join, the newer stays in use. When someone dies on the way, the bucket passes on like other gear (`pass_on_gear`, `cord.rs:773`) and the water is spilled.

**Impossible without it:** drinking at night or when ill without leaving the fire, a camp a little further from the shore whose small children are still safe, and one walk that serves several people.

### How people come to know it

A new skill, "making a bark bucket", which needs flakes, bark and cord.

- **The idea** can come each time somebody comes home from a walk made only for water. The chances are those of the bark tray: 10,000 per million for the idea, 200 and 100 per thousand for learning it by seeing and being shown (estimates).
- **Learning** works as for every skill, from whoever folds one nearby. Using a bucket needs no skill, and neither does filling one.
- **Children born here** do not know it.
- **Founders:** decision 1. They arrive about nine days before the bark stops peeling in a 90-day year. If they know the skill, they can make buckets for the first winter. If they must invent it, I expect most to have none before the second year (a guess, not worked out).

### Agent Boundary (`LocalView`)

New, for a person who is at their hearth or within talking distance (20 m) of the bucket:

- the bucket of their household: whether it is there, how much is in it, and whether it is frozen
- another bucket in camp they may drink from, and how much its owners would let them have
- what the small children they care for will lose before dark or dawn, judged from size as for food

And always: their own minutes walked for water. Away from home they do not know whether the bucket is empty. No total for the camp and nobody else's thirst is shown, beyond the present rules for hearing a thirsty child (`orphans.rs:43`).

### Config & Anchoring

| Number | Value (least, most) | Standing |
| --- | --- | --- |
| `bucket_ml` | 4,000 (500, 15,000) | Estimate, from the size of the sheet |
| `bucket_bark_cm` | 400 (100, 2,000) | Estimate, the same as the tray |
| `bucket_cord_cm` | 100 (10, 1,000) | Estimate, the same as the tray |
| `bucket_build_minutes` | 60 (10, 600) | Estimate. The tray takes 30; heating, folding tight and a rim are added. I found no timing |
| `bucket_days`, `Anchor::Day` | 60 (1, 1,000) | Estimate, the same as the tray. Ojibwe families mended sap buckets and used them again [3], so it may be too short |
| Filling | 1 minute | Estimate |

Drinking stays at 10 ml a second. The bark season is the present one, 96 to 438 per thousand of the year. The sources put the best peeling in June and July [3] or late spring to early summer [4], which lies inside it.

### Clock & Streams

- No new wake-ups. Water is looked at when a person wakes anyway, and wear and ice in the present pass at midnight.
- No new random stream. The idea and the lesson use the present ones.
- **Cost:** one small record for each household and one number for each person. Drinking at home needs no search for a way to the water, so some work falls away, but trips to fill the bucket are added. Not measured.
- **Limit:** `valley-cli bench --days 90`, before and after on the same machine, must not be slower for each simulated day.

### Conservation & Invariants

Whole millilitres, checked every time the valley is checked:

- drawn from lakes = drunk at the shore + poured into buckets
- poured into buckets = drunk from buckets + spilled + still in buckets
- drunk by people = drunk at the shore + drunk from buckets, and the present balance of bodies (`invariants.rs:357`) still holds
- no bucket holds less than nothing or more than it can, and no household has two in use
- bark: birch sheets join the bark books, and a bucket's cord joins the cord books (`gear_faults`, `cord.rs:944`)

The lakes do not go down, as today; what is taken is only written up. Drying out and slopping over are left out, so a little too much water gets home. New state goes into the fingerprint, and the pinned fingerprints will change once.

### What you will see

- A bucket by the hearth with the water at its real height, and ice when it is frozen.
- Somebody walking home with it in their hand, and somebody drinking by the fire or giving a child water.
- A badge for the skill, and lines in the feed: folded a bucket, fetched water, gave a child water.
- In a household's panel: how much water stands at home.

Nothing is drawn that is not there. The bark tray shows how: it is already drawn on the ground and in the hand (`goods.rs:1684` and `people.rs:2237` in `crates/valley-app/src`).

### Tests

In a new `tests/vessels.rs`:

- a small child at home drinks from the bucket with no shore in reach, and thirst falls by what the bucket loses
- an ill person and one awake at night drink at the hearth and do not leave
- a carer with an empty bucket fetches water; without a bucket they carry the child, as today
- a carer about to leave a child behind fills the bucket if it holds too little, and does not if it holds enough
- somebody far from home does not act on a bucket they cannot see
- someone with a full load fills only what they can lift
- beside the water nobody makes a bucket; far from it with a child at home somebody does
- pine and broadleaf give no bucket bark, birch does, and only in season
- after a cold day without fire nobody drinks from it; with a fire they do
- moving, dying, joining and splitting leave no water or bark unaccounted for
- a baby who lives on milk gets none

### Pattern Checks

First count on today's code, then again after: seeds 1 to 12 for ten years, as for the orphans. Reported, never tuned towards.

| Look at | Expected, or known |
| --- | --- |
| Deaths by thirst, and whether the child lay at home or away | Fewer at home; away unchanged |
| Minutes walked for water a person a day | Fewer |
| How far camps lie from water | Counted on 2026-12-26 with `examples/to_water.rs`, seeds 1 to 4 for two years: half the homes lie within 9 to 21 m of the nearest shore their people know, nine in ten within 35 to 85 m, the furthest 146 m, in a straight line. Grown people spend about 5 minutes a day walking to a drink, the way back not counted. Nobody died of thirst in those runs. So the bucket will save little walking while camps lie where they do now |
| Trips with the bucket, and litres a person a day | No figure for foragers found. Herders in northern Kenya turned over about 7.5 litres each a day, all uses of the body included (measured) [11] |
| Who fetches | Mostly those with small children, by itself |
| Households without a bucket in winter | Some |

**It is not working if** people fetch water that nobody drinks, walk more for water than before, or stay home to fill buckets while they go hungry.

### Where this meets the influence step

That step changes `homes.rs`, `ties.rs` and the order in which food is offered in `wake.rs`. This one needs `forager.rs`, `cord.rs`, `lore.rs`, `household.rs`, `body.rs`, `invariants.rs` and other parts of `wake.rs` (the end of a drink, near line 1945).

- **Shared ground:** coming home in `wake.rs`, and packing up to leave in `homes.rs` (near line 1290), where the water must be poured out. Both are small. Build this step after influence is merged.
- **Kept out on purpose:** water given is not a gift in `ties.rs`, water brought home does not count as food brought home, and the distance to water in choosing a camp stays as it is.

### Explicitly Left Out

Plates, forks and a cup for each person. Bowls, ladles, broth, heating and melting snow. Skin bags and pots. Pitch and sewn seams, as a folded bucket needs none. More than one bucket for a household. Buckets for berries or for storing food. Trading buckets. Dirty water and illness from it. Drinking from frozen lakes. Children left lying away from camp.

## Decisions for the owner

1. **Do the founders know how to fold a bark bucket?** I recommend yes. Carrying water is basic survival, and the oldest find is as old as the world we are building. They would bring the knowledge and not the bucket. Children born here must still learn it. The other way, someone has to invent it, which is more fun to watch but probably leaves the first year or longer as it is now.
2. **May anybody in camp drink from a household's bucket?** I recommend yes, as long as enough is left for that household's own small children. Water costs a walk, not a hunt, and a thirsty orphan beside a full bucket would be hard to believe. The other way, only the household and those it feeds may drink.
3. **Is it right to build only the bucket now, and bowls and ladles when there is broth to eat from them?** I recommend yes. Before that they would change nothing in anybody's life, and plates and cutlery would not be true to these people.

## Sources

Opened and read, unless it says otherwise.

1. A birch bark container from Friesack, Free University of Berlin, after Gramsch 1993. Read in the Internet Archive's copy. https://blogs.fu-berlin.de/interactionlab/2023/05/15/a-birch-bark-container-from-friesack/
2. Langley 2024, doctoral thesis on organic containers in the north European Mesolithic, University of York. Relevant parts read. https://etheses.whiterose.ac.uk/id/eprint/36571/1/Langley_204048192_deposit_amended.pdf
3. Smith 1932, Ethnobotany of the Ojibwe Indians. Passages on birch and maple sugar read. https://gutenberg.org/cache/epub/49527/pg49527-images.html
4. Nyholm 1981, on Ojibwa birch bark, Smithsonian Folklife Festival. https://folklife-media.si.edu/docs/festival/program-book-articles/FESTBK1981_03.pdf
5. Kephart, Camping and Woodcraft: a woodsman's manual, not a study. https://bookdome.com/outdoors/Camping-Woodcraft/Bark-Utensils.html and https://bookdome.com/outdoors/Camping-Woodcraft/Boiling-Water-In-A-Bark-Kettle.html
6. National Museum of Denmark, Wooden vessels. https://en.natmus.dk/historical-knowledge/denmark/prehistoric-period-until-1050-ad/the-neolithic-period/the-skarpsalling-pot/wooden-vessels
7. Langley and others 2023, trials of heating water in hide and stomach. https://eprints.whiterose.ac.uk/id/eprint/203677/
8. Ertebølle culture, Wikipedia: an overview, not a study. https://en.wikipedia.org/wiki/Erteb%C3%B8lle_culture
9. Boas 1888, The Central Eskimo. Passage on meals read. https://www.gutenberg.org/files/42084/42084-h/42084-h.htm
10. VanStone, The Cherry collection of Deg Hit'an (Ingalik) material culture. Household equipment read. https://www.archive.org/download/cherrycollection27vans/cherrycollection27vans_bw.pdf
11. McGrosky and others, water turnover among Daasanach herders. https://par.nsf.gov/servlets/purl/10552752

**Looked for and not found:** hours to make a bark bucket or a burnt-out bowl; litres and lifetime of a bark bucket; litres a forager camp fetched and how often; leaking and freezing of bark vessels; how often foragers used dishes. That Hadza camps are normally within a mile of water, and seldom more than three or four, I saw only in a search result and could not open; nothing here rests on it.

## As built, 2026-12-26

The owner took all three recommendations. Where the plan left something open, the simplest reading was taken:

- **What counts as walked for water.** Every minute of a walk made only for water, there and back, by day or night, ill or well, with a child or without. Being ill or lying thirsty has no price of its own, because nobody in the valley weighs hardship against minutes. Someone else who goes for the same household counts their own walks, not those of the others.
- **How much a bucket saves.** Of its four litres, what the carrier would have drunk anyway saves no walk, so only the rest counts.
- **Most households make one.** The task expected few, because homes stand so near the water. But the work is an hour in 60 days, so a little more than a minute saved a day is enough.
- **A grown-up who gives a small child water** is written down as the giver, but it takes none of their time, and they are not drawn holding it out.
- **Others in camp drink all they want or nothing.** If the owners cannot spare that much, they go to the shore.
- **Water left behind** when a camp moves is counted as spilled in the next hour.
- **Ice** is looked at every hour with the rest of the camp, not at midnight.

What it did in a year is in [CALIBRATION.md](CALIBRATION.md). By this plan's own list it works: people walk less for water than before, and nearly all they carry home is drunk. Whether anybody went hungry to fill a bucket was not looked at.
