# How to keep the valley fast

Measured on 24 December 2026 at commit `6d47506`, seed 1, with 40 people on 7 km of land unless it says otherwise. The computer was shared with other work, so trust the ratios more than the seconds. Where a number was not measured, it says "estimate" or "not measured".

## The answer

**The engine should not move to the graphics card, and today no part of it should.** The card is good at millions of equal small sums at once. About 96% of the valley's time goes to people who wake up one after another, look around and choose, and what one does can change what the next one finds.

- One question to the card and its answer take about 0.12 ms (thousandths of a second). Half of all wake-ups are finished in 0.034 ms.
- The part that does look like work for a card (plants, stocks, weather, animals) takes about 4% of the time with 40 people and under 1% with 200. Even if it cost nothing, you would hardly notice.
- The picture is already drawn by the card. That stays.

What slows the valley down is work done again and again. It grows with the number of people and, it seems, with how much they remember.

## What will hurt first

- **Long runs.** The first half-year took 11.6 s. The eighth, a winter and spring in the fourth year, took 71.6 s with 51 people instead of 40. That is slower than one day a second.
- **More people.** Twice the people cost 2.5 to 3.8 times as much. In the first 45 days, one day a second is lost at about 95 people (estimate, between measurements at 50 and 100). With 200 people a day takes 4 seconds.
- **More land matters little.** Six times the land costs 1.4 times as much.

## What I would do, in this order

| Step | What | Expected gain | Rests on |
|---|---|---|---|
| 1 | Three small savings in the new foods (appendix 3) | 13 to 18% of the fourth winter | **Built and measured** (part 5b) |
| 2 | Go through fewer remembered places at each decision | 37 to 40% of the fourth winter together with step 1 | **Built and measured** (part 5b) |
| 3 | Keep the ways people worked out when they learn of new ground elsewhere | Almost nothing in the fourth winter: **not worth building** | Only 2 in 100 of those searches had been made before (part 5b) |
| 4 | Work out what a person sees only when a decision asks for it, and copy fewer lists of people | About 5% with 40 people, more with 200 (estimate) | That part is 11 to 13% of the time |
| 5 | Let several processor cores plan for people who wake in the same minute | At most 1.35 times as fast | Timing of every wake-up |
| 6 | Ask again about the card if the land gets a fine grid of its own, such as soil, snow or spreading fire | None now | Card test |

Steps 1, 2 and 4 help every run and stay simple. Step 5 is a large change for a small gain. To run many valleys, one on each core already uses the processor well.

## How we know that nothing changed

Every valley has a fingerprint, a number made from everything in it. Before and after each step, the same seed must give the same fingerprint at 25 days, at 55 days and at each half-year of a long run. The tests hold pinned fingerprints too. They are never re-recorded for a speed step: if one changes, the step comes out. The engine uses whole numbers only, so cores or a card can give exactly the same answers, as long as the order of events is kept.

## What you have to decide

1. **Do steps 1 and 2 come before the next feature?** I recommend it. Steps 3 and 4 can follow.
2. **How many people, for how many years, must run at one day a second?** 100 people in their first year is close. 200 people is four times too slow, and these steps alone will probably not get there.
3. **May people forget places?** After four years each knows about 67,000 of the valley's 77,000 places. Forgetting would be realistic and probably faster, but it changes how the valley plays out, so it is your decision and not a speed step.

---

# Appendix: the measurements

All figures are processor time of the engine's own thread, from one run each, unless it says otherwise. The same days took up to 1.6 times as long in one run as in another.

## 1. Where the time goes

Every wake-up timed over 60 days.

| Part | Nut season, days 10 to 22 | Winter, days 38 to 58 |
|---|---|---|
| Finding walks and routes | 19.6% | 19.6% |
| Decisions | 13.7% | 23.6% |
| Gathering what a person knows and sees for the decision | 10.8% | 12.2% |
| Looking around | 7.4% | 5.5% |
| Weighing where to live | 5.9% | 4.3% |
| Land: hourly and at midnight | 3.7% | 3.3% |
| Settling, arrivals, meeting, setting off | 1.7% | 1.4% |
| The rest of a wake-up | 37% | 30% |

"The rest" was not timed piece by piece. The profile of the nut season shows in it bending walks round trunks (9%), checking for ducks (4%) and deer (4%) along the way. Asking for memory and copying are about 10% of all time, spread over every part.

A wake-up takes 0.034 ms in the middle, 0.19 ms at the slowest tenth and 1.5 ms at the slowest hundredth. The 2% that take over 1 ms hold 37% of the time.

## 2. How the cost grows

First 45 days, ms for each day:

| People (7 km) | A day | Wake-ups a day | Decisions | Walks | Gathering | Looking | Settling | Land |
|---|---|---|---|---|---|---|---|---|
| 25 | 155 | 3,651 | 47 | 29 | 14 | 11 | 0.7 | 7.5 |
| 50 | 384 | 10,380 | 72 | 64 | 48 | 30 | 4.5 | 11 |
| 100 | 1,076 | 24,050 | 187 | 174 | 139 | 83 | 20 | 16 |
| 200 | 4,081 | 61,070 | 573 | 563 | 543 | 303 | 114 | 24 |

Settling grows fastest (6 times from 100 to 200 people), then gathering (3.9 times). Decisions and walks cost most.

| Land (40 people) | 4 km | 6 km | 7 km | 10 km |
|---|---|---|---|---|
| ms a day | 223 | 260 | 242 | 315 |

### Why a five-year run takes so long

One run, alone in the valley's place in the queue, stopped by its time limit after 400 days and 293 s. The whole five years would take about 6 minutes (estimate).

| Year | Time | Wake-ups | For each wake-up | People at the end | Places they have stood at and remember, all together |
|---|---|---|---|---|---|
| 1 | 30.8 s | 493,222 | 0.062 ms | 44 | 122,428 |
| 2 | 43.3 s | 867,770 | 0.050 ms | 51 | 171,622 |
| 3 | 56.7 s | 861,016 | 0.066 ms | 54 | 262,178 |
| 4 | 107.7 s | 973,923 | 0.111 ms | 51 | 468,486 |
| 5, first 40 days | 54.3 s | 525,623 | 0.103 ms | 45 | 391,058 |

- **Steps of 30 minutes: no.** One year took 28.9 s in steps of 30 minutes and 29.8 s in steps of a day, with the same fingerprint.
- **The sums of the measuring program: no.** Its one-year run took 34.4 s by the clock, start-up included. The plain run took about the same.
- **People: partly.** They bring more wake-ups.
- **What they remember: probably the main cause.** The last half of year 4 had as many people and wake-ups as the last half of year 2, but took 3.4 times as long. Remembered places had grown 2.7 times, time for decisions 9 times (4.1 to 36.5 s) and for walks 3.6 times (3.8 to 13.7 s). The two grow together, which does not prove cause. A profile of that winter was stopped before it finished.
- **Load: probably the rest.** Three runs at once on a busy computer took 14 to 21 minutes against about 6 here. That was not tested by running three at once.

## 3. The first 25 days since the new foods

| Commit | 25 days | Wake-ups | Each | 55 days | Wake-ups | Each |
|---|---|---|---|---|---|---|
| `67dae83`, before | 5.8 s | 84,838 | 0.068 ms | 26.4 s | 307,521 | 0.086 ms |
| `6d47506`, after | 14.1 s | 117,962 | 0.120 ms | 33.4 s | 282,730 | 0.118 ms |

No single cause. Nearly all of the extra 0.052 ms is in planning the next task, spread over many parts (from two profiles of about 12,200 samples; the parts overlap):

| Part | Before | After |
|---|---|---|
| Finding walks | 0.013 ms | 0.025 ms |
| Bending walks round trunks | 0.004 | 0.012 |
| Choosing food | 0.002 | 0.009 |
| Gathering what they know and see, with the deer near them | 0.004 | 0.011 |
| Checking for ducks along the way (new) | 0 | 0.005 |

The hunting code hardly changed, so that part costs more mostly because of what people now do and where. It is the price of a fuller life more than of waste.

Three savings look safe by reading the code. They are **not built, not tested and not in this commit**:

- What is left of a bush's nuts is worked out day by day, with two slow divisions a day. One is enough for all days. This is 12% of the first winter and 0.4% of the first 25 days.
- The search for food goes on outwards after the last place somebody knows of. It can stop there. At most 4% of the first 25 days.
- Each duck is measured against every stretch of a walk, also those far away. At most 4% of the first 25 days.

## 4. What must happen in order, and what could run at once

- About 7 wake-ups fall in each minute in which anybody wakes. 49% of the time is in minutes with 9 or more people.
- A person who wakes can wake others in the same minute, and all share the stocks of plants and fish, the groups and the totals. So results must be put in place in the fixed order.
- Planning can run at once and be checked. When each person due in a minute started from the valley as it was before that minute, 99.5% chose the same next task in the nut season (2,427 of 2,438) and 99.8% in winter (1,294 of 1,297). The rest would have to be planned again.
- Allowing only for the start of the cores, 4 cores would make this at most 1.35 times as fast, and 16 cores 1.37 times. A few slow wake-ups hold up each minute.
- Starting 8 cores takes 0.004 ms when they are awake and about 0.09 ms after a short rest.

## 5. The card

NVIDIA GeForce RTX 4070 Laptop, through the same library the viewer uses.

| Test | Time in the middle |
|---|---|
| There and back with 64 or 4,096 small sums | 0.12 to 0.14 ms |
| A million sums, one number back | 0.10 to 0.11 ms |
| A million sums, all answers back | 1.8 ms |
| The million sums on one processor core | 0.54 ms |

So the card wins only when a million sums stay on it. The valley has some 960 minutes a day in which somebody wakes. One trip for each would cost about 115 ms a day, against 242 ms for the whole valley today and about 45 ms for all walks (worked out from the measurements).

Which parts would suit a card: plants and stocks do, but they are too small. Decisions are long chains of "if this, then that". Searches for a way take a different number of steps for each person and depend on each step before. Neither suits it.

Exact whole-number results are possible, with limits. The card's language has whole numbers of 32 bits ([WGSL specification](https://www.w3.org/TR/WGSL/)). Numbers of 64 bits are an extra that not every card and system offers ([wgpu features](https://docs.rs/wgpu/latest/wgpu/struct.Features.html)). This card has it. We found none of 128 bits there, and the engine uses those in its routes, shores and bodies, so these would have to be rewritten.

## 5b. Why a wake costs more in the fourth winter, and what to do

Counted on 26 December 2026, seed 1, for each wake, in the first half-year and in the eighth (the fourth winter). The timers add some cost of their own.

| For each wake | First half-year | Fourth winter |
|---|---|---|
| Time in all | 106 us | 327 us |
| Searches for food to eat | 0.024 | 0.208 |
| Time in those and in searches for the store | 11 us | 116 us |
| Patches of land looked at | 64 | 929, of which 223 held a place of the food looked for |
| Remembered thickets gone through to see whether food is left | 4 | 523 |
| Times the catch of a water was worked out | 0.1 | 151 |
| Searches for a way that nobody had looked for before | 0.061 | 0.096, each over three times as much ground |

In the fourth winter people are hungry. They look for food about nine times as often as in the first half-year, and each look goes through everything they know. Searches for food in the same hour at the same spot are few (0.05 a wake), so keeping answers would save little. Of the searches for a way, 2 in 100 had been made before, so **step 3 of the plan would save almost nothing in the fourth winter**.

**Design.** Three lists are gone through in full where a short look is enough. No choice changes.

1. **Patches without the food.** The land keeps, for each food, which patches hold it. The outward search passes over all others at once. Expected: 45 of 327 us.
2. **Thickets with too little left.** One table says how much must have hung there on each day for enough to be left today. One comparison then replaces working out the loss of every day since. Expected: 17 us.
3. **Waters fished before.** What each is expected to bring is worked out once for each search. Expected: 25 us.

Expected in all: about 87 us, or 27% of the fourth winter. The searches for a way (69 us) are left alone: they are new each time, and a quicker method could give another way.

**Result.** Measured the fair way: one program holds each version, brings it to day 325 once, and then times the same 15 days from a copy of that state, each version in turn, six times, on one fast core.

| Version | Billions of processor cycles, least / middle / most |
|---|---|
| Before | 75.9 / 86.6 / 89.4 |
| Step 1 | 66.1 / 71.5 / 74.7 |
| Steps 1 and 2 | 48.0 / 51.5 / 53.5 |

**What is left.** Every wake is cheaper, but one in the fourth winter still costs about three times one in the first half-year (224 and 70 us, with the counters running). In the fourth winter, the ways take 61 us of the 224, the outward search for food 29 and the bends round trunks 28. No one change that keeps every choice the same is known to save another quarter.

## 6. What was not measured

- The gain of steps 1 and 2 outside the fourth winter, by the fair way of part 5b.
- More than one seed, more than 200 people, and more than 45 days with other numbers of people.
- Three long runs at once.
