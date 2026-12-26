# Groups panel and better trees (approved by the owner in chat, 2026-12-26)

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

To be filled in.
