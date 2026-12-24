# Step 19: Evenings by the fire

Approved by the owner: "I also really like the evenings by the fire idea. I thought it was already
implemented. Please implement that." And: "Let's not do conflict or anything like that yet."

## What an evening was before this step

**There already:**
- People are awake at home after dark, for about as long as real foragers are.
- They sit "by the fire", but each at their own hearth, 7 m or more from the campfire.
- Some of them harden a spear, twist cord or work a skin by its light.
- Two people resting at their hearths within 20 m have a small chance an hour that one shows the
  other a skill.
- Time within 20 m of each other makes people familiar, even asleep.
- News passes in four narrow cases: whoever proposes a move tells the party about the water there,
  hunters tell their camp where they saw deer, and a camp hears what an axe and firewood go for.

**Not there:** nobody went to sit with anybody. Nobody said anything about what had happened. There
were no stories, no hearsay, and nobody could think well or badly of somebody they had not dealt
with. Food that one person found stayed that person's secret.

## Mechanism & Why

**Gathering.** In the dark, someone who is neither sleepy nor has something to eat or cook at home
weighs company: the people awake at the campfire, those awake around the camp who may come, and those
at their own hearth. How closely they are related and how much of their days they share say how much
each is worth, as when they choose where to live. What they have heard of somebody counts too.
Outgoing people go most evenings, others less, and it differs from one evening to the next. They walk
there, sit, and go home when they are sleepy, hungry with food at home, or left alone. So some
families stay in and everybody goes to bed at their own time. Someone of another camp, or of none,
whose own fire is close enough to hear the voices comes if they know somebody there. They stay if
somebody there has the goodwill for it.

**Talk.** At a lit fire one person speaks at a time, for 5 to 20 minutes, and the others listen. What
they tell is a **tale**: one thing that really happened, when, and to whom.

| Tale | Where the first teller has it from |
|---|---|
| Where they fished or picked, what they got and what is left | they did it |
| Meat cut from a deer | they did it |
| A skill somebody came to | their own, or they were there |
| A birth, a death | they were there |
| A walk to another camp | they went |
| Who gave them something, who refused it with some to spare | they were giver or asker |

Whoever has the strongest wish to speak goes next. That hangs on how outgoing they are, how much the
best thing they know is worth telling, and how long ago they last heard or told it. A death is still
worth telling years later; a berry bush is not worth telling next week.

**Hearsay.** Everyone who sat there from beginning to end now holds the tale too, with who told them,
when, and through how many mouths it came. They can tell it again. So a story can outlive those in
it. A tale is never changed on the way: there are no lies and no mistakes in this step.

**What it does**, through what people know and feel and nothing else:
- *Places.* When someone weighs where to fish or pick, a tale newer than what they saw themselves
  shifts what they expect there, by as much as they trust it: 70% from someone who was there, 49% at
  second hand. If they do not know the place at all, it draws them that way when they go looking for food.
  What they saw themselves stays apart and is never overwritten.
- *Skills.* The rule in `lore.rs` stays the only one. In the dark it now asks that both sit at the
  same fire, and someone who has heard that the other can do a thing asks to be shown that thing first.
  The chance an hour is the same as before. An afternoon side by side that ends at dusk counts as by day.
- *Ties.* Sitting together counts as time together, as it always has.
- *Regard.* Hearing that somebody gave, or came to a skill, is worth some minutes of acquaintance with them, and hearing
  that they refused costs as many. It fades the better the two know each other. It sways whom people
  ask first, whom they give to, and whose fire they like. Regard is worked out from the tales a person
  holds, so it is their own, and it goes when they forget.

Without this step no knowledge can cross from one family to another except by watching, and nobody can
be known for anything. It is also what step 20 needs: the engine still names nobody as standing above
others, and the viewer only counts who is well spoken of.

## Agent Boundary (`LocalView`)

`ForagerView` gets `evening`: which lit fire within earshot they would rather sit at than at home,
and whether they would rather stay where they sit. Only people awake whom they know weigh in it. It
also gets what they have heard of food places, out of their own memory. A listener learns only what
the teller already held, and only by sitting there. Nobody learns of a death that nobody saw. Who
speaks next is nobody's decision: whoever there has the strongest wish begins.

## Config & Anchoring

| Parameter | Min | Max | Default | Source |
|---|---|---|---|---|
| `tale_minutes` | 2 | 60 | 12 | Assumed. Wiessner counted conversations of over 20–30 minutes; a tale here is one turn in one |
| `tales_remembered` | 1 | 1,000 | 60 | Assumed; keeps memory bounded |
| `hearsay_trust_per_mille` | 0 | 1,000 | 700 | Assumed: less than seeing it |
| `said_goodwill_minutes` | 0 | 10,000 | 120 | Assumed: two hours of acquaintance a tale |
| `earshot_cm` | 0 | 100,000 | 20,000 | Assumed: voices round a fire on a still night |

None of these is tied to a day or a year. How long each kind of tale stays worth telling is in days,
in `tales.rs`.

## Clock & Streams

Nothing runs every minute. A tale ends when its teller's rest ends, and that wakes the next speaker.
New streams: `Evening { day, forager_id }` for the mood of the evening, and `Talk { minute,
forager_id }` for what is told, how long it takes and who goes on.

## Conservation & Invariants

- Every tale of a birth, death or skill matches the record of it.
- A tale is held at first hand with nobody as its source, or from somebody else through at least one mouth.
- Nobody holds more than `tales_remembered`, or a tale from a time to come.
- One tale at a time at a fire, and its teller sits there.
- Sitting at the campfire burns no wood of its own; the campfire burns what it always did.

## Pattern Checks

- Stories make up most of the talk by the fire, talk of food little (Wiessner 2014: 81% and 4%).
- Several people at one fire on most evenings, up to about 15.
- Time asleep and the time of dropping off stay where Yetish et al. 2015 have them.
- Counterfactual: the same valleys without evenings, for skills, places known, ties, starved and alive.

## Explicitly Left Out

Quarrels, lies, mistakes in the telling, jokes, songs, talk by day, feasts, working on something while
sitting with the others, going to look for somebody who has not come home, and any influence of regard
on where the camp moves (step 20). `tell_of_water` in `homes.rs` still writes what it tells as if it
had been seen; it is older than this step and is left alone.
