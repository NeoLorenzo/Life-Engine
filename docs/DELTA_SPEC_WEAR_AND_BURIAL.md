# Wear, mending and burial

The owner asked for this ("I really like your wear and burial idea"), so it was built without a
second approval. Choices made on the way are marked **Choice**.

## What happened before

- **Shelters.** Only the leaves on a lean-to rotted. Poles, ties, bark and logs stayed whole until a
  fixed day (180, 360 or 900 after it was begun). At midnight of that day everything vanished at once,
  lived in or not. Nobody mended. An abandoned shelter looked new until that same day.
- **The dead.** Their things went to a partner or the youngest at home. The body kept its place in
  the numbers, but nobody saw it, nothing drew it, and nobody did anything about it.

## 1. Wear and mending

- **Mechanism & Why:** Each shelter loses poles, ties, bark and logs a little every day. It keeps out
  as much wind as its weakest part allows (leaves or bark, poles, ties), and that goes through the
  numbers for cold and comfort that were there already. Without it nobody has a reason to look after a
  home, and empty camps look the same as lived-in ones.
  - *Fall.* A shelter comes down when fewer than half of its poles or ties are sound. The daily loss is
    set so that an untouched shelter falls on the day its lifetime in `config.rs` says. Lifetimes keep
    their meaning and belong to the session "Everything keeps the same time".
  - *Ruin.* What is left lies where it fell and rots on at the same pace, so it is gone after about the
    same time again. Its sound poles can be used. Whoever builds on the spot takes them first and
    clears the rest away.
  - *Mending.* People weigh it as they weigh a better shelter: warmer nights and comfort, and the work
    on the next shelter that it puts off, against poles, bark, ties, a log, the walk and the work. The
    walk is the same for one pole as for ten, and it takes half an hour to look the shelter over and
    get at the bad parts, so they wait until enough is missing. What they gain counts for as many days
    as it takes to get that bad again, or until it would have come down. Careful people
    value it more, by the same rule as for all shelter work, and so start sooner. No bonus.
  - *Poles from an empty shelter.* Someone who needs poles and sees an unused shelter or a ruin from
    where they stand takes them there if that is nearer than the trees.
- **Agent Boundary (`LocalView`):** what is missing in the roof they live under, and the unused
  shelters within sight of where they stand. Nobody knows of a shelter they cannot see.
- **Config & Anchoring:** `hut_fall_per_mille` (100, 900, 500): share of poles or ties below which it
  falls. `hut_mend_minutes` (30): work besides the parts themselves, `Anchor::Day`. Lifetimes: `hut_days`,
  `bark_hut_days`, `post_house_days`, in natural days, `Anchor::Year` ([Same time](DELTA_SPEC_SAME_TIME.md)).
- **Clock & Streams:** the midnight pass. No chance, so no new stream.
- **Conservation & Invariants:** every kilo of wood that rots or is cleared goes to `left_wood`, ties
  to `ties_gone`, bark to `strips_lost`, logs to `rotted_logs`. Nothing is put in that nobody brought.
  Each shelter remembers in `renewed` all the new parts that were ever put in.
- **Pattern Checks:** an untouched shelter falls on its day; a mended one outlives it; hours spent
  mending stay small beside those spent building; empty camps turn into ruins and then nothing.
- **Sources:**
  - Untreated stakes in the ground last one to four years: southern pine about a year in Mississippi,
    Japanese cedar and larch 1.5 to 3.8 years ([Springer](https://link.springer.com/article/10.1186/s10086-021-01976-6),
    [US Forest Service](https://research.fs.usda.gov/treesearch/33204)). No figures found for birch or
    pine in northern Europe.
  - Roofs sag and come down once the posts that hold them rot
    ([Friesem et al. 2014](https://edisciplinas.usp.br/pluginfile.php/4936226/mod_resource/content/1/Where%20are%20the%20roofs%20%28Friesem%20et%20al%202014%29.pdf)).
  - Twenty to thirty years after foragers left, a camp is a low mound
    ([Friesem et al. 2016](https://link.springer.com/article/10.1007/s10816-015-9268-5)).
  - "Half" for the fall is an estimate. No study of taking poles from old shelters was found.

**Choice:** one pace for poles, ties, bark and logs, because no source separates them for a hut.

## 2. Burial

- **Mechanism & Why:** The dead stay where they died. Those who see them know. Each of them decides
  alone whether to bury them, and a stranger far away may never be found.
  - *Who.* They ask the question they ask before any favour: would I do this much work for this person
    for nothing? That is `goodwill_covers`, from their own ties, kinship and nature. A body near their
    own hearth is also unpleasant to live with, which adds a reason even for those who did not care.
  - *How.* A shallow pit: 4 hours with an antler to dig, 8 with bare hands for a grown body, less for
    a child. Or, where there is enough wood, branches and earth heaped over the body. They pick what is
    least work with what they have. Several can work at it, and it goes faster.
  - *Where.* A body by a hearth is carried a short way off. If they know of a grave nearby they carry
    it there. Far from any hearth they bury it where it lies.
  - *At the grave.* Those who dug, and others who know and cared enough, stand there for a while.
  - *Gifts.* Each may lay in something of their own (antlers, a spare axe) if they would have
    given its worth in work. It leaves the valley's stock and stays in the grave.
  - *Living beside the dead.* An unburied body near a hearth counts against that camp when people
    weigh where to live.
  - *Quiet days.* Someone who lost a partner, parent, child or other close person makes no visits,
    walks or practice for some days. They still eat, drink, fetch wood and look after children.
- **Agent Boundary (`LocalView`):** the dead they have seen or been told of, how close they were,
  and the graves they know.
- **Config & Anchoring:** all estimates unless said; all `Anchor::Day`.
  `grave_minutes` (30, 2,000, 240), `grave_bare_hands_per_mille` (1,000, 5,000, 2,000),
  `grave_cover_minutes` (10, 1,000, 120), `grave_cover_wood` (1, 200, 40 kg), `grave_away_cm`
  (500, 20,000, 4,000), `body_near_cm` (500, 50,000, 6,000), `body_minutes_per_day` (0, 480, 60),
  `mourning_days` (1, 60, 7), `graveside_minutes` (0, 240, 30).
- **Clock & Streams:** noticed on arriving somewhere and on waking; no new stream.
- **Conservation & Invariants:** each dead person has exactly one record, lying, buried or never found;
  gifts and covering wood are counted out of the stock into the graves.
- **Pattern Checks:** close people bury, strangers do not; people who die alone far off stay unburied;
  graves gather near camps.
- **Sources:**
  - Skateholm I has 65 graves and Skateholm II 22, beside a settlement. Some people lay crouched.
    Red deer antlers were common in the graves of Skateholm II. Ochre was common. Dogs had graves too
    ([Encyclopedia.com](https://encyclopedia.com/humanities/encyclopedias-almanacs-transcripts-and-maps/skateholm)).
  - At Vedbæk graves held anything from rich goods to none, single and double, and children too; loose
    bones in the waste suggest that not everyone got a proper burial
    ([National Museum of Denmark](https://en.natmus.dk/historical-knowledge/denmark/prehistoric-period-until-1050-ad/the-mesolithic-period/a-woman-and-a-child-from-goengehusvej/stone-age-hunter-burials)).
  - Early forager burials are often shallow pits under or beside a camp, soon after death, one person
    each, with few goods ([PMC](https://pmc.ncbi.nlm.nih.gov/articles/PMC6971134)).
  - Grief brings tiredness, poor appetite and withdrawal from others
    ([PMC](https://pmc.ncbi.nlm.nih.gov/articles/PMC3384448/table/T1)). That is medical work on people
    today, not on foragers, and seven days is an estimate.
  - **Not found:** depth of the graves, and how fast people dig with sticks or antler. That foragers
    leave a camp after a death is often said, but no source found here confirms it.

**Choice:** no ochre, as there is none in the valley. **Choice:** the way people bury is not written
down as a custom. People go back to a grave they know because it is a known, quiet place.

## 3. What is shown

Shelters drawn from what is in them now: gaps, missing sheets, a frame that sags, then a heap that
shrinks. Mending, digging, carrying and standing at a grave use poses that exist. A body lies still
on its side, as if asleep; it is never drawn decaying. The ground of the viewer cannot be hollowed,
so an open pit is a dark patch with the earth from it beside it. Leaves slowly hide one that nobody buries, within 60 days,
which only the drawing knows. A grave is a low mound that sinks and grows over. Clicking
it tells who lies there, who buried them and what they laid in.

## Explicitly Left Out

- Weather as a cause of wear (the weather session), digging sticks (more foods), ochre, dogs, burning
  a hut with its dead, beliefs about death, and moving a grave.
- Wear of traps and of racks, spits and stores beyond what they had.
