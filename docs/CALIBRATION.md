# Calibration of the Life core

This document records measurements, derivations, estimates and proposals for the Life core. The current specification gives implemented defaults; earlier tables retain the context in which their evidence was gathered. It follows [design rule 15](../SIMULATION_DESIGN_RULES.md#15-do-not-calibrate-by-aesthetics): parameters come from documented measurements, not from how the run looks.

**Days and years.** Every number of days, and every rate, here and in the settings, is a real-life one. A year in the valley may have 8 to 365 days. `crates/valley-core/src/year.rs` fits the real numbers to it, and [One clock for everything](DELTA_SPEC_SAME_TIME.md) says which go by the day and which by the year. "Natural days" are days of a real year, of which 365 go by in a year of any length, so about four in each day of a 90-day year. Runs recorded before 2026-12-23 were made before this: in them lakes and hares grew at a quarter of the speed, stores lost a quarter as much, and shelters stood for four times as many winters.

Each real-world figure is marked by how far it can be trusted:

- **Measured:** the source reports the number.
- **Derived:** computed here from a measured number; the working is shown.
- **Estimate:** no source was found, so the figure is reasoned and needs a source before it is final.

The reference body is a 60 kg adult, as in `referenceBodyKg`; Life 14 scales task energy to each adult's own weight. One MET is taken as 1 kcal per kilogram per hour, so 60 kcal an hour for this body.

## The headline

The current valley gives far more than any real land would.

- **Berries.** Each bush regrows 20 kcal a day all year, about 15 kg of berries a year. A wild blueberry bush gives 1 to 2 kg a year, in one season of a few weeks. The thickets produce about **19,000 kg a hectare a year**: more than a commercial blueberry farm, and 300 to 900 times a good wild bilberry forest.
- **Firewood.** A bush regrows 1 kg of sticks a day, 365 kg a year, and a tree 6 kg of branches a day, about 2,200 kg a year. A whole 15 cm tree weighs about 85 kg.
- **Trees** grow back from the stump in 60 days. A pole 14 cm thick takes **15 to 25 years** to grow.
- **Huts** lose a log every 10 days, so a whole hut rots away in 230 days. Untreated poles last a few years.

The numbers for people are mostly close to real ones: body, sleep, rest, walking speed, picking rate, and the time to cut a log with a stone axe. Four are off: the body's energy reserve is too small, carrying a load slows a walker far too much while costing nothing extra, cold nights cost too much, and firewood is gathered too fast.

With realistic production, the valley's 36 hectares of berries would feed one or two people a year, not eight. Realistic numbers alone therefore create the scarcity the engine lacks. They also mean the band would starve unless the valley grows, its diet widens, or seasons and storage arrive. See [What realistic numbers imply](#what-realistic-numbers-imply).

## Food

| Parameter | Now | Real world | Trust | Proposal |
| --- | --- | --- | --- | --- |
| `berryKcalPerKg` | 500 | Raw blueberries 570 to 640 kcal per kg [1] | Measured | **600** |
| Yield of a bush | `bushRegrowthKcalPerDay` 20, about 15 kg a year, all year | Wild lowbush blueberry clones 0.2 to 4.8 kg a bush a year, averaging 1.1 to 2.2 kg by year [2]; cultivated highbush 2.3 to 4.5 kg [3] | Measured | **About 1.5 kg a year (900 kcal), ripening over a season of 4 to 8 weeks** |
| Yield of land | About 19,000 kg a hectare a year in the thickets | Bilberry forest 4 to 65 kg a hectare a year [4]; an exceptional huckleberry field in an exceptional year about 630 kg a hectare (112 US gallons an acre [5], at an estimated 0.6 kg a litre) | Measured, then derived | Follows from the bush yield |
| `bushCapacityKcal` | 400 (0.8 kg ripe at once) | At the peak of the season, most of a bush's 1 to 2 kg is ripe at once [2] | Derived | **900** (1.5 kg) in season |
| `forageKcalPerHour` | 1,200 | An experienced picker in the best huckleberry patch picks about 1 US gallon an hour [6], about 2.3 kg or 1,400 kcal | Derived | **1,200 to 1,400 at a full bush.** Picking should slow as a bush empties, since a sparse bush takes longer per berry |
| `shelfLifeHours` | 48 | Fresh berries keep 2 to 4 days unrefrigerated | Estimate | **Keep 48 to 72** |

## The body

| Parameter | Now | Real world | Trust | Proposal |
| --- | --- | --- | --- | --- |
| `bodyKg` | 60 | Hadza adults weigh about 43 to 51 kg [7] | Measured | **Keep 60**, a lean modern adult |
| `walkCmPerSecond` | 125 | Self-chosen walking speed 1.32 m/s [8] | Measured | **Keep 125**, allowing for rough ground |
| `sleepKcalPerHour` | 60 | Basal metabolism of a 60 kg adult man is about 1,600 kcal a day, 66 kcal an hour (FAO/WHO/UNU: 15.3 × 60 + 679) [9] | Derived | **Keep 60 to 65** |
| `restKcalPerHour` | 90 | Standing at rest is about 1.5 × body mass in watts [10], 77 kcal an hour; sitting and light tasks 1.3 to 1.5 MET | Derived | **Keep 80 to 90** |
| `forageCostKcalPerHour` | 300 (all work) | Picking fruit 3.0 to 3.5 MET [11], 180 to 210 kcal an hour; chopping wood 6 MET [11], 360 kcal an hour | Measured | **Split by task:** picking 200, gathering sticks 250 (estimate), chopping 360, making an axe 150 (estimate, seated grinding) |
| Daily total | Not yet measured from a run | Hadza men use about 2,600 kcal a day, women 1,900 [7] | Measured | A check on the whole budget, not a parameter |
| `reserveMaxKcal`, `initialReserveKcal` | 20,000, 16,000: a forager starves in about a week | A lean 60 kg adult holds about 9 kg of fat, about 70,000 kcal at 7,700 kcal a kilogram; people survive one to two months without food [12] | Derived | **Reserve of about 70,000 to 80,000**, so scarcity shows as weight lost over weeks before death |
| `hungryBelowKcal`, `satiatedAtKcal` | 14,000, 18,000 | People feel hungry daily, long before their fat runs low | Estimate | **Hunger set by a day's shortfall below the full reserve**, not by a fixed fraction of a small one |

## Carrying loads

Real people barely slow down under a load: in a 2022 study walkers carrying 20% of their body mass kept the same pace, and at 40% slowed by only 3% [8]. The load costs energy instead; Pandolf's equation [10] puts a 60 kg walker at about 220 kcal an hour unloaded and about 330 kcal an hour with 30 kg, on the low side for heavy loads.

Life 12 keeps these magnitudes without the equation (realism rule 2). Walking costs `walkKcalPerHour`, 250 kcal an hour, on the flat, the middle of that range. A load slows the walker slightly: speed falls by `loadSlowdownPerMille`, 75 per mille of the load's share of body mass, about 3% at 40% of body mass, as measured.

## Warmth at night

| Parameter | Now | Real world | Trust | Proposal |
| --- | --- | --- | --- | --- |
| `coldSleepKcalPerHour` | 150, 2.5 times sleeping metabolism | Australian Aboriginal men sleeping without fire at 0 to 5 °C kept their metabolism near resting; unacclimatised men shivered and raised it [13]; Arctic Indian men's oxygen use rose about 30% overnight in moderate cold [13] | Measured, qualitative | **About 80 to 100** in a cool climate. Much more only in freezing weather, which needs seasons |
| `hutSleepKcalPerHour`, `fireSleepKcalPerHour` | 120, 80 | Between cold sleep and sleeping metabolism | Estimate | **Scale them to the new cold cost**, keeping the order: fire and hut, fire, hut, neither |

How much cold costs depends on the climate. The owner chose a cool northern climate: see [Decisions](#decisions).

## Wood and trees

| Parameter | Now | Real world | Trust | Proposal |
| --- | --- | --- | --- | --- |
| `logKg` | 20 | A pole 14 cm thick and 2.4 m long is 0.037 m³. Seasoned birch is about 700 kg/m³ [14], so 26 kg; freshly cut wood is roughly half water, about 35 kg | Derived | **About 35 kg freshly cut**, drying towards 25 kg |
| Tree size | 3 logs and 25 kg of branches, about 85 kg | Trees 14 to 20 cm thick are what the felling experiments cut [15] | Derived | **Keep** |
| `treeRegrowthDays` | 60 | Coppiced hazel gives thin poles in 7 to 10 years, and oak and ash poles in 20 to 25 [16] | Measured | **About 20 years** (7,300 days) for a 14 cm pole, from the stump or from seed |
| `treeRegrowthWoodPerDay` | 6 kg a day, about 2,200 kg a year | A tree of about 85 kg grows a few kilograms of wood a year | Estimate | **About 5 kg a year**, and a living tree drops only part of that as dead branches |
| `bushRegrowthWoodPerDay` | 1 kg a day, 365 kg a year | A berry bush grows well under 1 kg of wood a year | Estimate | **About 0.2 kg a year** |
| `woodPerHour` | 24 kg | Women in Ciskei gathered a 24 kg headload in a little over two hours [17], so about 10 to 12 kg an hour including walking | Derived | ~~About 15 kg an hour~~ **600 kg an hour** of picking up alone: see the [audit of task times](#audit-of-task-times-2026-12-22) |
| `woodLoad` | 30 kg | Headloads of 24 kg [17] and 33 kg [18] | Measured | **Keep 30** |
| `campfireWoodPerHour`, `fireWoodPerHour` | 1 kg, 12 kg a night | A three-stone fire burns roughly 0.4 to 0.75 kg an hour (the abstract's units are unclear) [19]; a fireplace at least 3.3 kg an hour [20]; households use about 9 kg a day [18] | Measured | **Keep 1** |

Most real firewood is dead wood: branches a tree has shed and trees that have died. Living plants cannot regrow kilograms of sticks a day. Under the owner's rule of firewood from living plants only, a realistic valley could not keep a fire burning. See [Decisions](#decisions).

## Felling and cutting logs with a stone axe

| Parameter | Now | Real world | Trust | Proposal |
| --- | --- | --- | --- | --- |
| `logChopMinutes` | 30 a log, the first felling the tree | With polished stone axes, a 20 cm willow fell in 30 to 60 minutes and a 20 cm ash in 60 to 90 [15]. In Denmark three men felled more than 100 small birches in 4 hours [21], about 7 minutes per tree per man. The work grows with the cut's area, so a 14 cm trunk takes about half as long as a 20 cm one | Measured, then derived | **About 20 to 30 minutes to fell, and 15 to 25 for each cross-cut**, so 30 a log on average is close |
| Felling cost | 300 kcal an hour | Chopping wood 6 MET [11] | Measured | **360 kcal an hour** |

## Making an axe

There are two kinds of stone axe.

- **A flaked axe** is knapped from a flint nodule. An experienced knapper makes a hand-axe in about 20 minutes, by a widely quoted but unchecked figure [22].
- **A ground axe** is roughed out by flaking, then ground smooth. Grinding a flint axe takes about 60 hours [23]. A good handle also needs a long period of scraping and drying [15].

In the Scandinavian experiments, ground axes lasted much longer than flaked ones [23].

| Parameter | Now | Real world | Trust | Proposal |
| --- | --- | --- | --- | --- |
| `axeHours` | 4 | Flaked: under an hour. Ground: tens of hours of grinding, plus the handle | Measured, roughly | **Flaked, 1 hour; or ground, 40 to 60 hours** |
| `axeLogs` | 40 | A ground axe outlasts a flaked one many times over [23]; no count per log was found | Estimate | **Flaked, about 10 logs; ground, a few hundred, with resharpening** |
| `axeWood` | 1 kg | A haft of about 0.5 to 1 kg of seasoned wood | Estimate | **Keep 1** |

## Huts

These are the log huts of before 22 December 2026. What is built now: [starter shelters](#step-198-starter-shelters-2026-12-22).

| Parameter | Now | Real world | Trust | Proposal |
| --- | --- | --- | --- | --- |
| `hutLogs` | 23 | Set by the hut plan in update 046 | Derived | **Keep 23** |
| `hutLogDays` | 10: a whole hut rots in 230 days | Mud huts last 1 to 2 years [24]; untreated poles in the ground last a few years | Measured roughly, plus estimate | **About 60 days a log**, so a hut lasts about 4 years, with the poles in the ground going first |

## Hazel and the lake

Added in Life 9.7, after every forager starved in Life 9.6's valley of berries alone. The owner chose to change the land, not the bodies: Mesolithic people in northern Europe lived largely on hazelnuts [25, 26] and beside water, and the valley gains both. The valley grows from 600 m to 800 m across to make room for 32 hazel thickets, and the lake lies beyond its north edge.

| Parameter | Value | Real world | Trust |
| --- | --- | --- | --- |
| `nutKcalPerKg` | 2,500 kcal a kg of nuts in their shells | Hazelnut kernels 628 kcal per 100 g [27]; about 250 per 100 g weighed with shells [28], the kernel being 35 to 45% of the weight | Measured |
| `hazelRegrowthKcalPerYear` | 3,750, 1.5 kg of nuts in their shells | Wild woodland hazel about 400 kg a hectare [30]; varieties in trials 126 to 448 kg a hectare [30]; garden bushes 2 to 5 kg, alternating heavy and light years [31] | Measured, then derived: 40 bushes on a thicket 20 m in radius are 318 a hectare, giving 477 kg a hectare, at the top of the wild range |
| `hazelCapacityKcal` | 1,875, half a year's nuts | Fallen nuts lie for months, but rodents take many | Estimate |
| `nutKcalPerHour` | 3,500 at a full bush | Hand collection from the ground 4.5 to 8 kg an hour in orchards [33]; wild bushes are sparser, and the nuts must be cracked. About 1.4 kg in their shells an hour, gathered and cracked. Nuts for the store are gathered only, and cracked when they are eaten: 1 / (1/3,500 − 1/6,000) = 8,400 kcal, 3.4 kg in their shells, an hour, still below the orchards. On a thinner bush only the picking slows down, the cracking takes the same time | Derived from orchard rates, then estimate. A full bush is one as laden as it ever is, at the peak of a good year, not one with a whole year's crop on it ([why](DELTA_SPEC_SAME_TIME.md#picking-measured-against-a-laden-bush)); berries likewise |
| `nutShelfLifeHours` | 4,380, half a year | Dry hazelnuts in their shells keep for months | Estimate |
| `fishKgPerHectare` | 100 kg a hectare, 1,800,000 kcal for the lake | Perch alone 16 to 44 kg a hectare in a Finnish lake [34]; a whole fish community up to about 540 kg a hectare in a rich reservoir [34] | Measured, then estimate |
| Fish yield | `fishGrowthPercentPerYear` 40: at most 10 kg a hectare a year, at half the stock | 166 northern Finnish lakes yielded 0.2 to 43 kg a hectare a year [29] | Measured, then derived |
| `fishKcalPerKg` | 600 kcal a kg of whole fish | Raw perch and pike flesh about 900 kcal a kg [27]; about two thirds of a fish is eaten with its roe and liver | Measured, then estimate |
| `fish_sizes` | 50 g to 12.8 kg, 247 g on average, most of them small | Fish netted in four Swedish lakes, see [Sizes of fish](#sizes-of-fish) | Measured, then a choice at both ends |
| `fishKcalPerHour` | 600 at a full lake, 1 kg of fish | Anglers after perch catch 4 to 7 fish an hour [35], about 0.5 to 1 kg | Measured, then derived |
| `fishShelfLifeHours` | 24 | Fresh fish spoils within a day unchilled | Estimate |
| Work at either | `pickKcalPerHour`, 200 | Fishing from a bank and gathering nuts are light work, as picking fruit is | Estimate |
| `skillMinPercent`, `skillMaxPercent` | 75, 125 | Return rates differ widely between individual foragers of the same age and sex [32] | Measured, qualitative |

### Sizes of fish

Every fish landed draws its own weight. First its class, as often as the count says, then any weight within the class.

| Weight | Fish counted [80] | In the valley | Share of the catch by weight |
|---|---|---|---|
| Under 50 g | 1,131 | left out | |
| 50 to 100 g | 354 | 354 | 15% |
| 100 to 200 g | 191 | 191 | 16% |
| 200 to 400 g | 106 | 106 | 18% |
| 400 to 800 g | 45 | 45 | 15% |
| 800 g to 1.6 kg | 30 | 30 | 20% |
| 1.6 to 3.2 kg | 3 | 3 | 4% |
| 3.2 to 6.4 kg | 0 | 3 | 8% |
| 6.4 to 12.8 kg | 0 | 1 | 5% |

- **Measured.** The counts are 1,861 fish from survey nets of many mesh sizes, set in four small lakes at Forsmark, on the Swedish coast north of Stockholm, in August 2003 [80]. They were mostly roach and perch, with some pike. The lengths there were turned into weights with one formula for all kinds and another for pike of 50 cm and more; that gives 178 kg, against 155 kg weighed in the survey. One length that looked like a misreading was left out.
- **Chosen: nothing under 50 g.** Such fish are about 15 cm long or less. A net holds them, but a person with a spear or bare hands hardly gets one.
- **Chosen: four big pike in 733 fish.** The nets caught none over 3.2 kg, and survey nets catch few big pike. At Ringkloster, an inland camp in Denmark from the end of the Mesolithic, 17 pike could be measured from their bones and were 27 to 130 cm long; two thirds of the pike vertebrae came from fish of 50 to 96 cm and a third from bigger ones [81]. A pike of 85 cm weighs about 4 kg and one of 115 cm about 10 kg.
- **Check.** At 1 kg an hour this gives a fish every fifteen minutes. Anglers after perch catch 4 to 7 an hour [35], which was not used to choose the sizes.
- **Lake or stream.** No count of whole catches from small northern streams was found, so streams use the same sizes.
- **Drawn.** Length goes with the cube root of weight, and the drawn fish is 40 cm at 1 kg. A perch of 1 kg is about 42 cm and one of 247 g about 27 cm [82]; here it is 25 cm.
- **Hands or spears.** No measured comparison of what the two catch was found. There are only hints: at some sites prongs of fishing spears lay with the jaws of big pike, and heaps of small fish are put down to traps and nets. So a spear may take bigger ones. Nothing is built on that.

Lakes in a northern climate yield little fish for their area, so the lake gives at most 180,000 kcal a year, about 70 days of food for one forager: a reserve that can be fished down, not a staple. The hazels give 4.8 million kcal a year, and with the berries and the lake the valley feeds about seven. Hazel yields swing between heavy and light years [31], and nuts ripen in one season; both are spread evenly over the year until seasons arrive.

## Terrain

Added in Life 10, which merges the roadmap's scale and terrain steps. The valley becomes a generated stretch of young moraine country 4 km square, with every kind of site as dense by the hectare as in Life 9.7. Life 11 retains those landforms with signed datum heights and terrain-derived water.

| Parameter | Value | Real world | Trust |
| --- | --- | --- | --- |
| `valleySizeCm` | 400,000: 4 km square, 1,600 hectares | A few kilometres across, as the roadmap asks | Choice |
| Site counts | 800 berry thickets, 800 hazel thickets, 300 stands, 100 outcrops | 25 times Life 9.7's, as dense by the hectare | Derived |
| `reliefCm`, `reliefWavelengthCm` | 3,500 over 120,000: broad relief up to 35 m, varying over 1.2 km | Young moraine country has irregular relief of end moraines, kames, till plains and meltwater valleys, with numerous lakes [36]; Denmark's highest point is 171 m | Estimate; the planned DHM/Terræn comparison will test it |
| Ice flow and moraine belts | A 1 km direction lattice; 3 broken belts, half-width 50 m to 180 m and height 8 m to 22 m | End moraines form long, irregular fronts transverse to ice movement [36, 44] | Structure from mapped geology; dimensions are estimates |
| Drumlins and kames | 56 drumlins 200 m to 700 m long, 5 m to 18 m high and at least 3:1, the first 12 in an offset central train; 18 irregular kames 40 m to 120 m in radius and 5 m to 15 m high | Streamlined subglacial hills align with ice flow; kames interrupt dead-ice terrain [44, 45] | Form from literature; counts and ranges are estimates |
| Dead-ice hummocks | 4 clusters containing 240 hummocks, 15 m to 50 m wide and 2 m to 7 m high | Hummocky moraine forms clustered knobs and kettles rather than uniform noise [36, 45] | Upper tail widened for legibility at the 5 m lattice |
| Small and large kettles | 64 at 15 m to 55 m radius and 12 at 60 m to 200 m | 39,712 depressions mapped in Schleswig-Holstein, about 2.5 a km², 64% of them 1 ha or less, mainly in young moraine [37] | Mixed sizes correct the earlier all-small distribution; counts are estimates |
| Kettle depth | One eighth of radius, capped at 12 m | The kettle lake Ukleisee averages 7.5 m deep [38] | Estimate |
| Tunnel valleys | 2 broad dry valleys, 120 m to 350 m wide and 6 m to 20 m deep | Meltwater valleys are a characteristic large-scale element of the assemblage [36, 44] | Count and dimensions are estimates; Life 11 adds drainage and water |
| Microrelief | Linearly interpolated 60 m / 2.5 m and 15 m / 0.7 m noise scales | Realistic terrain retains structure at several spatial scales rather than one smooth octave [46, 47] | Visual and structural choice, to be tested against DHM/Terræn [48] |
| `dirtSlopePercent`, `stoneSlopePercent`, `dirtCurvatureCm` | 10, 30 and 40 cm | Fine soil is exposed on disturbed slopes and sharp local breaks; stone is rare | Estimate |
| `grassTerrainPercent`, `dirtTerrainPercent` | 120, 120 | Pandolf terrain factor for light brush is 1.2 [39] | Grass measured as light brush; dirt held equal until evidence supports a difference |
| `stoneTerrainPercent` | 150 | Pandolf's heavy-brush factor is 1.5 [39]; rough stony ground lies between firm ground and loose sand | Estimate |
| `startAreaCm` | 80,000: starts within the middle 800 m | The size of Life 9.7's valley, so the band still meets | Choice |

Walking speed and cost come in three slope classes instead of Tobler's and Pandolf's grade terms [40, 10]: flat below 10%, moderate to 30%, steep above. People walk about 4.5 km an hour on flat grass (125 cm a second, slowed by the ground's terrain percentage). A moderate climb divides the speed by 1.3 and costs one and a half times as much; a steep climb halves it and costs twice as much; descents cost nothing extra and a steep one is slowed by 1.3, as Santee's downhill correction and the cost minimum near −10% suggest [41, 42]. Choosing a target allows `climbMinutesPerMetre`, a minute a metre of climb, close to Naismith's hour per 600 m [43]. Routes run over known ground, and through water shallow enough to wade where that is quicker.

The land is rich: as dense by the hectare as Life 9.7's valley, it grows about 164 million kcal a year, enough for about 180 people, against a band of 8. Real Mesolithic densities were far lower, about 0.1 to 1 person a square kilometre, because of winter, which this land does not yet have. Seasons, at step 12, bring the hungry months.

## Water and drinking

Added in Life 11 and kept unchanged by Life 12; drinking now happens in whole-minute tasks at the same rate.

Permanent water now follows the generated land. The former north-edge lake area and terrain ramp are removed. Existing lake biomass/growth evidence is retained per body, while applying it to river reaches is explicitly provisional. The earlier 30 ha example above is a historical calculation, not a fixed current lake.

| Parameter or mechanism | Current value | Evidence and limits | Trust |
| --- | --- | --- | --- |
| Lakes and drainage | Priority-Flood, four cardinal neighbours, open boundary outlets; connected filled cells at one spill level form a lake | [Priority-Flood, Barnes et al. 2014](https://rbarnes.org/sci/2014_depressions.pdf) establishes drainage connectivity. Filling every depression assumes saturated land; it is not a groundwater or rainfall model. | Algorithmic reference plus explicit physical approximation |
| Glacial water setting | Lakes in hollows and connected downhill reaches | [GEUS Sakskøbing map and description](https://eng.geus.dk/media/13287/map6_p01-42.pdf) supports the regional setting. Generated sizes/depths still need a selected real comparison window. | Geographic basis; dimensions uncalibrated |
| `riverCatchmentM2`, `riverDepthCm` | 250,000 m²; 50 cm prescribed depth | [Danish stream research](https://www2.dmu.dk/1_Viden/2_Publikationer/3_ovrige/rapporter/PhD_MLP_Web.pdf) supplies stream/habitat context. The threshold and depth are not measured discharge or fitted channel dimensions. | Choice and estimate |
| Represented width | One 5 m terrain cell | Many real streams are narrower. Width is a resolution limit, so a crossing is often longer than the real one would be. | Explicit discretisation limit |
| `poolMinAreaM2` | 1,000 m² | Smaller lakes that no river meets have dried up and leave bare clearings. They were 150 waters per km², where [kettle holes in north-east Germany reach 40 per km²](https://doi.org/10.1002/hyp.13699), and typically less than 50 cm deep; [19 of 20 kettle holes sampled there dried out completely](https://doi.org/10.1002/eco.1929) (abstract only). About 16 per km² remain. The area itself is a choice, equal to `fishMinAreaM2`; no yearly filling and drying is modelled, and the few pools under it that are deeper than 1 m dry up too. | Choice, checked against field studies |
| `fishMinAreaM2` | 1,000 m² | Smaller pools on rivers and short river reaches remain water but contain no modelled fish stock. Eligible bodies start full; empty stocks are not reseeded. | Choice |
| `fishKgPerHectare`, `fishGrowthPercentPerYear` | 100; 40 | Existing northern-lake evidence above supports the order of magnitude. A separate stock belongs to each lake/reach. River values remain provisional. | Lake estimates, provisionally extended |
| `waterBaseMlPerDay` | 2,000 ml net resting replacement | [EFSA 2010](https://efsa.onlinelibrary.wiley.com/doi/abs/10.2903/j.efsa.2010.1459) gives adequate total intake of 2.0 L/day for adult women and 2.5 L/day for adult men under moderate conditions, including food moisture. Those values do not directly establish this net drinking requirement. | Reference range plus model estimate |
| `LEGS_PERCENT`, `SHALLOW`, `DEEP` in `wading.rs` | Grown-ups 50% of their height and never over 100 cm, children of 25 to 50 m·kg (height times weight) 50 cm, smaller ones none | Hikers are told to keep to knee depth, deeper only in calm pools [189], and that water above the thighs is too dangerous [190]. Troops on foot, who carry loads, ford up to 1.0 m [84]. Children of 25 to 50 m·kg kept their footing up to 0.5 m and adults up to 1.2 m under good conditions [83], and footing grows with height times weight [191]. Streams here have no current, which would lower all of it. | Between the sources; half of the height, the top of the legs, is an estimate |
| `DETOUR_CM` in `wading.rs` | 2 m of dry way for each cm of depth: 100 m for a ford to the knees | No source. About two minutes of walking, for taking off what is worn on the legs, drying and dressing again. | Estimate |
| `wade_shallow_percent`, `wade_deep_percent` | 200 to 50 cm, 230 to 100 cm: 0.62 and 0.54 m/s for an unloaded adult | People chose about 0.62 m/s at the knee and 0.54 m/s at the hip [85]; walking speed halved at 0.5 m in a flood study [86]. All read as summaries, not in full. | Rough, two sources agree |
| Energy of wading | The flat walking rate per hour, so about twice as much per metre | Slow wading costs about the same as walking on land [87]. Held to 4 km/h in thigh-deep water, oxygen use doubled, 9.84 to 20.16 ml/min/kg [88]; people here slow down instead. | Rough |
| `trunk_clearance_cm` | 60 cm between the middle of a walker and of a tree | Estimate, no source: trunks here are 16 cm from middle to bark in a birch, 23 cm in a pine and up to 36 cm at the foot, and half a walking person is about 25 cm. No tree grows nearer than this to a spot where people drink or fish |
| `waterExtraMlPerKcal` | 1 ml per kcal above resting expenditure | Food moisture and metabolic water are absorbed into the net requirement; heat and humidity are not modelled. Four hours picking instead of resting add 440 ml. | Estimate and exact model consequence |
| Thirst, urgent thirst, fatal deficit | 10, 30, 100 per mille of body mass: 600, 1,800, 6,000 ml for 60 kg | Coarse behavioural/death thresholds, not clinically validated boundaries or guaranteed survival times. | Model choices |
| `drinkMlPerSecond`, `drinkStopMl`, `drinkBankHeightCm` | 10 ml/s; stop at 100 ml deficit; bank at most 100 cm above water | Drinking takes action time and records an external withdrawal without lowering fixed levels. | Estimates and hysteresis choice |

`waterStats` reports generated water area, lake area/depth distribution, river length/density and exits. These are measurements of this model, not empirical validation. Rainfall, evaporation, groundwater, seasonal water, infection, containers and fish migration remain outside this step. No survival-driven placement or lake-size fitting is used.
## What realistic numbers imply

These are worked out from the proposals above, not from runs.

- **Food.** 1,920 bushes at 1.5 kg a year give about 2,900 kg, or 1.7 million kcal a year. Eight people need about 8 million. Berries would feed one or two people, and only for a few weeks of the year. Foragers live at about 0.1 to 1 person a square kilometre; the valley is 0.36 km².
- **Firewood.** Trees and bushes would grow about 1,100 kg of wood a year, and one group's fire burns about 4,400. Fire would draw down the valley's wood.
- **Logs.** 144 trees regrowing in 20 years give about 22 logs a year. Eight huts take 184 logs to build and about 46 a year to repair. The stands would be cleared within a few years.
- **Time.** A day's food would take most of the daylight to gather in season, and could not be had at all out of season.

So realism gives the pressures the engine lacks: food and wood that run short, land that matters, and work worth sharing out. It would also starve the band unless something else changes at the same time.

## Decisions

The owner decided on 2026-10-19:

1. **The valley is in temperate northern Europe in the Mesolithic:** bilberry, hazel, birch and flint, with a real winter.
2. **Every realistic number applies at once, to the current valley.** The band is not rescued by a larger valley or new foods; it shrinks to what the valley can feed.
3. **Dead branches fall from trees at a realistic rate** and are firewood, alongside sticks from bushes and the crowns of felled trees. This replaces the Life 9.5 rule of firewood from living plants only.
4. **Axes are ground stone axes:** 40 to 60 hours to make, lasting a few hundred logs.

Later on 2026-10-19, after every forager starved in the implemented Life 9.6, the owner revised the second decision: **change the land, not the bodies.** The valley gains hazel thickets and a lake, at realistic yields, and grows to 800 m across to hold them (see [Hazel and the lake](#hazel-and-the-lake)).

## Sources

1. USDA FoodData Central, "Blueberries, raw" (FDC 171711, 2263889, 2709275), 57 to 64 kcal per 100 g. https://fdc.nal.usda.gov/ (via https://getfoodfacts.com/food/blueberries-raw-171711)
2. Yields of wild lowbush blueberry clones in Latvia, 2015 to 2019. Estonian University of Life Sciences, *Agronomy Research*. https://agronomy.emu.ee/tag/one-berry-weigth
3. Iowa State University Extension, "What kind of yield can I expect from blueberries?" https://yardandgarden.extension.iastate.edu/faq/what-kind-yield-can-i-expect-blueberries
4. Raatikainen, M., and Raatikainen, T. (1983), and Raatikainen et al. (1984), bilberry yields in central Finland, cited in *Silva Fennica*. https://silvafennica.fi/article/5180
5. Minore, D. (1972). *The wild huckleberries of Oregon and Washington: a dwindling resource*. USDA Forest Service Research Paper PNW-143. https://research.fs.usda.gov/treesearch/26265
6. Stark, N., and Baker, S. (1992), cited in Barney, D. L. (2003). Prospects for domesticating western huckleberries. https://wildhuckleberry.com/wp-content/uploads/2020/05/Barney-2003-Prospects-for-Domesticating-Western-Huckleberries.pdf
7. Pontzer, H., et al. (2012). Hunter-gatherer energetics and human obesity. *PLoS ONE*, 7(7), e40503. https://journals.plos.org/plosone/article?id=10.1371/journal.pone.0040503
8. Middleton, K. J., et al. (2022). Mechanical differences between men and women during overground load carriage at self-selected walking speeds. *IJERPH*, 19(7), 3927. https://pmc.ncbi.nlm.nih.gov/articles/PMC8997774/
9. FAO/WHO/UNU (1985). *Energy and protein requirements*. WHO Technical Report Series 724.
10. Pandolf, K. B., Givoni, B., and Goldman, R. F. (1977). Predicting energy expenditure with loads while standing or walking very slowly. *Journal of Applied Physiology*, 43(4), 577–581. Summary and terrain factors: https://en.wikipedia.org/wiki/Pandolf_equation
11. Ainsworth, B. E., et al. *Compendium of Physical Activities*. https://pacompendium.com/
12. Rough survival times without food: https://www.medicinenet.com/how_long_does_it_take_to_die_if_you_dont_eat/article.htm. The fat store is derived from about 15% body fat at 7,700 kcal a kilogram.
13. Scholander, P. F., et al. (1958), and Hammel, H. T. (1959), on Australian Aboriginal men sleeping in the cold, reviewed in Leppäluoto, J., and Hassi, J.; and the overnight response of Arctic Indian men. https://pmc.ncbi.nlm.nih.gov/articles/PMC1359946, https://openpolar.no/Record/ftdtic:AD0261234/Details
14. Engineering ToolBox, "Wood species: moisture content and weight". https://www.engineeringtoolbox.com/weigt-wood-d_821.html
15. French Ministry of Culture, *Palafittes*: "Felling trees" with polished stone axes in antler sleeves. https://archeologie.culture.gouv.fr/palafittes/en/felling-trees
16. *Conservation Handbooks*, coppice species and growth. https://conservationhandbooks.com/?p=379
17. Fuelwood headloads in Ciskei, South Africa (1990). Southern Cross University. https://researchportal.scu.edu.au/esploro/outputs/doctoral/What-is-free-about-fuelwood-A/991012821125202368
18. Headloads in Uttarakhand, India, and household use in Malawi. https://krishi.icar.gov.in/jspui/handle/123456789/39131?mode=full, https://microdata.fao.org/index.php/catalog/1910/variable/V99
19. Characterization of conventional cooking stoves in south-eastern Nigeria. *CIGR Journal*. https://cigrjournal.org/index.php/Ejounral/article/view/3037
20. Sacramento Metropolitan Air Quality Management District, Rule 417 comments. https://www.airquality.org/ProgramCoordination/Documents/Rule417%20WrittenComments%20102606%20Item21.pdf
21. Iversen, J. (1956). Forest clearance in the Stone Age. *Scientific American*, 194; and Steensberg, A. (1979). *Draved*. Summary: https://bactra.org/reviews/natures-keepers/stone-axes.html
22. Miles, D. *The Tale of the Axe*, as quoted at https://www.greaterwrong.com/posts/bkjqfhKd8ZWHK9XqF/should-you-make-stone-tools/comment/TsYzcSL3oFfPtnqzJ. Unverified.
23. "Testing times: examining insights from experimental archaeology". *The Past*. https://the-past.com/feature/testing-times-examining-insights-from-experimental-archaeology
24. "African round hut". Wikipedia. https://en.wikipedia.org/wiki/African_round_hut
25. Mithen, S., et al. (2001). Plant use in the Mesolithic: evidence from Staosnaig, Isle of Colonsay, Scotland. *Journal of Archaeological Science*, 28(3), 223–234. Summarised in ScARF, Mesolithic activities: https://scarf.scot/?p=1817
26. Holst, D. (2010). Hazelnut economy of early Holocene hunter-gatherers: a case study from Mesolithic Duvensee, northern Germany. *Journal of Archaeological Science*, 37(11), 2871–2880. https://en.wikipedia.org/wiki/Duvensee_archaeological_sites
27. USDA FoodData Central: hazelnuts (FDC 2707502), 628 kcal per 100 g; raw perch and pike about 90 kcal per 100 g. https://fdc.nal.usda.gov/ (via https://getfoodfacts.com/food/hazelnuts-2707502)
28. Hazelnuts, kernel only, weighed with shells, 247 kcal per 100 g. https://www.caloriecounter.com.au/?p=617699
29. Ranta, E., and Lindström, K. (1998). Fish yields of 166 northern Finnish lakes, 0.2 to 43 kg a hectare a year. *Annales Zoologici Fennici*, 35. https://www.annzool.net/PDF/anzf35/anzf35-095p.pdf
30. Wild hazel in Arasbaran forest, Iran, about 395 kg a hectare: https://www.magiran.com/paper/865071/?lang=en; hazel varieties in Ukrainian trials, 126 to 448 kg a hectare: https://journal.udau.edu.ua/assets/files/88/agro/angl/17.pdf
31. Garden hazel bushes, 2 to 5 kg a bush, alternating heavy and light years; 1 kg of whole nuts gives about 350 g of kernels. Anecdotal: https://permies.com/mobile/t/40/27229/Hazelnuts-harvest-processing-propagation
32. Koster, J., et al. (2020). The life history of human foraging: cross-cultural and individual variation. *Science Advances*, 6(26), eaax9070.
33. Traditional hand harvesting of hazelnuts, 4.5 to 5.3 kg an hour: https://journals.tubitak.gov.tr/agriculture/vol40/iss3/1; manual collection from the ground, 6 to 8 kg an hour: https://fsantos.utad.pt/Bibliografia/04TarragPap0615.pdf
34. Perch biomass 16.1 to 44.2 kg a hectare over 20 years in a Finnish humic lake: https://jukuri.luke.fi/bitstreams/436ea40c-cadf-40f5-a5eb-b4d71634d13f/download; a whole fish community about 537 kg a hectare in a Polish reservoir: https://czasopisma.pan.pl/Content/89902
35. Sodus Bay creel survey: anglers after yellow perch caught 4.4 to 7.1 perch an hour. https://extapps.dec.ny.gov/docs/fish_marine_pdf/sbaycreel.pdf
36. Old and Young Drift: the area of the last glaciation is recognisable by its irregular relief and numerous lakes, with end moraines, kames, till plains and meltwater valleys. https://en.wikipedia.org/wiki/Old_and_Young_Drift
37. 39,712 topographic depressions mapped in Schleswig-Holstein, 63.88% of them 0.01 km² or less, mainly in young moraine landscapes. *E&G Quaternary Science Journal*, 65, 24 (2016). https://egqsj.copernicus.org/articles/65/24/2016/egqsj-65-24-2016.pdf
38. Ukleisee, a Weichselian kettle lake in Ostholstein, 17.0 m deep at most and 7.5 m on average. https://en.wikipedia.org/wiki/Ukleisee
39. Soule, R. G., and Goldman, R. F. (1972). Terrain coefficients for energy cost prediction. *Journal of Applied Physiology*, 32(5), 706–708. Reviewed in: Terrain factors for predicting walking and load carriage energy costs: review and refinement. https://jhp-ojs-tamucc.tdl.org/jhp/article/view/67
40. Tobler, W. (1993). *Three presentations on geographical analysis and modeling*. NCGIA Technical Report 93-1. Summarised in the movecost documentation: https://www.rdocumentation.org/packages/movecost/versions/3.0.0/topics/mc_cost_functions
41. Santee, W. R., Allison, W. F., Blanchard, L. A., and Small, M. G. (2001). A proposed model for load carriage on sloped terrain. *Aviation, Space, and Environmental Medicine*, 72(6), 562–566. Its correction is summarised at https://en.wikipedia.org/wiki/Pandolf_equation
42. Minetti, A. E., et al. (2002). Energy cost of walking and running at extreme uphill and downhill slopes. *Journal of Applied Physiology*, 93(3), 1039–1046.
43. Naismith's rule: an hour for every three miles, and an hour more for every 2,000 feet of ascent (1892). https://en.wikipedia.org/wiki/Naismith%27s_rule
44. Pedersen, S. A. S., Rasmussen, L. A., and Fredericia, J. (2015). *Geological map of Denmark 1:50,000, Sakskøbing 1411 I and 1412 II Syd*. GEUS Map Series 6. https://eng.geus.dk/media/13287/map6_p01-42.pdf
45. Möller, P. (2010). Melt-out till and ribbed moraine formation, a case study from south Sweden. *Sedimentary Geology*, 232(3–4), 161–180. https://doi.org/10.1016/j.sedgeo.2009.11.003
46. SideFX. *HeightField Erode 2.0*: terrain structure from interacting erosion, deposition and material layers at multiple scales. https://www.sidefx.com/docs/houdini/heightfields_cop/erosion.html
47. Cordonnier, G., et al. (2016). Large scale terrain generation from tectonic uplift and fluvial erosion. *Computer Graphics Forum*, 35(2), 165–175. https://onlinelibrary.wiley.com/doi/10.1111/cgf.12820
48. Klimadatastyrelsen. *Danmarks Højdemodel – Terræn (DHM/Terræn)*, nationwide bare-earth elevation data from airborne LiDAR. https://dataforsyningen.dk/data?filter=99%3Btag-103&view=gallery

Life 11 continuous-bank refinement: the 5 m lattice still supplies drainage and channel samples, but habitat area now comes from non-overlapping water polygons clipped against the shared bank surface. Sum doubled integer square-centimetre areas, then floor once to square metres. No fish-density, hydration or terrain calibration parameter changes accompany this geometric correction. The existing need for measured lake/river comparisons remains.

## Life 14: adult bodies and personality

The body rules approved in Life 14, kept in the [current specification](LIFE19_SPEC.md), use Mesolithic European adult means: women 154 cm and 52 kg; men 165 cm and 62 kg; within-sex spreads 6 cm and 6 kg (Formicola and Giannecchini 1999; Ruff 2018). Grip means are 24 kg and 38 kg, spread 6 kg, following forager-horticulturalist field magnitudes (Gurven et al. 2006; Apicella 2014). Within-sex height/weight, height/grip and weight/grip correlations are 0.55, 0.35 and 0.40. These are magnitude targets, not calibrated trajectories.

The ten Big Five correlations follow van der Linden et al. (2010), in O-C, O-E, O-A, O-N, C-E, C-A, C-N, E-A, E-N, A-N order: 0.20, 0.43, 0.21, -0.17, 0.29, 0.43, -0.43, 0.26, -0.36, -0.36. Trait effects on approach distance, bargaining share, stocks/satiation, dusk margin and novelty are directional estimates. Their strengths remain questions for later experiments. The carrying rule keeps average women's loads closer to men's than grip strength alone would, consistent with forager loads of roughly 15 to 25 kg or more (Lee 1979; Marlowe 2010). Full reference details are in the specification.

## Life 18: seasons and stores

The rules approved in Life 18, kept in the [current specification](LIFE19_SPEC.md), replace the all-year regrowth of berries and hazel above with crops that ripen in a season, are lost to animals and rot, and swing from year to year. The land's food is now day-anchored: a thicket's yearly crop is stated per 365 days, so at the default 90 days a year it grows 90/365 of it. Foragers and subsistence farmers lose a few per cent of body weight in their lean season and regain it at harvest [50]; Life 18 is checked against that pattern.

| Parameter | Value | Basis | Status |
| --- | --- | --- | --- |
| `berrySeason` | 330‰ to 450‰ of the year from the spring equinox, about 19 July to 31 August | Bilberry ripens in July and August in northern Europe [4] | Measured |
| `nutSeason` | 450‰ to 580‰, about 31 August to 20 October | Hazelnuts fall from late August to October [31] | Measured |
| `arrivalPerMille` | 330‰, the first day of the berry season | Founders arriving in spring would starve before any food grew | Decision |
| `berryThicketKcalPerYear` | 5,400 kcal (9 kg) a normal year | 200 kg a hectare over a thicket's 452 m²; wild bilberry gives 4 to 65 kg a hectare on forest average and up to 630 in an exceptional field [4] | Measured range, judged |
| `hazelThicketKcalPerYear` | 150,000 kcal (60 kg in shells) | Kept from Life 9.7: wild woodland hazel about 400 kg a hectare [30] | Measured |
| Year classes | Poor, normal or good with chances 250‰, 500‰, 250‰; berries 500‰, 1,000‰, 1,400‰ of normal; hazel 300‰, 1,000‰, 1,600‰ | Nut crops swing widely and in step over regions; hazel bears heavy and light years [31] | Estimate |
| `berryLossPerMille`, `nutLossPerMille` | 48 each natural day, half gone in 14 of them | Fallen hazelnuts removed by rodents with a median of about two weeks [49] | Estimate from a related species |
| `nutShelfLifeHours` | 8,760 real hours, one year of any length | Dry hazelnuts in their shells keep about a year; Mesolithic people roasted them | Estimate |
| `storeKcalPerDay` | 2,500 for the 60 kg reference body, scaled by weight | A day's food for the reference body, as in the eating rules above | Derived |
| `storeKcalPerHour` | 6,000 | Cracking and eating stored nuts at home; faster than picking because the walking and searching are done. Until 2026-12-24 whoever picked for the store paid for the cracking twice, at the bush and here | Estimate |

Sources added for Life 18:

49. Hazel seed fate. The task named a 2024 study of *Corylus mandshurica* seed fate in *Global Ecology and Conservation* (October 2024). **It could not be verified**: PubMed and the publisher could not be read from this session, and no paper with that species, journal and date was found. Candidates found instead: a study of habitat differences in scatter-hoarding reporting a mean removal time of about 14 days (14.24 ± 10.53 d pooled across species; PubMed 37234965, PMC10208085); a 2024 *Global Ecology and Conservation* paper on *Corylus heterophylla* (https://doi.org/10.1016/j.gecco.2024.e03073); and work in *ZooKeys* (2021) on *C. mandshurica* finding 15.83% of seeds eaten in place and 84.17% dispersed by rodents. The 14-day half-life stands as an estimate until the source is confirmed.
50. Jenike, M. R. (2001). Nutritional ecology: diet, physical activity and body size. In C. Panter-Brick, R. H. Layton and P. Rowley-Conwy (eds.), *Hunter-Gatherers: An Interdisciplinary Perspective* (pp. 205–238). Cambridge University Press.

## Life 19: generations

The rules approved in Life 19, kept in the [current specification](LIFE19_SPEC.md), add ages, growing bodies, nursing, pairing, births and deaths of illness, accident or age.

### Mortality by age

Deaths other than of hunger and thirst follow the Siler fit to the !Kung (Gurven and Kaplan 2007, Table 2 [51]): yearly hazard at age `t` is `a1·e^(−b1·t) + a2 + a3·e^(b3·t)` with a1 0.340, b1 0.913, a2 0.010, a3 3.31×10⁻⁴, b3 0.077. The specification as first drafted had b1 0.943; the paper's table gives 0.913, which is used. The fit gives 79% surviving the first year, 66% to 5, 59% to 15, 38% to 45 and 13% to 70, a life expectancy of 32 at birth, 38 more at 15 and 20 more at 45.

`deathPerMillionByAge[a]` is the fit's mean yearly hazard over age `a` to `a+1`, `H(a+1) − H(a)` with `H` the cumulative hazard, times a million and rounded. The daily rule (chance `entry / daysPerYear` per million each midnight) reproduces the fit within 0.04 of a percentage point at 90 days a year. The 111 entries, ages 0 to 110:

```
233292,99845,46309,24844,16251,12827,11478,10964,10787,10748,10767,10812,10871,10938,11012,11092,11180,11274,11376,11486,11605,11733,11872,12022,12184,12359,12547,12751,12972,13209,13466,13744,14043,14367,14717,15094,15502,15942,16418,16932,17487,18086,18733,19432,20187,21002,21883,22834,23861,24971,26169,27463,28861,30371,32001,33763,35665,37719,39937,42334,44922,47717,50736,53997,57518,61322,65429,69866,74658,79833,85423,91460,97980,105022,112628,120842,129715,139297,149646,160823,172896,185934,200016,215226,231652,249394,268555,289251,311603,335743,361817,389977,420391,453239,488717,527035,568419,613116,661391,713530,769842,830661,896348,967294,1043917,1126674,1216055,1312590,1416852,1529460,1651080
```

The fit counts all causes, hunger among them, so the valley's deaths are expected to exceed it.

### Children, nursing and births

| Parameter | Value | Basis | Status |
| --- | --- | --- | --- |
| `growthByAge` | Weight, height and grip per mille of the adult value at ages 0 to 18; weight 60‰ at birth, 300‰ at five, 490‰ at ten, full at 18 | About 3 kg at birth, 15 at five and 25 at ten for a 52 kg woman (Walker et al. 2006); strength grows late | Measured shape, judged |
| `metabolismByAge` | Energy per kg, 2,900‰ of the adult rate at birth, falling to 1,000‰ at 18 | An average child's day is about 600 kcal in the first year, 800 at one, 1,300 at five and 2,000 at twelve (FAO/WHO/UNU 2004) | Measured |
| `walkByAge`, `workByAge` | Walking from one, at an adult's pace by 15; work from three, full at 18 | Children's foraging returns are low and rise through the teens (Blurton Jones et al. 1989; Kaplan et al. 2000) | Judgement |
| `rangeByAge` | 300 m from the hearth at three to 3 km at 11, unlimited from 12 | Forager children forage near camp, further as they grow (Hawkes et al. 1995) | Judgement |
| `carryBelowPerMille` | Carried while below 450‰ of adult weight | A child walks on their own from about three | Judgement |
| `solidFoodMilliYears`, `weaningMilliYears` | Solid food from six months, weaned at three years | Weaning at about 2.5 to 3 years (Marlowe 2005; Konner 2005) | Measured |
| `feedKcal`, `milkMlPerThousandKcal` | 400 kcal a feed; 1,500 ml of water in 1,000 kcal of milk | Breast milk is about 0.67 kcal a ml | Measured |
| `amenorrheaMilliYears` | Two years after a birth | Births three to four years apart among foragers (Howell 1979; Konner and Worthman 1980) | Measured |
| `pairFromYears`, `lastBirthYears` | 15 and 45 | First marriage for forager women at about 17 to 19 (Marlowe 2004) | Measured |
| `fecundReserveKcal` | 56,000 kcal of reserve | Energy-dependent ovulation (Ellison 2001; Valeggia and Ellison 2009, direction) | Judgement |
| `fecundPerMillePerCycle` | 200‰ a cycle, a cycle a twelfth of a year | Fecundability about 0.2 a cycle (Wood 1994) | Measured |
| `pregnancyMilliYears`, `pregnancyKcalPerDay` | Nine months; 300 kcal a day, charged as 12 kcal an hour (288 a day) | About 80,000 kcal over a pregnancy (Butte and King 2005) | Measured |

Sources added for Life 19:

51. Gurven, M. and Kaplan, H. (2007). Longevity among hunter-gatherers: a cross-cultural examination. *Population and Development Review* 33(2): 321–365. Table 2, Siler parameter estimates.

## Step 19.1: judgement and family

No source gives these directly; all are judged.

| Setting | Value | Why |
| --- | --- | --- |
| Hunger starts to change judgement | below 60% of a full reserve | Well before starvation, after weeks of short food |
| Hunger overrides caution | at 30% of a full reserve | Close to death |
| Share of a year's food kept against a bad harvest | 25% on average, 0 to 75% by neuroticism | Nobody stores for a second full year |
| Days between visits to another camp | 10, by extraversion | Often enough to keep ties, rarely enough not to cost a living |
| Most food in one gift from a store | 3 days | Help, not a transfer of the store |
| Food kept back when asked | 10 days | A household feeds itself first |

## Step 19.2: densities of single plants and stones

Figures for the [approved spec](DELTA_SPEC_REAL_LAND.md) that replaces round sites with single trees, bushes, wood piles and stones. All are averages per hectare over mixed woodland on young moraine; soil, slope and wetness should move them up and down. "Now" spreads the 4 km valley's round sites over its 1,600 hectares.

| Figure | Now | Central | Range | Real world | Trust |
| --- | --- | --- | --- | --- | --- |
| Live trees thick enough for a hut log (about 14 cm or more), per hectare | 2.25 | **250**, about 6 m apart | 100 to 500 | Strictly protected lowland forest in Białowieża: 609 to 791 live trees a hectare of 5 cm or more, mean 693 [52]. Wood-pasture: about 8 a hectare in Romania, 16 to 28 in Spain, up to 200 in central Sweden, 368 and more in Estonia [53] | Measured for all trees; the share thick enough and the openness are estimates |
| Fallen wood a person can pick up, kg a hectare (dry) | About 120, with the wood in berry thickets | **4,000** | 2,000 to 9,000 | Downed wood under 10 cm thick: 7,300 in a mixed oak forest, 7,600 and 9,400 in two other mature broadleaf forests; all downed wood 4,700 to 54,000 [54] | Measured, then derived |
| New fallen wood of that kind, kg a hectare a year (dry) | Not compared | **600** | 300 to 1,100 | Fine woody litter averages 460, 770 and 1,110 in three temperate data sets [55] | Measured for fine litter; an estimate for firewood |
| Loose surface stones fit for an axe, per hectare | 3.75 | **20** | 2 to 200 | No direct count was found; see below | **Estimate** |
| Hazel bushes, per hectare | 20, in thickets | **20** | 5 to 150 | About 60 a hectare in a "rather dense" stand on a grazed Finnish island [59]; about 84 bearing shrubs a hectare assumed for wild hazel thickets [60]; 730 to 1,600 stools a hectare in English coppice, a planted ceiling [61] | Measured for stands; the average over all land is an estimate |
| Nuts per hazel bush, kcal a year | 3,750 | **3,750** | 2,000 to 11,000 | 970 nuts on a wild bush in Northern Ireland and 2,000 on a free-standing wild bush in the Rhineland [60], about 5,500 and 11,300 kcal at 0.9 g a kernel | Measured on single bushes, then derived |
| Berry clumps, per hectare | 6, in thickets | **6, each about 6 m across** | 5 to 50, smaller as they grow more numerous | Bilberry patches average 3.7 m², at most 74.6 m² [63]; bilberry covers 9.2% of the ground on Finnish forest plots [64] | Patch size and cover measured; the count is derived |
| Berries per clump, kcal a year | 450 (0.75 kg) | **450** | 50 to 1,800 | Bilberry yields 21.9 kg a hectare over a whole Finnish municipality, 27 to 65 on the best sites [4] | Measured by the hectare, then derived |

**In the engine.** The config counts per hectare of the whole valley, water included. About a third of the default valley is water, so `trees_per_hectare` is 170 to give about 250 on dry land. Each tree has 16 kg of fallen wood under it (about 4,000 kg a hectare) and gains 2 kg a year (about 500).

**Trees.** Białowieża is closed forest and counts stems from 5 cm, so it is a ceiling. Its size classes could not be read. If about half its stems are 14 cm or thicker, closed forest holds 300 to 350 log trees a hectare; gaps and wet ground bring the average to about 250. Both steps are estimates. At 250 a hectare an even grid is 6.3 m apart; scattered at random, the nearest neighbour is 3.2 m away on average. Use 300 to 350 for closed stands, up to 500 in young dense ones, and 20 to 100 for open ground.

**Fallen wood.** The oak forest's 7,300 kg includes rotten pieces, twigs and pieces buried in the litter. Leaving out twigs under 1 cm and pieces over 2.5 cm classed as rotten leaves about 4,400 kg (221 g of carbon a square metre, at half carbon); taking off buried pieces, an estimate, brings it to about 4,000. Logs thicker than 10 cm are extra and need an axe. The yearly figure is weaker: litter traps catch mostly thin twigs and miss whole fallen trees, two errors that pull opposite ways. The two figures agree if a stick lasts about seven years, which is plausible but not sourced. One fire burns about 4,400 kg a year ([above](#what-realistic-numbers-imply)), the yearly fall of about 7 hectares. Real woodland therefore has some 30 times the firewood now on the land, and scarcity should come from clearing the ground near a camp, not from the valley running short.

**Stones for axes.** What is documented is larger stones. Undisturbed pasture on Minnesota drumlins often carries more than 2,000 surface boulders a hectare of 30 cm or more [56]. Canada's soil survey puts stones 8 to 25 m apart on slightly stony ground and 1 to 8 m apart on moderately stony ground [57], counting stones from about 25 cm [58]: 16 to 156 a hectare, and 156 to 10,000. The estimate runs:

1. About 150 large stones a hectare, the border between those two classes.
2. About ten times as many cobbles of 10 to 25 cm, the size for an axe: 1,500. On one mapped field, stones of 8 inches outnumbered those of 10 inches by 462 to 138 [58], so numbers climb steeply as size falls. The factor of ten is an estimate.
3. About 10% of tough dark rock (gabbro, diabase, basalt): 150. In the Minnesota tills far from their source these are 5% and 12% of stones of 15 to 30 cm [56]. Greenstone was counted with gneiss and schist, so it cannot be added.
4. About a third sound and of a workable shape (estimate): 50.
5. About 40% showing through leaf litter and moss (estimate): **20**.

Every step could be out by a factor of two or three, so the result is an order of magnitude. Stone should be patchy: several hundred a hectare on stony crests, stream beds and shores, and almost none on peat and lake clay. Flint would add to it where the ice crossed chalk; no usable share was found.

**Hazel.** The working figures are plausible and the total stays at 75,000 kcal (30 kg in shells) a hectare a year. Twenty bushes a hectare is sparse: at the 17 m² crown of the largest shrub in one Slovak sample [62] they shade about 3% of the ground. Hazel is the main undergrowth in more than half of Lithuania's birch and aspen stands on very fertile soils [65], so good ground could hold several times more. A bush's 3,750 kcal is about 660 nuts, two thirds of the wild Irish bush. That suits a partly shaded bush but is too low for one in the open. A review of Scottish Mesolithic plant foods found no detailed yield data for unmanaged hazel woodland [66], so the confidence is medium at best.

**Berries.** The total stays at 2,700 kcal (4.5 kg) a hectare a year, at the low end of the 4 to 65 kg in [4]. Six clumps a hectare is plausible **only if each is a patch, not a bush**. Dividing 21.9 kg a hectare by 9.2% cover gives about 24 g a square metre of bilberry, so 0.75 kg needs about 31 m², a patch 6 m across. (The yield and the cover come from different studies, so this is rough.) Six such patches cover 1.9% of the ground. That is low for Finland but fits richer soils: other things equal, the Finnish model gives herb-rich sites 15 to 40% of the bilberry cover of ordinary mesic forest [64]. The same food as average patches of 3.7 m² would be about 50 a hectare at 54 kcal each. No yield by the hectare was found for wild raspberry; it fruits well in clearings and hardly at all under closed canopy [67], so berries belong in gaps and at edges.

Sources added for Step 19.2. All were opened and read, in full or in the part cited, unless marked:

52. Białowieża National Park, five permanent plots (15.44 ha), 1936 to 2012, Table 3. Structural and compositional dynamics of strictly protected woodland communities with silvicultural implications. *Annals of Forest Science* (2018). https://link.springer.com/article/10.1007/s13595-018-0767-x
53. Reviving wood-pastures for biodiversity and people: a case study from western Estonia. The Romanian, Spanish and Swedish figures are cited there from Hartel et al. (2013), Plieninger et al. (2003) and Jakobsson and Lindborg (2014). https://pmc.ncbi.nlm.nih.gov/articles/PMC4752564/
54. Currie, W. S., and Nadelhoffer, K. J. (2002). The imprint of land-use history: patterns of carbon and nitrogen in downed woody debris at the Harvard Forest. *Ecosystems* 5, 446–460. Tables 4 and 5, the second comparing other North American forests. https://harvardforest1.fas.harvard.edu/publications/pdfs/Currie_Ecosystems_2002.pdf
55. Jevon, F. V., et al. Patterns and controls of aboveground litter inputs to temperate forests. Manuscript submitted to *Biogeochemistry*, Table 3. https://par.nsf.gov/servlets/purl/10451104
56. Berthold, A. J. (2015). *Surface boulder concentrations of the Late Wisconsinan Rainy lobe, Minnesota, USA*. MSc thesis, University of Minnesota. Table 3: mafic stones 15 of 282 (Wadena) and 36 of 310 (Brainerd) in the 15 to 30 cm class. https://conservancy.umn.edu/items/051edaac-fd95-476f-8bb4-63bbdd3deadb
57. Canadian Soil Information Service. *Surface Stoniness Class*. https://sis.agr.gc.ca/cansis/nsdb/dss/v2/cmp/stoniness.html
58. TerraClear, a stone-clearing company. *How rocky is your field?* States the Canadian 25 cm threshold and gives one field's count by size, without its area. https://www.terraclear.com/rocky-field-rock-density/
59. Hæggström, C.-A. (2012). Hazel (*Corylus avellana*) pollards. *Memoranda Societatis pro Fauna et Flora Fennica* 88, 27–36: about 30 hazel trees on half a hectare, citing Eklund (1927). https://journal.fi/msff/article/download/7815/5991/19432
60. Holst, D. (2010), the full paper of source 26: Table 2 for nuts per bush; 135 bearing shrubs assumed on four thickets of 0.4 ha. https://www.academia.edu/803910/
61. Forestry Commission (1956). *Utilisation of Hazel Coppice*, Bulletin 27, Table 16: 294 to 650 hazel stools an acre. https://cdn.forestresearch.gov.uk/1956/04/fcbu027.pdf
62. Pajtík, J., et al. (2025). Shrub height and crown projection area are effective predictors in aboveground biomass models for multi-stemmed European hazel. *Forest Ecosystems* 13, 100316: crowns of 0.59 to 17.35 m² on 30 shrubs. https://doi.org/10.1016/j.fecs.2025.100316
63. Patsias, K., and Bruelheide, H. (2011). Is the degree of clonality of forest herbs dependent on gap age? *Ecology and Evolution* 1(3), 290–305. Spruce forest in the Harz. https://pmc.ncbi.nlm.nih.gov/articles/PMC3287309/
64. Miina, J., et al. (2021). Lessons learned from assessing the cover and yield of bilberry and lingonberry using the national forest inventories in Finland and Sweden. *Silva Fennica* 55(5), 10573. Tables 1 and 2. https://doi.org/10.14214/sf.10573
65. Šilingas, M., et al. Evaluation of undergrowth under the canopy of deciduous forests on very fertile soils in the Lithuanian hemiboreal forest. *Forests* (2022) 13(12), 2172. https://www.mdpi.com/1999-4907/13/12/2172
66. Bishop, R. R., et al. (2013). Seeds, fruits and nuts in the Scottish Mesolithic. *Proceedings of the Society of Antiquaries of Scotland* 143, p. 52. https://journals.socantscot.org/index.php/psas/article/download/9799/9766/9750
67. Review of models of food resources evaluation of the forests of central Russia. *Forest Science Issues* (2019) 2(2). https://jfsi.ru/en/2-2-2019-dulina_chumachenko/

## Step 19.3: daylight, sleep and choosing a camp

| Setting | Value | Source or reason | Kind |
| --- | --- | --- | --- |
| Day length | 56° north: about 17½ hours at midsummer, 7 at midwinter | Solar geometry | Computed |
| Sleep pressure, grown-ups | closes all but 1/e of the gap in 18.2 hours awake, drains to 1/e in 4.2 asleep | Two-process model [1] | Sourced |
| Pressure at which people drop off and wake | 0.67 and 0.17 of full, moved 0.10 either way by the body clock | Two-process model [1]; the clock's reach is 0.12 there | Sourced, reach adjusted |
| Build-up in the young | 4 hours at birth, 11.5 at ten | Faster before puberty [2]; set so that babies sleep 13 to 16 hours and ten-year-olds about 10 | Fitted |
| Middle of the biological night | 02:00, moved by age from an hour early to 45 minutes late | Set so that grown-ups sleep within hunter-gatherers' hours [3] | Fitted |
| Biological night in winter | grows by half of what the real night does | Melatonin lasts longer in winter under natural light [4] | Direction sourced, size judged |
| Days ahead people look when choosing a home | 61 natural days | A sixth of any year; 15 days in a 90-day one | Judged |
| Leisure that company can fill | 4 hours a day | | Judged |
| Living with one's partner | worth 8 hours a day; half that for the hope of finding one | Couples should hardly ever live apart | Judged |
| Packing and waiting for the others | 3 hours | | Judged |

1. https://pmc.ncbi.nlm.nih.gov/articles/PMC4780325
2. https://pmc.ncbi.nlm.nih.gov/articles/PMC2980811
3. Yetish et al. (2015), three hunter-gatherer societies: 5.7 to 7.1 hours asleep within 6.9 to 8.5 in bed, from about 3.3 hours after sunset, an hour more in winter. https://pubmed.ncbi.nlm.nih.gov/26480842/
4. https://www.colorado.edu/today/2017/02/01/cant-get-sleep-wilderness-weekend-can-help

The judged values are in minutes a day so that they can be set against time spent getting food. None depends on how many people a camp has.

## Step 19.4: cooking, dried fish, leaf beds and tidying

Approved in [the specification](DELTA_SPEC_COOKING_DRYING_BEDS_AND_ORDER.md). Few of these have a measured source, so most are estimates to look at again. The food value of fish stays at 600 kcal a kg and now stands for cooked fish.

| Setting | Value | Reason | Quality |
|---|---|---|---|
| `cook_minutes`, `cook_hand_kg`, `cook_spit_kg` | 30 minutes; 1 kg by hand, 5 kg on a spit | A whole fish of a few hundred grams over embers | Estimate |
| `spit_wood`, `spit_build_minutes` | 3 kg, 3 minutes (was 20, then 10; see [true times of handwork](#true-times-of-handwork-2026-12-26)) | Two forked sticks pushed in and a crossbar | Estimate |
| `rack_wood`, `rack_build_minutes`, `rack_kg` | 15 kg, 25 minutes (was 2 hours, then 1; see [true times of handwork](#true-times-of-handwork-2026-12-26)), holds 20 kg fresh | A row of sticks on two trestles | Estimate |
| `hang_kg_per_hour` | 20 kg (was 10) | Gutting, splitting and hanging, 3 minutes for a fish of a kilogram | Estimate |
| `dry_days_warm`, `dry_days_cold`, `dry_days_fire` | 3, 10 and 1 days | Small fish dry in 2 to 3 days and large in 4 to 5 in hot dry weather, over 7 in wet [68]. The cold half and the smoke of a fire are estimates | Measured in Africa, then estimate |
| `dried_weight_per_mille` | 250‰ | About 80% of the water goes in stockfish [69] | Tertiary source |
| `dried_fish_shelf_life_per_mille` | Half a year | Nearly six months [68] | Measured |
| `cooked_fish_shelf_life_hours` | 48 | Between fresh and dried | Estimate |
| `floor_wood`, `floor_build_minutes` | 15 kg, 20 minutes (was 1 hour) | A platform of sticks about a metre across | Estimate |
| `ground_loss_per_mille`, `floor_loss_per_mille` | 5‰ and 1‰ each natural day | Damp and mice | Estimate |
| `leaf_kg_per_year`, `leaf_season` | 5 kg within reach of the ground on one tree; on the tree or freshly fallen from 100‰ to 720‰ of the year, about 25 April to 8 December, then rotting away until spring | Only low branches can be reached. The dates are those the viewer draws | Estimate |
| `leaf_load`, `leaf_kg_per_hour`, `leaf_lay_kg_per_hour` | 5 kg in the arms; gathers 60 and lays 300 kg an hour (gathering was 120; see [true times of handwork](#true-times-of-handwork-2026-12-26)) | See the audit of task times | Estimate |
| `bed_leaves`, `bed_kg_days` | 10 kg, crushed in 30 days | About 5 cm of pressed leaves under a sleeper | Estimate |
| `bare_ground_kcal_per_hour` | 10 | Heat flow into soil from a lying body, with and without 5 cm of pressed leaves | Derived |
| `stack_kg_per_hour` | 900 (was 60) | See the audit of task times | Estimate |
| `damp_loss_per_mille` | 50‰ a day of wood left lying in camp | Damp, trodden and scattered sticks | Estimate |
| `mess_kg`, `mess_rule` | Most people clear 25 kg of loose sticks, about one load; very careful people nearly any, careless people about 50 kg | Conscientiousness includes orderliness | Estimate |
| `night_fire_rule` | A worried or careful person (one standard deviation) lays 25% more than the night burns, at most 75% | Same trait effects as elsewhere | Estimate |

Sources added for step 19.4:

68. FAO. Fermented fish in Africa: drying. http://www.fao.org/4/t0685e/T0685E06.htm
69. Stockfish, a tertiary source. https://en.wikipedia.org/wiki/Stockfish

## Step 19.5: hares, traps and hides

| Setting | Value | Reason | Quality |
|---|---|---|---|
| `hares_per_km2` | 25 | Chosen by the owner for a valley without foxes. The pages with sourced densities could not be opened to check their numbers, so none is quoted here | Owner's choice |
| `hare_grams` | 3.3 kg | Mountain hares weigh 2 to 5.3 kg [70] | Tertiary source |
| `hare_kcal`, `hare_kcal_per_kg` | 2,000 kcal a hare, 1,300 a kg | 129 kcal in 100 g of raw hare [71]; about half the animal is meat | Measured, then estimate |
| `hare_young_per_year`, `hare_grown_days`, `hare_life_days` | 5 for each female in 365 days, grown in 180 days, at most 5 years | Real days. They live by the year, so a year of any length brings a real year's young | Estimate |
| `hare_range_hectares` | 20 ha | Good land without foxes | Estimate |
| Young hares moving on | They look one run further on about once a week and move where there is more room | Without it, land emptied by traps never filled again | Estimate |
| `trap_wood`, `trap_build_minutes`, `trap_reset_minutes`, `trap_stands_days` | 15 kg, 6 minutes, 2 minutes, 30 days (work was 30 and 5; see [true times of handwork](#true-times-of-handwork-2026-12-26)) | A bundle that kills a hare, on three sticks | Estimate |
| `trap_catch_per_mille` | 3% of the hares that come along the run trip the trap | A hare notices a new thing on its path | Estimate |
| `trap_kill_per_mille`, `trap_idea_per_million` | 75% killed at once; 150 in a million have the idea when they find a run (was 2%; see [how rarely things are found](#how-rarely-things-are-found-2026-12-26)) | | Estimate |
| `hare_keeps_warm_hours`, `hare_keeps_cold_hours` | 1 day and 4 days | Raw meat | Estimate |
| `skin_hare_minutes`, `scrape_minutes`, `skin_dry_days`, `soften_minutes` | 8 minutes, 20 minutes, 2 days, 1 hour (the first two were 15 and 30; see [true times of handwork](#true-times-of-handwork-2026-12-26)) | A small, thin skin. Skinning uses as many minutes of a flake's edge (step 19.6) | Estimate |
| `skin_keeps_warm_hours`, `skin_keeps_cold_hours` | 2 days and 8 days | A fresh skin that nobody scraped | Estimate |
| `bed_skins` | 10 soft skins do the work of a leaf bed | | Estimate |

Pattern check, reported and never tuned to: 0.25 to 0.39 hares caught per 100 trap nights over ten years, and about 1.9 in the first 120 days of seed 3, while hares are still many. British fox snares caught 0.85 hares per 100 snare nights by chance [72].

Sources added for step 19.5:

70. Mountain hare, a tertiary source. https://en.wikipedia.org/wiki/Mountain_hare
71. Norwegian food table: hare, raw. http://www.matvaretabellen.no/en/hare-raw/
72. Defra and GWCT snare studies compared. https://www.gwct.org.uk/media/199147/defra_and_gwct_snare_studies_compared_by_results_1.pdf

## Audit of task times, 2026-12-22

The owner saw someone pick up sticks for 20 minutes and asked for every task to be checked. The largest fault was `wood_per_hour`. The headload figures behind it [17] include the walk out and back, and the engine charges that walk separately, so it was counted twice. Nothing here was tuned to improve survival.

What a stick is: 80 cm long and 5 cm thick, a kilogram of dry wood. The viewer draws exactly one for each kilogram. A tree has up to 16 under it.

What someone carries without a container: an armful of 12 sticks (`wood_armful`), more for the strong and less for children. The 30 kg of `wood_load` is a headload tied into a bundle, which now takes a strap of cord. It remains the limit for everything together.

| Task | What someone does | Before | Now | Realistic, and why | Quality |
|---|---|---|---|---|---|
| Gather sticks | Pick up 12 sticks lying a metre apart | 48 minutes | 1 to 2 minutes | 6 seconds a stick, bending and stepping to the next. The owner's own figure is ten in about a minute | Estimate |
| Gather a stone | Pick up one stone | 1 minute | 1 minute | A few seconds; the clock's shortest step is a minute | Clock limit |
| Tidy | Stack 35 loose sticks | 35 minutes | 3 minutes | 4 seconds a stick, eight at a time to a stack a few steps away | Estimate |
| Pick leaves | Strip 5 kg from shoots within reach | 15 minutes | 3 minutes | 2 kg a minute with both hands. Growers cutting leafy branches for fodder need 0.75 to 2 hours for about 23 kg with sorting and transport [73], a slower and more careful job | Estimate |
| Lay leaves | Spread 5 kg on a bed | 5 minutes | 1 minute | Drop it and spread it | Estimate |
| Spit | Push in two forked sticks, lay a third across | 20 minutes | 10 minutes | Includes finding and trimming the forks | Estimate |
| Drying rack | Two trestles and a row of sticks, 15 pieces | 2 hours | 1 hour | 4 minutes a piece with its tie | Estimate |
| Store floor | 15 sticks side by side on two bearers | 1 hour | 20 minutes | A minute or so a stick; its ties are cut and peeled first | Estimate |
| Hang fish | Gut, split and hang 1 kg of fish | 6 minutes | 3 minutes | Practised hands | Estimate |
| Cook | A batch over the fire | 30 minutes | 30 minutes | Set by the fire, not by the cook | Estimate |
| Drink | Half a litre | 50 seconds | 50 seconds | Swallows of cupped water | Estimate |
| Cut a log | Fell and trim a 14 cm pole | 30 minutes | 30 minutes | Experiments with stone axes [15] | Measured, then derived |
| Make an axe | Flaked, tranchet or ground | 1, 2 or 50 hours | Same | See the axe section | Measured, roughly |
| Berries, nuts, fish | 2 kg of berries, 1.4 kg of nuts or 1 kg of fish an hour at best | Same | Same | See the food section | Measured, then derived |
| Eat from the store | Crack and eat nuts, 6,000 kcal an hour | Same | Same | See `storeKcalPerHour` | Estimate |

The audit left two faults standing: people carried up to 30 kg of berries, nuts or fish with nothing to put it in, and no building needed a tie. Both are gone since step 19.6, below.

73. Harvesting tree leaves as fodder, SARE project FNE22-013. https://projects.sare.org/project-reports/fne22-013/

## Step 19.6: cord, flakes and something to carry in, 2026-12-22

[Specification](DELTA_SPEC_CORD_FLAKES_AND_CARRYING.md), approved by the owner. These are first values, most of them estimates. None was changed to improve survival.

| Setting | Default | Basis | Quality |
|---|---|---|---|
| `flake_minutes`, `flakes_per_stone` | 1 minute; 8 | A blow or two each; a hand-sized stone gives several useful flakes | Estimate |
| `flake_cut_minutes` | 60 | An edge of flint is soon dull on bark and stems | Estimate |
| `strip_cm_per_minute` | 200 | Cut across, get the fingers under it and pull | Estimate |
| `bark_cm_per_tree` | 2,000 | About ten strips of 2 m, a third of the way round the trunk, once. Trees peeled three quarters of the way round lived two years; three in four of those peeled all the way round died [79] | Estimate, checked against tropical trees |
| `bark_regrowth_years` | 60 | Until then the scar stays and the tree gives no more bark. Beech closes 0.6 to 1 cm of a wound a year, and a wound 10 cm wide takes 10 to 15 years [78]; a third of the way round is about 50 cm, so 50 to 80 years. In five of twelve tropical species wounds closed by less than 1 cm a year too [79] | Measured, then derived |
| `bark_season` | 96 to 438 per mille of the year | Lime is peeled in May, when the sap rises [76]; the end is an estimate | Partly sourced |
| `nettle_season` | 330 to 1,000 per mille | Tall enough from early summer; dry stalks can be used until the next leaves | Estimate |
| `nettle_minutes`, `nettle_cord_cm` | 4 minutes; 16 cm of cord a stem | One maker's own figures: about 4 minutes and 1 g of fibre a stem [74] | One source |
| `nettles_per_bush` | 40 | Nettles like the rich, open ground berries grow on | Estimate |
| `cord_cm_per_hour` | 300 | About ten feet an hour by hand [77], more with skill | One source |
| `strip_days`, `strap_days`, `tray_days` | 20, 90, 60 | Strips dry out; cord and bark wear through | Estimate |
| `floor_ties_cm`, `rack_ties_cm` | 4 and 12 m of strip | About a metre for each joint | Estimate |
| `axe_cord_cm`, `tray_cord_cm`, `strap_cord_cm` | 2, 1 and 4 m of cord | Binding a head, four corners, twice round a bundle and over the shoulders | Estimate |
| `tray_bark_cm` | 4 m of strip | One sheet of bark | Estimate |
| `hands_food_kg`, `tray_kg` | 2 kg; 8 kg | Two cupped hands and the crook of an arm; a tray 42 by 28 by 10 cm heaped | Estimate |
| `tray_build_minutes`, `strap_build_minutes` | 15 and 10 (were 30 each; see [true times of handwork](#true-times-of-handwork-2026-12-26)) | | Estimate |
| `bucket_bark_cm`, `bucket_cord_cm` | 4 m of birch bark; 1 m of cord | A sheet of 40 by 40 cm in one piece, off a birch and only while bark peels; ties at four corners and something to hold it by | Estimate; [Kephart](https://bookdome.com/outdoors/Camping-Woodcraft/Bark-Utensils.html) folds one of a single sheet without seams |
| `bucket_ml` | 4,000 | That sheet with its sides turned up is 20 by 20 by 10 cm inside | Reckoned |
| `bucket_build_minutes`, `bucket_days` | 60; 60 | Warmed over the fire, folded and tied; bark cracks at its folds | Estimates: neither was found |
| Hours of frost until the water is ice | 24 with no fire by it | A fire or a thaw melts it | Estimate |

What this makes of a job, with bark in season:

| Job | Getting the ties | The work itself |
|---|---|---|
| Store floor | 1 minute for a flake, 2 minutes of peeling | 20 minutes |
| Drying rack | 6 minutes of peeling | 1 hour |
| One-person shelter | 3 minutes of peeling | 48 minutes, besides picking up its poles and leaves |
| Axe | 1 minute of peeling, 40 minutes of twisting | See the axe section |
| Strap | 2 minutes of peeling, 80 minutes of twisting | 30 minutes |

Without bark, from autumn until spring, the ties come from nettles: 25 stems and 100 minutes for a floor, and with the twisting about 9 hours for a rack. Walks to the tree or the nettles come on top.

People make a tray or a strap only when it saves them more walking over its life than it takes to make. Someone short of ties, a flake or cord makes them, or gets them from a campmate as they do an axe.

Simplified: the weight of strips, cord and flakes is left out; what someone asks for an axe does not yet count the time spent on its cord; the scar of a peeled tree keeps its full width until it closes, where a real one narrows year by year.

What it did to 40 people over 900 days (ten 90-day years), as alive / born / died, with deaths by hunger in brackets:

| Valley | Before the audit | Corrected times and loads | With cord, flakes and trays |
|---|---|---|---|
| Default (20260813) | 13 / 44 / 71 (44) | 6 / 46 / 80 (54) | 14 / 47 / 73 (41) |
| Seed 1 | 12 / 53 / 81 (53) | 63 / 50 / 27 (9) | 27 / 39 / 52 (34) |
| Seed 2 | 18 / 45 / 67 (41) | 40 / 44 / 44 (25) | 33 / 35 / 42 (25) |
| Seed 3 | 62 / 51 / 29 (0) | 64 / 55 / 31 (0) | 50 / 49 / 39 (9) |
| Seed 4 | 4 / 42 / 78 (53) | 9 / 44 / 75 (55) | 6 / 27 / 61 (47) |
| All five | 109 / 235 / 326 (191) | 182 / 239 / 257 (143) | 130 / 197 / 267 (156) |

Cord and small loads of food cost lives and births, which is what real work would do; one run a valley is too few to say how much. Nothing was tuned in answer.

Two side effects of sticks that take seconds: wood is worth about 2 kcal of work a kilogram instead of 75, so hardly anyone pays food for it, and sharing a fire saves less, so eight people alone in the valley may choose to live apart. With 40 people as many camps form as before.

With step 19.5 joined to it (hares, traps, and hares skinned with a flake), 900 days again, one run each:

| Valley | Hares without cord (19.5) | Hares with cord and flakes |
|---|---|---|
| Default (20260813) | 7 / 36 / 69 (45) | 17 / 42 / 65 (39) |
| Seed 1 | 25 / 51 / 66 (42) | 31 / 40 / 49 (34) |
| Seed 2 | 21 / 39 / 58 (36) | 25 / 36 / 51 (33) |
| Seed 3 | 61 / 53 / 32 (2) | 52 / 53 / 41 (11) |
| Seed 4 | 11 / 39 / 68 (50) | 8 / 29 / 61 (49) |
| All five | 125 / 218 / 293 (175) | 133 / 200 / 267 (166) |

In the joined valley 0.23 to 0.41 hares are caught per 100 trap nights, hares fall to between 104 and 290, and they are 1.4 to 2.9% of winter food.

With step 19.7 on top (fish one by one and each of its own size, fruit off the bush as it is picked, bark that stays off), people alive after 900 days, one run each. The last three columns are trials with other rules, made before fish had sizes: every fish 1 kg, every fish 100 g, and fish of 1 kg with bark that is back each year.

| Valley | Before | Step 19.7 | All fish 1 kg | All fish 100 g | 1 kg, bark back each year |
|---|---|---|---|---|---|
| Default (20260813) | 17 | 13 | 3 | 11 | 8 |
| Seed 1 | 31 | 18 | 13 | 37 | 15 |
| Seed 2 | 25 | 29 | 30 |  |  |
| Seed 3 | 52 | 47 | 53 |  |  |
| Seed 4 | 8 | 6 | 10 |  |  |
| Seed 5 | 42 | 28 | 39 | 46 | 28 |
| Seed 6 | 19 | 13 | 1 | 17 | 20 |
| Seed 7 | 4 | 2 | 2 | 4 | 3 |
| Seed 8 | 29 | 19 | 18 | 19 | 3 |
| Seed 9 | 13 | 17 | 12 |  |  |
| Seed 10 | 14 | 12 | 5 |  |  |
| Seed 11 | 7 | 0 | 7 |  |  |
| All twelve | 261 | 204 | 193 | | |
| The six tried in every way | 142 | 93 | 76 | 134 | 77 |

Fewer people live through the famines at the end: fewer in ten valleys than before, more in two. Mixed sizes hardly help: against fish of 1 kg there are more people in six valleys, fewer in five, and the difference of 11 is no more than chance. Fish that come one at a time do it, not the bark. The food gathered per person and day is as good as before for eight years (2,389 before and 2,421 kcal now in years 5 and 6, 2,252 and 2,303 in years 7 and 8) and 3% lower in years 9 and 10. But when lakes are fished down and nuts fail, a catch is now luck, and a hungry person can have too many bad days in a row; before, every hour brought its exact share.

Small fish were expected to even out that luck, and they do not. Someone who can expect 1 kg in a day goes home with nothing on 2% of days, against 37% when every fish weighs 1 kg. But over a third of the catch by weight is in the one fish in twenty that is heavier than 800 g, so on most days there is less than the average and now and then much more: they get less than half of what they could expect on 37% of days either way (20,000 days drawn by lot for each). With fish of 100 g it is 3%. That sharing a big fish would help is likely, and not tested.

The six valleys were picked mostly because they had lost people, so trust the comparison between columns more than its size. Nothing was tuned in answer.

Ties do not run short. Over ten years in the twelve valleys people peeled 36,322 m of bark, against 33,436 m before, and used 54,600 m of ties, against 52,849 m (from 17% less to 17% more in a single valley). At the end 226 to 329 of about 313,000 to 344,000 broad-leaved trees in a valley stood peeled.

74. Sally Pointer, a maker of prehistoric textiles. https://sallypointer.blogspot.com/2021
75. Cordage and basketry at La Draga, about 5300 BC: lime bast and nettle were both twisted into cord. https://ddd.uab.cat/pub/artpub/2023/7df72699be6e/1-s2.0-S2352409X23002675-main.pdf
76. Review of Pointer and Harward on harvesting lime bast, EXARC Journal (2026). https://www.exarc.net/sites/default/files/2026-08/Book%20Review_%20Lime%20Bast%20Harvest%2C%20Preparation%20%26%20Use%20by%20Sally%20Pointer%20and%20Chiz%20Harward%20_%20The%20EXARC%20Journal.pdf
77. Making cordage by hand. https://primitiveways.com/cordage.html
78. T. Jelonek and others, wounds of bark-stripped beech, Forests 13 (2022) 1531; the closing rate is cited from an earlier study. https://www.mdpi.com/1999-4907/13/10/1531/html
79. C. Delvaux and others, 925 debarked trees in Benin followed for two years, Biological Conservation 143 (2010) 2664 to 2671. https://www.africamuseum.be/publication_docs/Delvaux%20et%20al%202010_Biological%20Conservation.pdf
80. Fish survey of four lakes at Forsmark, August 2003, SKB report P-04-06, appendix 1. https://skb.se/publikation/21400/P-04-06webb.pdf
81. I. B. Enghoff, fishing at the inland Ertebølle settlement of Ringkloster, Journal of Danish Archaeology 12, 99 to 106. https://tidsskrift.dk/jda/article/download/127778/174029/269959
82. Lengths and weights of perch, pike and roach, FishBase. https://www.fishbase.se/summary/Perca-fluviatilis.html , https://www.fishbase.se/summary/Esox-lucius.html , https://www.fishbase.se/summary/Rutilus-rutilus.html
83. Smith, Davey and Cox 2014, *Flood Hazard*, WRL Technical Report 2014/07, Table 4-1, after Cox, Shand and Blacka 2010. https://knowledge.aidr.org.au/media/2334/wrl-flood-hazard-techinical-report-september-2014.pdf
84. US Army Engineer School, EN 5621, Table 1-3: fording depths. https://armyengineer.tpub.com/EN5621/EN56210017.htm
85. An in-depth look at shallow-water walking (2025), read as a summary only. https://pmc.ncbi.nlm.nih.gov/articles/PMC12698785/
86. Lee et al. 2019, older people walking in 10 to 50 cm of water, as cited in later flood studies, read as a summary only. https://iwaponline.com/jh/article/22/5/1078/75432/Agent-based-modelling-of-pedestrian-responses
87. The energy costs of wading in water (2014), read as a summary only. https://www.ncbi.nlm.nih.gov/pmc/articles/PMC4154292/
88. Pohl and McNaughton 2003, Table 1. https://www.ewacmedical.com/wp-content/uploads/2017/08/Pohl-2003-The-physiological-responses-to-running-and-walking-in-water-at-different-dephts-1.pdf

## Step 19.8: one stock for each household, 2026-12-22

[Specification](DELTA_SPEC_HOUSEHOLD_STOCK.md). No new number: a household's winter target is the sum of what its grown-ups each want, and its firewood target the most any of them wants. A family is a couple at one hearth and their children. Measured with `cargo run --release -p valley-cli --example households -- <seed> 90`, before → after, on day 90:

| Valley | Food stored a family, kcal | Firewood a family, kg | Floors a family | Racks a family | Hours gathering nuts | Hours fishing to dry | Food spoiled, kcal |
|---|---|---|---|---|---|---|---|
| Default (20260813) | 82,051 → 89,588 | 37 → 21 | 1.85 → 1.00 | 1.77 → 1.07 | 7,150 → 7,243 | 13,026 → 13,649 | 1,363,901 → 1,693,442 |
| Seed 1 | 91,692 → 96,429 | 37 → 22 | 1.67 → 0.82 | 1.92 → 1.00 | 7,103 → 7,408 | 15,494 → 14,674 | 1,699,970 → 1,540,173 |
| Seed 3 | 138,447 → 135,096 | 34 → 19 | 1.93 → 1.00 | 1.27 → 0.85 | 7,132 → 7,688 | 9,978 → 8,720 | 1,122,046 → 1,326,641 |

Families keep half the floors, racks and firewood they did. The food and the hours spent storing it stay about the same, because two people still eat for two. Each had planned only for themselves; it was the children who were counted twice. All were alive after 90 days but for one who died of illness in seed 3, before and after.

Ten 90-day years, one run each, as alive / born / died, with deaths by hunger in brackets:

| Valley | A stock each | One a household |
|---|---|---|
| Default (20260813) | 17 / 42 / 65 (39) | 15 / 44 / 69 (42) |
| Seed 1 | 31 / 40 / 49 (34) | 11 / 36 / 65 (47) |
| Seed 2 | 25 / 36 / 51 (33) | 22 / 39 / 57 (37) |
| Seed 3 | 52 / 53 / 41 (11) | 57 / 51 / 34 (5) |
| Seed 4 | 8 / 29 / 61 (49) | 12 / 32 / 60 (45) |
| All five | 133 / 200 / 267 (166) | 117 / 202 / 285 (176) |

The difference is nearly all in seed 1. One run a valley is too few to tell chance from a real cost, and there may be one: families no longer put by for their children twice, which was an accidental reserve. Nothing was tuned in answer.

## Step 19.9: a store that people build bigger, 2026-12-22

[Specification](DELTA_SPEC_STORE_TIERS.md).

| Value | Setting | Why | Kind |
|---|---|---|---|
| `nut_kg_per_m3` | 450 | Hazelnuts in the shell: 410 to 491 in one study, 305 to 383 in another [89] | Measured, upper study |
| `dried_kg_per_m3` | 300 | Pressed dried cod is given as about 600 [90], a lead not checked at its source; loose split pieces lie more open | Estimate |
| `heap_litres` | 25, about 11 kg of nuts | A cone 72 cm across. Pinyon nuts lie at 27 to 28° [91]; none found for hazelnuts | Estimate |
| `floor_litres` | 100, about 45 kg | The same nuts heaped on the floor of 0.9 by 1.3 m | Estimate |
| `crib_litres` | 250, about 112 kg | That floor with walls about 20 cm high | Estimate |
| `crib_wood`, `crib_build_minutes`, `crib_ties_cm` | 25 kg, 40 minutes and 8 m of strip on top of the floor | Sticks laid on each other round the edge between stakes, as log pens and corn cribs are [92] | Estimate |
| `SKILL_RULES`, floor and crib | An idea 20 in a thousand nights of need, times openness | Nobody can measure it | Estimate |

A heap loses 5‰ each natural day. A floor and a crib lose 1‰, as the floor did; a crib is open and mice climb it, so it is not better. No source was found for an open stick-walled store of nuts as such. Since 2026-12-24 what does not fit lies on the ground beside it and loses 5‰ too. The measurements below are from before that.

Measured with `cargo run --release -p valley-cli --example households -- <seed> 90`, before → after, on day 90:

| Valley | Food stored a family, kcal | Floors / cribs a family | Hours gathering nuts | Hours fishing to dry | Food spoiled, kcal | Alive |
|---|---|---|---|---|---|---|
| Default (20260813) | 89,588 → 84,054 | 1.00 / 0 → 0.21 / 0.79 | 7,243 → 4,968 | 13,649 → 16,394 | 1,693,442 → 1,115,531 | 41 of 41 → 41 of 41 |
| Seed 1 | 96,429 → 85,768 | 0.82 / 0 → 0.45 / 0.55 | 7,408 → 3,707 | 14,674 → 18,892 | 1,540,173 → 1,240,346 | 40 of 40 → 43 of 44 |
| Seed 3 | 135,096 → 84,795 | 1.00 / 0 → 0.08 / 0.83 | 7,688 → 5,515 | 8,720 → 14,749 | 1,326,641 → 1,748,469 | 39 of 40 → 41 of 42 |

By day 90, 34 to 39 of about 40 grown-ups know floors and 28 to 32 know cribs. People gather fewer nuts, because there is not always room for them, and fish more instead.

Ten 90-day years, one run each, as alive / born / died, with deaths by hunger in brackets:

| Valley | A store without a size | A store that is built bigger |
|---|---|---|
| Default (20260813) | 15 / 44 / 69 (42) | 9 / 40 / 71 (48) |
| Seed 1 | 11 / 36 / 65 (47) | 25 / 41 / 56 (35) |
| Seed 2 | 22 / 39 / 57 (37) | 20 / 36 / 56 (38) |
| Seed 3 | 57 / 51 / 34 (5) | 50 / 48 / 38 (8) |
| Seed 4 | 12 / 32 / 60 (45) | 8 / 32 / 64 (49) |
| All five | 117 / 202 / 285 (176) | 112 / 197 / 285 (178) |

Four of the five valleys end with fewer people and one with more; one run each is too few to tell a small cost from chance. Nothing was tuned in answer.

The first 90 days take 8 to 18% longer on the clock. A wake-up costs no more than before, but there are 16 to 37% more of them, as people fish side by side more and whoever wakes wakes those beside them.

89. Physical properties of hazelnuts: https://distantreader.org/stacks/journals/ijfs/ijfs-1666.pdf and https://www.degruyterbrill.com/document/doi/10.1515/ijfe-2012-0162/pdf
90. FAO, stowage rates of fish products. https://www.fao.org/4/x5898e/x5898e01.htm
91. Physical properties of pinyon nuts, table 1. https://pmc.ncbi.nlm.nih.gov/articles/PMC6400730/table/Tab1
92. National Park Service, Preservation Brief 26: log buildings. https://www.nps.gov/orgs/1739/upload/preservation-brief-26-log-buildings.pdf; corn cribs: https://en.wikipedia.org/wiki/Corn_crib

## Step 19.10: discoveries, 2026-12-22

From birth people do what a bare body can: gather and crack nuts, pick berries, catch fish by hand, eat raw, heap up leaves to sleep on. Fire is assumed, with roasting on a stick in the hand. What the other 15 skills take to find and to pass on is not in any source as a number: archaeology shows what was made, not how often somebody thought of it. The rates below are therefore judgements, set once by how plain each thing is and not adjusted to what the runs showed.

**The chance that something occurs to someone** is the skill's ease, times how open the person is, times how much of the situation there was. The situation is a real one: an hour of fishing by hand, a night in the open, a load of sticks, food of theirs that went bad. **The chance to pick it up** is for one hour beside someone who is doing it, or one hour awake by the same fire as someone who can.

| Skill | Idea, per million | From | Seen, per mille an hour | Shown, per mille an hour |
|---|---|---|---|---|
| Fishing spear | 20,000 | An hour of fishing by hand | 300 | 200 |
| Cooking spit | 50,000 | An hour of roasting on a stick in the hand | 600 | 400 |
| Stone flakes | 2,000 | Each outcrop passed; each day's nuts cracked | 200 | 100 |
| Bark strips | 5,000 | A load of sticks | 300 | 200 |
| Cord | 2,000 | A load of sticks; each peeling | 200 | 100 |
| Bark tray | 10,000 | Each time their hands were full of food | 200 | 100 |
| Carrying strap | 10,000 | Each time their arms were full of wood | 300 | 200 |
| Bark bucket | 10,000 | Each time they come home from a walk for nothing but water; founders know it | 200 | 100 |
| Drying rack | 20,000 | Each time fish of theirs went bad; ten hours at a spit | 300 | 200 |
| Store floor | 20,000 | Each time their stored food went bad | 600 | 300 |
| Flaked axe | 1,000 | A load of sticks, then attempts | 100 | 50 |
| Tranchet axe, ground axe | 0 | Work on axes, as before | 100 | 50 |
| Hut | 10,000 | A night in the open, with an axe or the making of one | 100 | 50 |
| Traps | 0 | The runs of hares, as before | 300 | 100 |
| Soft skins | 20,000 | Each raw skin brought home | 200 | 100 |

What the sources do support:

- **From parents.** Aka foragers put about 80% of what they know of 50 skills down to their parents [93]. Here it follows from children spending their time beside them; no bonus is given for it. `learns_from_age_milli` (4 years) is a judgement.
- **Flakes from nuts.** Macaques that crack nuts on stones break off sharp flakes without meaning to [94], so nut cracking is one of the two ways to the idea. Few of the flakes would be useful, which is why the chance is small.

| Setting | Value | Reason | Quality |
|---|---|---|---|
| `hand_fish_kcal_per_hour` | 300 | No source found gives a catch per hour by bare hand. Hand fishers in Texas report about 8 catfish a day [95]. At an assumed 5 hours and 300 g a fish that is about 0.5 kg an hour, half the rate with a spear. The same reports would allow anything from 135 to 3,000 kcal | Judgement; run at half as well, below |
| `raw_yield_per_mille` | 850 | Cooked meat gives mice more energy than raw [98]. In pythons, grinding beef cut the cost of digesting it by about 12% and cooking and grinding together by about 23% [99]. For fish the findings go both ways [100][101]. No figure for people was found, so 15% lost is a judgement. The illness and parasites raw fish can bring are not modelled | Judgement; direction sourced |
| `fish_kcal_per_hour` | 600 | As before, now with a spear. 1 kg an hour is low against 1.9 to 2.1 kg for hand spears on a Madagascan reef [96] | Partly sourced |
| `spear_wood` | 2 kg | A pole of about 2 m and what is burned and scraped off it | Judgement |
| `spear_make_minutes` | 60 (was 90; see [true times of handwork](#true-times-of-handwork-2026-12-26)) | Cut to length, char the end, scrape it to a point. Charring makes the tip slightly harder but takes about a third off its strength; it may mostly have helped shape it [97] | Judgement |
| `spear_lasts_minutes` | 2,400 | 40 hours of fishing before the point is gone | Judgement |

**What work is worth doing.** Food used to be worth getting only if it brought more than the whole 200 kcal an hour that working burns. But someone who sits still burns 90 of those anyway. The right cost is the 110 kcal that working adds to resting (`effort_kcal_per_hour`). Before this was put right, people with nothing else to eat sat beside a stream they knew how to fish and starved, because their catch was below 200. The correction holds for all food, not for fishing alone.

**A spear before more fishing by hand.** People made spears only by the evening fire or with time to spare. The hungry have neither, so on days 60 to 95 those who knew the spear still did about half of their fishing by hand (seeds 20260813 and 1), and they were the weakest. Now someone about to fish by hand weighs what they and their children lack today: with the walk home and 90 minutes of work first, would twice the catch bring it sooner? If so they make the spear. One could also not be begun without a whole night's firewood at home, which is more than some people can carry without a strap; an hour's fire is now enough. No rate was changed.

**Eating raw.** Someone hungry with raw fish or meat in hand eats it raw if they know of no fire they can use, if the 15% it loses is less than the effort of cooking it and of a walk home made for that alone, or if they are too weak to wait. It comes to 1 to 2% of the fish and hare eaten in the first 100 days and 2 to 5% over ten years.

What the runs showed, 40 founders for 100 days (a year is 90), one run each:

| | Seed 20260813 | Seed 1 | Seed 3 |
|---|---|---|---|
| Founders alive | 40 | 40 | 39 |
| Everyone alive | 46 | 46 | 43 |
| Deaths | None | 2 babies, illness | 1 adult, illness |
| Fish and hare eaten raw | 2.3% | 0.9% | 2.4% |

Nobody starved. The day each skill was first found, and the day half the adults had it:

| Skill | Seed 20260813 | Seed 1 | Seed 3 |
|---|---|---|---|
| Fishing spear | 0 / 5 | 0 / 2 | 0 / 2 |
| Cooking spit | 0 / 3 | 0 / 3 | 0 / 3 |
| Stone flakes | 0 / 12 | 0 / 8 | 3 / 14 |
| Bark strips | 17 / 27 | 3 / 26 | 12 / – |
| Traps | 17 / 27 | 6 / 32 | 30 / 75 |
| Store floor | 19 / 27 | 17 / 30 | 26 / – |
| Soft skins | 27 / 32 | 9 / 38 | 33 / 77 |
| Cord | 45 / 93 | 7 / – | 26 / – |
| Flaked axe | 68 / – | – | – |
| Hut | 69 / – | – | – |
| Drying rack | 80 / 83 | 12 / – | – |
| Carrying strap | 83 / 94 | 11 / – | – |
| Bark tray | 93 / 96 | 32 / – | 92 / – |
| Tranchet axe, ground axe | – | – | – |

Two "what if" runs of the same 100 days, not used to set anything:

- **The idea of a spear ten times rarer** (2,000): the first spear comes on day 3, 3 and 0, and half the adults can make one by day 10, 9 and after day 100. 46, 46 and 44 are alive and nobody starves.
- **Hands half as good at fishing** (150 kcal an hour): 43, 44 and 42 are alive, and 3, 2 and 1 founders starve, between days 71 and 99. So early survival rests on the hand rate, which no source settles.

Ten years (900 days), one run each. "Before" is the code this step started from; "skilled" is today's code with founders who arrive knowing their crafts.

| Alive after ten years (deaths by hunger / illness / thirst) | Seed 20260813 | Seed 1 | Seed 3 |
|---|---|---|---|
| Before | 17 (39 / 22 / 4) | 31 (34 / 13 / 2) | 52 (11 / 29 / 1) |
| Skilled founders | 8 (47 / 14 / 8) | 35 (28 / 17 / 2) | 50 (11 / 30 / 0) |
| Founders with fire and their hands | 11 (44 / 17 / 7) | 13 (49 / 14 / 8) | 42 (16 / 26 / 2) |

Hunger comes in famines, in all three rows. With founders who know only fire they fell in years 5, 6 and 10 (seed 20260813), year 9 (seed 1) and year 3 (seed 3). Every death by thirst is of a child of two or under, nearly all in those years; the likely reason is a mother who died or went dry, but no single case was traced. Single runs differ too much to say how many of the deaths come from having to find the skills.

One famine was followed hour by hour (seed 1, days 313 to 316, before people made spears when hungry). The stores were empty after a poor nut autumn. With about 7 hours of light, adults fished for 4.3 to 4.7 of them and caught 1,900 to 2,100 kcal a day, against about 2,700 burnt and children to feed. The water still held about two thirds of its fish. What decides it is the catch per hour, no fishing after dark and little fish dried in summer. None of these is part of this step, and none was adjusted.

In ten years the drying rack was found on day 80, 12 and 274, the flaked axe on day 68, 441 and 536, the hut on day 69, 510 and 583, the tranchet axe on day 157 and 524 and in seed 3 not at all, and the ground axe only in seed 1, on day 708.

93. Review of how foragers learn, citing Hewlett and Cavalli-Sforza on the Aka. https://pmc.ncbi.nlm.nih.gov/articles/PMC3049106
94. Wild macaques make flakes by accident, Science Advances (2023). https://pure.mpg.de/pubman/item/item_3497363_2/component/file_3499058/Proffitt_Wild-macaques_SciAdv_2023.pdf
95. Texas survey of hand fishers, as reported by Oklahoma State University. https://news.okstate.edu/articles/agriculture/2018/_noodling_Oklahoma.html
96. Catch rates of small-scale fishers in Madagascar, Frontiers. https://quantmarineecolab.github.io/pdfs/2026_FortunatoJackson_etal_Frontiers.pdf
97. Ennos and Chan (2016), fire hardening spear wood. https://pmc.ncbi.nlm.nih.gov/articles/PMC4892246
98. Carmody, Weintraub and Wrangham (2011), energy from cooked and raw food in mice. https://pubmed.ncbi.nlm.nih.gov/22065771/
99. Boback and others (2007), cost of digesting beef in pythons. https://www.sciencedirect.com/science/article/abs/pii/S1095643307015632
100. Sardines and sprats digested in the laboratory; cooking helped. https://pmc.ncbi.nlm.nih.gov/articles/PMC12191957/
101. Review (2021), how cooking changes the digestion of fish and meat protein, either way. https://pubmed.ncbi.nlm.nih.gov/34350699/

Sources 93 to 101 were found by search and read as search extracts, not in full.

## Step 19.12: starter shelters (2026-12-22)

A lean-to of fallen poles, ties and leaves for one to four sleepers takes the place of the log hut. No axe: each pole is wood that people pick up.

| Sleepers | Floor | Poles | Ties | Work on the frame | Full cover of leaves |
|---|---|---|---|---|---|
| 1 | 2.4 m² | 14 kg | 4.8 m | 48 min | 24 kg |
| 2 | 3.6 m² | 21 kg | 7.2 m | 72 min | 36 kg |
| 3 | 4.8 m² | 28 kg | 9.6 m | 96 min | 48 kg |
| 4 | 6.0 m² | 36 kg | 12 m | 120 min | 60 kg |

| Setting | Default | Basis | Quality |
|---|---|---|---|
| `hut_base_dm2`, `hut_place_dm2` | 1.2 m², and 1.2 m² a sleeper | Aka huts are 4.8 m², 1.5 m² a person; Efe 5.1 m², 1.6 m²; Mbuti 2.0 m² in all [102]. Hadza grass shelters are 5 to 7 m² [103]. This gives 2.4 m² a person alone and 1.5 m² for four | Measured, then fitted |
| `hut_wood_per_10_m2` | 60 kg | About ten poles of 1.4 kg for one sleeper: a ridge, two props and rafters | Estimate |
| `hut_ties_per_m2` | 2 m | A strip of half a metre for each joint | Estimate |
| `hut_minutes_per_m2` | 12 minutes (was 20; see [true times of handwork](#true-times-of-handwork-2026-12-26)) | With poles and leaves to fetch, a one-person shelter comes to between one and two hours. A lean-to takes under an hour [104], a one-person leaf hut a couple of hours [105], and Mbuti huts a matter of hours [106] | Derived |
| `hut_leaves_per_m2` | 10 kg | 8 to 10 cm of loose leaves over roof and ends, enough to stop the wind. Survival schools pile up 60 to 90 cm against real frost [105, 107], which this shelter does not claim to do | Estimate |
| `hut_cover_days` | 200 natural days | The rate the leaves on the log hut rotted at | Estimate |
| `hut_days` | 180 natural days | **No source gives the life of a tied frame.** Debris shelters are said to last days to several weeks and camps of Mbuti move about every three weeks [106], so nobody waits to see one fall. Half a year is a guess for thin poles on damp ground | Estimate |

What the wind takes from a sleeper is as before: see `cold_sleep_kcal_per_hour` and the settings beside it.

A one-person frame is up about 55 minutes after its first pole and has all its leaves after about 83 (the middle of some 200 in the first 35 days of three valleys; those who break off to eat, fish or sleep take days).

Grown people without a roof at four in the morning, before and after:

| Valley | Day 5 | Day 15 | Day 35 | Day 90 |
|---|---|---|---|---|
| Default (20260813) | 39 → 0 | 38 → 1 | 32 → 0 | 8 → 0 |
| Seed 1 | 40 → 1 | 40 → 2 | 34 → 0 | 12 → 0 |
| Seed 3 | 40 → 0 | 36 → 1 | 22 → 1 | 5 → 0 |

People alive after 900 days, one run each, for seeds 20260813 and 1 to 9: before 17, 31, 25, 52, 8, 42, 19, 4, 29 and 13 (240 in all); after 5, 31, 36, 53, 2, 45, 28, 2, 35 and 20 (257). On average 44.6 and 45.1 people were alive over the ten years. A single valley says little: how many are left depends on which year a famine falls in.

102. Hewlett et al. (2019), hut and bed sizes of the Aka, Efe, Mbuti and others. https://anthro.vancouver.wsu.edu/documents/604/Hewlett_et_al_sharing_2019_final.pdf
103. Hadza grass shelters, 5 to 7 m², quick to build. https://www.cambridge.org/core/product/F7FDE6DB62059212A353FE78916868CE
104. Lean-tos and leaf huts. https://www.popsci.com/story/diy/how-build-emergency-winter-shelters/
105. A one-person debris shelter. https://wildernessawareness.org/articles/how-to-build-a-survival-shelter/
106. Mbuti people. https://en.wikipedia.org/wiki/Mbuti_people
107. Debris hut. https://www.wildernesscollege.com/debris-hut.html


## Step 19.13: three tiers of shelter, comfort and beds (2026-12-22)

Measured before this step was joined with the others of the day; the chances of the ideas now stand in `SKILL_RULES` (`lore.rs`). The lean-to of step 19.12 is the first of three shelters people learn. Each better one is built on the one before. For two sleepers:

| | Lean-to | Bark hut | Post house |
|---|---|---|---|
| Floor | 3.6 m² | 3.6 m² | 4.8 m² |
| Poles | 21 kg | 36 kg | 120 kg |
| Ties | 7.2 m | 14.4 m | 28.8 m |
| Bark | none | 372 m of strip, about 20 m² | the same bark |
| Logs | none | none | 9 |
| Work in all, besides fetching | 72 min | 288 min | 1,440 min |
| Stands | 180 days | 360 days | 900 days |
| Tool | Flake | Flake, while bark peels | Axe |

| Setting | Default | Basis | Quality |
|---|---|---|---|
| `bark_hut_wood_per_10_m2`, `bark_hut_ties_per_m2` | 100 kg, 4 m | Laths over the bark, as on wigwams, which hold it down with a second frame [142, 143] | Estimate |
| `bark_hut_bark_cm_per_m2`, `bark_hut_ends_cm` | 70 m and 120 m of strip | Worked out from the slope, the front and both ends, with a third lost to overlap. The drawing uses the same area within 12% | Derived |
| `bark_hut_minutes_per_m2` | 80 minutes | A wickiup takes about three days, fetching included [143]. For two sleepers this comes to one to two days with the bark to peel and carry | Derived |
| `bark_hut_days` | 360 natural days | Bark itself lasts 10 to 20 years [144], but the poles are those of the lean-to and stand on damp ground | Estimate |
| `closed_sleep_kcal_per_hour` | 65 | Between a hut open on one side (75) and no loss at all (60) | Estimate |
| `post_house_logs`, `post_house_place_logs` | 7, and 1 a sleeper | Corner and ridge posts, ridge and wall beams | Derived |
| `post_house_place_dm2` | 1.8 m² a sleeper | Near the 20 square feet a person that Cook and Heizer (1965) are cited for [145]; their own formula was not checked | Second-hand |
| `post_house_minutes_per_m2` | 300 minutes | A reconstructed Mesolithic house at Howick went up in a fortnight [146]; one dug into the ground at Toruń took about 64 person-days with a ground stone axe [147]. Those are larger and heavier. This one is not dug in and has no turf | **Estimate, on the low side** |
| `post_house_days` | 900 natural days | Howick stood about eight years [146]; Toruń was still sound after four with slight repair [147]. This is how long one stands that nobody mends | Estimate |
| Lean-to: chance of the idea, per mille | 200 a night in the open | An easy idea, as the owner asked | Judgment |
| Bark hut: the same | 50 each time they peel bark, and up to 50 a night under a lean-to, by how uncomfortable they are | Need or related work | Judgment |
| Post house: the same | 100 each time they work with an axe or on one | Related work | Judgment |
| Any of them, when seen | 100 each time they walk past one | One look is not enough for a closed shelter | Judgment |

### Comfort

A feeling from 0 to 1,000 that follows the last three nights. **No study gives a scale for this. The order of things is sourced where it can be; the weights are judgments.**

| Part | Most | From |
|---|---|---|
| Shelter | 350 | A third for each tier, less where the cover has rotted |
| Warmth | 300 | The food really burnt that night, between the worst (bare ground in the wind) and the best (nothing lost) |
| Leaves | 150 | Share of a whole bed |
| Soft skins | 100 | Share of ten |
| Room | 100 | Floor for each sleeper, up to 2.5 m² |

- **Worth:** someone without any comfort would work 60 minutes a day to have all of it. The more they have, the less more of it is worth. For scale: !Kung men and women are reported to have spent 64 and 45 minutes a day on tools and gear, and 2.2 and 3.2 hours on housework (Lee, second-hand [148]).
- **Bed:** people slept on grass over ash 200,000 years ago [149], and chimpanzees build nests and choose what they are made of [150]. Leaves with a hide over them come first, then leaves, a hide, and the bare ground. That a hide alone comes below leaves is a judgment: ten hare skins are thin.
- **Personality:** people high in neuroticism report more discomfort from the same thing [151], so it is worth up to 1.5 times as much to them. No other trait is used.
- **Nothing happens to the body.** Cold does disturb sleep [152, 153, 154], but no study found gives a size for people used to sleeping like this. The food burnt in the cold is counted as before.
- **Clothes** will add to warmth in one named place (`worn` in `comfort.rs`), which is 0 now.
- **Leaves under skins** are fetched for comfort only. Skins alone keep the ground's cold out as well as leaves do.

### The first 90 days

Seeds 20260813, 1 and 3, forty people each, final build. Before is step 19.12, where the founders already knew how to build a lean-to.

| Grown people without a roof on day | 5 | 15 | 35 | 90 |
|---|---|---|---|---|
| Before | 0, 1, 0 | 1, 2, 1 | 0, 0, 1 | 0, 0, 0 |
| Now | 20, 21, 23 | 6, 11, 9 | 2, 6, 5 | 0, 5, 1 |

| On day 90 | 20260813 | 1 | 3 |
|---|---|---|---|
| Lean-tos, bark huts, post houses standing | 32, 8, 20 | 24, 9, 19 | 35, 7, 22 |
| People sleeping in each | 3, 7, 30 | 5, 2, 28 | 6, 2, 30 |
| On bare ground, leaves, hides, hides over leaves | 1, 23, 2, 14 | 1, 12, 1, 26 | 0, 9, 1, 29 |
| Mean comfort, day 2 → day 90 | 492 → 842 | 488 → 817 | 490 → 878 |
| Food stored, before → now (million kcal) | 1.86 → 1.93 | 2.22 → 2.25 | 2.57 → 2.22 |

People start without a roof because nobody knows how to build one yet. By day 90 about three in four sleep in a post house.

**Speed:** 90 days in five valleys side by side took 14.9 to 23.4 s before and 16.8 to 23.7 s with all three tiers, comfort and beds, about 5 to 15% longer on a computer that was doing other work too. The later correction to moving house was not timed by itself.

### Ten years

Twenty-two valleys (seeds 20260813, 1 to 20 and 23), 900 days, compared valley by valley. ± is one standard error. "Lean-tos only" is that build without the ideas of a bark hut and a post house, so people still have to learn the lean-to, feel comfort and make beds.

| | Before (19.12) | Lean-tos only | All three tiers |
|---|---|---|---|
| People alive after ten years | 26.9 | 27.0 | 23.5 |
| Mean number alive over the ten years | 44.0 | 43.9 | 42.3 |
| Against before: alive after ten years | | +0.0 ± 2.1 | −3.4 ± 2.2 |
| Against before: mean alive | | −0.1 ± 0.8 | **−1.7 ± 0.5** |

- **Bark huts and post houses cost lives:** 1.6 ± 0.6 fewer people alive on average than with lean-tos only. Learning, comfort and beds with lean-tos alone make no difference that can be seen.
- **When:** the gap opens in the second dry season, from about day 315, and does not close.
- **What differs:** with the better houses people walk about 7 minutes a day more in the first five years (6.5 ± 1.3 in the first 90 days), rest less, store a little less, and leave more fish in the lakes. That fits people living farther from their food for the sake of a good house. It was not tested by itself.
- **Moving away from empty water:** weighing a move used to count every night to come as a night in the open when no bark peeled, so people with a good house stayed at fished-out water. That is corrected and has a test (`good_houses_do_not_hold_a_camp_to_empty_water_when_no_bark_peels`), but over ten years it made no difference that can be seen (−0.3 ± 2.5 alive at the end, ten valleys).

### Ten years with everything joined, 2026-12-23

Measured again once steps 19.7 to 19.15 were joined, seeds 1 to 6, 900 days, with and without the ideas of a bark hut and a post house. Each cell is alive after ten years / starved in ten years / mean number alive.

| Seed | All three tiers | Lean-tos only |
|---|---|---|
| 1 | 19 / 49 / 50 | 23 / 43 / 46 |
| 2 | 25 / 39 / 52 | 13 / 44 / 47 |
| 3 | 53 / 4 / 49 | 59 / 1 / 51 |
| 4 | 15 / 50 / 38 | 17 / 47 / 42 |
| 5 | 33 / 40 / 56 | 40 / 35 / 56 |
| 6 | 20 / 41 / 51 | 29 / 30 / 51 |
| All six | 165 / 223 / 49.3 | 181 / 200 / 48.8 |

- **Better houses no longer show a cost:** +0.5 ± 1.4 people alive on average over the ten years, and −2.7 ± 3.1 at the end. Six valleys are too few to rule out a small one. The build measured above had people carrying the same bark back and forth, which is mended (see STATUS, "Joining the steps"); that may be the reason, but was not tested by itself.
- **The famines are still there:** three quarters of the starved, with either kind of house, die in years nine and ten, after the lakes have been fished down.
- **Not in these runs:** two later corrections, to people who live alone and to the cord for an axe.

142. Building a wigwam. https://www.nativetech.org/wigwam/construction.html
143. Wigwam, with the time a wickiup takes. https://en.wikipedia.org/wiki/Wigwam
144. Life of bark covers. https://exhibitions.nysm.nysed.gov/iroquoisvillage/constructiontwo.html, http://www.woodlandindianedu.com/wigwamlonghouselodge.html
145. Cook, S. F., and Heizer, R. F. (1965). *The quantitative approach to the relation between population and settlement size*. https://digitalassets.lib.berkeley.edu/anthpubs/ucb/text/ucas064-001.pdf
146. The Howick house reconstructions. https://gefrin.com/howick-reconstructions/
147. A reconstructed house from Ssieczno, EXARC Journal 2015/1. For light Mesolithic huts: EXARC Journal 2015/4, https://exarc.net/ark:/88735/10220
148. Lee's hours of work among the !Kung, as quoted at https://theanarchistlibrary.org/library/bob-black-primitive-affluence-a-postscript-to-sahlins and https://en.wikipedia.org/wiki/Original_affluent_society
149. Wadley, L., et al. (2020). Fire and grass-bedding construction 200 thousand years ago at Border Cave. https://doi.org/10.1126/science.abc7239
150. Chimpanzee nests. https://doi.org/10.1038/s41598-023-44192-6
151. Neuroticism and discomfort. https://www.frontiersin.org/articles/10.3389/fnint.2019.00077
152. Okamoto-Mizuno, K., and Mizuno, K. (2012). Effects of thermal environment on sleep. https://doi.org/10.1186/1880-6805-31-14
153. Haskell, E. H., et al. (1981). https://doi.org/10.1016/0013-4694(81)90226-1
154. Palca, J. W., et al. (1986). https://doi.org/10.1152/jappl.1986.61.3.940

## Step 19.14: deer, 2026-12-22

[Specification](DELTA_SPEC_DEER.md). Two amounts of food were fitted to the density of deer in Białowieża, and the fat of calves to the share that live to two years on Rum. Nothing was tuned to help people. Several papers could not be opened. Where a figure was read only in a search summary, the table says so.

| Setting | Value | Reason | Quality |
|---|---|---|---|
| `red_deer_per_km2`, `roe_deer_per_km2` | 3 and 3 at the start only | Red deer in Białowieża 2 to 3.5 a km² [108]; over a century 0 to 5.4 red and 0.6 to 4.8 roe [109] | Measured, read as a summary |
| `red_deer_food_kg_per_hectare`, `roe_deer_food_kg_per_hectare` | 20 and 8 kg of dry food at the end of summer | Fitted, so that numbers settle near those densities. They stand for grass, herbs and browse, which are not plants in the valley yet | Fitted |
| Food eaten in a day, dry | Red hind 2.6 kg, stag 3.6 kg; roe 0.65 and 0.7 kg | About 2 to 3% of body weight | Estimate |
| Red deer births, rut | Late May to mid June; mid September to early November | Calves late May to June, rut mid September to mid November [110] | Measured |
| Roe deer births, rut | Late May to mid June; mid July to late August | Fawns in June, usually two; rut July and August [111] | Tertiary, read as a summary |
| Antlers, red | Cast around 1 April, clean in late August | Cast in March and April, velvet cleaned in August and September [110] | Measured |
| Antlers, roe | Cast in late November, clean in April | Cast in November and December, clean by April or May [112] | Secondary, read as a summary |
| Calves lie hidden | Red 10 days, roe 22 days | Red calves follow from 7 to 10 days [113]; roe estimated | Secondary; estimate |
| Newborns lost early | Red 16%, roe 28% in the first month | Cold, illness and foxes | Estimate |
| Accidents and illness, grown | Red 4%, roe 7% a year | | Estimate |
| Worn teeth | From 9.5 years (red) and 7 years (roe) | Red deer on Rum that lived past youth died just under 9 (stags) and just over 10 years old (hinds) [110]; roe live 7 to 8 years [111] | Measured; tertiary, read as a summary |
| Calves' fat | 74% of a grown deer's share | Fitted so that about as many red calves see their second birthday as on Rum | Fitted |
| Largest winter group | Red 12, stags 5, roe 6 | Red groups of 2.7 on average in spring and summer and 6.9 in autumn and winter [114] | Measured, read as a summary; the limits are estimates |
| Home range radius | Red 1.5 km, roe 500 m | Roe does use about 60 ha in winter [115]; red ranges run from 26 ha to over 5,000 ha | Read as a summary, then estimate |
| Distance at which a walker makes them run | Roe 55 m, red 100 m in the open | Roe and fallow deer fled a walker at 42 to 65 m, sooner in open land than in cover [116]. No figure in metres was found for red deer | Roe measured; red estimate |
| Cover | Trunks and bushes on the line of sight shorten it: twelve trunks halve it | Shorter in dense cover [116], amount not given | Estimate |
| Watching, shunning | They stand and look from up to twice that distance; they keep off the place for 5 days | | Estimate |
| Feeding and chewing | Bouts of about two hours, day and night | Several bouts in 24 hours, more of them by day in winter [117] | Measured, read as a summary; bout length estimate |
| Drinking | After 14 to 21 hours in the warm half of the year, 36 to 54 in the cold half | Fresh plants hold much of their water | Estimate |
| Walk, trot, gallop | 1.25, 4 and 11 m/s; a gallop of 250 m at most | | Estimate |
| Water they walk through | Up to 80 cm (red) and 40 cm (roe) | About the length of their legs | Estimate |
| Shoulder height, drawn | Red hind 113 cm, stag 124 cm; roe 65 and 67 cm | Red 95 to 130 cm [118]; roe 63 to 67 cm [111] | Tertiary |

Predators: wolves were the main killer of red deer in Białowieża and took 9 to 13% of the spring and summer number a year, and 3 to 4% of the roe [108]. The valley has none. Hunger at the end of winter, worn teeth, accidents and the early loss of calves take their place. On Rum, when culling stopped, numbers rose and then levelled because fewer calves were born and fewer lived [119]; the same happens here.

Pattern check over ten years, with no people:

| | Seed 20260813 | Seed 3 | Compared with |
|---|---|---|---|
| Red deer a km², lowest and highest year | 2.8 to 4.1 | 1.8 to 4.0 | 2 to 3.5 [108] |
| Roe deer a km² | 2.7 to 3.4 | 2.8 to 3.9 | 0.6 to 4.8 [109] |
| Red group, summer / winter | 1.6 / 6.1 | 1.5 / 6.2 | 2.7 / 6.9 [114] |
| Red calves that reached two years, female / male | 50% / 50% | 40% / 40% | 50% / 45% [110] |
| Age of grown red deer at death, female / male | 8.5 / 8.2 | 8.6 / 8.7 | just over 10 / just under 9 [110] |

Red deer therefore stand a little above the forest's figures in good years, hinds die about a year and a half too young, and summer groups are too small. In seed 3 one hard winter took red deer from 4.0 to 2.5 a km².

Speed, 90 days with people: the deer's own work, timed inside the run, is 5.2% (seed 20260813) and 5.6% (seed 3) of the rest. Whole runs side by side differ by 5 to 7%.

Sources added for step 19.14:

108. Survival and cause-specific mortality of red deer in Białowieża, Wildlife Biology 13(1), 2007; read as a search summary.
109. Jędrzejewska and others, ungulates of Białowieża over a century; read as a search summary. https://rcin.org.pl/dlibra/publication/edition/12705/content
110. Isle of Rum red deer project: the deer year. https://biology.ed.ac.uk/rumdeer/deer-year
111. Roe deer, a tertiary source. https://en.wikipedia.org/wiki/Roe_deer
112. British Deer Society: antler cycles; read as a search summary. https://bds.org.uk/index.php/advice-education/species/deer-antler-cycles
113. Wildlife Online: red deer breeding biology; read as a search summary. https://www.wildlifeonline.me.uk/animals/article/red-deer-breeding-biology
114. Red deer group sizes in Białowieża; read as a search summary, and the paper is not certain. https://link.springer.com/doi/10.1007/BF00317805
115. Winter ranges of roe deer, Wildlife Biology 2(3), 1996; read as a search summary.
116. de Boer and others, 2004: flight distance of roe and fallow deer; abstract. https://agris.fao.org/search/en/records/65def2bb0f3e94b9e5d32977
117. Kamler and others, 2007: activity of red deer in Białowieża; read as a search summary.
118. Red deer, a tertiary source. https://en.wikipedia.org/wiki/Red_deer
119. Isle of Rum red deer project: population ecology. https://biology.ed.ac.uk/rumdeer/current-research/population-ecology

## Animals from outside, 2026-12-25

[Specification](DELTA_SPEC_ANIMALS_FROM_OUTSIDE.md), with the sources of every setting that comes from life.

Two things are counted once in valleys without people and then fixed in `OutsideRules`:

| Setting | Value | How it is counted |
|---|---|---|
| `young_stags`, `young_hinds`, `young_bucks`, `young_does` | 52, 53, 85, 85 | Deer that reach the age of leaving (red 2 years, roe 0.9 years) in a year, for every 1,000 deer of their kind, both sexes and all ages together |
| `ducks` | 2,435 | Ducks that find no stretch of shore in spring, for every 1,000 stretches |

- **Method:** `cargo run --release -p valley-cli --example crossings -- count <seed> 14`, for seeds 20260813, 3 and 1. No deer cross the edges and no ducks come in. The first four years are left out, because the animals a valley starts with are of ages drawn up for them. The value is the mean of the three valleys.

| For 1,000 deer or stretches | Seed 20260813 | Seed 3 | Seed 1 |
|---|---|---|---|
| Stags / hinds a year | 47 / 69 | 51 / 52 | 57 / 37 |
| Bucks / does a year | 91 / 90 | 81 / 75 | 82 / 90 |
| Ducks each spring | 2,582 | 2,413 | 2,311 |

- **Pattern check:** the same example with `empty` and with `people`, for ten years. It gives density, arrivals and departures by kind and sex, kills by kind, and the days on which each animal was missing.
- **Taken from our own rules, not from a source:** young hinds draw at the age at which stags leave, since hinds had no such age. The hares outside live by the same rules as those in the valley, on as much land, and one that comes in is not taken from them.

Ten years in three valleys (seeds 20260813, 3 and 1), one run each, so differences between two runs are partly chance. "Before" is the same code without crossings.

| In and out, for one valley in one year | Without people | With people |
|---|---|---|
| Stags | 1.8 in, 1.2 out | 1.8 in, 1.5 out |
| Hinds | 0.27 in, 0.03 out | 0.27 in, 0.1 out |
| Roe, both sexes | 3.7 in, 3.5 out | 3.7 in, 3.3 out |
| Hares | 0.3 in, 77 out | 10 in, 22 out |
| Ducks | 0 in, 424 out | 0 in, 272 out |

| Before → now, by seed in the order above | Without people | With people |
|---|---|---|
| Red deer, mean number | 75→80, 79→97, 110→106 | 73→85, 94→82, 83→84 |
| Roe deer, mean number | 83→67, 93→94, 68→57 | 70→63, 97→77, 58→63 |
| Hares, mean number | 573→524, 580→543, 605→570 | 152→158, 99→144, 138→170 |
| Red deer killed in ten years | | 23→29, 39→41, 30→42 |
| Roe deer killed in ten years | | 25→37, 57→71, 32→59 |
| Hares trapped in ten years | | 1,202→1,125, 1,084→1,217, 1,039→1,204 |
| Ducks caught in ten years | | 139→126, 158→131, 85→104 |

- **Ducks** hardly changed in number. None came in, because the valley's own ducks filled every stretch.
- **Hares** without people are 6 to 9% fewer: the valley starts with 25 per km² and the land outside has 16, so more leave than come.
- **Red deer** without people gain about 0.9 a year from outside, in valleys that hold fewer of them than the land outside. Hares and ducks lose, and roe are about even. This does not show a gain beyond the difference in density, but three valleys are few.
- **Absent:** no kind was missing on any day of these runs.
- **Where hunted hares live:** after five years with people (seed 3), 75 hares lived on the 312 spots within 500 m of the edge and 54 on the 702 further in, about three times as many for each spot near the edge. Without people it is the other way round after ten years: 121 and 395.

The same three valleys without people, started without deer, hares and ducks (`emptied`), to see how they come back:

| | Seed 20260813 | Seed 3 | Seed 1 |
|---|---|---|---|
| Hares in years 1, 5 and 10, mean number | 20, 105, 265 | 17, 147, 335 | 14, 147, 337 |
| Ducks in the first spring | 368 | 368 | 364 |
| First stag / first hind, year | 2 / 3 | 2 / 2 | 2 / 8 |
| First roebuck / first doe, year | 2 / 2 | 2 / 2 | 2 / 3 |
| Red deer at the end of year 10 | 18 | 22 | 23 |
| Roe deer at the end of year 10 | 42 | 60 | 31 |

Ducks are back at full number in one spring. Hares and deer are still well below their usual number after ten years, and hinds come last.

## Step 19.15: hunting with spears and bows, 2026-12-23

[Specification](DELTA_SPEC_HUNTING.md). Nothing was tuned towards a number of deer killed. "Estimate" means that no figure was found; several figures come from people of our time with modern arrowheads or dogs, which is said where it matters.

| Setting | Value | Reason | Quality |
|---|---|---|---|
| Spear in the air | 16 m/s, let go at 170 cm | Trained throwers with 760 and 800 g copies let go at 15.9 m/s on average, 11.8 to 20.1 [120] | Measured |
| Aim with a spear | Fitted so that 150 throws of practice hit about as in the trial | 58, 25, 25, 17 and 0% at 5, 10, 15, 20 and 25 m on a bale of 105 by 55 cm [120] | Fitted to a measurement |
| Distance people try for with a spear | 8 m, 13 m at most when the animal leaves | Recent hunters threw from 7.8 m on average, give or take 2.2 [121] | Measured, read as a summary |
| Arrow in the air | 35 m/s, let go at 145 cm | 43 m/s for a 30 g arrow from a 42 lb copy of the Meare Heath bow [122], 45 m/s for Hadza bows of 70 lb [123]; less for a hazel bow and a 45 g arrow | Estimate from measurements |
| Aim with a bow | Fitted: a lifelong archer hits a chest 24 cm across about 60, 20 and 5% of the time at 10, 15 and 20 m | No trial with arrows without feathers was found. An early 20th-century archer called them erratic beyond 10 yards [124]; long front-heavy ones from New Guinea still hit at 20 yards [125] | Estimate |
| Distance people try for with a bow | 12 m, 18 m at most | As above | Estimate |
| `pole_minutes`, `spear_minutes` | 15 and 60 min (were 30 and 90; see [true times of handwork](#true-times-of-handwork-2026-12-26)) | No timed copy was found. Hardening a point over the fire takes about half an hour [126] | Estimate |
| `stave_minutes`, `bow_minutes` | 45 min and 25 h | 23 h for a bow with stone tools from green wood [127]; an expert needs far less | Measured, one maker |
| `bow_cord_cm` | 540 cm of cord | Twisted from nettle, the oldest bowstring known [128]. In the trial a string took 7 h [127] | Estimate |
| `shaft_minutes`, `arrow_minutes` | 4 min and 2.5 h | 10 h for an arrow with feathers and a stone tip [127], 1 to 2 h among the Tsimane [129]; these have neither | Between two sources |
| `bow_lasts_shots` | 1,500 on average | The elm bows of Tybrind Vig often broke [130] | Estimate |
| Spears and arrows that break | Spears 10% on wood, 25% on bone, 1% on the ground; arrows 20, 40 and 3% | | Estimate |
| Arrows that nobody finds again | 20% of those that miss away from home | Young Ache lose several on one hunt [131] | Estimate |
| Startled by the shot | 85% of animals, after 0.07 to 0.15 s | Reaction times of white-tailed deer to a bow | Secondary |
| A hit in heart or lungs | Dies in 4 to 25 s | Deer hit with a bow ran 60 m on average, half of them under 45 m [132] | Measured with modern arrowheads |
| Hits that do not kill | All in leg and shoulder, 60 to 70% of those in neck, head and haunch | Of 22 deer hit with traditional bows 11 were found, 3 died unfound and 8 lived [133] | Pattern measured, shares estimated |
| Weights | Red stag 170 kg, hind 110; roe 26 and 24 | Stags 90 to 260 kg, hinds under 150 [118] | Tertiary |
| Meat and fat of the living weight | 45% (red), 50% (roe) | A carcass is 51 to 65% of a red deer [134]; what can be eaten is 57% of a roe [135] | Measured |
| `venison_kcal_per_kg` | 1,050 | Roe 950 [136]; a little more for fat | Measured, rounded up |
| Cutting up | 27 min at least, then 1,180 kcal a minute | A young doe took about 95 min of cutting, and half an hour the second time [137] | Measured, two animals |

What was left out and why:

- **Running a sound deer down.** The well-described cases are kudu at 39 to 42 °C [138], deer in deep snow, and red deer before hounds, half of which got away. A survey found the method among 40% of forest peoples, and snow helped in a third of the cases [139]. The valley has no snow, no dogs and mild summers, so people only follow deer that they have wounded.
- **Stone tips.** They go in about 10% deeper than sharpened wood [140] and need glue, which the valley does not have.
- **Feathers.** The valley has no birds. This is what limits the bow most: beyond 10 m an arrow swings, and its spread grows with the square of the distance.
- **Elm and yew.** Early northern bows are of elm. The valley has no elm, so a stave is a hazel stem about 5 cm thick. Hazel makes a weaker bow.
- **No plain hunting spear from the Mesolithic was found.** Barbed points and arrows are what survives, so the bow was probably the main weapon. Spears come first here because they need less.

Hits by distance, in trials without an animal (400 shots each):

| | 5 m | 10 m | 15 m | 20 m | 25 m |
|---|---|---|---|---|---|
| Spear at a bale of 105 by 55 cm, 150 throws of practice | 64% | 19% | 10% | 6% | 2% |
| The same in Milks 2019 [120] | 58% | 25% | 25% | 17% | 0% |
| Spear at the bale, first throws | 34% | 8% | 3% | 1% | 2% |
| Arrow at the bale, 1,000 shots of practice | 100% | 96% | 60% | 23% | 10% |
| Arrow at a chest 24 cm across, lifelong archer | 99% | 58% | 17% | 6% | 2% |
| The same as assumed from the sources | | 60% | 20% | 5% | |
| Arrow at a chest, first shots | 23% | 5% | 1% | 0% | 0% |

At 15 and 20 m the spears here hit less often than in the trial, which had 24 and 18 throws there. Nobody in the valley throws at an animal from so far.

Ten years in two valleys, where nobody knows any of this at the start:

| | Seed 20260813 | Seed 3 |
|---|---|---|
| Deer killed (red and roe) | 59 (23 and 36) | 45 (19 and 26) |
| Killed in the best and the worst year | 17 and 0 | 12 and 1 |
| Venison in all food eaten | 1.3% | 0.7% |
| Best year | 3.8% | 3.9% |
| Hunter-days for a deer | 28 | 41 |
| Red deer per km², lowest and highest at the end of a year | 2.59 and 3.11 | 2.58 and 3.34 |
| Roe deer per km² | 2.25 and 3.17 | 1.99 and 3.51 |
| Hares hit | 1 | 1 |

Among the Hadza, with better bows, 3.4% of hunter-days ended with a large animal [141]; here 3.6 and 2.4%. The herds hold in both valleys. Without hunting they ran from 1.84 to 4.05 red and from 2.68 to 3.86 roe (step 19.7), so roe stand somewhat lower where they are hunted.

Throws and shots at live animals, both valleys together (hits of tries):

| | under 5 m | 5 to 10 m | 10 to 15 m | 15 to 20 m | further |
|---|---|---|---|---|---|
| Spear at a deer | 1 of 5 | 8 of 37 | 1 of 7 | none tried | none tried |
| Arrow at a deer | 6 of 6 | 57 of 94 | 129 of 270 | 1 of 23 | 0 of 2 |
| Spear at a hare | 0 of 1 | 0 of 2 | none tried | none tried | none tried |
| Arrow at a hare | 1 of 2 | 0 of 2 | 1 of 9 | none tried | 0 of 1 |

People tried for a hare 17 times in twenty years of both valleys. A hare sits tight and is hard to see, and one that is seen is small, so hunting them seldom works and snares stay the way to catch them.

Sources added for step 19.15:

120. Milks and others, 2019: external ballistics of Pleistocene hand-thrown spears. https://doi.org/10.1038/s41598-018-37904-w
121. Churchill, 1993: weapon technology and prey size; read as a search summary.
122. Somerset Archaeology and Natural History Society: a copy of the Meare Heath bow.
123. Hadza bows; abstract. https://scholars.duke.edu/publication/1323613
124. Pope, Hunting with the Bow and Arrow, 1923.
125. Ashby on arrows of New Guinea, on the site of a maker of arrows.
126. Ennos and Chan, 2016: fire-hardening spear wood does slightly harden it, but makes it much weaker and more brittle; the time read as a search summary.
127. A bow, a string and arrows made with stone tools for the Kierikki centre, EXARC Journal. https://exarc.net/ark:/88735/10538
128. The bowstrings of La Draga, read in a news report.
129. Tsimane bows and arrows; read as a search summary.
130. Bows and arrows of Tybrind Vig, Journal of Danish Archaeology. https://tidsskrift.dk/jda/article/download/126204/172585/265976
131. Hill and Hawkes, 1983: hunting among the Ache. https://www.unm.edu/~robwal/achehunt.pdf
132. Bow hunting of roe deer in Denmark, technical report 218. https://dce2.au.dk/pub/TR218.pdf
133. Ditchkoff and others, 1998: wounding of white-tailed deer by traditional archery.
134. FAO: deer farming, carcass yields. https://www.fao.org/4/X6529E/X6529E08.htm
135. Weiner, 1973: dressing percentage and composition of roe deer; Acta Theriologica.
136. Norwegian food composition table. https://www.matvaretabellen.no
137. Butchering a deer with stone tools, University of California Archaeological Research Facility 33.
138. Liebenberg, 2006: persistence hunting by modern hunter-gatherers; page read.
139. Morin and Winterhalder, 2024: running down prey. https://escholarship.org/content/qt09p20578/qt09p20578.pdf
140. Making a point: wood- versus stone-tipped projectiles, Antiquity.
141. Hawkes, O'Connell and Blurton Jones, 2014: more lessons from the Hadza about men's work.

## Step 19.16: roots, 2026-12-23

Settings hold the real number. What roots stand in the ground and grow in a year is multiplied by the days of the valley's year over 365, since people eat them by the day.

| Setting | Value | Real world | Quality |
|---|---|---|---|
| `stick_kcal_per_hour` | 1,200 kcal/h with a digging stick | Bitterroot dug with a stick 1,237 kcal/h [155] | Measured on another root |
| `hand_dig_kcal_per_hour` | 300 kcal/h by hand | A quarter of that with the stick | Estimate |
| `reedmace_kcal_per_hour` | 250 kcal/h | Cattail roots 128 to 267 kcal/h [155] | Measured, high end |
| `root_kcal_per_kg` | 720 | Raw burdock root about 72 kcal in 100 g [156] | Tertiary |
| Burdock | 3 clumps a hectare, 720 kcal each | Roots of 230 g and more [157]; a clump is a few plants | Number is an estimate |
| Reedmace | A quarter of the shore, 5,000 kcal a clump | Starch 30 to 46% of the rhizome, about 7 t of flour a hectare [158]; a clump here is about 2 m² | Worked out |
| `root_growth_per_mille`, `root_seeding_per_mille` | 400‰ of what is left and 50‰ of a full clump, a year | | Estimate |
| Fresh roots keep | 14 days | | Estimate |
| Digging stick | 1 kg of wood, 30 min, lasts 40 h of digging | | Estimate |

Burdock stands for the roots of dry land and reedmace for those of the water's edge. That people of the time ate roots is known from their hearths and teeth [159].

Over six valleys of 90 days (seeds 1–6), alive counts stay 41–43 and starvations 0–1 (3 across the six valleys, unchanged from before). Fish stocks left rise from 93–96% to 94–98%, and hares end at 447–588 (429–567 before). Share of all calories eaten across the six valleys:

| Season | Berries | Nuts | Store | Fish | Hare | Venison | Roots | Total (Mcal) |
|---|---|---|---|---|---|---|---|---|
| Spring (before) | 0.0% | 10.4% | 5.2% | 79.1% | 3.0% | 2.2% | — | 16,497 |
| Spring (roots) | 0.0% | 14.9% | 3.8% | 48.6% | 4.8% | 0.8% | 27.0% | 16,964 |
| Summer (before) | 9.4% | 21.0% | 1.2% | 66.7% | 1.3% | 0.3% | — | 17,110 |
| Summer (roots) | 8.8% | 22.2% | 1.1% | 50.0% | 2.7% | 1.0% | 14.2% | 17,230 |
| Autumn (before) | 0.0% | 58.9% | 29.4% | 0.5% | 11.0% | 0.1% | — | 12,628 |
| Autumn (roots) | 0.0% | 62.1% | 29.6% | 0.6% | 7.6% | 0.0% | 0.1% | 12,794 |
| Winter (before) | 0.0% | 46.2% | 20.3% | 26.8% | 6.6% | 0.1% | — | 14,313 |
| Winter (roots) | 0.0% | 41.0% | 21.2% | 21.0% | 6.2% | 0.6% | 10.1% | 14,402 |

Roots carry 27.0% of spring calories (taking pressure off spring fishing, down from 79.1% to 48.6%), 14.2% in summer, 0.1% in autumn when hazelnuts dominate, and 10.1% in winter.

### Acorns and mushrooms, 2026-12-24

What grows in a year follows the same rule as the roots.

| Setting | Value | Real world | Quality |
|---|---|---|---|
| `oak_per_mille` | 70 of 1,000 trees | Oak was common in the mixed woods of the time [159] | Estimate |
| `acorn_kcal_per_year` and `acorn_year_factors` | 8,000 kcal an oak in a middling year; ×0.05, 1 and 3 | Poor years 23 to 54 kg a hectare, seven in ten damaged [160]; great crops every 2 to 3 years or more over 27 years [161] | Poor years measured, good years an estimate |
| `acorn_loss_per_mille_per_day` | 50‰ of those on the ground | Eaten by mice, jays and boar | Estimate |
| `acorn_kcal_per_hour` | 3,300 kcal/h of gathering | Gambel oak: 0.6 to 2.4 h/kg [155]; 5,711 kcal/h [162] | Between two sources |
| `leach_minutes_per_kg` | 60 min | Processing 1.0 to 1.1 h/kg [155] | Measured |
| `acorn_kcal_per_kg`, `meal_kcal_per_kg` | 2,700 in the shell, 4,500 leached and dry | Kernel 3,870 kcal/kg fresh and 5,090 dried [171]; the shell is about three tenths | Tertiary; the loss in water is an estimate |
| `mushrooms_per_hectare`, `mushroom_kcal_per_year` | 1 patch a hectare, 3,000 kcal (10 kg) | 16 to 78 and 22 to 41 kg a hectare, 6 to 36% of it good to eat [163] | Measured; the share taken is rounded |
| `mushroom_year_factors` | ×0.3, 1 and 1.4 | 3.3 million kg picked in a poor year, 16.1 in a good one [163] | Measured |
| `mushroom_loss_per_mille_per_day` | 150‰ | A cap stands about a week | Estimate |
| `harmful_per_mille` | 3 patches in 10 | | Estimate |
| Harm | A day ill, 1 in 100 dies | | Estimate |

**What the rates are measured against.** Acorns fall over 44 days and mushrooms come up over 82, and
some of what is there is lost on each of them, so a whole year's crop never lies there at once. The
rate of gathering is the full one where the most lies that ever does: 41% of a good year's acorns and 8%
of its mushrooms. Roots stand in the ground all year, so a full clump is one that nobody has dug.

### Ducks, basket traps and nets, 2026-12-24

Ducks are met one by one, so there are as many as in life, and they live by the year. What people make
and set in the water, and what it catches, goes by the day.

| Setting | Value | Real world | Quality |
|---|---|---|---|
| `pair_apart` | Pairs of ducks 500 m apart along the shore | 0.53 to 0.66 mallard pairs per km of shore [164] | Measured; a little denser here |
| Clutch, brooding, fledging | 8 to 11 eggs, 28 days, 55 days | 8 to 13, 27 to 28 and 50 to 60 [165] | Measured |
| `nest_loss_per_day` | 32‰ | Half as many broods as pairs, 2.9 fledged for each pair [166] | Worked out from it |
| Deaths a year | 467‰ grown, 658‰ in the first year (as rates) | Survival 0.627 and 0.518 [165] | Measured |
| Duck | 1,210 g, 630 kcal of food | 1,210 g [165]; 630 kcal a bird [155] | Measured |
| Egg | 50 g, 85 kcal | 54 g, 8% of it shell [165] | Measured |
| Eggs keep, taking a nest | 3 weeks, 5 min | | Estimate |
| Ducks fly off | At about 60 m | 92 ± 60 m [167] | Measured, for hunted birds |
| Basket trap | 8 h, lasts 60 days, 500 g of fish a day in a full lake | Finds at Bergschenhoek of 170 by 70 cm [168] | Size known, work and catch estimated |
| `net_cord`, `net_knot_minutes` | 48 m of cord and 60 min for each m² (was 150; see [true times of handwork](#true-times-of-handwork-2026-12-26)) | Counted from a mesh of 6 cm, as in the Antrea net [169] | Worked out |
| `net_most_m2` | 12 m² | Antrea about 27 to 30 by 1.3 to 1.5 m [169] | A net one person can make |
| `net_grams_per_m2_day` | 92 g for each m² in a full lake | Gillnets took 123 to 681 g of perch a night in small lakes, and about twice as much roach [170]: 0.4 to 2 kg a net. One of 12 m² takes 1.1 kg | Measured on modern nets, scaled |
| Net lasts | 120 days in the water for each m² | | Estimate |
| Nooses | 9.6 m of cord, 45 min, 30 days, 1 duck in 10 days | | Estimate |

Left out: two people hauling a net, driving moulting ducks, shooting ducks with a bow, ice.

### What people eat with all the new foods, 2026-12-24

Measured with `cargo run --release -p valley-cli --example diet -- 90 1 2 3 4 5 6` and `-- 900 1 2 3`,
40 founders on 7 km. Percent of the calories eaten in each season, all valleys together:

| First year, seeds 1–6 | Berries | Nuts | Store | Fish | Hare | Venison | Roots | Acorns | Mushrooms | Duck | Eggs |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Spring | 0.0 | 0.3 | 18.9 | 59.1 | 1.6 | 2.7 | 16.4 | 0.0 | 0.0 | 0.2 | 0.8 |
| Summer | 13.4 | 22.4 | 3.6 | 39.2 | 5.4 | 1.2 | 13.5 | 0.0 | 0.2 | 0.1 | 0.9 |
| Autumn | 0.0 | 45.1 | 18.1 | 7.2 | 14.6 | 0.0 | 0.8 | 14.0 | 0.0 | 0.1 | 0.0 |
| Winter | 0.0 | 1.5 | 45.9 | 28.7 | 4.0 | 1.3 | 15.3 | 3.3 | 0.0 | 0.0 | 0.0 |

| Ten years, seeds 1–3 | Berries | Nuts | Store | Fish | Hare | Venison | Roots | Acorns | Mushrooms | Duck | Eggs |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Spring | 0.0 | 0.3 | 23.0 | 55.0 | 1.3 | 1.4 | 17.6 | 0.1 | 0.0 | 0.0 | 1.3 |
| Summer | 14.9 | 27.1 | 11.9 | 27.7 | 0.7 | 0.6 | 15.9 | 0.0 | 0.5 | 0.0 | 0.7 |
| Autumn | 0.0 | 52.5 | 18.5 | 11.0 | 3.1 | 0.9 | 1.0 | 13.1 | 0.0 | 0.0 | 0.0 |
| Winter | 0.0 | 1.2 | 45.8 | 41.4 | 1.4 | 0.9 | 7.7 | 1.6 | 0.0 | 0.0 | 0.0 |

- **Rarely used.** Mushrooms hold little energy and three patches in ten are harmful. Ducks and eggs
  are few for each kilometre of shore. Nooses caught next to nothing.
- **Basket traps** caught 20% of the fish of ten years, **nets** 1%: a net costs far more hours of
  cord and knotting for each fish than a basket does.
- **The lakes** as a whole hold 75 to 91% of their fish after one year and 44 to 59% after ten. The
  poorest are fished out in every valley. Before nuts were cracked once it was 51 to 70% after ten
  years, with half as many people left to fish.
- **Simulating a day** takes 321 to 625 ms over the first year and 571 to 823 ms over ten, with other
  programs running.

### Work counted twice, and work slowed by a thin bush, 2026-12-24

The time that food takes after it is picked does not depend on how full the bush or patch was. Four
places got that wrong; each now has a test.

| What | Before | Now |
|---|---|---|
| Nuts for the store | Cracked at the bush and again when eaten | Picked at 8,400 kcal/h, cracked at 6,000 when eaten |
| Nuts on a thin bush | Picking and cracking both slowed | Only the picking slows; a full bush stays at 3,500 |
| Nuts eaten while picking for the store | Eaten without cracking | Cracked at 6,000 kcal/h, taken off the picking |
| Roots in a thin patch, when choosing | At a third of a patch and roasted by hand, 200 kcal/h | 300 kcal/h; the digging itself was right |

People also learn now that their traps catch nothing and try again the next year, and expect the last
nuts on bushes they have not looked at as they do on those they have.

Alive at the end of each of ten years, and starved in it. P is a poor year for hazel:

| Seed | Before these four | With them |
|---|---|---|
| 1 | 40, 49, 54, P 15 (33), 9 (6), 10, 8, 10, P 8 (3), 8 | 40, 48 (2), 53, P 49 (3), 15 (29), 19, 19, 19, P 19 (1), 17 (5) |
| 2 | 40, 44 (1), 50, 49, P 18 (29), 10 (6), 12, 10 (1), 10, P 7 (2) | 40, 44, 48 (1), 49, P 50 (3), 22 (24), 24, 24, 25, P 26 |
| 3 | 39, 47, P 46, 49, 47 (5), 23 (22), 23 (1), 22, 23 (1), 21 (1) | 39, 47, P 46, 49, 51 (1), 30 (18), 33, 30 (3), 31, 31 |

After ten years 74 people live in the three valleys instead of 36, and 90 starved instead of 111. The
great hunger of seeds 1 and 2 now comes at the end of the winter after the poor harvest and in the spring.

What is in store when the nuts are over, of what people want:

| Seed | Year 1 | 2 | 3 | 4 | 5 |
|---|---|---|---|---|---|
| 1 | 24% | 39% | 41% | P 4% | 53% |
| 2 | 23% | 32% | G 59% | G 54% | P 8% |
| 3 | G 46% | 40% | P 10% | 38% | 22% |

G is a good year. In year 5 of seed 1 there are few people left to store for.

Adults hungry, as a share of their daylight in summer, autumn and winter of a poor year:

| Poor year | Before | With them |
|---|---|---|
| Seed 1, year 4 | 91, 87, 98% | 41, 20, 92% |
| Seed 1, year 9 | 18, 32, 97% | 36, 15, 43% |
| Seed 2, year 5 | 67, 79, 94% | 36, 18, 76% |
| Seed 2, year 10 | 30, 33, 61% | 22, 8, 67% |
| Seed 3, year 3 | 11, 4, 17% | 19, 5, 20% |

**The first poor year of seeds 1 and 2.** It begins with 1,900 and 2,800 Mcal in store, where people want
about 8,600: food for some 12 and 20 days. By the nut season nearly all of it is eaten. The poor harvest
leaves 350 and 770 Mcal. An hour of the best food, with the walk, gives half the grown people less than
340 to 480 kcal in spring and summer, 310 to 380 after the nuts, and 195 to 230 late in the next spring,
when the near lakes and patches are thin. In the nut season itself it is 590 to 760, and 1,650 to 2,900 in
that of the next year.

Sources added for step 19.16:

155. Simms, 1985: acquisition cost and nutritional data on Great Basin resources, tables 3 and 4. https://escholarship.org/content/qt9dm4z045/qt9dm4z045.pdf
156. Burdock root, food table at yazio.com.
157. Burdock, foragerchef.com; read as an excerpt.
158. USDA plant guide for *Typha latifolia*, citing Harrington 1972.
159. Bishop and others, 2022. https://doi.org/10.1007/s00334-022-00882-1 ; Kubiak-Martens, 2002. https://doi.org/10.1007/s003340200003 ; Buckley and others, 2023. https://pmc.ncbi.nlm.nih.gov/articles/PMC10582258
160. Acorn crops in poor years. https://doi.org/10.2478/fsmu-2023-0002
161. Oaks in Southampton over 27 years. https://pmc.ncbi.nlm.nih.gov/articles/PMC7787049
162. Kievman and others, 2025: Gambel oak, foraging only; read as an excerpt.
163. Mushroom yields and picking in Finland, Luke. https://jukuri.luke.fi ; Karstenia 18, 1978.
164. Nummi and Pöysä, 1995. https://ornisfennica.journal.fi/article/download/133889
165. BTO BirdFacts, mallard. https://www.bto.org/understanding-birds/birdfacts/mallard
166. Broods for each pair of mallards. https://doi.org/10.2981/wlb.2003.001
167. Distance at which water birds fly. https://pmc.ncbi.nlm.nih.gov/articles/PMC6634859
168. Basket traps of the Mesolithic, EXARC Journal. https://exarc.net/ark:/88735/10150
169. The Antrea net. https://en.wikipedia.org/wiki/Antrea_Net
170. Gillnet catches in Finnish lakes, University of Jyväskylä (JYU 200807035580); perch by the hectare after Vainikka and others, 2024, Fisheries Research 271, 106922.
171. Acorns, raw and dried, from the food tables of the USDA as given at https://en.wikipedia.org/wiki/Acorn and https://happyforks.com/food/acorns/4214

## Step 19.17: going to others for help, 2026-12-23

People driven by hunger go to a camp they know of, ask, and may come to live there ([spec](DELTA_SPEC_ASKING_FOR_HELP.md)).

| Quantity | Value | Source and range | Basis |
| --- | --- | --- | --- |
| Taking in people from elsewhere in hard times | The usual answer of someone of average kindness who is not hungry | Ju/'hoansi in hard times "would disperse and live with hxaro kin, contributing their hunting abilities and gaining the resources of their hosts" [172]; visits spread people over the food there was, and most visitors were brothers, sisters, parents or children of the hosts [173] | From sources that were read; the scale is a judgment |
| How seldom a plea is refused | One yes is enough; each person answers for themselves | 1 of 218 Maasai asked in an experiment refused to help [174] | Read; cattle herders, not foragers |
| Food for whoever asks | By the rules of step 19.1 | Mbendjele expect whoever has food to share it on demand [175] | Read |
| Work in return | Firewood a guest gives pays off what they owe, at the time it takes to gather | Guests hunted for their hosts [172] | Judgment |
| Sending guests away | Never | Only 14% of punishments among the Ju/'hoansi were aimed at able people who did not pull their weight, and one group of families was made to leave after months of tension [173] | Simplified: left out |
| `guest_days` | 5 | Partners were lived with "for months at a time" [172] | Judgment: the least time; a guest stays as long as anybody in the household is hungry |
| `fire_sight_cm` | 2.5 km | A candle at 2.6 km is as bright as the faintest star seen with the naked eye [176] | Calculated, not tested, and read as a search summary. A camp fire is far brighter, so this is cautious |
| `help_watch_days`, `help_again_days`, `welcome_minutes`, `endure_rule` | 3; 5; 120; 500 ± 250 per unit | None found | Judgment |

How far the smoke of a camp is seen by day was not found, so smoke is left out.

Two valleys over two years (730 days, 40 founders, measured on `95dc155` before it was joined):

| | Seed 3 before | Seed 3 after | Seed 5 before | Seed 5 after |
| --- | --- | --- | --- | --- |
| Starved, adults and children | 2 and 3 | 2 and 0 | 1 and 0 | 0 and 0 |
| Other deaths | 25 | 26 | 16 | 16 |
| Alive | 55 | 58 | 70 | 71 |
| Biggest camp | 20 | 37 | 25 | 43 |

Sources added for step 19.17:

172. University of Utah on Wiessner and Huang: money and hunter-gatherers. https://attheu.utah.edu/facultystaff/money-hunter-gatherers/
173. Wiessner, 2005: norm enforcement among the Ju/'hoansi Bushmen. https://doi.org/10.1007/s12110-005-1000-9
174. Lightner, Pisor and Hagen, 2023: need-based transfers among the Maasai. https://anthro.vancouver.wsu.edu/documents/769/LightnerPisorHagen2023.pdf
175. Lewis, 2019: sharing pleasures, on the Mbendjele. https://discovery.ucl.ac.uk/10177703/1/Lewis%202019%20Sharing_Pleasures_ch7.pdf
176. Krisciunas and Carona, 2015: at what distance can the human eye detect a candle flame? Read as a search summary. https://arxiv.org/abs/1507.06270

## Wear, mending and burial, 2026-12-23

What it does is in the [spec](DELTA_SPEC_WEAR_AND_BURIAL.md). The lifetimes themselves (`hut_days`, `bark_hut_days`, `post_house_days`, `hut_cover_days`) are not changed here. They are natural days: 180 of them are 44 days in a 90-day year.

| Setting | Default | Basis | Quality |
|---|---|---|---|
| `hut_fall_per_mille` | 500 | A shelter comes down once fewer than half its poles or ties are sound. Roofs sag and fall when the posts that hold them rot ([Friesem et al. 2014](https://edisciplinas.usp.br/pluginfile.php/4936226/mod_resource/content/1/Where%20are%20the%20roofs%20%28Friesem%20et%20al%202014%29.pdf)); no source gives a share | Estimate |
| Loss a day | So that an untouched shelter falls on the last day of its lifetime | Untreated stakes in the ground last one to four years ([Springer](https://link.springer.com/article/10.1186/s10086-021-01976-6), [US Forest Service](https://research.fs.usda.gov/treesearch/33204)), so half a year for a lean-to is short and 900 days for a house is inside the range | Derived |
| Poles, ties, bark and logs go at one pace | | No source separates them for a hut | Judgment |
| Loss of a ruin | The same pace | A birch log on the forest floor loses about 6.6% of what is left each year (Shorohova 2008), so thick wood lies far longer than this. Thin poles, sticks and bark go faster | Estimate, **too fast for the logs of a house** |
| `hut_mend_minutes` | 15 minutes (was 30; see [true times of handwork](#true-times-of-handwork-2026-12-26)) | To look it over and get at the bad parts, besides the work on each part | Estimate |
| `hut_unlash_per_mille` | 250 | Share of the work on a bark hut to take its sheets off whole and roll them up. Bark lodges of the Great Lakes were made for it: the sheets were rolled up and carried to the next camp and the frame stayed ([Woodland Indian education](http://www.woodlandindianedu.com/wigwamlonghouselodge.html), [Milwaukee Public Museum](https://www.mpm.edu/index.php/educators/wirp/great-lakes-traditional-culture/material-culture/housing-architecture), both read as search summaries). **No source found** for how long it took | Estimate |
| `hut_break_per_mille` | 100 | Share of the poles and sheets taken out of a shelter that breaks. Bark that dries without being held flat rolls up and is of no use any more (the same pages). **No source found** for a share | Estimate |
| `grave_minutes` | 240 minutes | A shallow pit for a grown body of 60 kg, and filling it, with an antler. **No source found** for how deep these graves were dug or how fast people dig with antler | Estimate |
| `grave_bare_hands_per_mille` | 2,000 | Twice as long without an antler. Red deer antler works as a mattock in replication ([study](https://www.researchgate.net/publication/367617837)) | Estimate |
| `grave_cover_minutes`, `grave_cover_wood` | 120 minutes, 40 kg | Branches and earth over a grown body | Estimate |
| `grave_away_cm`, `body_near_cm` | 40 m, 60 m | Early forager burials lie under or beside a camp ([review](https://pmc.ncbi.nlm.nih.gov/articles/PMC6971134)); Skateholm's 87 graves lie beside a settlement | Estimate |
| `body_minutes_per_day` | 60 minutes | As much as a whole life of comfort is worth to someone who has none | Judgment |
| `mourning_days` | 7 days | Grief brings tiredness and withdrawal ([study of people today](https://pmc.ncbi.nlm.nih.gov/articles/PMC3384448/table/T1)); no figure for foragers | Estimate |
| `graveside_minutes` | 30 minutes | | Estimate |
| A mound sinks in 2 years and is green in 1; leaves hide an unburied body in 60 days | Drawing only | | Estimate |

Sources were read as search extracts or in part, not in full.

Measured with wear and mending, before lifetimes went by the year: shelters stood four times as many days of a
90-day year as they do now, so mending should be a larger share of the work today; not measured again (`cargo run --release -p valley-cli --example wear`, wall times on a busy machine, no burial yet):

| Seed | Days | Alive (starved / deaths) | Build h | Mend h | Standing [L, B, H] | Empty [L, B, H] | Roofed | Wall s |
|---|---|---|---|---|---|---|---|---|
| 1 | 90 | 43 (1 / 2) | 38 | 4 | [0, 5, 0] | [0, 0, 0] | 13 / 43 | 40.5 |
| 2 | 90 | 43 (0 / 0) | 63 | 1 | [1, 9, 0] | [0, 0, 0] | 30 / 43 | 41.7 |
| 3 | 90 | 41 (0 / 1) | 19 | 1 | [4, 1, 0] | [3, 0, 0] | 13 / 41 | 69.8 |
| 4 | 90 | 43 (0 / 0) | 118 | 10 | [0, 10, 0] | [0, 4, 0] | 31 / 43 | 153.8 |
| 5 | 90 | 42 (1 / 1) | 54 | 3 | [0, 8, 0] | [0, 0, 0] | 25 / 42 | 91.1 |
| 6 | 90 | 41 (1 / 1) | 30 | 2 | [1, 4, 0] | [0, 0, 0] | 12 / 41 | 61.6 |
| 1 | 270 | 55 (1 / 5) | 629 | 55 | [2, 8, 6] | [21, 16, 2] | 54 / 55 | 337.0 |
| 2 | 270 | 48 (0 / 7) | 239 | 55 | [0, 13, 0] | [7, 9, 0] | 39 / 48 | 333.0 |

Mending stays a small share of building hours (21 h against 322 h over 90 days across seeds 1 to 6; 55 h against 629 h and 239 h over 270 days in seeds 1 and 2).

Building takes off around day 80 to 90, so how many have a roof on day 90 hangs on a few days and says little. Over
120 days in the joined valley, with wear and with next to none (`hut_fall_per_mille` at 999), the same build:

| Seed | Person-days under a roof, wear | none | Roofed on day 120, wear | none |
|---|---|---|---|---|
| 1 | 355 ‰ | 264 ‰ | 43 / 49 | 25 / 49 |
| 2 | 249 ‰ | 321 ‰ | 23 / 46 | 42 / 46 |
| 3 | 194 ‰ | 594 ‰ | 41 / 44 | 41 / 44 |
| 4 | 440 ‰ | 486 ‰ | 45 / 50 | 44 / 50 |
| 5 | 248 ‰ | 189 ‰ | 27 / 49 | 22 / 49 |
| 6 | 226 ‰ | 183 ‰ | 37 / 49 | 17 / 48 |

More in three valleys and fewer in three: six valleys show no lasting loss of roofs to wear, only that small
changes send a valley another way.

Five years of 90 days, seeds 1 to 3, with wear (joined at f24920c) and before it:

| Seed | Alive, wear | before | Starved, wear | before | Died, wear | before |
|---|---|---|---|---|---|---|
| 1 | 57 | 60 | 3 | 1 | 7 | 6 |
| 2 | 52 | 52 | 0 | 1 | 12 | 15 |
| 3 | 53 | 51 | 0 | 2 | 13 | 14 |

With burial as well (`--example wear`, 2026-12-24):

| Seed | Days | Alive (starved / deaths) | Build h | Mend h | Bury h | Roofed | Dead: buried, just died, never found | Median days to burial |
|---|---|---|---|---|---|---|---|---|
| 1 | 90 | 44 (0 / 1) | 70 | 3 | 0 | 32 / 44 | 0, 1, 0 | |
| 2 | 90 | 43 (0 / 0) | 63 | 1 | 0 | 30 / 43 | | |
| 3 | 90 | 41 (0 / 1) | 38 | 4 | 9 | 13 / 41 | 1, 0, 0 | 0.3 |
| 4 | 90 | 43 (0 / 0) | 118 | 10 | 0 | 31 / 43 | | |
| 5 | 90 | 43 (0 / 0) | 41 | 1 | 0 | 23 / 43 | | |
| 6 | 90 | 41 (1 / 1) | 37 | 2 | 0 | 14 / 41 | 0, 0, 1 | |
| 1 | 450 | 58 (3 / 12) | 512 | 109 | 115 | 55 / 58 | 12, 0, 0 | 0.4 |
| 2 | 450 | 53 (0 / 12) | 555 | 138 | 111 | 41 / 53 | 12, 0, 0 | 0.4 |
| 3 | 450 | 53 (1 / 15) | 492 | 113 | 123 | 52 / 53 | 15, 0, 0 | 0.3 |

Within five years someone had buried every one of the 39 dead, always in a pit. Branches are only used by
whoever has 40 kg of wood to spare and would have less work that way; so far that happened in the tests only, and
which of the two was missing in the valleys was not measured. That everybody is buried is more than the finds
suggest (loose bones in the waste at Vedbæk). A burial takes nine hours of work in all. About as many people live
and starve as with wear alone.

Speed: the first year of seed 2, twice each, took 16.4 s and 23.4 s with wear alone (f24920c) and 22.1 s and 18.4 s with burial, on a busy
machine: no difference that can be told from the noise. Nobody died in that year. Speed before wear is not
compared.

## Evenings by the fire, 2026-12-24

After dark people go and sit at one fire, their own camp's or another's, and tell each other what happened ([spec](DELTA_SPEC_EVENINGS.md)). Wiessner's paper itself was not read (it is behind a check for robots): her figures come from the press release and a review [177, 178].

| Quantity | Value | Source and range | Basis |
| --- | --- | --- | --- |
| Who sits together | Families keep their hearth; whoever likes the company at another fire better goes there | Ju/'hoansi hearths are one for each family, and people often gathered at one of them at night, up to 15 on most nights [177] | Read; how strongly company draws is a judgment |
| What is told at night | See below | Stories 81%, complaints and gossip 7%, economic matters 4%; by day 6%, 34% and 31% [177] | Read |
| Whom stories are about | People they know, living and dead | Mostly known people: hunts, marriages, births, getting lost, disputes, travels; told by men and women [177, 178] | Read |
| When people go to sleep | As before this step: 459 minutes asleep | 5.7 to 7.1 hours asleep, from about 3.3 hours after sunset (sources of step 17.3) | Read |
| How much there is to tell, and for how many days it is news | Death 100, 360 days; birth 100, 120; hunt 100, 30; journey 60, 20; gave or refused 40, 20; new skill 20, 10; catch 10, 3; picking 8, 2 | Set until people outweigh food, as above | Judgment |
| `tale_minutes` | 12, half to one and a half times | None found; Wiessner counted only talks of more than 20 to 30 minutes, which may hold several tales | Judgment |
| `hearsay_trust_per_mille` | 700, again for each further mouth | None found | Judgment |
| `tales_remembered`; what a good or bad word is worth | 60; 120 minutes of acquaintance | None found | Judgment |

Agta camps with more good storytellers cooperate more, and good storytellers are named nearly twice as often as people to live with [179]. Nothing in the simulation says so: it is something to look for.

**Six valleys (seeds 1 to 6), without evenings (`4694c8b`) and with them:**

| | 90 days, without | 90 days, with | 3 years, without | 3 years, with |
| --- | --- | --- | --- | --- |
| Alive, all six | 256 | 254 | 148 | 138 |
| Starved, all six | 0 | 1 | 253 | 253 |
| Minutes asleep; awake in the dark | 459; 288 | 458; 288 | 460; 280 | 460; 281 |
| Minutes in the dark with four or more others within 3 m | 0 | 63 | 20 | 118 |
| Skills of a grown-up | 12.5 | 10.5 | 21.0 | 20.7 |
| People a grown-up has spent over 5 days with | 9.3 | 11.7 | 53.9 | 46.3 |
| Wakes, all six | 2.16 million | 3.31 million | 54.0 million | 66.3 million |
| Processor time, all six | 262 s | 225 s | 5,575 s | 5,603 s |
| Peak memory, three valleys at once | 1,446 MB | 1,447 MB | 1,496 MB | 1,482 MB |

- **Lives:** no difference that six valleys can show. Single valleys swing by up to 18 people either way.
- **Skills spread a little slower at first.** People used to teach each other after dark from hearth to hearth, up to 20 m apart. Now they must sit at the same fire. With the old rule kept beside the gatherings a grown-up has 11.9 skills after 90 days. After three years there is no difference. The spread between valleys is wide (7 to 18 skills), so take these as rough.
- **What is told over three years:** births, deaths, hunts, skills and journeys 72%, who gave or refused 17%, food 7%. In the first 90 days, when little has happened yet, it is about 40%, 31% and 26%. Gossip stays above Wiessner's 7%: there are no marriages, disputes or adventures to tell of, and no jokes.
- **Stories outlive people:** after three years grown-ups hold tales of people now dead, passed on through up to seven mouths.
- **Processor time** was measured on a busy computer: trust the wakes, not the seconds. How fast places with food become known was not measured.

Sources added for this step:

177. University of Utah on Wiessner, 2014, Embers of society: firelight talk among the Ju/'hoansi Bushmen. https://www.eurekalert.org/news-releases/518005 ; the paper, not read: https://doi.org/10.1073/pnas.1404212111
178. Peaceful Societies, review of the same paper. https://peacefulsocieties.uncg.edu/?p=1001
179. Smith et al., 2017: cooperation and the evolution of hunter-gatherer storytelling. https://pmc.ncbi.nlm.nih.gov/articles/PMC5717173

## Step 19.16: weather, and what cold and wet do to people, 2026-12-24

The figures, with their sources numbered 1 to 16, stand in the [spec](DELTA_SPEC_WEATHER.md): the climate in section 1,
bodies in section 2, work in section 3. In short: the monthly normals of Karup in Jutland, summers up to 2 °C warmer; a naked
person at rest needs 60 kcal an hour at 27 °C and 192 at 5 °C, can shiver up to 3.5 times rest, and dies at 30 °C inside.

What rests on judgment alone: the sun (+10 °C at most), a camp fire (+10 °C on whoever sits by it, less in wind), what each
kind of roof keeps off, a bed of leaves (0.8 clo), what snow hides, and the rain that puts out a fire (3 mm in an hour).

Six valleys of 90 days, with weather and with `weather: false`, 40 founders:

| Seed | Alive without | Alive with | Frozen | Starved | Wood burned without / with, kg | Shelters without / with |
| --- | --- | --- | --- | --- | --- | --- |
| 20260813 | 42 of 42 | 21 of 42 | 21 | 0 | 14,932 / 12,358 | 12 / 11 |
| 1 | 44 of 45 | 36 of 45 | 9 | 0 | 13,365 / 12,789 | 7 / 13 |
| 2 | 43 of 43 | 26 of 41 | 12 | 3 | 13,262 / 10,064 | 10 / 13 |
| 3 | 41 of 42 | 27 of 43 | 15 | 0 | 11,682 / 15,677 | 13 / 10 |
| 4 | 43 of 43 | 12 of 42 | 26 | 4 | 11,426 / 8,262 | 17 / 9 |
| 5 | 43 of 43 | 15 of 41 | 26 | 0 | 12,953 / 11,866 | 6 / 6 |

Three valleys over four winters (360 days), alive at day 90, 180 and 360:

| Seed | Without | With | Frozen in all | Starved | Died of thirst |
| --- | --- | --- | --- | --- | --- |
| 20260813 | 42, 49, 50 | 21, 2, 3 | 40 | 1 | 2 |
| 1 | 44, 51, 56 | 36, 42, 3 | 20 | 19 | 9 |
| 3 | 41, 46, 47 | 27, 30, 10 | 23 | 8 | 5 |

Nearly all who freeze do so between days 33 and 60 of a year, naked, by a lit fire, in wind at 1 to 6 °C, and most of them
without a roof. A naked body there loses more than shivering makes, as the sources say. What was open to them: a bed, somebody
to lie beside, the fire, wood, and for whoever had found out how, a lean-to or a bark hut. Nobody could dress: these valleys
had no clothes yet. The weather was not softened for this.

**With clothes** (sources 17 to 21 of the spec) the same six valleys had 22, 36, 26, 27, 12 and 15 alive after 90 days: next to
no difference. Nobody knows clothes in the first winter, and later few have them. Most learn of the cape, but a valley takes only
45 to 59 deer in ten years, a cape of hare skins has to be sewn, and in most valleys only a few people wear one.

**Ten years of 90 days**, joined with burial, wear and evenings by the fire (`67dae83`), with weather and clothes, at `b9f216a`:

| Year | Seed 1: alive (frozen, starved, thirst, other) | Seed 2 | Seed 3 |
| --- | --- | --- | --- |
| 1 | 34 (11, 0, 0, 0) | 30 (12, 0, 0, 0) | 39 (5, 0, 0, 1) |
| 2 | 36 (0, 2, 1, 1) | 36 (0, 0, 0, 0) | 26 (8, 6, 3, 1) |
| 3 | 16 (7, 10, 3, 2) | 41 (0, 0, 0, 1) | 4 (5, 12, 3, 3) |
| 4 | 7 (2, 7, 2, 0) | 41 (0, 0, 0, 2) | 4 (0, 0, 0, 0) |
| 5 | 6 (0, 0, 0, 1) | 17 (14, 8, 5, 2) | 6 (0, 0, 0, 0) |
| 6 | 6 (0, 0, 0, 0) | 18 (0, 0, 0, 0) | 6 (0, 0, 0, 0) |
| 7 | 5 (1, 0, 0, 1) | 20 (0, 0, 0, 0) | 6 (0, 0, 0, 0) |
| 8 | 6 (1, 0, 0, 0) | 16 (4, 0, 0, 0) | 7 (0, 0, 0, 1) |
| 9 | 7 (0, 0, 0, 0) | 18 (0, 0, 0, 0) | 7 (0, 0, 0, 1) |
| 10 | 7 (0, 0, 0, 0) | 5 (9, 3, 1, 2) | 8 (0, 0, 0, 0) |
| All | 22, 19, 6, 5 | 39, 11, 6, 7 | 18, 18, 6, 7 |
| `67dae83`, without weather | 29 alive | 44 alive | 57 alive |

Without weather 65 starved in the three valleys together; with it 48 starved and 79 froze. Of the 79, 66 froze between days 40
and 69 of a year and 28 in the first winter. Each valley still lost most of its people in poor nut years (seed 1 in the third and
fourth, seed 2 in the fifth and tenth, seed 3 in the second and third), when cold, hunger and thirst came together. Before `b9f216a`
109 froze and 31 starved, and 8, 3 and 4 were alive at the end: turning back when chilled saved people from the cold, not the
valleys. Three valleys show how large the toll is, not which year it falls in.

**The three collapse winters, person by person** (at `5763f6c`: seed 1 year 4, seed 2 year 10, seed 3 year 3; 93 deaths). 49 froze,
26 starved, 14 died of thirst and 4 of something else.

- *A fault, mended in `b9f216a`.* 12 of the 38 frozen from 4 years up died on the way to or from asking another camp for food. They
  had set out while warm and did not turn round when chilled, though a fire burned at home. Now they do.
- *The rest froze at home or on the way there*, 17 beside a dead fire. In a winter night of 15 to 17 hours a fire burns about a kg an
  hour. People came home at dusk with 8 to 16 kg, so it went out 2 to 8 hours before dawn. Dead wood was never short: 40 t or more lay
  within 300 m. The hungry look for food first, and people are hungry from about 90% of their fat.
- *Beds and roofs* went as the winter wore on. None of the 38 had a full bed of leaves, 2 had one of hare skins, and 23 had no roof. When a camp moves both stay
  behind. Who has less than a quarter of their fat left looks for food before leaves, and by late winter the leaves have rotted.
- *A fire alone is not enough* for somebody naked and nearly without fat: they shiver less, and cool slowly beside it.
- *Thirst.* All 14 were children of 0.2 to 2.6 years whose mother was dead. They cannot walk to water, and only a mother's milk or
  being carried there gives them any. Nobody older died of thirst. People drink from a frozen lake as if it were open.
- *Afterwards* one or two women are left. They are well fed, but a woman bears a child about every 2.75 years while the last one
  lives, several of the children die, and those that live are 8 at most by the end of the run. So nobody new becomes a parent.

**Wood for the night before food** (`6946070`, after the table above). Whoever expects a night that would freeze them, and has too little
wood at home to last until dawn, now fetches wood before they look for food. Those with a quarter of their fat or less, or with a
family to feed at once, keep the old order. Counted once, from traces of the same three valleys: 75 froze, 56 starved and 19 died of
thirst in ten years, and 3, 10 and 5 were alive at the end. The fingerprints, the whole core suite and clippy were not run with it.

*Fires still go out*: 167 times in the frost against 186, and 1,172 dark hours against 1,310 (camps only). At noon before such a night,
the people of those camps (706 person-days) did not fetch wood because

- 437 did not expect to freeze: they judge by the last nights and by their bed and roof;
- 179 thought there was enough. The pile did cover the night at noon, but in the afternoon the fire burned 4 to 8 kg of it;
- 65 had a quarter of their fat or less, 17 had a family to feed, and 8 were chilled and warming up.

*Who still froze beside a dead fire*: 28 of the 57 frozen from 4 years up. 21 had a quarter of their fat or less. The other 7 had 56 t
of wood or more within 300 m, and all lived alone. Four of them died in air of 7 to 12 degrees, two of these soaked. Three died in
colder weeks, after 6 to 16 hours of their last day "warming up", two of them with no fire and no wood at all.

*Two faults mended after these counts*, not counted again. Whoever is chilled, has nothing to burn and more than a quarter of their fat
now fetches wood by day, with or without a bed; before, a bed was enough to lie down in. And the wood they want before a freezing
night counts what the fire burns until dark as well as until dawn, by the fire's own rate.

**A night of shivering has its price** (day 208 to 234 of seeds 3 and 20260813, where in the third winter everybody or all but one
died). By day, whoever had too little wood for the night mostly "feared no frost": naked at 0 °C they could just live by shivering, at
up to 250 kcal an hour for some 15 hours, and so they fished on for hours, though an armful of sticks takes 10 to 20 minutes.
Now they weigh the two. By the heat formula a fire saves a naked sleeper of 60 kg about 80 kcal an hour and one in a whole bed 40,
in frost as at 10 °C. No new number. Camp fires in that frost burned about 90% of the time (45 to 75% in the worst weeks before), and 14
instead of 39 and 20 instead of 34 froze that winter. These counts are from before people carried that wood home ahead of looking for
food; since then 3 and 0 people live through that winter, so the rule does not save such valleys. Over twelve valleys of three years it
makes no clear difference: 387 alive without it and 383 with it, 254 and 269 dead. Most of the others starve: the stores that autumn
held 28 and 11% of what they had the year before.

**Founders who know how to hunt** (Lorenzo, 2026-12-28). While hunting had to be found, nobody in these two valleys hunted for a single
day in ten years. One run each of ten years, seeds 3 and 20260813:

| | Hunting to be found | Founders know it |
|---|---|---|
| Alive after year 3 | 3 and 0 | 23 and 3 |
| Alive after year 10 | 4 and 0 | 20 and 1 |
| Deer killed in ten years | 0 and 0 | 65 and 13 |
| Venison in the food | none | 4.0 and 0.3% |

Single valleys swing widely, so what this does for survival is not settled by two.

*A cape was put off for weeks; mended after these counts*, not counted again. Read from the code: with a deer hide it takes five hours
at home, four to scrape it and one to cut it, but by day it came after nearly everything, and in the evening whoever shivered and had
a bed lay down instead. Now whoever would freeze in the night, has more than a quarter of their fat and can make a cape does so after
wood and bed, before the roof (which takes days) and before food. Whoever shivers does it instead of lying down if the fire is warm
enough: sitting there they lose no more than the 250 kcal an hour that shivering can make, and they are not chilled through.

**Hides in ten years** (seeds 1 to 3). Of 13, 81 and 13 deer hides 10, 59 and 7 were taken, and 3, 22 and 6 rotted with the carcass. 3, 55
and 6 were sewn or lost with their owner, and 7, 4 and 1 were still kept. None became bedding; only hare skins do. On 23 frosty
person-days somebody who knew the cape had a deer hide and no cape yet; whether they were at work on it was not looked at. Two
people froze who knew the cape and had 27 and 12 hare skins in their bed. A hare skin is 8 dm2 and a cape takes 100, so a dozen must
be sewn together, and neither knew the awl. Nobody can wrap a loose skin round themselves: the simulation has no such thing.

**A small camp until midwinter** (8 founders, seeds 1 to 4, 40 days, no births): 8, 7, 8 and 8 alive. Everybody had a bed and,
in a camp, a fire; nobody had clothes or a roof. By day 20 they had 120,000 to 174,000 kcal of nuts. In the frost they burn 32,000
to 38,000 kcal a day together, against 19,000 without weather (seed 1), so in three of the four the store was empty by day 40, with 79% or
65% of their fat left. Of the daylight from day 15 to 27 grown-ups spent a third to over half on nuts for the store and 15 to 25%
at rest and full (seeds 1 and 2); from day 28 on a third by the fire and the rest mostly on fishing and late nuts. The one who died
lived alone, hungry and without wood: they picked nuts two days running, 9 hours a day, and lay down on a thin bed at 9 °C with no
fire. It rained that night. Eating comes before wood, and people judge their bed by how cold and windy the last nights were, not
how wet. That is how people choose here, and it was left as it is.

**What it costs to run.** A person's day takes about as long to simulate as before: 90 days took 25, 33 and 16 s with weather
(23 to 28 people) and 23, 27 and 22 s without (42 to 44). Drawing a frame takes 1.7 to 4.9 ms, by view; it was not measured
against a build without weather.

In `tests/fingerprints.rs` only the valleys of forty have weather. The small ones run without it, as their checks need camps and
stores that last to day 40.

## Taking in orphans (step 19.18)

No new number. Two assumptions beyond those in [the plan](DELTA_SPEC_ORPHANS.md), neither from a source: a woman has milk for another's baby
if she bore or nursed a child within the last day, and a house with nobody who nurses refuses a baby under six months.

Counted over ten years on seeds 1 to 12 (`crates/valley-cli/examples/orphans.rs`), before this step and after it. "Through" is alive a year
after the loss; the rest died, but for a few too recent to tell.

| Lost | Age at the loss | Before: through | After: through |
| --- | --- | --- | --- |
| both parents | under 6 months | 0 of 6 | 2 of 8 |
| both parents | 6 months to 3 years | 0 of 65 | 19 of 75 |
| both parents | 3 to 14 | 1 of 5 | 1 of 9 |
| the mother only | under 6 months | 0 of 21 | 1 of 17 |
| the mother only | 6 months to 3 years | 22 of 91 | 38 of 93 |
| the mother only | 3 to 14 | 3 of 19 | 2 of 17 |

No child over six months died of thirst any more while their father lived. Of the 69 who lost both and died, 46 died of thirst; in a trace made before the last fixes most of those lay away from camp with nobody near.
At the end 152 people were alive in the twelve valleys, against 183 before: fewer in six, more in four, the same in two. Two valleys (3
and 6) make up 30 of the 31. That can be chance, or the cost of raising more children; twelve valleys do not tell.

## Influence (step 20)

No new number. Assumptions, none from a source: what was seen fades like a tie (half in 180 days); it is seen from 30 m; a kilocalorie seen
counts as much as one's own; with no record on either side each view counts half; an unknown place is taken to be like the present home.

Counted over one year of 90 days on seeds 1 to 3 (`crates/valley-cli/examples/influence.rs`), before this step and after it. A follower is a
household that moved on somebody else's proposal.

| | Before: 1, 2, 3 | After: 1, 2, 3 |
| --- | --- | --- |
| Alive, of all who ever lived | 42 of 43, 41 of 41, 42 of 43 | 42 of 44, 41 of 41, 41 of 42 |
| Moves | 88, 71, 48 | 62, 52, 69 |
| of the whole camp | 1, 4, 2 | 2, 0, 3 |
| that split a camp | 51, 31, 21 | 31, 24, 31 |
| back to within 500 m of a home left in the last 60 days | 36, 29, 20 | 20, 14, 25 |
| Households that followed | 58, 48, 40 | 32, 24, 44 |
| Share that followed the most followed person | 24%, 17%, 20% | 28%, 17%, 14% |
| the same parties dealt out at random | 15%, 16%, 16% | 31%, 20%, 13% |
| how often chance gives as much | 1%, 49%, 19% | 100%, 100%, 56% |
| Fat of followers 30 days after a split, kcal | -4,952, -2,669, -1,270 | -1,375, -2,112, -1,043 |
| Fat of those who stayed | -4,118, -3,559, -1,380 | -2,681, -1,248, -829 |
| Households living with someone, correlated with their fishing skill | 0.11, -0.03, -0.12 | 0.10, 0.04, 0.01 |
| correlated with food they gave | 0.06, 0.19, 0.40 | 0.22, 0.31, 0.39 |

Against the plan's list of what would mean that it is not working:

- **Say is no different from chance: yes, in all three.** Households go in parties, so parties are dealt out whole. Dealt one household at a
  time, say looks concentrated in seed 1, but that is one party of many.
- **One person holds it for life: no.** Another person was most followed in the second half of the year.
- **Followers are hungrier afterwards than those who stayed: not shown.** A little thinner in seeds 2 and 3, fatter in seed 1, on 10 to 47
  households each. Those who stayed were counted, not those who were asked and declined.
- **Camps stop splitting, or go to and fro.** They still split. A third of moves went back near an earlier home, against two fifths before.
- **Old people are never followed: cannot be told.** Nobody was 50 or older.

Why, as far as it was looked at: a proposer's word weighed 11 to 17% with the households that came and 8 to 10% with those that did not.
So it points the way the plan meant, but little. People see all of their own food and only some of another's. And 63 of the 100 followers
moved within the first 15 days, when nobody had seen much of anybody.

Food seen of a person hardly matched their fishing skill (correlation 0.16, -0.03 and -0.06), less than the "noisy" of the source. Fishing
is only one of the kinds of food work in it. Among households asked where a party formed, 77%, 71% and 61% came. The most followed were declined by
none of 9, 4 of 8 and 4 of 11. They were given 2,258, 307 and 0 kcal against 2,191, 3,084 and 1,883 for the mean grown-up, gave 2,920, 3,996
and 0 against about the same means, and had 0.5, 2.0 and 1.2 times the mean store.

Three valleys for one year are few, and nothing was tuned. The ten-year run is still to be done, and it should be counted again after roles
and deals.

**What it costs to run.** `valley-cli bench --days 90`, by turns on the same busy computer: 1,090 and 1,119 ms a day before, 856 and 769 after.
Each wake-up is quicker too (4,700 to 4,800 a second before, 5,600 to 6,200 after), as an evening's estimates are now kept. The histories differ.
At the end of that run 273,000 kcal were stored against 535,000 before, with the same 42 alive; why was not looked at.

## The bark bucket

One year of 90 days on seeds 1 to 4 (`crates/valley-cli/examples/to_water.rs`), before this step and after it. Nothing was tuned to these.

| | Seed 1 | Seed 2 | Seed 3 | Seed 4 |
| --- | --- | --- | --- | --- |
| Buckets made | 65 | 64 | 62 | 58 |
| Days a household had one | 86% | 83% | 83% | 87% |
| Times one was filled | 1,147 | 1,144 | 1,141 | 1,119 |
| Litres poured in, drunk from, spilled | 4,588, 4,425, 145 | 4,576, 4,393, 145 | 4,564, 4,412, 131 | 4,472, 4,313, 137 |
| Drinks at a shore, before and after | 13,989, 10,470 | 14,601, 9,761 | 14,447, 9,404 | 14,965, 10,072 |
| Minutes a grown-up walks to water a day, before and after | 6, 3 | 7, 2 | 6, 3 | 6, 2 |
| Litres drunk in all, before and after | 10,480, 10,868 | 10,603, 10,385 | 10,404, 10,117 | 10,757, 10,329 |

The walk to the water counts with the bucket or without it. The way home with a full one is not in these minutes. The lives go differently once there are buckets, so the last row is not the same people doing the same things.

**Most households have one, more than was expected.** An hour of work over 60 days is paid back by a little more than a minute saved a day, and people walked more than that. Nobody gets a bonus for it.

Speed over 90 days (`valley-cli bench --days 90`), taken by turns: 327 and 328 ms a simulated day before, 303 and 296 after. It was not worked out where the gain comes from; the people also lived differently.

## True times of handwork, 2026-12-26

The owner saw people take ten minutes over three sticks and a quarter of an hour over a trap ([plan](DELTA_SPEC_TIMINGS.md)). Every time of
handwork was gone through once more against what the viewer draws, for a practised person with flint tools, without the walking and the
gathering that the engine charges for by themselves. "Measured" means that somebody timed the work; "estimate" is a judgement and no source
was found. Pages marked with a star were read only as a search summary.

| Thing | Before | After | Why | Basis |
|---|---|---|---|---|
| Trap (`trap_build_minutes`, `trap_reset_minutes`) | 30 minutes, set again 5 | 6 to make, 2 to set; 10 with picking up the wood | Five short logs bound by two sticks: 3. Three trigger sticks trimmed: 3. Propped up and set: 2, the first time as well as again. One man builds 8 to 12 deadfalls a day with an axe, with the poles to look for and the round to walk, and a mink trap of chopped logs takes an hour [180]; a small one on sticks takes "minutes", about 70 in half a day [181]* | Estimate between the two |
| Cooking spit | 10 | 3 | Two forks pointed: 1. Pushed in: 1. The third laid across: 1. Its wood is fetched as work of its own, so looking for it was counted twice | Estimate |
| Drying rack | 60 | 25 | 9 sticks and about 12 ties are drawn. Four legs pointed and pushed in: 6. The rest at a minute and a half a tie. Peeling the strips is work of its own | Estimate |
| Lean-to, each m² | 20 | 12 | About 15 poles and a dozen ties for one sleeper: 28 minutes instead of 48. A guide allows 8 minutes for ridge and ribs [182], but does not say who timed it | Estimate |
| Mending a shelter, before any part of it | 30 | 15 | Lift the cover off the bad place and lay it back | Estimate |
| Bark tray | 30 | 15 | One sheet cut to size, four corners folded, holed and tied. The bark and the cord are work of their own | Estimate |
| Carrying strap | 30 | 10 | Four metres of cord that is twisted already, doubled and knotted | Estimate |
| Skin and gut a hare | 15 | 8 | 10 minutes each in a poor place, 3 to 5 with practice, both with a steel knife [183] | Timed by its writer, slowed for flint |
| Scrape and stretch a hare skin | 30 | 20 | A deer hide takes 240 here and is some twelve times as large; stretching it out comes on top | Derived |
| Pole for a throwing spear | 30 | 15 | Cut a sapling 3 cm thick, trim and peel it | Estimate |
| Throwing spear, from the pole | 90 | 60 | Charring and scraping a point by turns took 45 minutes against 2 hours of carving; browning thin rods took 30 [184] | Measured, with some time for smoothing |
| Fishing spear | 90 | 60 | The pole, 15, and the point, 45 [184] | Measured in part |
| Net, each m² | 150 | 60 | A mesh of 6 cm has about 280 knots in a m². A maker of nets ties about 350 an hour [185]* | Measured, slowed for cord twisted by hand |
| Nooses, a row | 45 | 25 | A dozen loops tied along one line | Estimate |
| Picking leaves (slower) | 120 kg an hour | 60 | Growers who cut leafy branches get 11 to 30 kg an hour, sorting and transport included [73]. Four times the best of them was too fast; twice allows for what they do besides | Derived |

Looked at and kept:

| Thing | Time | Why |
|---|---|---|
| Store floor | 20 minutes | 25 sticks and 36 short ties drawn: 20 seconds each |
| Crib walls | 40 | 8 stakes to point and drive, 20 sticks to stack, 16 ties |
| Bow, from the stave | 1,500 | One bow made with stone tools at Kierikki took its maker 23 hours and its string 7 more, by his own estimate [186] |
| Stave | 45 | Fetching one took 3 hours there with looking for it and carrying it home [186], which are walks here |
| Arrow | 150, and 4 to cut the shoot | The first one there took 10 hours, 4 of them on the shaft, with a ground slate head and string [186]; ours is a pointed shoot |
| Cord | 300 cm an hour | About ten feet an hour [77] |
| Digging stick | 30 | Its point is hardened in the fire, which alone takes most of it [184] |
| Basket trap | 480 | A section of a lath fish screen took 20 minutes of fetching, 440 of making and 30 of putting up [187]* |
| Deer hide, cleaned and softened | 240 and 480 | Accounts differ from two hours of softening a hide for a professional* to far longer for beginners with flint* |
| Bark hut, each m² | 80 | One family's dwelling is about one day's work of eight hours in all [188]*. Four sleepers come close to that |
| Post house, axes, felling a log, clothes, grave, flakes, nettles, strips, picking up sticks, hanging fish, cooking | As before | Sourced earlier, or nothing better was found |

Four valleys of 40 people over the first five days, looked at every minute, one run each before and after. Minutes a person a day, seeds 1 to 4:

| Work | Before | After | One piece, before and after |
|---|---|---|---|
| Building a trap | 30, 41, 40, 49 | 16, 20, 14, 17 | 32 and 10 minutes |
| Frame of a lean-to | 21, 21, 24, 21 | 15, 14, 13, 13 | 44 and 27 |
| Making a spear, thrown or for fish | 20, 23, 22, 25 | 15, 21, 17, 16 | 90 and 60 |
| Cutting a pole | 7, 9, 8, 10 | 4, 5, 5, 5 | 25 and 14 |
| Cooking spit | 1.9, 2.2, 2.1, 1.9 | 0.6, 0.7, 0.6, 0.5 | 11 and 3 |
| Gathering leaves | 9, 9, 7, 8 | 16, 17, 11, 16 | 6 and 10 |
| Checking traps | 8, 15, 11, 14 | 15, 22, 16, 21 | 8 and 8 |

As a trap costs less, people build more: 974 stood after five days before, 1,338 after. The time that is saved went mostly into waiting for
deer. Building was slow because of the numbers and not because of waiting: a trap was built in 1.2 to 1.3 goes, and a rack begun again by the
same person went on where it was. A lean-to is broken off two or three times while its poles are fetched. Nothing was tuned in answer.

180. Harding, Deadfalls and Snares, trappers' letters, the first 200,000 characters read. https://gutenberg.org/files/34110/34110-h/34110-h.htm
181. Paiute deadfall, a trapping site without a source of its own; read as a search summary.
182. A guide to a shelter in twenty minutes; nobody is named who timed it. https://dev.to/sikhoai/build-emergency-shelter-in-20-minutes-survival-guide-2mpi
183. Smallholders on how long they take to kill and butcher each animal. https://permies.com/mobile/t/96973/TIME-animal-species-killing-butchering
184. Ennos and Chan, 2016: fire hardening spear wood does slightly harden it, but makes it much weaker and more brittle. https://pmc.ncbi.nlm.nih.gov/articles/PMC4892246
185. Traditional Arts Indiana on the net makers Danny Cain and Ervin Garrison; read as a search summary. https://traditionalarts.indiana.edu
186. Neolithic bow build at Kierikki Stone Age Centre, table 1. https://exarc.net/sites/default/files/2026-02/Neolithic%20Bow%20Build%20at%20Kierikki%20Stone%20Age%20Centre%20%28FI%29%20_%20The%20EXARC%20Journal.pdf
187. The lath screen of a fish weir made at Kierikki; read as a search summary. https://exarc.net
188. Morgan et al., 2018, on the work in a family's dwelling; read as a search summary. https://core.tdar.org/document/450970

## The ground of a camp, 2026-12-26

Sources are in [DELTA_SPEC_CAMP_CARE.md](DELTA_SPEC_CAMP_CARE.md). They say what people did, but give no speeds or weights, so every number
here is an estimate.

| What | Value | Why |
|---|---|---|
| Ground looked after | 4 m round the fire, 50 m² | Room for the ring of sitters and to walk behind them |
| Low plants on it | 0.5 kg a m² | A thin woodland floor |
| Clearing | 1 m² a minute | Pulling and kicking away loose growth by hand, about 60 m² an hour |
| Picking up rubbish | 0.5 kg a minute | A handful at a time |
| Treading | 1% of the plants left a day for each who lives there | Ten people wear it half bare in a week |
| Growing over | All of it in half a year, in the season of leaves | Weeds on bare soil |
| Shells and bones | 550 g of a kilogram of nuts, 150 of fish and hare, 200 of duck, 100 of roots and eggs | Shells are over half the weight of a hazelnut. Only what is eaten in the camp |
| Rotting of rubbish | The part that would be all of it in a year | |
| Settling in | People put up with 14 times as much on day 1, twice as much on day 7, and the usual from day 14 | Rubbish is left lying in stays up to a week or two |
| A log | 12 kg, 2 m, two people, 5 minutes, 3 years | 11 cm thick at 600 kg a m³ |
| Bare ground under a sitter | Half of what it costs a sleeper | About half as much of them touches it |

## Wading and swimming, 2026-12-27

All read as search summaries, not in full. The rows for wading are in the tables above.

Swimming for fun, in `swimming.rs` and `heat.rs`. No source was found on how often foragers swim for pleasure, so how often it happens here is a result and has nothing to be checked against.

| Number | Value | Evidence | Status |
| --- | --- | --- | --- |
| `COLD_WATER`, `MILD_WATER` | Nobody goes in for fun at 14 °C, nobody is put off at 22 °C | Cold shock is strongest in water of 10 to 15 °C [193]. Germany counts bathing days from water of 15 °C [195], races ask for wetsuits below 18 °C [194], and bathers at a lake called it comfortable above 21 °C [196]. Polish lakes pass 18 °C in their season [197]. | Between the sources |
| `WARM`, `HOT` | Air and sun together: no wish to cool down at 20 °C, all of it at 30 °C | None | Estimate |
| `IN_WATER_CLO` | 0.46 clo in all, whatever is worn | Set so that somebody at easy work loses heat in water below about 25 °C, as was measured [193] | Fitted to one source |
| `SHIVERS_BELOW` | Out at 36.5 °C inside, half a degree down | None; well above the 35 °C that counts as too cold | Estimate |
| `FILL_MINUTES`, `SPELL` | An hour in the water at most, thought over every 10 minutes; as keen as ever a day later | None | Estimate |
| `AFLOAT_PERCENT`, `OUT_CM` | They go in where the water within 10 m of the bank gets as deep as 40% of their height | None; about the top of the thighs, enough to lie in it and kick | Estimate |
| `SHADE`, `UNDRESSING`, `WALK_PER_KM` | 300, 100 and 1,000 thousandths of the best swim | None | Estimate |
| Energy | The rate of gathering | Leisurely swimming is 6.0 MET [192], but people here stand about for part of it | Rough |

189. US National Park Service on crossing streams. https://www.nps.gov/kaww/stream-crossing-safety.htm and https://home.nps.gov/articles/safe-river-crossings.htm
190. Appalachian Trail Conservancy and Green Mountain Club on crossing streams. https://appalachiantrail.org/explore/plan-and-prepare/hiking-basics/safety/river-and-stream-crossings/ and https://www.greenmountainclub.org/education/hiking-101-vermont/safe-water-crossing/
191. Arrighi, Oumeraci and Castelli 2017, on people losing their footing in floods. https://hess.copernicus.org/articles/21/515/2017/hess-21-515-2017.pdf
192. Compendium of Physical Activities, water activities, code 18310. https://pacompendium.com/water-activities/
193. A review of cold water and exercise in Extreme Physiology & Medicine. https://link.springer.com/doi/10.1186/2046-7648-3-12
194. World Aquatics on wetsuits in open water. https://www.worldaquatics.com/news/4479872/
195. German Environment Agency, bathing temperatures as an indicator for tourism. https://www.umweltbundesamt.de/en/monitoring-on-das/cluster/tourism-industry/tou-i-1/indicator
196. Bathers at Lake Balaton and the warmth of its water. https://www.mdpi.com/2073-4433/16/4/387
197. The warmth of lakes in Poland in the bathing season. https://apcz.umk.pl/BOGPGS/article/view/15726

## Staying dry, 2026-12-26

Constants in `staying_dry.rs` and `damp.rs`. Only two of them lean on something published; the rest are marked as estimates.

| What | Number | From |
| --- | --- | --- |
| Rain that soaks a bed through | 17 mm | Litter of spruce, beech and oak holds about 2 l a kg of dry leaves (abstracts on forest litter in the Alps, seen as search results and not read in full; another study gives 1.4 to 4.2). 10 kg on 1.2 m² |
| Drying of soaked firewood | 6 mm of water at 0.04 mm an hour at 0 degrees, 0.12 at 16: two to six days | "A couple of days to a week" for seasoned wood that was rained on, on firewood sellers' pages. The mm are an estimate |
| Drying beside a lit fire | twice as fast | Estimate |
| Rain that soaks a pile of sticks | 6 mm | Estimate |
| Rain that wets a heap of nuts | 5 mm | Estimate |
| Warmth a soaked bed keeps | half | Estimate. Insulation soaked through loses 30% in clothing on a manikin (15 to over 30% in liferafts; an old army report has 3.36 clo falling to 2.26) [200]; whether they count the heat that drying takes was not checked. No figure for leaves under a sleeper was found |
| Drying of a soaked bed | 17 mm at 0.09 mm an hour at 10 degrees, twice that by a fire: eight days, or four | The rate is the estimate above. By the fire it takes about 0.2 kg of water an hour out of 20 kg, a small part of what a fire of 1 kg of wood an hour gives off |
| Rain that soaks the skins of a bed | 1.7 mm | Estimate: ten soft skins weigh 1 kg against the 10 kg of leaves they do the work of, and hold as much for their weight. They dry in under a day |
| Wet wood that goes into boiling off its own water | half | Estimate. By the heat of evaporation alone it would be about 15% at equal weights of wood and water; the rest is smoke and wood that will not catch |
| Drying that an hour of rain costs a skin | 2 hours | Estimate: that hour, and the one that dries it again |
| Rain below which things dry | 0.1 mm an hour | Estimate |
| Room under a roof | the floor beside the beds, 0.5 m high; 3 l a kg of sticks, 5 l a skin in its hoop | Estimate |
| People who sit where one sleeps | 2 | Estimate |
| Water that bothers as much as the best company pleases | 150 ml an hour more than dries | What skin holds, in Step 19.16's weather; the comparison is an estimate |

Measured on seeds 1 to 4 for eight days, person-minutes sat by the fire in rain of 0.5 mm an hour or more: 0 / 0 / 0 / 3,290 before and
0 / 0 / 0 / 50 after. In rain of 0.1 to 0.5 mm: 0 / 11,740 / 0 / 0 before and 0 / 12,540 / 0 / 0 after, as the fire dries people as fast as
that wets them. One wet spell in one valley is little to go by.

200. Studies of wet clothing on thermal manikins, read as search summaries only. https://www.sciencedirect.com/science/article/abs/pii/S0360132324011417, https://www.researchgate.net/publication/267605180, https://apps.dtic.mil/sti/tr/pdf/AD0099563.pdf

### Wet skin, 2026-12-27

| What | Number | From |
| --- | --- | --- |
| Heat that drying takes from the body | 0.58 kcal a ml, times (air and cover) / (flesh, air and cover) | In Gagge's two-node model evaporation is taken from the skin, and heat reaches the skin through the flesh [208] |
| How long a naked man lasts | 1.8, 2.5, 4.1 and 9 hours at -30, -20, -10 and 0 degrees in air that moves 1 km an hour, over a day at 10 | Tikuisis 1995, read as a search summary only [209]. A test holds the valley to within a factor of two of it |
| Shivering below a fifth of the fat | 150 kcal an hour against 250 | Estimate, no source |

208. Code of pythermalcomfort, Gagge's two-node model. https://pythermalcomfort.readthedocs.io/en/latest/_modules/pythermalcomfort/models/two_nodes_gagge.html
209. Tikuisis, 1995. Predicting survival time for cold exposure. https://pubmed.ncbi.nlm.nih.gov/8530210/

## How rarely things are found, 2026-12-26

These replace the rates of ideas in step 19.10 and the later steps for everything founders do not bring. The rates, how often each occasion comes and the measurements are in [DELTA_SPEC_INVENTIONS.md](DELTA_SPEC_INVENTIONS.md).

| What | Value | Source | Quality |
|---|---|---|---|
| A plain thing | One person in 40 thinks of it in a year of all that suggests it | About 2% of British adults a year make or change any product for themselves [198] | Estimate, over ten times that for all things together, as the owner wants them found within a few years |
| A harder thing | One in 100 | None | Estimate |
| Copying against finding | Seen and shown rates unchanged, 5% to 60% an hour | 8% of children of 4 to 5 think of a hook, nearly all make one once shown [199] | Direction sourced |

198. von Hippel, de Jong and Flowers, 2012, abstract. https://dspace.mit.edu/handle/1721.1/76350
199. Review citing Cutting et al., 2011. https://pmc.ncbi.nlm.nih.gov/articles/PMC4027417

## Berries against roots, 2026-12-27

No number changed. [The spec](DELTA_SPEC_BERRIES.md) has what the choices were worth.

| Setting | Value | Real world | Quality |
|---|---|---|---|
| `berry_kcal_per_hour` | 1,200 at a full bush, about 2 kg | Best huckleberry patch 2.3 kg an hour [6]; bilberries by hand 0.225 kg, up to 0.3 in a good spot [201]; berries in general 0.2 to 0.5 kg, 110 to 300 kcal [202]; huckleberries from 1 US gallon in 4 hours to 1.5 in one [203] | Generous end. [201] is one picker, [202] names no source |
| Burdock with a stick | 1,200 | Bitterroot 1,237 [155]; roots of the Great Basin from tens to about 3,000 by kind [204]; burdock is called slow, its root breaks [205] | Estimate, not measured for burdock. Cleaning is not in it |
| `root_kcal_per_kg` | 720 | Counts all carbohydrate at 4 kcal a gram; inulin gives about 1.5 [206] | May be too high; how much of burdock is inulin was found in secondary sources only |

201. One picker's bilberries by hand and with a comb. https://atomicshrimp.com/post/2012/06/29/Bilberries-And-The-Test-Run-Of-The-Berry-Picker
202. A guide to food on camping trips. https://fanvancouver.com/explore/camping-bc/survival/food/
203. Huckleberry pickers in a newspaper of Idaho. https://www.eastidahonews.com/?p=549584
204. Return rates of roots in the Great Basin. https://par.nsf.gov/servlets/purl/10385438 (read as extracted text, its columns out of line)
205. Digging burdock. https://henriettes-herb.com/comment/196
206. Roberfroid, 1999: caloric value of inulin. https://www.farm.ucl.ac.be/Full-texts-FARM/Roberfroid-1999-4.pdf

## Stones at home, 2026-12-27

| Setting | Value | Why | Quality |
|---|---|---|---|
| `stone_kg` | 2 | A round cobble 11 cm across is 0.7 l, at 2.8 kg a litre. Stones for axes are given above as 10 to 25 cm | Estimate |
| Days they look ahead and back | 10 | No source says how many stones a household kept. Small stores of stone at camps are known: 27 nodules of chalcedony lay together at Cova Gran in Spain [207] | Estimate |

207. A store of nodules at Cova Gran de Santa Linya; read as a search summary. https://ddd.uab.cat/pub/artpub/2022/250640/jouarcscirep_a2022m2v41p103125.pdf

## Bracken, 2026-12-27

`config.bracken` (`bracken.rs`). The numbers of its sources start at 230, to leave room for others at work on this file.

| Setting | Value | Why | Quality |
|---|---|---|---|
| `clump_kg` | 15 kg of dry fronds in a square of 5 m | At 28 to 38 fronds a m² and 28 g each, stands in Cumbria held 794 g/m² in August, 430 on shallow soil and 940 on deep [230]. Later work gives 404 to 1,947 [231]. At 750 g/m² that is 20 of the 25 m² | Derived |
| `comes_up` | 85‰, about 20 April | Fronds emerge from the middle to the end of April [230] | Sourced |
| `full_grown` | 340‰, about 22 July; weight grows with the square of the days, height with the days | One frond weighed 2.7 g in May, 14.6 in June, 28.4 in July, 29.9 in August, and stood 41, 80, 102 and 121 cm high [230] | Derived |
| `turns_brown` | 640‰, about 9 November | It dies back at the first autumn frosts [232] | Date is an estimate |
| `winter_loss` | 120‰ | Dead stalks lost 14.4% and leaflets 9.9% in their first 20 weeks [230]. It is spread evenly until April | Derived |
| `clumps_per_hectare` | 20, 5% of the land | Dense bracken covers 2,600 to 4,400 km² of Great Britain, and there is some on 17,000 km² [233]: 1 to 2%, and 7%. A valley of light woods without grazing or ploughing lies between | Estimate |
| Where it stands | Not in water, on its edge or on stone; best where trees shade a third of the ground, none in deep shade; more on poor soil and on slopes | It needs 30% of open light, does not grow in waterlogged soil and does best at pH 3 to 5.5 [230]. The weights in `likes` are estimates | Sourced direction, estimated weights |
| `pull_kg_per_hour` | 50 | One frond of 28 g every two seconds. No timing of pulling by hand was found. Leaves come at 60 | Estimate |
| Warmth and softness of a kg | as leaves | Bracken was cut for the bedding of animals [234, 235], and it is called long lasting and absorbent [235]. No measurement against tree leaves was found | Estimate |
| Dead bracken | as good as green | It was cut for bedding from late September through the winter, and fallen fronds were still used late in it [235] | Sourced |
| Growing again after cutting | what is cut is missing until next April; what an uncut clump would still put on, it does too | Nothing was found on growth in the same season. Cutting in July and early August weakens it, from late August much less [234]. That loss from year to year is left out | Estimate |

230. Chen & Lindley, 1981: bracken at Hampsfell, Cumbria (Merlewood paper 80). https://nora.nerc.ac.uk/id/eprint/6810/1/R%26D080.pdf
231. Rowe and others, 2016: yields of bracken in Great Britain; read as a search summary. https://nora.nerc.ac.uk/id/eprint/513860
232. Common bracken through the year. https://northwestnatureandhistory.co.uk/2026/08/26/common-bracken/
233. Questions about bracken, with the survey of 1990; read as a search summary. https://www.moorlandassociation.org/post/faqs-bracken-management-in-great-britain
234. Pitman & Webber, 1998: bracken as a peat alternative (Forestry Commission). https://cdn.forestresearch.gov.uk/1998/01/fcin003.pdf
235. Cutting bracken with a scythe for bedding. https://www.scythecymru.co.uk/2019/01/18/in-praise-of-bracken/ and https://www.scythecymru.co.uk/2020/03/17/late-bracken-harvest/

## A skill for each kind of work, 2026-12-28

`skills.rs`. What used to be one experience of all food work is now four: picking and digging, fishing, hunting, trapping. Building is a fifth, beside wood and axes. Each is learned by the hours really spent at it.

| Setting | Value | Why | Quality |
|---|---|---|---|
| `transfer_per_mille` between picking, fishing and hunting | 300, as between axe techniques | All of them take knowing the land and its seasons | Estimate, no source for these pairs |
| The same between trapping and building, and from axe making to both, not back | 300 | Work with sticks, cord and an edge | Estimate |
| `forage_half_hours` | 8,530, was 16,000 for all food work together | 16,000 × (1/3 + 0.3 × 2/3). Whoever spreads their hours evenly over the three is exactly as able as before, so splitting the skill alone makes nobody better or worse. The curve itself is that of [32] | Derived |
| Half hours of trapping and building | `craft_half_hours`, 300 | No learning curve for either was found. Both are handwork like making axes | Estimate |
| `founder_forage_hours` | 16,425, a third to each of picking, fishing and hunting | Founders arrive knowing all three | Estimate |
| `founder_build_hours` | 255 | Grown-ups who arrive have built lean-tos before | Estimate |
| Talents for fishing, hunting and handwork | Drawn as the others are | | Estimate |

What each skill does: fishing and picking set the food an hour brings. Building sets how much of a shelter, rack or frame an hour finishes. Hunting sets how close people get and how seldom they lose a trail. Trapping sets how often a trap that is visited catches.

**Couples.** Two who share a stock compare what each gives up: if the partner loses less food by fetching the wood, or by building, this person gets food instead. It holds only when nobody is hungry or cold and tonight's fire is not at stake, and only for a partner who is grown, well and fed. Nothing is assigned or stored. People so far know how well their partner works without having to watch them first.

**What came of it, measured 2026-12-29.** Twelve valleys of 270 days with and without it: 377 alive against 391 (a mean difference of -1.2 a valley, give or take 1.7), 170 births against 161, 273 deaths against 250, and as much in store. No difference that chance does not explain. In four valleys, days 90 to 180 (`cargo run --release -p valley-cli --example work_shares -- 180 1 2 3 4`):

- **People specialise modestly.** A grown-up spends 51 to 60% of their work on one kind and still does the others.
- **Couples hardly divide anything.** The two spend their days a little more alike (0.13 to 0.16 apart, where 1 is nothing in common) than two others of their camp (0.18 to 0.25). Gathering firewood takes them about a minute a day and building about six, against some six hours for food, so there is little to leave to each other. The rest of a trip for wood is the walk, which is not counted.
