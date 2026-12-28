# Step 19.10: Discoveries

Lorenzo's decision, 2026-12-22: whatever an ape could do with its bare body, people do from birth, and fire is assumed. Whatever needs a tool, a change to a material or something built is learned: invented by somebody, or picked up from others. You can see what leads to what and who found it. (This replaces the first version of the same day, in which people arrived with nuts and fire alone.)

His decision, 2026-12-24: founders grew up somewhere, so they arrive knowing how to stay alive (`lore::BROUGHT`): fire, the cooking spit, stone flakes, bark strips, cord, the digging stick, the fish spear, the hunting spear, the lean-to, soft skins and the cape. Since 2026-12-28, also his decision, they know how to hunt deer with that spear; bows are still to be found. Children born here still start with fire and their bare hands and learn from the people around them. Everything else is still to be found.

## Mechanism & Why

- **One record of skills** (`lore.rs`). Each person has one list: for every skill, whether they have the idea of it, whether they can do it, since when, how (from the start, invented, seen, shown, from a parent) and from whom. `person.knows(skill)` is the one question and `lore::learn` the one way in. The axes' ideas and known techniques, and the trappers' `knows`, move into it.
- **Natural, so not skills at all:** walking, drinking, sleeping, carrying, picking up sticks; gathering, cracking and storing nuts; picking berries; catching fish by hand; eating raw; heaping up leaves to lie on. They have no rule, no badge and no event.
- **Assumed (`lore::ASSUMED`):** making fire, which includes roasting on a stick in the hand. Everyone born here has it; founders also bring what `lore::BROUGHT` lists.
- **Skills to be found, 15:** fish spear, cooking spit, stone flakes, bark strips, cord, bark tray, carrying strap, drying rack, store floor, hut, flaked axe, tranchet axe, ground axe, traps, soft skins. Felling comes with having an axe, skinning a hare with having a flake, cutting nettles with peeling bark.
- **The tree.** `Skill::needs` says what must be known first, and that is the whole skill tree. A skill cannot be found or picked up before what it needs. `SkillSet` has room for 64.
- **Finding out.** An idea can only come in the situation that suggests it: an hour of fishing by hand, meat held over the fire by hand, stones passed or nuts cracked, sticks and fibres in the hands, full hands, food that went bad, a night in the open. Seeing an axe gives the idea of it, whoever holds it. The idea of a hut comes on a night in the open to someone who has an axe or can make one. An axe takes attempts after the idea. Its chance is how easy the thing is, times the person's openness, times how much of the situation there was. Some skills need others first.
- **Passing on.** Someone who watches another at work may pick it up. Campmates awake at the hearth show each other what they can do. From a parent it is the same thing, recorded as such. Nobody learns what nobody near them knows.
- **Fishing in steps.** By hand first, slowly. A spear is a real object: a pole from the person's own wood, its point charred in the fire and scraped, which takes real time and wears out. It doubles the catch. Someone hungry who knows how makes one before they fish on by hand, if they would then have what they lack today sooner. An hour's fire and 2 kg of wood at home are enough to start.
- **Eating raw.** Someone hungry who has raw fish or meat in hand eats it raw when they know of no fire they can use at home, when what cooking adds is less than what cooking and the walk home for it cost, or when they are too weak to wait. Raw food gives 85% of what it gives cooked; the rest counts as undigested. Nobody eats raw what they are keeping for their family, and small children are fed only ready food.
- **What work is worth doing:** food is worth getting when it brings more than working costs on top of resting (110 kcal an hour), not more than all that working burns (200). Without this, people starved beside a stream they knew how to fish.
- **Impossible without it:** a valley with a history. A group that never finds the spear is a different group.

## Agent Boundary (`LocalView`)

Decisions read only the person's own record, gear and spear, already part of their own `Forager`. Learning happens on waking, from people within sight, never from a list of who knows what.

## Config & Anchoring

- `founder_skills`: which skills people arrive with; default `lore::BROUGHT`, and it cannot be less than fire.
- `raw_yield_per_mille` (1..=1000, 850): what raw fish and meat give of what they give cooked.
- `skill_rules`: one row per skill. `idea_per_million` for one hour, one night or one occasion of its situation; `seen_per_mille` and `shown_per_mille` for one hour of watching or being shown. All `Anchor::Day`: a real hour of learning is a real hour.
- `hand_fish_kcal_per_hour` (100 to `fish_kcal_per_hour`, 300). `fish_kcal_per_hour` (600) becomes the rate with a spear.
- `learns_from_age_milli` (0..=20,000, 4,000): the age from which children learn by watching.
- `spear_wood` (1..=10, 2 kg), `spear_make_minutes` (15..=600, 90), `spear_lasts_minutes` (60..=60,000, 2,400).
- `founder_tranchet_per_mille` and `founder_ground_per_mille` default to 0.

Sources and judgements: `docs/CALIBRATION.md`, Step 19.10.

## Clock & Streams

No new wake-ups. New streams `Idea { minute, forager_id, skill }` and `Lesson`, keyed on the minute, who learns, who from and the skill.

## Conservation & Invariants

- Every known skill has its needs met, a date not in the future, and a teacher unless it was found alone.
- Whoever taught it knew it at that moment.
- The wood of a spear leaves the person's wood; spears made = held + worn out + left by the dead.
- The rate of fishing follows from the record and the spear in hand.
- What is lost by eating raw (`undigested_kcal`) is counted in the energy balance.

## Pattern Checks

- Nobody has a skill unless somebody before them invented it.
- Easy things (a spit, a spear) appear within days, axes and ground stone late or never.
- Survival: deaths and causes over a year on seeds 20260813, 1 and 3, and ten years on one.

## Explicitly Left Out

- Forgetting a skill nobody uses, and doing a thing badly at first except through the existing experience curves.
- Fish landed one at a time (`real-gathering`), deer (`deer`), shelter tiers (`starter-shelters`), the household stock (`household-stock`).
