# Step 19.7: Discoveries

Lorenzo's decision, 2026-12-22: people arrive knowing only how to collect and eat nuts and how to make fire. Everything else is invented or learned from others, and you can see who found what.

## Mechanism & Why

- **One record of skills** (`lore.rs`). Each person has one list: for every skill, whether they have the idea of it, whether they can do it, since when, how (from the start, invented, seen, shown, from a parent) and from whom. `person.knows(skill)` is the one question and `lore::learn` the one way in. The axes' ideas and known techniques, and the trappers' `knows`, move into it.
- **Skills.** Nuts and fire (which includes roasting on a stick in the hand) are known at the start. To be found: berries, fishing by hand, fish spear, cooking spit, stone flakes, bark strips, cord, bark tray, carrying strap, drying rack, store floor, leaf bed, hut, flaked axe, tranchet axe, ground axe, traps, soft skins.
- **Not skills:** walking, drinking, sleeping, carrying, picking up sticks. Storing nuts comes with nuts, felling with having an axe, skinning a hare with having a flake.
- **Finding out.** An idea can only come in the situation that suggests it: hungry beside ripe berries, hungry at water with fish in it, an hour of fishing by hand, meat held over the fire by hand, stones passed or nuts cracked, sticks and fibres in the hands, full hands, food that went bad, a night on bare ground. Seeing an axe gives the idea of it, whoever holds it. The idea of a hut comes on a night in the open to someone who has an axe or can make one. An axe takes attempts after the idea. Its chance is how easy the thing is, times the person's openness, times how much of the situation there was. Some skills need others first.
- **Passing on.** Someone who watches another at work may pick it up. Campmates awake at the hearth show each other what they can do. From a parent it is the same thing, recorded as such. Nobody learns what nobody near them knows.
- **Fishing in steps.** By hand first, slowly. A spear is a real object: a pole from the person's own wood, its point charred in the fire and scraped, which takes real time and wears out. It doubles the catch.
- **Hungry with no food they know of:** people look further, and otherwise go to what might be food (berry bushes, water with fish), where they may find out how to get it.
- **What work is worth doing:** food is worth getting when it brings more than working costs on top of resting (110 kcal an hour), not more than all that working burns (200). Without this, people starved beside a stream they knew how to fish.
- **Impossible without it:** a valley with a history. A group that never finds the spear is a different group.

## Agent Boundary (`LocalView`)

Decisions read only the person's own record, gear and spear, already part of their own `Forager`. An unknown food gives a rate of 0, so nobody plans a trip for food they do not know as food. Learning happens on waking, from people within sight, never from a list of who knows what.

## Config & Anchoring

- `founder_skills`: which skills people arrive with; default nuts and fire.
- `skill_rules`: one row per skill. `idea_per_million` for one hour, one night or one occasion of its situation; `seen_per_mille` and `shown_per_mille` for one hour of watching or being shown. All `Anchor::Day`: a real hour of learning is a real hour.
- `hand_fish_kcal_per_hour` (100 to `fish_kcal_per_hour`, 300). `fish_kcal_per_hour` (600) becomes the rate with a spear.
- `learns_from_age_milli` (0..=20,000, 4,000): the age from which children learn by watching.
- `spear_wood` (1..=10, 2 kg), `spear_make_minutes` (15..=600, 90), `spear_lasts_minutes` (60..=60,000, 2,400).
- `founder_tranchet_per_mille` and `founder_ground_per_mille` default to 0.

Sources and judgements: `docs/CALIBRATION.md`, Step 19.7.

## Clock & Streams

No new wake-ups. New streams `Idea { minute, forager_id, skill }` and `Lesson`, keyed on the minute, who learns, who from and the skill.

## Conservation & Invariants

- Every known skill has its needs met, a date not in the future, and a teacher unless it was found alone.
- Whoever taught it knew it at that moment.
- The wood of a spear leaves the person's wood; spears made = held + worn out + left by the dead.
- `fish_rate`, `berry_rate` and `nut_rate` follow from the record.

## Pattern Checks

- Nobody has a skill unless somebody before them invented it.
- Easy things (berries, hand fishing, leaf beds) appear within days, axes and ground stone late or never.
- Survival: deaths and causes over a year on seeds 20260813, 1 and 3, and ten years on one.

## Explicitly Left Out

- Forgetting a skill nobody uses, and doing a thing badly at first except through the existing experience curves.
- Fish landed one at a time (`real-gathering`), deer (`deer`), shelter tiers (`starter-shelters`), the household stock (`household-stock`).
