# Step 19.15: Hunting with spears, then with bows

Asked for by the owner: people hunt deer on foot with spears, then with basic bows and arrows, and
hares with both. Founders arrive knowing the spear and how to hunt with it (Lorenzo, 2026-12-28); bows
are found, and whoever is born here learns all of it. Sources and numbers are in `docs/CALIBRATION.md`.

- **Mechanism & Why:** Deer are the largest store of food in the valley and nobody can use it. People
  who hit on the idea make a spear, look for deer, creep up on them or wait by their ways, and throw.
  Most hunts fail. A kill is more food than one household can eat before it goes bad, so it is
  shared, dried or lost.
- **What the evidence supports, and what is built:**
  - *Waiting* by a way or a drinking place, throwing from 5–10 m. Built.
  - *Driving*: one walks at the deer, others wait where they will run. Built. People hunt this way
    only when it has brought them more than hunting alone.
  - *Creeping up* on deer through cover. Weak with a spear, since roe leave at 40–65 m and a spear
    is thrown from 8 m. Built, and it mostly fails.
  - *Tracking a wounded deer.* Built. About half are lost.
- **What is left out:** *Running a sound deer down.* The good cases are from 40 °C heat, deep snow or
  hounds. The valley has no snow, no dogs and a mild summer, so nobody does it. Following a wounded
  deer for hours is the part of it that holds here. Stone tips are left out too: they go in barely
  10% deeper than sharpened wood, and need glue that the valley does not have.
- **Exact throws and shots (`shots.rs`), one piece of code for spears and arrows:**
  - The tick stays a minute. A throw has its own moment in it, to a hundredth of a second.
  - Flight takes distance over speed. The animal's place is read from its own plan at the release and
    at the arrival. If it hears or sees the release it starts to run after its reaction time, at an
    exact moment, so the place at the arrival already holds the start of its flight.
  - The aim is off sideways and up or down by an angle from a named stream: more for the unpractised,
    the tired and a moving mark. Misjudged distance matters more for a slow spear than for an arrow,
    because it falls more steeply.
  - What it hits follows from where its path meets the bodies there: chest, belly, haunch, neck, leg
    or nothing. The first trunk or body in the way stops it. There is no chance to catch anywhere.
  - All throws of a minute are settled after everybody has acted, in order of time and then id.
  - Each is kept as a record that the viewer plays at its true moment.
- **Wounds:** A chest hit kills within a minute or so. A hit in the belly kills in hours, and the deer
  lies down when left alone. Others mostly heal. A deer that is hit leaves its group and runs with the
  flight already built. It dies where its own path has brought it.
- **Things:** Spears, bows, arrows, poles and staves are counted from the hazel or tree they were cut
  from until they break, are lost or burn. They lie where they came down and can be fetched.
- **The carcass (`carcass.rs`)** lies where the deer fell. It is cut up with flakes, taken home in
  loads, eaten, cooked, dried, shared, or it rots. Hide, bone, antler and sinew are counted and can be
  brought home. Nothing is made of them yet.
- **Bows:** The stave is a hazel stem, since the valley has no elm. The string is twisted cord, which
  stays with the bow. Shafts are hazel shoots, scraped, straightened over the fire and pointed. A
  bow takes some 25 hours, most of them in the evening by the light of the fire. People start one
  when they expect more of a bow than of their spear and of an hour of other work.
- **Practice** at a mark on the ground near home makes the aim better, with spears and with bows.
- **Knowledge:** Making a spear, hunting deer, making a bow, making arrows and shooting are five
  skills of the tree (`docs/DELTA_SPEC_DISCOVERIES.md`). Each starts unknown, comes as an idea during
  related work and spreads by being seen or shown.
- **Agent Boundary (`LocalView`):** Animals in sight from where they stand; tracks on ways they
  crossed; where they themselves saw deer; the trail of an animal they hit; carcasses they made or
  were told of; their own things that lie about. What a hunt brings is learned from their own hunts.
- **Clock & Streams:** `Shot { cs, forager }`, `Wound`, `Breaks`, `Stalk { minute, forager }`, `Trail { minute, forager }`.
  No work while nobody shoots.
- **Conservation & Invariants:** Deer born, dead by themselves and killed add up. So do the meat of the
  carcasses (carried, left, rotted), hides and antlers, and all spears, poles, bows and arrows.
- **Pattern Checks:** Hits by distance beside Milks 2019 for spears and the bow sources; hunts that end
  in a kill (2–4% of hunter days with bows among the Hadza, 10% of deer met among the Ache); half of
  the deer that are hit are brought home; herds that last ten years.
- **Explicitly Left Out:** Wind and scent, snow, dogs, poison, traps for deer, clothes, stone tips, and
  feathers, since the valley has no birds.
