# Step 19.17: going to others for help

The owner asked for this to be developed: "People shouldn't starve if they know that there's a camp nearby with food. If they're loners, it should be a higher barrier to entry, but people should be driven by their need to survive." It builds on step 19.1 (the starving ask for stored food), on ties (`ties.rs`) and on households that weigh where to live (`homes.rs`).

- **Mechanism & Why:** Today people only ask whoever happens to stand within 20 m, and nobody walks anywhere to ask. Someone who chose to live alone never joins a camp again. In thirteen valleys of 40 people, 6 grown-ups starve in the first 90 days, all of them alone or nearly so, over about 56 days in which they could have walked to others. After this step hunger drives them there.

  1. **Going.** Each person remembers what their reserves were three days ago. When reserves have fallen since, and hunger has grown past what their nature puts up with, they set out after noon for the camp that costs them least, by the walk and by how they stand with the people they know there. If they know of no camp, they go to where they last saw somebody. Whoever is not in sight there has gone elsewhere, and is not looked for there again, and nobody searches more than once a day. Someone who lives in a camp they know of is looked for at that camp.
  2. **How much they put up with.** Reserves of 60% of full count as no hunger and 30% as starving. An average person goes halfway. The more withdrawn and the more anxious they are, the longer they wait; old grievances against people there add to it. At 30% everybody goes. That leaves about 17 days of reserves at the rate the six fell, and no walk in the valley takes more than a few hours.
  3. **Asking.** They wait by the camp's fire until an hour after dusk, when people are home. Everyone they meet there is asked once for a place, then for food by the rules of step 19.1. Each decides alone. Whoever they meet, anywhere, also tells them of the camps they know and the way there.
  4. **The answer.** Someone takes them in if goodwill (their agreeableness, what they shared, kinship) outweighs what the asker already owes them, old grievances, and their own hunger. One yes is enough. Whoever takes them in tells them the way to the camp, if they met elsewhere. A no is remembered, as with food, and that person is not asked again for five days. Food given is owed. When a whole camp turned them away, they neither go back nor move in there of their own accord for five days.
  5. **Staying.** A person alone stays there and then. A family, a couple or a member of another camp goes home to fetch the rest and everything they can carry, and all move in the next morning by the rules for moving. As guests they belong to the camp: they sleep there, are offered food, see others work and so get ideas. Firewood a guest puts on the camp's fire pays off what they owe. In the first five days a guest does not go to ask elsewhere.
  6. **Afterwards.** Once nobody in the household is hungry and five days have passed, they weigh one evening whether to go home or stay for good. It is the weighing of `homes.rs`, except that they remember how hungry they were at home. Someone who goes home lives alone by choice again.

- **Agent Boundary (`LocalView`):** `ForagerView` gets the hunger of the worst-off person they provide for, and the hosts they could go to: camps in their own memory, or the place where they last saw a person, with how reluctant their own ties make them. What a camp has is not shown; they may walk there for nothing. Someone in need who is awake in the dark also comes to know of a camp whose fire burns within 2.5 km with no hill between.

- **Config & Anchoring:** all by the day.

  | Name | Min | Max | Default | Anchor |
  | --- | --- | --- | --- | --- |
  | `help_watch_days` | 1 | 365 | 3 | Day |
  | `help_again_days` | 1 | 365 | 5 | Day |
  | `guest_days` | 1 | 365 | 5 | Day |
  | `fire_sight_cm` | 1 | valley | 250,000 | none |
  | `welcome_minutes` | 0 | - | 120 | none |
  | `endure_rule` | | | 500 + 250 per unit of (neuroticism - extraversion), 100 to 1,000 | none |

  Sources are in [CALIBRATION.md](CALIBRATION.md#step-1917-going-to-others-for-help-2026-12-23). The distance is that of a candle flame; the other numbers are judgments.

- **Clock & Streams:** No new wake-ups and no chance: it is weighed when a person wakes anyway.

- **Conservation & Invariants:** Food and wood move only through gifts, the camp's fire and the packing of `homes.rs`, all checked already.

- **Pattern Checks:** Visitors in hard times are mostly taken in and work for their hosts; able people are seldom sent away for not working; people whose camp has nothing can still starve. No walking to and fro: person-days with 40 or more walks of five minutes or less must not rise.

- **Explicitly Left Out:** Hiring ("help me today and I will feed you") belongs to roles and deals. Hosts do not send a guest away later; tension in a camp is not modelled. Smoke by day and trees that hide a fire are left out. Nobody invites a hungry person they have not been asked by.

## Choices made without asking

1. **A camp has no single voice.** Any one person can take somebody in; nobody can forbid it.
2. **The most withdrawn still go at 30%.** The alternative, letting some die of pride, went against "nobody should starve beside a camp they know".
3. **Neuroticism makes them wait longer**, as the owner described it, though worry about food could also hurry them.
4. **People see fires at night.** By day they notice a camp within 1 km. Three of the six who starved lived 1.9 to 2.6 km from the nearest and knew of none. The light of a fire is something they can really see.
5. **People without a home of their own to fetch stay at once**; the rest go back for their family. That costs a day and keeps families together.
6. **A refusal is one person's**, so the asker holds it against that person and not the camp.
7. **Someone in need asks the way.** Without it person 10 of seed 6 followed people seen in the distance for twelve days and starved, and a couple that was taken in far from the camp never found it.
