# Step 19.16: More wild foods, basket traps and nets

The owner asked for this on 2026-12-23: "you can add woven fishnets ... You can also add roots. You
can add acorns and mushrooms and eggs and ducks." It is approved. Sources are listed at the end; the
numbers with their quality go to `docs/CALIBRATION.md`.

## Mechanism & Why

People eat berries, hazelnuts, fish, hares and deer. Everything that grows comes in late summer, so
from midwinter on they live on the store and on fish, and the lakes are fished down to about half.
Real foragers of northern Europe also had roots all year, acorns to put by, mushrooms in autumn, and
eggs and ducks in spring and summer. A net and a basket trap catch fish while their owner does
something else.

Nothing here is a gift. Each plant and bird stands at its own place, holds a counted stock and can
run out. People weigh all of it as they weigh berries: food for an hour of work, with the walk.

### Roots

| | Burdock and its like, on land | Reedmace, at the water's edge |
|---|---|---|
| Where | Glades and thin woods, in patches | Cells of land that touch a lake or stream |
| Digging | 1,200 kcal an hour with a digging stick, 300 by hand | 250 by hand; a stick does not help in mud |
| A clump holds | 1 kg of root, 720 kcal | 1.5 kg of starch, 5,000 kcal |
| Comes back | four tenths of what is left grow on in a year, and one part in twenty is sown in from around | the same |

Digging thins a clump and can empty it. An empty clump is a dead one, and it takes years until seed
fills it again. Roots are raw food: roasted like fish, eaten raw with a loss, dried on the rack. Fresh
ones keep two weeks. They can be dug all year. **From birth:** digging with the hands. **Skill:** the
digging stick, which wears out.

### Acorns

Some broad-leaved trees are oaks, in woods of their own. Each oak drops a crop in autumn, of its own
sort of year: some years next to none, some a great deal. Mice, jays and boar take a twentieth each
day. A felled oak bears nothing. Raw acorns are bitter and nobody eats them. **Skill:** leaching.
Someone who has it gathers a load, takes it to the water, pounds and rinses it there (an hour a
kilogram) and carries the sweet meal home to the store, where it keeps like nuts. Whoever has not found
this out walks past them.

### Mushrooms

Clumps come up in the woods from late summer and rot within days; the crop swings from year to year.
Anybody can pick them. Three clumps in ten are harmful. Someone who cannot tell them apart picks
both, and a harmful meal lays them low for a day and empties the body of part of its reserve; one in
a hundred dies of it. They weigh that risk by what has happened to them so far. **Skill:** knowing
mushrooms. It comes from having eaten them, from being ill, and from others; whoever has it leaves
the harmful ones standing.

### Ducks and eggs

Pairs of ducks live along the shores: they feed at the edge, rest on open water, and fly off when
somebody comes within about 60 m. In spring each pair makes a nest on land near its stretch of shore,
lays eight to eleven eggs, sits on them for four weeks, and leads the young on the water until they fly at
eight weeks. A pair that loses its eggs early lays once more. They leave when winter begins and come
back in spring; about four in ten old birds and half of the young are lost over a year, and a stretch
of shore holds only so many pairs. **From birth:** taking the eggs from a nest somebody walks past.
**Skill:** a noose of cord set in the reeds where ducks land.

### Basket traps and nets

Both stand in the water at a bank and catch while nobody is there. What comes is drawn hour by hour
from the fish of that water: the fuller the lake, the more. They hold only so much. A net takes more
work than anything else people make by hand, nearly all of it in the cord.

| | Basket trap | Net |
|---|---|---|
| Made of | hazel rods and strips of bark | 12 m² of mesh, 580 m of cord |
| Work | 8 hours | about 190 hours of twisting and 30 of knotting, a square metre at a time |
| Catches in a day, in a full lake | 0.5 kg | 1.1 kg |
| Lasts | 60 days in the water | 120 days in the water for each square metre |

**Skills:** the basket trap comes to people who fish and know bark; the net after it, to those who
twist cord.

**A net makes the work quicker. It does not make more fish.** Every fish in it comes out of the same
counted stock. The owner of a net learns from what it holds how full that water is, takes it
elsewhere when another water they know promises more, and leaves it at home when lifting it no longer
pays for the walk. What this does to the lakes is measured and reported.

## Agent Boundary (`LocalView`)

- Plants are remembered in the places people have seen, with the stock they found. Oaks can be told
  from other trees by anybody.
- Whether a mushroom clump is harmful reaches the view only for someone who knows mushrooms.
- A nest is known only to someone who has walked past it.
- Of their own traps, nets and nooses people know where they stand and since when. What is in
  them they find out at the water. What they expect comes from their own earlier catches.

## Config & Anchoring

The rule of `docs/DELTA_SPEC_SAME_TIME.md` (branch `claude/same-time-96d0c6`) is followed: each
setting holds the real-life number, and one function turns it into the valley's.

| Kind of amount | What is done | Which |
|---|---|---|
| Yearly amounts used up by the day | × days per year / 365, both what grows and what stands | roots, acorns, mushrooms |
| Animals met one by one | numbers as in life; they breed, grow and die by the year | ducks, nests, eggs |
| Nature's clock | real days × days per year / 365 | nesting, losses on the ground, how long acorns keep |
| Body and work | as in life | all hours of work, fresh food going bad, leaching, wear of nets and traps |

## Clock & Streams

Plants grow at midnight in `regrow_places`. Ducks breed and die at midnight; between those times where
a duck is follows from the minute alone, as with hares. Traps and nets are drawn once an hour.

New streams: `WildPlants`, `Ducks { day }`, `Sets { minute }`, `Poison { minute, forager_id }`. Oaks
and new plants are drawn after everything else, so all earlier things keep their places. The mast year
is a third draw of `Harvest`, mushrooms a fourth.

## Conservation & Invariants

- Everything eaten was picked, dug or caught from a counted stock: the energy sum of the valley gains
  roots, acorns, mushrooms, eggs, ducks, and what stands in traps and nets.
- What fish a net holds has left the lake; what is lost when it rots is counted as lost.
- Eggs are those of a nest. An egg that is taken is not hatched.
- Ducks born less dead less caught make the living ones.

## Pattern Checks

Reported, never tuned to:

- Reedmace is a food of hard times and little else: its return is a fifth of that of a digging stick
  in good ground.
- A mast year fills stores and a poor one does not.
- Eggs and ducks are a small part of the year's food, and stretches of shore near camps lose their
  nests.
- With nets, lakes fall sooner and not less far.

Measured on 2026-12-24 ([numbers](CALIBRATION.md#what-people-eat-with-all-the-new-foods-2026-12-24)):
reedmace, eggs, ducks and mushrooms stay a small part. Nets hardly matter, since almost nobody finds
the hours to make one that is big enough; the basket traps take a fifth of the fish. The lakes hold 44
to 59% of their fish after ten years.

## Explicitly Left Out

- Two people hauling a net round, which would need a shared task.
- Driving moulting ducks, shooting ducks with a bow.
- Water lilies, silverweed and other roots as kinds of their own; burdock stands for the roots of
  dry land and reedmace for those of the water's edge.
- Drying mushrooms, boiling, storing eggs in the ground.
- Ice on the lakes. A net can be set in winter.

## Sources

- Return for an hour of work: S. R. Simms, *Acquisition cost and nutritional data on Great Basin
  resources*, 1985, tables 3 and 4. https://escholarship.org/uc/item/9dm4z045
- Reedmace: USDA plant guide for *Typha latifolia*; starch 30 to 46% of the rhizome, about 7 t of
  flour a hectare.
- Root foods of Mesolithic Europe: Kubiak-Martens 2002, https://doi.org/10.1007/s003340200003 ;
  Bishop and others 2022, https://doi.org/10.1007/s00334-022-00882-1 ; Buckley and others 2023,
  https://pmc.ncbi.nlm.nih.gov/articles/PMC10582258
- Acorn crops: https://doi.org/10.2478/fsmu-2023-0002 (poor years, 23 to 54 kg a hectare, seven in
  ten damaged); 27 years of oaks in Southampton, https://pmc.ncbi.nlm.nih.gov/articles/PMC7787049
- Mushrooms: Luke, https://jukuri.luke.fi (16 to 78 kg a hectare; good and poor years differ five
  times over).
- Mallard: BTO BirdFacts, https://www.bto.org/understanding-birds/birdfacts/mallard ; pairs along
  shores after Nummi and Pöysä 1995, https://ornisfennica.journal.fi/article/download/133889 ;
  distance at which they fly, https://pmc.ncbi.nlm.nih.gov/articles/PMC6634859
- Basket traps: https://exarc.net/ark:/88735/10150
- The Antrea net: https://en.wikipedia.org/wiki/Antrea_Net . Its cord and hours are worked out here
  from the mesh, as no source for them was found.
