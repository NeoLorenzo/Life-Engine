# Chiefs and the plan for the day (approved by the owner 2026-12-28, to be built after roles, deals and group work)

Some people speak up, make a plan for the camp and tell others what to do. Others go along, grumble, refuse or leave. Whoever is followed for long is what the viewer calls a chief. The owner asked for this on 2026-12-28, together with [roles and lasting deals](DELTA_SPEC_ROLES_AND_DEALS.md), which comes first.

The words chief and leader stay out of `valley-core`. The engine knows only who proposed a plan and who followed it.

## What it was really like

- **Mostly weak chiefs.** Leaders among egalitarian foragers have no power to force anybody. They lead by good decisions, and followers give respect and trust in return [1]. When a Hadza man tried to get others to work for him, they let him see that they found it funny [2].
- **What lifts somebody up.** Skill, a name for good decisions, being outgoing, speaking well and being physically imposing [1]. Among the Tsimane, who farm and forage, elected leaders are strong and have more kin and partners [3]. Support from others predicts getting one's way in a group best, and body size comes second [4].
- **What brings them down.** Followers criticise, ridicule, disobey, depose or desert them, and in some societies killed them [2]. Nambikwara families went to another band when a chief could not keep them in food or asked too much [2].
- **Power for one job.** The "rabbit boss" of the Great Basin had real authority, which ended with the hunt [5].
- **When chiefs grow stronger.** In larger groups, with stores or rich places worth holding, and with conflict [1].
- **In our time and place.** In Mesolithic Denmark a social hierarchy is "far from clear" [6].

So a bossy chief is possible here, but should be hard to become and easy to lose. Strong chiefs should appear, if at all, in big camps with full stores.

## What is missing today

- Nobody plans for more than their own household. Two people at most drive deer together (`join_a_hunter` in `hunting.rs`).
- Influence (step 20) came out no different from chance. It counts only food seen brought home. The support of friends and kin, the strongest thing in [4], has no part in it.
- Nobody can ask for work, so nobody can agree, sulk or refuse.
- Nobody is cleverer than anybody else. People differ in body, personality and three talents (gathering, wood, craft).

## Mechanism & Why

1. **A quick mind.** Each person is born with one, partly from their parents. It does two real things: they learn every kind of work faster, and they remember more exactly what others are good at. A clever planner puts the right people in the right place because they know better, not because of a bonus.
2. **No number for aura.** Charisma is what others make of somebody: how outgoing they are, how strong they look, what they have been seen to bring home and give, and how many friends and kin they have there. It differs for each onlooker and can be lost.
3. **Speaking up.** In the evening at the fire, or in the morning, somebody may lay out a plan for the next day. Outgoing and conscientious people do it more, anxious ones less, and only if they expect the camp to do better by it than if everybody goes their own way.
4. **The plan.** It says who does what: fish, gather, fetch wood, build, hunt together. The planner knows only what they have seen of people's work and of the camp's stores. Those who find food feed those who do the other work. It is a lasting deal among many, arranged by one person, and uses the same rules.
5. **Each person answers for themselves.** They weigh:
   - what they expect to gain, trusting the planner as far as the planner has earned it
   - how much worse the work is for them than what they would have done
   - what they owe the planner, and who else goes along
   - pressure: standing up to somebody much stronger is harder, above all for the anxious
   - their own nature: agreeable and conscientious people go along more easily [7]
6. **Four answers.**
   - *Gladly:* they gain and like it.
   - *Grudgingly:* they do it and remember it. Grudges add up.
   - *No:* they do their own thing. The others see it, and the plan carries less weight next time.
   - *Enough:* somebody with many grudges argues in front of everybody, and then leaves with their household and whoever sides with them, if they expect to live better elsewhere.
7. **Nice and bossy.** An agreeable planner gives people what they like. A disagreeable one gives them what the plan needs, liked or not. That gets more done for a while, and makes more grudges.
8. **Rising and falling.** When a day goes well, those who took part trust the planner more. When it goes badly, they trust them less. If two people keep making plans, each household chooses whose to follow, and the camp may split.
9. **Bigger work together.** Three or more people can drive deer, and several can build one shelter. This is where planning can really pay. Without it a chief would have little to offer.

**Better cohesion and better roles are results, not rules.** A camp with a good chief does better only because fewer people do the same job twice, the right people do the right work, and larger work gets done. A bad chief makes things worse.

## Approaches considered

| Approach | For | Against |
| --- | --- | --- |
| **A. Plans that people answer one by one** (recommended) | Chiefs rise, get bossy and fall through what people really do | The most work; many camps may never have a chief |
| B. The camp elects a chief who then assigns roles | Simple and easy to see | A role handed out by the code, and not how foragers did it |
| C. Only stronger influence, no orders | Small | Nobody delegates, so not what was asked for |

## Agent Boundary (`LocalView`)

A planner uses what they have seen of others' work, the stores they have seen, and their own knowledge of the land. A listener uses the plan as spoken, their own ties and memories, and how strong the speaker looks. Nobody knows another's true skill, personality, mind or grudges.

## Config & Anchoring

To be set with sources in `docs/CALIBRATION.md` before coding: the spread of the quick mind and how much is inherited; how much it speeds learning; how traits shift speaking up and going along. Modern studies link leading with being outgoing (0.31), conscientious (0.28), open (0.24) and calm (0.24), and hardly with being agreeable (0.08) [8]. They guide the direction, not the exact size.

## Clock & Streams

At most one round of plans per camp a day, at the evening fire or in the morning. One new random stream, for the quick mind at birth. The cost for each simulated day is measured before and after.

## Conservation & Invariants

- A plan creates no food, wood, skill or time.
- Everybody who follows has answered for themselves; nobody is moved by the engine.
- Every plan has one living planner. It ends with the day, or with the planner's death.
- Food promised for work comes out of what somebody really holds.

## What the viewer shows

- who is the chief of each camp, and who follows them gladly or grudgingly
- on a person's panel: what they mostly do, their open deals, whose plans they follow, and their grudges
- in the feed: plans, refusals, arguments, people walking out, and a chief losing their following
- **"Chief"** only for somebody whose plans at least two other households have followed on most days of a season

## Pattern Checks

Against the version before it, on twelve paired valleys for three years:

- followers are chosen by more than chance, which influence alone did not reach
- most small camps have no chief; larger camps with stores have one more often
- chiefs are more often outgoing, strong, clever and well connected; some are bossy
- refusals and walk-outs come mostly from disagreeable people and under bossy planners
- chiefs change; hardly anybody holds on for life
- the difference in food, spare time and deaths between camps with and without a plan is reported, whichever way it goes

If chiefs turn out not to help, that is reported. It is not a reason for a bonus.

## Explicitly Left Out

- blows, injuries and killing, which have [their own plan](DELTA_SPEC_FIGHTS.md) and are built last
- chiefs taking a bigger share, tribute, and a title that passes to a child
- right and wrong, which belongs to morality
- several camps under one chief

## Order of work

1. **Roles:** each kind of work has its own experience, and couples divide their work.
2. **Lasting deals** between two people.
3. **Bigger work together:** hunting drives and building with several people.
4. **The quick mind, plans, answers and chiefs.**
5. **Arguments and walking out.**
6. **Strength and fights** ([plan](DELTA_SPEC_FIGHTS.md)).
7. Later, each with its own plan: tribes (camps that belong together through kin, visits and gatherings), then morality.

Each part is checked and goes into the app before the next.

## Sources

Read in part, except where noted.

1. Garfield, von Rueden & Hagen 2019. https://anthro.vancouver.wsu.edu/documents/584/garfield_et_al_2019.pdf
2. Boehm 1993, citing Woodburn on the Hadza and Lévi-Strauss on the Nambikwara. https://www.gwern.net/doc/sociology/intrasexual-aggression/1993-boehm.pdf
3. Von Rueden et al. 2014, abstract. https://digitalcommons.chapman.edu/esi_pubs/215
4. Von Rueden et al. 2008, men only. https://www.gurven.anth.ucsb.edu/sites/secure.lsit.ucsb.edu.anth.d7_gurven/files/sitefiles/papers/vonruedenetal2008.pdf
5. Great Basin societies. https://pages.hmc.edu/beckman/western/GBSociety.htm
6. Late Mesolithic burial at Strøby Egede (2022), seen only as quoted in search results. https://www.cambridge.org/core/product/71704BF7531EA5DE51F398A929C2F1DC/core-reader
7. Bègue et al. 2015, from search results: 65 people obeying orders to give shocks. https://archivesic.ccsd.cnrs.fr/sic_01158395
8. Judge et al. 2002, figures from search results. https://pubmed.ncbi.nlm.nih.gov/12184579/
