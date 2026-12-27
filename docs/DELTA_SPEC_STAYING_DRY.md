# Staying dry

- **Mechanism & Why:** Rain wets people, but in the evening they sat by the fire whatever fell, and what lay about a home never got wet at
  all. Now whoever sits up in the rain weighs the company there against getting wet, and goes under a roof or a tree. What lies outside
  gets wet, suffers for it and dries again, so a roof is worth something for belongings too.
- **Agent Boundary (`LocalView`):**
  - `refuge`: where they would go out of the rain now, if they want to. From the rain that falls on them, who sits with them, their own
    place under a roof, the shelters within earshot whose people are there and like them, and the trees they stand among.
  - `bring_in`: how much of their household's belongings lies outside at their own hearth and would fit under their own roof. Only at home.
  - Nobody knows what the weather will do. The careful see a covered sky.
- **Rules for people:**
  - Sitting by the fire is sitting outside. The roof of the shelter keeps no rain off there. Until now it did.
  - What bothers them is the water that stays on them by the fire: caught less dried, 150 ml an hour (all that skin holds) being as bad as all
    the company there could be is good. Their nerves make it more or less, and twice as much if they shiver already.
  - Then they go under their own roof; else that of somebody close by who is there, likes them and has room to sit (twice as many sit as
    sleep); else under a tree in leaf. A small child is where its parent is. With none of these they stay, as before.
  - Rain wakes someone who sleeps without a roof if a neighbour's is open to them. Guests sleep there and go home by day.
  - Every hour they think again, and come back out once it is no longer worse than the company is good.
  - By day someone at home without a roof sits out a downpour under a tree, as they did away from home.
  - Nothing new makes people want a roof. A wet night without one costs more warmth, which lowers comfort, which raises the worth of a roof.
- **Rules for things:** one function wets and dries all of them each hour, by mm of rain that fell on them.
  - A bed without a roof: soaked by 17 mm. A soaked one keeps in half the warmth.
  - Firewood: soaked by 6 mm. Dry wood is burned first. Half of the wet wood put on a fire goes into boiling off its water.
  - Stored food: the outside of the heap is wet after 5 mm. What is wet loses as much again each night as food on the bare ground.
  - Skins stretched to dry: an hour of rain costs two hours of drying. One that was wet as long as a raw skin keeps, rots.
  - Air takes up 0.04 mm an hour at 0 degrees and 0.12 at 16, and twice that by a lit fire.
- **Keeping things dry:** skins first, then food, then firewood go under the roof of whoever keeps them, as far as there is room: the floor
  beside the beds, half a metre high. Those at home and awake carry them in when it rains; those more careful than most do so once the sky is
  covered. Hunger, thirst and being chilled through come first.
- **Config & Anchoring:** none in `ValleyConfig`; constants in `staying_dry.rs` and `damp.rs`, per hour, with sources in `CALIBRATION.md`.
- **Clock & Streams:** the hourly world tick. No random draws.
- **Conservation & Invariants:** wood that a wet fire wastes counts as burned; food lost to the wet as spoiled; rotted skins in `skins_rotted`.
  New state is in the fingerprint and within bounds.
- **Pattern Checks:** minutes sat out in the rain before and after, seeds 1 to 4 for eight days.
- **Explicitly Left Out:**
  - A cover of bark over a stack or a rack. It would be a new structure and a new skill, in the skill tree, badges, building and drawing, for
    what a roof already does. Racks already stop drying in rain.
  - Cord and strips of bark: rain does them no harm. Soft skins and clothes: smoked ones dry soft again, and what is worn is already wet
    with its wearer.
  - Wood already on the pile of a camp's fire.
  - Tales under a roof. They stop when people go in.

## As built

- **Who lets whom in:** the rule for guests that was there already takes any acquaintance, and people who sat at one fire are acquainted within
  minutes. So nearly everyone in a camp is let in, and only a grudge keeps somebody out. No new rule was made for it.
- **Who goes in stays in** until the rain at their own home no longer wets them faster than it dries. Whoever shivers, or would in such cold,
  keeps to their bed at home if they have one, whoever is chilled to their fire, and nobody who shivers sits under a tree away from home. The
  first version had none of this: people walked to and fro in the rain all night and froze, or froze as guests with their own bed empty.
- Someone under a tree goes over as soon as a shelter opens to them, not only at the next full hour.
- **A drizzle does not send people in.** A lit fire dries them as fast as rain under about 0.5 mm an hour wets them, so they sit on. In valley
  2, where it only drizzled, the evenings did not change.
- **What it did**, seeds 1 to 4 for eight days (`cargo run --release -p valley-cli --example staying_dry`), in person-minutes sat by the fire
  in rain of 0.1 mm an hour or more, and of those in 0.5 mm or more: before 0 / 11,740 (0) / 0 / 3,290 (3,290); after 0 / 12,540 (0) / 0 / 50
  (50). As many people were alive as before. No skin rotted.
- **Deaths**, 20 founders each: 24 valleys with a year of 8 days had 478 people alive after 20 days before, and 465 after. 12 valleys with a
  year of 90 days had 93 after 100 days before, and 98 after. Nobody was found dead in or on the way to a refuge any more.
- **Drawn:** whoever is in a shelter sits in it. Firewood, food and skins under a roof lie beside the beds, the rest outside. Carrying in is
  seen as walks between the stack and the roof. Skins dry laced into hoops of withy that lean on a stick, no longer pegged to the
  ground. What is wet is darker. A person's page says what lies inside and what is wet.
- A test that a wet night without a roof is less comfortable passes without this step too. It only guards what the wish for a roof rests on.

### Wet beds and cold nights

- **Soaked leaves count as missing leaves.** Whoever would sleep warmer on dry ones fetches them as they fetch any bedding, out of what the cold
  costs them. When the bed is full, the soaked leaves are thrown out for the dry ones and go into the total of rotted leaves. Nothing new
  decides it. Leaves thrown out are not drawn lying about: they are gone.
- **The skins of a bed have a wetness of their own.** They are soaked by 1.7 mm, a tenth of what a bed of leaves holds, dry as much sooner, and
  stay dry while their owner is at home under a roof, who pulls them in.
- **Not built:** spreading leaves by the fire. It would dry them at most about twice as fast.
- **Drying and the halved warmth are as they were.** Studies of soaked clothing find a loss of about 30%. No figure was found for leaves under a
  sleeper, so a half remains an estimate.
- **Whoever shivers at home in the dark does the warmest thing there.** Before, only a bed of half the usual cover or more was thought of at
  night. Whoever had less sat up on it, which counts as away from the fire, until they froze. Now they lie down close to the fire, on what bed
  they have and beside the others there, and keep it fed. Lying there used to be warm without burning any wood; it no longer is.
- **Rain keeps nobody who shivers from their own fire and bed.** Six people in the first sample froze sitting out of the rain next to 13 to 15 kg
  of wood. That was a fault of this step.
- **A bare frame is no roof.** The pictures showed wood carried in, and people sitting out of the rain, under poles without a leaf, and what lay
  there stayed dry. Now a shelter counts as a way out of the rain, and as a place to carry things to, once it keeps off two thirds of it, as much
  as the trunk of a tree in leaf. What lies inside gets wet by as much of the cover as is missing, as the bed did already.
- **Deaths in 72 valleys**, 2 km, 20 founders, 40 days of an 8-day year: 811 without staying dry, 954 with it, 942 with the wet beds mended, 607
  with the cold nights mended too, 705 once the slower inventions were joined, and 711 with bare frames no longer taken for roofs. So the soaked beds killed mainly by pushing a bed under the
  half that was asked for at night. A year of 8 days makes a soaked bed last half a year, which overstates it.
- **Deaths of cold in eight valleys over two years** (`--example inventions`): 28, against 89 with the slower inventions alone and 29 before
  them. 17 of the 28 were in seed 7. Before the last change it was 18 there, all of them starving.
- **A wet skin cools the body less than it did.** Two people froze on day 11 at 17 to 18 degrees, wet, after their fire had gone out. The heat that
  drying takes was added in full to what the body loses. It is taken from the skin, which gets cooler and so loses less to the air; only the
  part that comes through the flesh is the body's. Published models of the body count it so too (CALIBRATION, "Wet skin"). Nobody froze like
  that in the eight valleys any more.
- **A bare frame keeps no fire in either** when it pours.
- **Wood before a deadly night.** Well-fed people let their wood run out with hundreds of stands within 700 m. Three causes, all mended:
  they went by the last three nights alone, also in the middle of a frosty day; they went round their traps first; and in bitter cold they
  stayed in as soon as they had wood for an ordinary night. Now nobody expects a night milder than the hour they are in, and whoever has fat
  to spare and no children to feed sees to the wood first.
- **After these**: 683 deaths in the 72 valleys against 711, which may be chance (0.4 fewer a valley, give or take 0.3), and 23 of cold in the eight
  valleys over 180 days against 28, 18 of them in seed 7. In seeds 3028720173 and 3186621092, 62 days (`--example cold_deaths`), 60 froze
  against 75, and 35 of them had no wood against 48.
- **Open:**
  - Most who still freeze are below a fifth of their fat, where food goes before wood and shivering is limited to an estimate without a source.
  - A few with fat to spare still run out: chilled at 0 degrees in wind and snow, they bring one small load before they must go in again.
