# Groups panel and better trees (asked for by the owner, 2026-12-26)

Two changes to what the viewer shows. Nothing in `valley-core` changes for them.

## 1. A panel of all groups

**Missing today:** one can look at a person, or at totals of the valley, but not at a group. Who belongs together shows only as the colour of small dots from high up.

**What it does:**

- A panel on the left (button "Groups") lists every group somebody lives in, and last the people without one. Each shows its colour, people, grown-ups and children, days since it was founded, days of food at home, places in shelters and how many have one, who is most listened to, and how many are hungry, ill or cold. Largest first; it can also be sorted by food, trouble or age.
- A click on a group flies to its camp, outlines each of its people in the group's colour with their name, also behind trees and hills, and opens the list of its members with what each does now. A click on a member follows them. Escape, the button at the top of the list or closing the panel ends it.
- Outlines and names are only painted, so clicks still go to whoever is under the pointer.

**Where each fact comes from** (all present state, worked out in `groups.rs` outside `valley-core`):

| Shown | Source |
| --- | --- |
| Days of food | what is in the stores of its households, by what those households eat in a day (`day_need_kcal`) |
| Places in shelters | `sleeps` of standing shelters at the hearths of its members |
| Most listened to | the title of step 20 (`following.rs`), over the last year |
| Hungry | reserves below `weak_per_mille`, where hunger starts to drive them |
| Ill | down with bad mushrooms (`is_ill`) |
| Cold | their body has cooled below its normal warmth (`owes_heat`) |

**Cost:** worked out four times a second in the simulation thread, as life stories are.

## 2. Better trees

**Wrong today:** broadleaf trees are a pole up to a ball of leaves, with thin shoots sticking out round the foot for people to pick from.

**What it does (`flora.rs`):**

- Trunks taper and fork. Boughs start at about a third of the height, and crowns reach lower with a broken outline, in the near, far and distant shapes alike.
- The leaves people pick hang from long drooping lower boughs, at the same places as before (`shoot`), so hands, stocks and picked leaves stay as they are.
- Trunks keep their thickness where bark is stripped.

**Check:** pictures of each kind near by, from 30 m and from far, in summer and winter; frame time of the million tree test before and after.

## 3. Bracken for beds

Looked at last. Built only if it is simple in the present way of places and leaves; otherwise what it would take goes in the report.

## As built

**Groups panel** as planned, in `groups.rs`. People have no names in the valley, so the label over a head is their number. In windows narrower than 1,200 points only one side panel is open at a time.

**Trees** as planned, with these differences:

- Pines have the low boughs too, since people pick from them as well.
- The distant shapes (beyond 900 m) are unchanged.
- Every tree of a kind has the same shape, so trees standing close together do not have higher crowns. That would need a second shape per kind, and the number of neighbours of each tree.

Frame time of the million tree test, mean of four runs each, old and new trees in turn on a computer in use by others:

| View from | Old | New |
| --- | --- | --- |
| 22 m | 7.6 ms | 8.3 ms |
| 120 m | 6.6 ms | 7.2 ms |
| 300 m | 5.6 ms | 5.9 ms |
| 900 m | 3.8 ms | 3.9 ms |
| 4,000 m | 6.5 ms | 6.8 ms |
| 9,000 m | 7.5 ms | 8.0 ms |

Single runs differ by up to 1.6 ms near by and about 0.7 ms further off. Near by the new trees do cost more, some 0.6 ms.

**Bracken** was not started, as it is not small. The drawn ferns are scattered round the camera by the viewer, and the engine knows nothing of them. It would take a new kind of place with a stock that is cut and grows back, people who notice, know and choose it, beds of bracken as well as tree leaves, yields with sources, and patches drawn from that state in place of the present ferns. It changes every history, so it deserves a step of its own.
