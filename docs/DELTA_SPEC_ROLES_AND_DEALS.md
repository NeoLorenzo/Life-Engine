# Roles and lasting deals (approved by the owner 2026-12-22)

The owner agreed on 2026-12-22 that nobody should be given a role. Roles should grow from what people are good at and from what they can trade. What is missing is a deal that lasts, such as "I fish for both of us, you build". The step gets its number when it is built.

**Built on 2026-12-28:** a skill for each kind of work, the couple's division of work, and the display (`skills.rs`, `couples.rs`, `forager.rs`; figures in [CALIBRATION](CALIBRATION.md)). Lasting deals are next.

## Why it cannot happen today

- **All food work is one skill.** `skills.rs` keeps a single forage experience, used for berries, nuts and fish alike. Someone who fishes every day becomes just as good at picking nuts, so nobody can become the fisher.
- **Only firewood and axes are exchanged.** A swap is wood for food, there and then, between two people of one camp (`trade.rs`). Axes are sold. Nobody can offer work.
- **Nothing is promised.** People remember favours and refusals (`Tie.credit` and `Tie.grievance`), but cannot agree on tomorrow.

## Mechanism & Why

1. **Each kind of work has its own experience.** Fishing, picking, trapping, hunting, woodwork and building each improve with practice and fade without it. Related work helps a little, as `transfer_per_mille` already does for axes. A small early difference in talent or practice can then grow into a real one.
2. **A couple divides its work first.** They share one stock, so no payment is needed. When both have work to choose, each takes what they are better at compared with the other. This is comparative advantage: someone who is best at everything still gains by doing what they are best at by the widest margin.
3. **Two people can agree on a lasting deal.** Each promises one kind of work or its product for the other, for a few days.
   - **When:** they are together and at rest, know each other, and each has work they would rather not do.
   - **Whether:** each compares the hours their needs take alone with the hours they would take under the deal, using only what they have seen of the other's work. Both must expect to save time. Otherwise there is no deal.
   - **Terms:** the saving is split by the bargaining rule that wood swaps already use.
   - **Keeping it:** goods are handed over when the two really meet, from what is really held.
   - **Falling short:** a bad day is remembered as a debt. Goodwill covers it for a while, as it does for gifts. After that the deal ends and the grievance stays.
   - **Going on:** when the days are over, both weigh it again with what they have learned. Deals that work are renewed, and a long run of renewals is what we would call a role.
4. **A single job is the short form.** "Help me with my shelter today and I will feed you" uses the same rules. The shelters session is building this help. This step should take it over, not add a second version.

No role is stored on anyone. The viewer works out what a person mostly does and for whom from their real work, and shows that, with their open deals, on their panel. Making, renewing and breaking a deal goes in the events feed.

## Agent Boundary (`LocalView`)

A person knows their own rates and needs, their own deals, what they have seen others bring home or make, and what they have been told. They do not know another person's true skill, stock at a distance, or plans. A wrong guess leads to a bad deal, which is what should happen.

## Config & Anchoring

To be set, with sources in `docs/CALIBRATION.md`, before coding:

- learning speed for each kind of work (`Anchor::Year`); today's forage and wood values are the starting point
- how much practice in one kind of work helps another
- how many days a first deal lasts (`Anchor::Day`)

Personality affects a deal only where research supports it. The likely cases are keeping promises (conscientiousness) and forgiving a short day (agreeableness).

## Clock & Streams

Deals are considered when two people who are both free are together at a hearth, at most once a day for each pair. No new random stream is expected.

## Conservation & Invariants

- A deal creates no food, wood or work. Everything handed over leaves one person and reaches the other.
- Each deal has two living people who both know its terms. A death ends it.
- Total experience gained matches the hours really worked in each kind of work.

## Pattern Checks

Compared with a run that has deals switched off, on three seeds for a year and one seed for ten years:

- hours of work per person fall, or the same hours bring in more
- some people specialise modestly; nearly everyone still does several kinds of work, as in known mobile foragers
- deals form mostly between people who live near each other and whose skills differ
- people do not die more often because they relied on a deal

If deals turn out to be rare because people are too alike, that is the result to report. It is not a reason to add a bonus.

## Explicitly Left Out

- a shared stock for a whole camp, which waits for the chief
- money, prices that everyone knows, and deals between more than two people
- orders: nobody can be told what to do

## Order of work

Build it after these sessions are joined, because it needs all of them:

- discoveries: which kinds of work exist and who knows them
- household stock: one stock for a couple
- starter shelters: help in return for food

Then: separate experience, the couple's division of work, lasting deals, and the display. Each part is checked before the next.
