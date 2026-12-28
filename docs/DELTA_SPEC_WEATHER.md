# Step 19.16: Weather, and what cold and wet do to people

The owner asked for this on 2026-12-23: "I want you to add temperature, rain, and snow. … Other stuff
would have more purpose with these things." It is approved in that sense. Clothes follow as a second
part, below. Sources are listed at the end; what has none is marked *estimate*.

- **Mechanism & Why:** A body makes heat and loses it to the air. When it loses more than its work
  makes, it shivers, and shivering burns food; when shivering is not enough, it cools, and at 30 °C
  inside it dies. Until now cold was a fixed price for a night, the same in July and in January, and
  only at night. So a roof, a fire, a bed, a hide and dry wood were all worth the same all year, and
  nobody could freeze. With weather each has its season and its hour: a fire in the rain, a roof in
  November, a day spent in because it pours.
- **Agent Boundary (`LocalView`):** People feel the air where they stand, whether it rains or snows,
  how wet they are and how cold (`felt` on the view). They remember how cold their last nights were.
  They learn that a lake is frozen when they see it. Nothing gives them tomorrow's weather, a
  temperature elsewhere, or the average of the season.
- **Config & Anchoring:** `weather: bool` (default on; off in `flat_land()`, where the old fixed
  prices of a night stand, so that tests of other things keep their meaning). The climate is a table
  in `weather.rs`, not a setting. **Weather keeps to the day, the seasons to the year**: a shower
  lasts hours, a cold spell days, frost needs its nights to close a lake, but January's average comes
  at January's share of the year (see `DELTA_SPEC_SAME_TIME.md`). A short winter therefore has fewer
  cold spells than a real one, each as long and as cold as in life.
- **Clock & Streams:** `StreamKind::Weather { layer, knot }`. The weather of a minute is a pure
  function of seed, minute and calendar; it cannot depend on how the run is stepped. Snow, ice and
  wetness are carried from hour to hour on the world tick.
- **Conservation & Invariants:** Snow lying is what fell less what melted; wetness, heat owed and ice
  are never below 0; nobody alive owes more heat than kills.
- **Pattern Checks:** Monthly averages, extremes, days with rain, snow and snow cover, frost days, in
  30 years of three seeds against the records of Denmark. Heat need of a naked person against measured
  metabolism at 5 °C and at the comfortable limit.
- **Explicitly Left Out:** see the end.

## 1. The weather

**Climate.** Monthly normals of Karup, Jutland 1971–2000 [1]: inland, sandy, 56° N, near the sea.
Summers are up to 2 °C warmer, as in the warm Holocene millennia [3]; January is left as measured,
since no winter figure was found. Interpolated over the year by its share.

| | Jan | Feb | Mar | Apr | May | Jun | Jul | Aug | Sep | Oct | Nov | Dec |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Mean °C | 0.7 | 0.8 | 2.8 | 6.2 | 11.2 | 14.0 | 16.0 | 15.8 | 12.4 | 8.7 | 4.5 | 2.0 |
| Daily max | 2.9 | 3.2 | 5.9 | 10.5 | 15.9 | 18.6 | 20.7 | 20.7 | 16.4 | 12.0 | 7.0 | 4.2 |
| Daily min | −2.0 | −2.0 | −0.5 | 1.8 | 6.1 | 9.3 | 11.5 | 11.0 | 8.4 | 5.2 | 1.6 | −0.7 |
| Rain, mm | 68 | 46 | 56 | 41 | 48 | 63 | 59 | 69 | 85 | 87 | 81 | 77 |
| Days ≥ 0.1 mm | 19 | 15 | 17 | 12 | 12 | 13 | 13 | 14 | 16 | 18 | 19 | 20 |
| Wind, m/s [2] | 6.5 | 6.1 | 6.3 | 5.6 | 5.2 | 5.1 | 5.3 | 5.0 | 5.8 | 6.0 | 6.5 | 6.5 |

**Spells.** Smooth noise at three lengths (9, 3 and 1 days) is added to the normal. It is stronger in
winter, and leans to the cold side there. By day the air warms towards 15 h and cools towards 3 h, less under
cloud. A front (noise of 34 and 7 hours) brings cloud, and rain when it is strong enough for the season.
Winter cloud is mild and summer cloud cool.

**Height.** 6.5 °C colder for each km up [4].

**Rain or snow.** Half and half at 1.0 °C, all rain at 2 °C, all snow at 0 °C [5].

**Snow lying** melts by 3.5 mm of water for each degree and day in the open, 2.4 under trees [6].
Fresh snow is about ten times as deep as its water, settled about four (*estimate*).

**Ice.** Water follows the air with a lag of some days, longer in a large lake (*estimate*: 5 days for
a pond, 15 for a big lake). At 0 °C it freezes: ice in cm is 2 times the root of the degree-days of
frost under some snow [7]. It melts by half a cm for each degree-day (*estimate*). Running water stays open.

**Clocks.** How each timing fits the length of the game year (90 days here, 365 in truth):

| Timing | Clock |
|---|---|
| Monthly normals, the leaning of spells to the cold side in winter | share of the year |
| Warm and cold spells (9, 3 and 1 days), fronts (34 and 7 hours), warmest hour | real days and hours |
| Snow: melting for each degree-day, hours to settle | real days and hours |
| Ice: lag of the water, freezing and melting for each degree-day | real days |
| Body: heat, wetness, the nights people go by, memory of ice | real hours and days |

So a shower and a cold night last as long as in truth, and a short year has fewer of them. A winter of 90
days in truth is 22 here: snow and ice reach the depth of a shorter winter.

**Wind** at a person's height is about 0.6 of that at 10 m in the open, 0.25 among trees (*estimate*).

## 2. Bodies

Heat a resting body must make, in kcal an hour, for a body of 60 kg:
`9.6 × (37 − air) / clo`, where clo is all that lies between the inside and the air. A naked person at
rest in still air has 1.6 clo: 0.9 of flesh and skin, 0.7 of still air. That gives 60 kcal, plain rest,
at 27 °C, the measured limit of comfort for the naked [8], and 192 kcal, 3.2 times rest, at 5 °C, where
3.5 times was measured [9].

| What | Effect | |
|---|---|---|
| Wind at the body | leaves 1 / (0.61 + 0.19 √v) clo of still air, v in cm/s; people stir 0.2 m/s themselves | [14] |
| Sun | up to +10 °C under a clear sky with the sun overhead, less as it sinks or clouds over | *estimate* |
| Wet | 0.58 kcal for each ml that dries, 80 to 250 ml an hour by wind, taken from the skin: the body gives the part that the air and cover are of all that keeps it warm; naked skin holds 150 ml | physics; two-node model, CALIBRATION [208] |
| Work | the heat of work counts; only what is missing costs food | |
| A lit fire near by | +10 °C on whoever lies or sits by it, less in wind (half at 6 m/s) | *estimate*; measured: enough for naked sleepers to rest in balance on windless nights [10] |
| Roof | no rain; wind × 0.4 (lean-to), 0.1 (bark hut), 0 (post house); air +2, +4, +5 °C from the people inside; with fire, bark hut and post house +5 more | *estimate* |
| Bed of leaves, soft skins | up to 0.8 clo | *estimate* |
| Someone lying close by | 15 % less heat lost on each side, two sides at most | what animals in a huddle use falls with their number to the power −0.33 [15]: 30 % less for three |
| Bare ground | −0.2 clo asleep without a bed | *estimate*, from the 10 kcal used before |
| A small child held by a grown-up | needs half, and is given up to 10 kcal an hour by the skin it lies against | *estimate*; newborns warm up on a parent's skin about as well as in an incubator [16] |
| Shelter of a wood | wind as above; a tree in leaf holds back a third of the rain [11] | |

A person can shiver up to 3.5 times rest, about 60 % of the peak, for hours [9]; below a fifth of the
reserve only 2 times (*estimate*). What is missing beyond that is **owed heat**: 50 kcal for each °C of
a 60 kg body. Below 35 °C (100 kcal owed) they are chilled through, and stop work that is not about getting warm.
At 30 °C (350 kcal) they die [12], with cause `Cold`. A cooled body goes on making up to 100 kcal an hour more
than it loses until the debt is paid (*estimate*).

**Heat** adds water: 5 % more for each °C over 20 while working (*estimate*).

## 3. Work

Done, in the order in which they change what people choose:

1. **Rain and fire.** 3 mm of rain in an hour puts an open fire out (*estimate*), unless one of those who
   share it has a roof to keep it under.
2. **Being wet**, as above. Heavy rain drives people home or under a tree.
3. **Snow and walking.** Speed ÷ (1 + depth / 20 cm), from the cost of walking in snow at 15 to 35 cm [13]
   and the terrain factor for snow of Pandolf, Haisman and Goldman 1976.
4. **Snow hides** fallen wood, stones, leaves and nuts on the ground: twice the time at 5 cm, nothing
   found at 25 cm but standing dead wood (half pace). All *estimates*.
5. **Ice** ends fishing at a frozen water. People find out when they see it, and remember
   it for five days. Rivers stay open.
6. **Drying** stands still in rain when no fire smokes the rack.
7. **Tracks** are easy to follow in snow.

## 4. What people decide

The weighing of minutes and food stays as it is; weather only changes the prices in it.

- An hour's food outdoors is less the extra food that cold burns there compared with home.
- Whoever is chilled through, or soaked and cold, goes home, or sits by the fire until warm.
- In heavy rain those outdoors go to a roof or under trees and wait, unless they are hungry.
- Once they shiver nobody goes on sitting under a tree: walking and work are warmer.
- By day a fire burns when someone sits by it and it is cold.
- Whoever is chilled by day, or shivers while sitting up at night, creeps into their bed until warm.
- Whoever would freeze in a night like the last ones without a fire sees to bed and roof before they eat, as long
  as a quarter of their fat is left. They reckon with being as wet as they are now, so that whoever is soaked at dusk
  fetches wood for a night they could bear dry.
- Anybody, thin or with children too, fetches wood for a fire that would go out in the night before they look for food,
  if the armful saves them more food than they could find in the time it takes: what a night of shivering costs them,
  by their own bed, clothes and roof, less what it costs by a fire. Children who are hungrier than they are come first.
- Whoever is chilled through in their sleep wakes, and nobody drops off while they are: on wet ground without a bed
  they lose more lying than sitting up.
- Whoever goes on cooling in bed or by the fire faster than they would at work gets up and works.
- Whoever shivers in the dark with no fire and no wood at home goes to the nearest fire where they are welcome, for the
  warmth as much as for the company, and may stay there while its people sleep. With a bed at home, the bed comes first, and nobody leaves a fire of their own in
  bitter cold.
- Nobody moves camp in bitter cold: a move leaves bed, roof and fire behind.
- The worth of a roof, a bed, a cover and firewood comes from how cold their own last nights were.
  Whether a night would freeze them they judge by those, and by the hour they are in if that is colder.
  As nights grow colder they gather more. The careful and the worried do it sooner, by the traits
  that govern this already. The price is all the heat a night takes, also what a body cannot make at once: that
  is owed, and made later. (Capped at what a body can make, a bed seemed worth less the colder it got.)

- Nothing gets into a basket, net or noose that stands in a frozen lake, and people leave those they take to be
  frozen in until they see the water open, or it is time to look again. Snow hides acorns and mushrooms as it hides nuts.
- Nobody digs burdock out of frozen ground, or pulls reedmace beside a lake they take to be frozen; by running water
  it can be had all winter. Frost in the ground is not measured: it counts as frozen while any lake of the valley is,
  and the ponds freeze first (*estimate*). A land without lakes has no frozen ground.
- Whoever would freeze and is only hungry themselves sees to wood, bed, cape and roof before they fetch food left at an
  old home. For children and families food comes first.

## 5. Drawing

Sky, light and fog by cloud; rain and snow around the camera, wet ground, rings on the water; snow on
ground, roofs and trees by its true depth; ice; breath below 5 °C; people who hunch in rain. At high speed the
eye gets the average of the last hours, so that nothing flickers. Temperature and weather stand in
the top line, and a chart shows the year. The feed tells of the first snow that lies (1 cm), lakes that freeze
or open, frost of −12 °C, heat of 28 °C, 20 mm of rain in a day and a gale (17 m/s for an hour).

## 6. Clothes (second part, after the weather)

Founders arrive knowing the cape (Lorenzo, 2026-12-24) and nothing else of it; children born here know none. Each step is learned like every other skill: found out by somebody who has
what it takes and a reason, or watched. **Cape** (a hide over the shoulders), **soft hides** (there already), **awl** of
bone, **sinew thread**, then **leggings** and **shoes** sewn with an awl, the **needle** of bone, and the **tunic**.

| Garment | Hide of a deer, dm² | Warmth, clo | Hours to cut and to sew with an awl | Worn hours it lasts |
|---|---|---|---|---|
| Cape | 100 | 0.5 | 1 and 6 (of hare skins; one deer hide needs no seam) | 5,000 |
| Leggings | 90 | 0.3 | 1 and 7 | 4,000 |
| Shoes | 20 | 0.1 | 0.5 and 2.5 | 500 |
| Tunic | 150 | 0.7 | 1.5 and 15 | 5,000 |

- **Hides** come from the hares and deer people kill. Two deer hides made an outfit for a year among the Indians of
  Texas, and moccasins wore out faster [17]; one careful count comes to 3.5 hides a person a year [18]. A blanket of rabbit
  skins took 40 [19], a robe about 100 [20].
- **Warmth**: clo of skin clothes is an *estimate* from tables of cloth [8]; loose capes against sewn, fitted clothes after
  Gilligan 2010 [21], as are the hours.
- **Worn** when the air is below 18 °C (*estimate*); the rest of the time they lie at home and do not wear.
- **Deciding**: whoever is at home, knows how and finds it so cold that out of doors they burn twice what rest takes works on
  the first garment that somebody of their household lacks and that there is hide for. It is a plain rule, not a weighing
  of the hours against the food saved. Hides are softened in the evening by the fire.
- **Clocks**: hours of work and hours of wear are real hours.
- **Left out**: fur turned in or out, hats and mittens, tanning in bark, dressing up, trading clothes with other camps.

## Left out

Fog, thunder, hail and storms that fell trees; floods and rising rivers; frost on plants, crops that hang on
the weather of the year; walking on ice; frostbite; illness from cold; wet firewood and the wood that rain costs a fire; drinking through a hole in the ice; telling others that a
lake is frozen;
swimming animals; sunstroke; wind direction. Deer and hares keep the winters they have.

## Sources

1. Karup normals, from DMI: en.wikipedia.org/wiki/Karup.
2. DMI Report 21-01, *Danmarks klima 2020*, country normals 1961–1990: wind; 171 days ≥ 0.1 mm, 121 ≥ 1 mm,
   17 ≥ 10 mm, 712 mm; 84 frost days, 23 ice days, 7 days over 25 °C, 33 mornings with snow lying.
3. Brown et al., *The Holocene*, 10.1177/0959683611414926: July in south-west Sweden above 18 °C.
4. en.wikipedia.org/wiki/Lapse_rate.
5. Jennings et al. 2018, *Nature Communications*, 10.1038/s41467-018-03629-7.
6. Kuusisto 1980, degree-day factors for forest and open land in Finland.
7. Stefan's law; Karkas 2000 on Pääjärvi: snow about halves the growth. The factor 2 is an *estimate*.
8. en.wikipedia.org/wiki/Thermal_neutral_zone; clo: en.wikipedia.org/wiki/Clothing_insulation.
9. Haman et al., PMC1464733: 5 °C, 3.5 × rest, about 60 % of peak; Eyolfson 2001: peak 4.9 × rest.
10. Scholander et al. 1958, *Cold Adaptation in Australian Aborigines* (abstract): camp fires on windless
    nights kept naked sleepers in heat balance.
11. en.wikipedia.org/wiki/Interception_(water): about 38 % under maple and lime.
12. Tikuisis 1995, PubMed 8530210.
13. en.wikipedia.org/wiki/Pandolf_equation; Richmond 2019, PubMed 30487109.
14. Burton and Edholm 1955, *Man in a Cold Environment*: the still air on the skin in wind.
15. Gilbert et al. 2010, *One for all and all for one: the energetic benefits of huddling in endotherms*,
    Biological Reviews 85, as later papers on huddling cite it; read as a search summary, not the paper itself.
16. Christensson 1996, *Fathers can effectively achieve heat conservation in healthy newborn infants*,
    Acta Paediatrica: read as an abstract.
17. texasbeyondhistory.net/waco/images/deer_page.html.
18. Gramly 1977, through a thesis at minds.wisc.edu/items/74aca639-8f00-4f47-9f38-76923d2e23ca.
19. National Park Service, nps.gov/pisp/historyculture/rabbit-blanket.htm.
20. Virgin Valley Heritage Museum, hub.catalogit.app/virgin-valley-heritage-museum/folder/entry/robe-1.
21. Gilligan 2010, *The prehistoric development of clothing*, doi 10.1007/s10816-009-9076-x.
