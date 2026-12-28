# Step 20: Influence (proposed 2026-12-24, approved by the owner with its recommendations)

People come to count for more or less in each other's eyes, by what they are seen to bring home and by what they give. When somebody proposes to move the camp, that decides how far each household believes them. Nobody is given a rank, and nobody has to obey. Conflict and dominance stay out.

## What is there today

All paths are in `crates/valley-core/src`.

- **Moves are proposed and joined freely.** Once an evening each household weighs where to live (`homes.rs:537`). If somewhere is better, it asks the others, who join one by one if they gain too (`homes.rs:841`).
- **Everybody is believed completely.** A listener takes the lower of two estimates of the daily food work, their own and the one from the proposer's knowledge (`homes.rs:341-354`). The best provider in the camp and the worst are believed alike.
- **Generosity already counts.** Help received and refusals are remembered in minutes of work (`Tie` in `ties.rs`). They make somebody's company worth more or less when people choose a home (`homes.rs:226`), so people already tend to go with those who gave to them.
- **Hearsay exists.** Tales tell who gave, who refused and who learned a skill. They change whom people ask, give to and sit with (`tales.rs:248-270`), but not where they live.
- **People learn from whoever is near** (`lore.rs:826`), without choosing whom to watch.

**Truly missing:**

1. Nobody remembers how much food they have seen another person bring home. Only the person who caught it holds it as their own experience; others may hear a tale of it.
2. Whose word it is makes no difference to a move.
3. Nobody asks "shall we all go?". The first household to join compares leaving with the proposer alone against staying with everyone else, so a move the whole camp would like can fail because nobody goes first.

## Mechanism & Why

1. **Seeing what comes home.** When somebody comes home with food they gathered or caught, the grown people of their camp who are awake within 30 m see how much. Each adds it to what they remember of that person. Everyone keeps the same count of their own food. Both fade like the rest of a relationship.
2. **Believing a proposer.** A listener's estimate becomes a mix of their own and the proposer's, weighted by the food each remembers the two of them bringing home. If I have seen you bring home three times what I do, your word counts for three quarters. If I have never seen you bring anything, I go by what I know. If neither has a record, it is half and half. A couple goes by the better of its two results, as today. This is used both for the new place and for staying.
   - Somebody who knows of no food near the new place assumes it is like where they live now. Today's sum would read not knowing as "food there takes all day" (`homes.rs:256`), and mixing that in would sink every move to new ground.
   - A proposer who knows of no food near the present home has no say about staying.
3. **"Shall we all go?"** The proposer first asks the whole camp. Each household compares everyone there with everyone here.
   - Those who prefer to go form the party.
   - Whoever no longer gains, given who is really going, drops out, until nobody else does.
   - Then the others may still join one by one, as today.
   - The proposer goes only if it is still worth it for them.
4. **Generosity keeps its present job.** It makes people want to live with somebody. It is not added to the food count, because the two have no common measure and any exchange rate would be invented.
5. **Who is offered food first.** Somebody with food to spare now offers it to hungry campmates in list order (`wake.rs:205`), which means nothing. They will offer it first to close kin, then to those they owe most, then to those they have seen bring home most. Whether they give at all does not change.

Following comes from two real reasons: "they know where food is" and "I do better living with them". There is no reward for following and no bonus for being respected.

**Impossible without it:** one person's opinion moving a camp more than another's, that weight growing and fading with what they do, and a camp leaving together because its members trust the one who proposed it.

## Agent Boundary (`LocalView`)

Each person uses only:

- what they saw carried home while awake and near, which can mislead: a lucky hunter looks better than a steady one, and someone who works longer looks more skilled
- their own count, their own ties, and what the proposer tells them at the fire

They never see another person's true skill, the view others have of anybody, or a camp average. No total or rank is kept in the engine.

One caution: `homes.rs` takes the whole state, not `&LocalView`, and so do most social rules. This step adds no new exception and passes the mixing rule only the two estimates and the two counts. It also leaves one present leak alone: a proposer's figure is turned into the listener's by comparing their true fishing rates (`homes.rs:351`). Moving `homes.rs` behind a view is separate work.

## Config & Anchoring

No new setting is planned.

| Number | Value | Source |
| --- | --- | --- |
| How fast the food count fades | `tie_fade_per_million_per_day`, 3,844 (half in 180 days) | Existing. Using it here is an assumption |
| How near one must be to see it | 30 m, `TALK_CM` in `hunting.rs` | Existing. Using it here is an assumption |
| Weight of a kilocalorie seen against one's own | equal | Assumption: the only choice that favours nobody |
| Trust in one's own view with no record on either side | half | Assumption |
| What an unknown place is taken to be like | the present home | Assumption: neither hope nor fear |

That food brought home stands for good judgement about places is also an assumption. Studies support prestige from skill in general, not this exact rule.

## Clock & Streams

- No new wake-ups and no chance.
- Seeing food happens when somebody arrives home, where the camp already hears of a deer (`wake.rs:2125`). Fading happens in the present daily pass.
- **Cost:** two numbers per relationship, one look round per homecoming, and at most one more round of weighing for each place considered. Choosing camps is already expensive. To pay for it, an evening's food-work estimates are kept by household, whose knowledge it is, place and number of mouths instead of being worked out again each time word goes round.
- **Limit:** `valley-cli bench --days 90`, before and after on the same machine, must not be slower for each simulated day. If it is, the step is not finished.

## Conservation & Invariants

- Seeing and believing move no food, wood or people.
- Counts are never negative. Nobody remembers seeing more of a person's food than that person gathered.
- Food counts once: not again when moved, stored, given away or fetched from an old home.
- A mixed estimate lies between the two it was made from.
- Every household in a party gained by its own weighing when it joined, and households are never split.
- The banned words stay out of `valley-core`.

## What the observer shows

The engine adds one event for each proposal: who proposed, where to, who was asked and who came. From it the viewer works out, outside `valley-core`:

- **Share of say:** of all households that came along on somebody else's proposal in the last year, the part that followed each person
- how that compares with the same followers dealt out at random among the proposers
- the label (decision 3)

## Pattern Checks

Compared with the version before it, on three seeds for a year and one for ten years. Moves, splits and followers are measured on today's version first. I found no published figure for how concentrated say is among mobile foragers, so that number is reported, not judged against a target.

| Real pattern | What we look at |
| --- | --- |
| Camp decisions are talked over and shared, with more weight for respected people [1, 2] | Say is less equal than chance, yet several people in a camp are followed |
| Some people influence camp moves without power to command [1, 3] | Some households decline even the most followed person |
| Followers check would-be leaders by ignoring or leaving them [4] | Camps still split; the most followed person changes over the years |
| Mixed: Tsimane leaders took no more of the spoils of shared tasks, but village representatives were given about twice the meat [3] | Report what the most followed eat, store and are given; no pass or fail |
| Hunting reputation reflects skill, but noisily [5] | What people have seen of someone matches their true skill only roughly |
| Hadza prefer to camp with good hunters and generous people [6, 7] | Good providers and givers have more households living with them |

**It is not working if:**

- the share of say is no different from chance
- one person holds nearly all of it for life
- households that followed are hungrier afterwards than those that declined
- camps stop splitting, or go to and fro
- old people are never followed. Many foragers respect elders [1], but they bring home less, so this rule may miss them. That would be reported, not patched with a bonus for age.

Deaths are reported and explained. They are not a reason to tune.

## Explicitly Left Out

- conflict, dominance, fear, orders, punishment
- blame for bad advice, boasting, lies, and speeches against a proposal
- choosing whom to learn from by respect
- tales of a catch adding to the food count, which would count the same food twice
- separate respect for each kind of work, until roles and deals gives each its own experience
- dividing a large kill among the whole camp (decision 2), and a shared store for a camp

## Fit with roles and lasting deals

Build influence first, then [roles and deals](DELTA_SPEC_ROLES_AND_DEALS.md).

- A deal is judged by "what they have seen of the other's work". This step builds that memory.
- Deals need partners who stay near each other. Camps that move together help.
- This step is small and touches mainly `homes.rs` and `ties.rs`. Deals change skills, daily choices and trade.

The price: all food work is still one skill, so people differ less than they will later, and say may come out fairly even. Measure it again after roles and deals. The food count is then split by kind of work, and an open deal becomes one more reason to stay together.

## Decisions for the owner

1. **Influence before roles and deals?** Recommended: yes, for the reasons above. The other order gives sharper differences between people sooner, but deals would need their own memory of others' work.
2. **Should this step also decide how a large kill is divided?** Recommended: no, leave it to step 21. Today anyone in the camp who knows of a dead deer may go and cut meat, so there is no shared pile to divide. Evidence on how far hunters control it is mixed; one Hadza study found their own households clearly gained [8]. This step changes only who is offered spare food first. The roadmap line for step 20 would be changed to match.
3. **When may the viewer say "chief"?** Recommended: only when one person holds more than half of a camp's say over a year, more than everyone else together. Below that, the viewer says "most listened to". Half is a definition, not a finding, and most camps may never have a chief.

## Sources

Read for this plan; "abstract" or "news" means only that was read.

1. Garfield, von Rueden & Hagen 2019, review, section on egalitarian foragers: Mbuti camps decide by discussion with respect for elders; older Aka men have more influence on moves. https://anthro.vancouver.wsu.edu/documents/584/garfield_et_al_2019.pdf
2. Batek of Malaysia, news: moves are discussed and decided together, before food runs out. https://www.eurekalert.org/news-releases/537258
3. Von Rueden et al. 2014, parts: !Kung leaders influence camp moves (citing Marshall 1960); Tsimane farmer-foragers, leaders' shares and gifts. https://www.gurven.anth.ucsb.edu/sites/secure.lsit.ucsb.edu.anth.d7_gurven/files/sitefiles/papers/vonruedenetal2014hn.pdf
4. Boehm 1993, parts: 48 small societies that keep leaders in check, among other ways by ridicule, disobeying and leaving. https://www.gwern.net/doc/sociology/intrasexual-aggression/1993-boehm.pdf
5. Stibbard-Hawkes et al. 2018, abstract. https://openresearch-repository.anu.edu.au/items/27b77f3b-e1b9-4160-871a-6494dec79446
6. Smith & Apicella 2020, abstract: 156 Hadza in 17 camps; hunting counted more in 2016, generosity more in 2019. https://rex.libraries.wsu.edu/esploro/outputs/journalArticle/Partner-choice-in-human-evolution-The/99901228253501842
7. Wood 2006, news: women and most men chose the camp of good hunters. https://www.sciencedaily.com/releases/2006/02/060228175555.htm
8. Wood & Marlowe 2013, abstract. https://onwork.edu.au/bibitem/2013-Wood,Brian+M-Marlowe,Frank+W-Household+and+kin+provisioning+by+Hadza+men/

Prestige also mattered more than dominance for who was elected among the Chabu, former foragers in Ethiopia (Garfield & Hagen 2019, abstract). https://par.nsf.gov/servlets/purl/10094844

## As built, 2026-12-26

Where the plan left something open or did not fit the code, the simplest reading was taken:

- **What counts as brought home.** What somebody gathered and still carries when they reach their hearth. Food eaten or lost on the way is seen by nobody, and nobody is credited with more than they still carry. It is counted before it is shared or stored.
- **"Knows of no food near"** means none within 500 m of the place, the distance the code already uses for new ground (`NEW_GROUND_CM`).
- **A proposer who knows of no food near the new place** has no say about it either, for the same reason as at the present home.
- **The event** is written for each place put to the others, not once an evening, and carries nobody who came if the proposer gave it up. Someone who lives alone or whom nobody could hear proposes to nobody, so there is none.
- **The count is kept in the tie.** Each person remembers a limited number of people, so it can be forgotten with the rest of the tie.
- **The check** that nobody remembers more of a person's food than that person counts themselves allows 1 kcal, because the two fade with their own rounding.
- **Share of say counts who really set off.** It is counted by camp over the households who live there now. The people one could have followed are those who proposed a move in that year.
- **One household is enough for "chief"** if nobody else was followed, because decision 3 sets no lowest number. The line beneath always gives the counts.

What it did in a year is in [CALIBRATION.md](CALIBRATION.md). In short: by this plan's own list it is **not working yet**. Say is spread no differently from chance.
