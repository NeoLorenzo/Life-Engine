# Step 19.14: Deer

The owner asked for deer in the valley as living animals, with no hunting yet. This spec names the
choices made for them. Numbers and sources are in `CALIBRATION.md`, section "Step 19.14: deer".

- **Mechanism & Why:** Red deer and roe deer live in the valley. Each deer is one animal with a sex, an
  age, a mother and body reserves. What decides and moves is the group (`Herd`), as `ROADMAP.md`
  asks: it feeds, lies down to chew, moves on to another feeding ground, goes to the water, and runs.
  - **Ground.** Feeding grounds of dry open land, 30 m in radius and about 300 m apart, joined by straight
    ways, and a drinking place at the bank near some of them. A way may cross water that the kind can
    walk through: 80 cm deep for red deer, 40 cm for roe. A deer is only ever on a ground, on a way, or at
    a drinking place, so none can stand in a lake. It drinks from the bank with its muzzle at the water.
    Deer settle only where at least 12 grounds hang together. They go round trunks and bushes. Grounds
    and ways next to a hearth in use or a hut are shut.
  - **Day.** A group feeds in bouts of about two hours, day and night, and lies and chews between them.
    By day it lies where there are more trees and bushes. It drinks when it is thirsty: 14 to 21 hours after the last time
    in the warm half of the year, 36 to 54 in the cold half. Its place at any second follows from its plan, so deer
    cost nothing between decisions.
  - **Food.** Every ground has its own stock of deer food, for each species apart. Deer eat it down over
    their whole range, it grows back in the growing season, and what is left in winter is harder to find the less there is.
  - **Body.** Reserves build up in summer and run down in winter. A hind in milk and a stag in the rut
    use more. A deer whose reserves are gone dies. A hind conceives only if she is in good enough
    condition in autumn. So crowding acts through hunger, not through a fixed number.
  - **Groups.** Red deer: hinds with their calves and yearlings, stags alone or a few together, one stag with
    a group of hinds in the rut, larger groups in winter. Roe deer: a doe with her fawns, bucks alone, a buck
    with a doe in the July rut, small groups in winter. A male looks for females he can walk to, and moves
    on once they carry young. Groups join by walking to each other, and only when
    they are at the same ground at midnight.
  - **Young.** Born in late May and June. They lie hidden for their first days while the mother feeds
    nearby, then stay beside her. Roe deer have twins the more often the fatter the doe is. Young stags leave at two years, young roe deer at one.
  - **People.** A group notices somebody by distance, less far with trees and bushes in between. First
    the deer stand and look, and closer in they run to a ground away from the person and keep off the
    old one for some days.
- **Agent Boundary (`LocalView`):** Nothing. People do not decide anything about deer yet, so nothing they
  could know about deer is on their view. A deer cannot see beyond its noticing distance.
- **Config & Anchoring:** `red_deer_per_km2` (0, 10, **3**) and `roe_deer_per_km2` (0, 10, **3**): deer in the
  valley at the start only. `red_deer_food_kg_per_hectare` (0, 500) and `roe_deer_food_kg_per_hectare` (0, 500):
  what a ground holds at the end of summer. The food amounts are fitted, see the calibration. Everything in
  a deer's life (age, growth, carrying young, antlers, eating, plant growth) is `Anchor::Year`: with 90 days to
  the year, one day counts for about four days of eating and growing. Bouts, walking, drinking and flight
  are `Anchor::Day`.
- **Clock & Streams:** Midnight: food, bodies, births, deaths, groups and the plan of the next day. Every
  hour: groups with people or a new camp near them. Every walk of a person: groups along the way. The box
  round each group's plan (`roams`) rules out groups that are nowhere near. New
  streams `DeerLand`, `Deer { day }`. Choices inside a day are drawn from the group's number and
  the second, so no walk of a person can change the luck of another group.
- **Conservation & Invariants:** `DeerConservation`: deer born (with those there at the start) = living + died,
  for each species. Every deer is in one group, no group is empty, young with a living mother are in her
  group, food stocks are never below 0 or above what the ground holds.
- **Drawing (`valley-app/src/deer.rs`):** Every deer at its real place, facing, gait and doing: feeding, lying,
  chewing, walking, trotting, running, watching, drinking. Size by age and sex, spots on the young, a winter
  coat, antlers by season and age. Hooves stand still on the ground while they carry weight. Small
  movements of the head and the exact timing of the legs are the drawing's own.
- **Pattern Checks:** Deer per km² over ten years on two seeds within the range recorded for Białowieża.
  Group sizes smaller in summer than in winter. Young deer reaching their second birthday, and the age of
  adults at death, near those on Rum. No deer in deep water or in a hut.
- **Explicitly Left Out:** Hunting, meat, hides, antler tools, and people deciding anything about deer.
  Wolves and lynx: hunger in late winter, old age, accidents and the early loss of calves stand in for them.
  Grass, herbs and browse as real plants: the food stock of a ground is a number. Deer do not take
  berries, nuts or leaves from the people's plants. Wind and scent. Snow. Bodies of dead deer. Cast antlers
  on the ground. Fighting stags. Swimming. Walking slower in water. Choosing a deer in the viewer to see its
  life. `valley-video` draws neither deer nor hares.
