# Step 19.18: Taking in orphans

Approved by the owner on 2026-12-26, with the answers at the end. The owner decided that people may take in a child whose parents have died, and that ties, personality and whether they can feed the child settle who does. File and line numbers are of commit `b7b17cd`, in `crates/valley-core/src`.

## What happens today

There is already a rule, but nobody decides anything. A grown-up **in the same camp** is given the job: closest relative first, then whoever the child knows best (`guardian_of`, `engine.rs:1172`). They cannot say no. Their kindness, their hunger and their food play no part. The choice is worked out afresh each time, so it can pass to someone else overnight.

| Age | When both parents are dead |
| --- | --- |
| Under 6 months | Takes only milk, and only from their own mother (`nursing.rs:30-61`). Nobody else feeds them (`engine.rs:1155`). They die, **even if the father lives**. |
| 6 months to 3 years | Cannot walk (`kin.rs:160`). Eats only at home, from the guardian's store (`forager.rs:3845-3885`). Only a relative carries them or brings them to water (`kin.rs:246-274`, `engine.rs:1249`). **With no living relative able to carry them they die of thirst beside the person feeding them**, unless they happen to lie at the water's edge. |
| 3 to 14 | With a grown-up in camp: fed without debt, and eats from that person's store (`engine.rs:1121`, `1146`). Goes on living at the parents' hearth with the eldest brother or sister, or alone (`household.rs:123-155`), and moves camp with the guardian (`homes.rs:143-147`). |
| 15 to 17 | Fed in the same way, but counts as a household of their own when camps move (`homes.rs:114`, `133`). |
| Any age, no grown-up in camp | No guardian. Those who can walk look for food within the range of their age. They cannot go to others for help, which needs a full-grown body (`asking.rs:122-131`). A child left quite alone joins a group if somebody comes within 20 m (`social.rs:548`, `wake.rs:2252`). Two or more children still count as a camp, and do not. |

Three faults follow from the same code:

- **Relatives know too much.** The relative who fetches a toddler may live anywhere in the valley, and knows of the death and where the child is without being told. The child's home does not change, so afterwards it cannot eat from that relative's store.
- **A household can be stuck.** If one person feeds a toddler and another is the one who may carry them, the first household can neither move nor be taken in elsewhere (`can_reach`, `homes.rs:492-497`).
- **A living parent at another hearth blocks the guardian.** The child is then not an orphan, and nobody at their own hearth has to feed them (`engine.rs:1160-1163`). This plan leaves that as it is.

Children learn from whoever they spend time beside (`lore.rs:880-921`). That needs no change: a child who lives with someone learns from them.

[CALIBRATION.md](CALIBRATION.md) notes that every death by thirst was of a child of two or under, probably after a mother died. The table shows how that can happen. No case has been traced.

## What is known

- **Adoption is usual.** Of 21 forager cultures in one survey, one had none, four had little and mostly of orphans, eleven had it commonly or as a custom, and five gave too little information. Relatives are often preferred. Seven of eight cultures said adopted children are treated as their own. Children often have a say in whom they live with [1].
- **It is not universal.** Ache foragers told researchers they disliked orphans, and some were killed [1, 2].
- **Age matters most.** In rural Gambia (farmers), children who had lost their mother were 5 to 6 times as likely to die in the first two years, with no clear effect after that [3]. A later Gambian study agrees [4]. In 11 of 13 studies the harm shrinks with age [2]. Among the Ache it lasted to age 10 but was small after 5 [3, citing Hill and Hurtado].
- **Losing a father** made a difference in about a third of studies [5]: it did for the Ache, not for the Hiwi [2].
- **Milk from another woman** occurs in 93% of cultures with data, mostly from relatives. It is fairly common among Aka and Efe foragers and absent among !Kung and Hadza [6].

No source gives how often forager orphans are refused, or the hours a carer spends.

## The plan

- **Mechanism & Why:** Somebody decides to take the child in, or nobody does. Without this no child can be refused, no kindness shows, and toddlers without relatives die beside food.
  1. **Who needs it.** A child under 18 whose parents are both dead and whom nobody is raising.
  2. **Asking.** When the child is awake, the grown-ups within talking distance (20 m) are asked one by one: closest relative first, then whoever the child knows best. This is the order people already use to ask for a place. A toddler asks by being there. The first yes settles it.
  3. **The answer.** The rule for taking in a hungry adult (`takes_in`, `asking.rs:310`), with the real cost of the child added. *For:* time spent together and an ordinary welcome, both scaled by kindness, plus kinship. *Against:* grievances, their own hunger, and the minutes a day they need to find what the child cannot find alone, at their own usual catch. The hungrier their household, the more those minutes weigh, as when choosing a home (`homes.rs:371`). Partners share one store, so they add up their goodwill and answer together.
  4. **Who cannot.** Anyone in such need that they would go to others for help themselves (the hunger and food test in `asking.rs:122`) says no.
  5. **Yes.** The child remembers who raises them. They move to that hearth and join that household, bringing what their parents left (`household.rs` already joins stocks). From then on they are a child of the house: fed, carried, given water, counted in the winter store, taken along when the family moves. That one person replaces both the guardian and the relative who carries, which removes the first two faults above.
  6. **No.** That person is not asked again for five days, as with adults. Until somebody says yes the child finds what they can, may ask for food as anyone may, and may die.
  7. **A starving child is given more.** This holds for every child under 18, orphan or not, who asks for food. Someone asked for food from their store keeps back ten days of it for their own household (`store_keep_days`). For a child they keep back less, by how much hungrier the child is than the worst off of their own household: the days kept are `store_keep_days × (1,000 − the difference) / 1,000`. A child no hungrier than they are changes nothing; for a starving child in a well-fed household they give from their last food. Whether they give at all is decided as before, by ties and kindness.
  8. **Brothers and sisters** ask together first. If nobody takes them all, each asks alone.
  9. **Nobody around.** Children who can walk and have no grown-up in camp set out for a camp they know, by the rules of step 19.17 but without waiting for hunger, and only as far as their age allows (300 m at three, 3 km at 11, no limit from 12). The eldest carries a toddler if strong enough.
  10. **A toddler left lying somewhere** is fetched by the closest campmate who knows of the death and would take them in. They look where the body lies and at the child's home. Relatives in other camps no longer know by magic.
  11. **It ends** when the child is 18 or pairs, or when the carer dies. Then the child asks again.
- **Agent Boundary (`LocalView`):** A grown-up knows their own ties, household hunger, store and usual catch, sees the child and roughly their age, and knows of the parents' death by having seen the body or been told (`burial.rs` keeps this), or because a child who can walk says so. The child knows whom they have spent time with, who is within talking distance, and the camps in their own memory. Not shown: what others would answer, what other camps have in store, or anything to come.
- **Config & Anchoring:** No new number. Reused: `welcome_minutes` 120, `kin_goodwill_minutes` 1,440, `trust_per_mille` 100, `help_again_days` 5 (Day), `talk_radius_cm`, and the tables of growth and range by age. Except for the growth tables these are earlier judgements, not measurements. Four assumptions of this step:
  - One day's cost is weighed against goodwill, although the care lasts years. Goodwill in the valley is measured against single favours, and a longer span would need an invented number.
  - Rough sizes: a five-year-old lacks about 1,000 kcal a day, some 100 minutes of fishing at 600 kcal an hour. An aunt's kinship is worth 360 and a stranger's welcome 120. So most relatives and old campmates would say yes, and refusals would come from strangers, the unkind and the hungry. This is arithmetic, not a result.
  - Partners add up their goodwill and give one answer. No source.
  - Children alone set out without waiting for hunger. No source.
- **Clock & Streams:** Weighed when the child wakes anyway. No chance and no new random stream.
- **Conservation & Invariants:** Food moves only through the existing joining of stocks, meals and gifts. New check: whoever raises a child is alive, grown and not the child, shares their hearth unless one of them is on the way there, and is named only when both parents are dead.
- **Pattern Checks:** Reported, never tuned towards.
  - First, on today's code, count orphans by age and what became of them, for seeds 1 to 6 over ten years. Nobody has counted, and if there are few, few runs will show a difference.
  - Then the same afterwards: who took them in (relative, campmate, stranger), refusals by kindness and hunger, and deaths by age at the loss. Losing a mother should do most harm before two and little after five.
  - Deaths may go up, because today nobody can refuse.

  Unit tests, in a new `tests/orphans.rs`:
  - A baby under six months whose mother died is nursed by a woman of the house who already nurses, out of her own body, and by nobody else.
  - Brothers and sisters stay together when somebody takes them all, and ask one by one only when nobody does.
  - The same neighbour gives a starving child food they would keep back from a grown-up, and keeps it when their own are as hungry.
  - An aunt is asked before a friend, and a friend before a stranger.
  - Of two equal strangers the kind one says yes and the unkind one no. The same person says yes when fed and no when in need.
  - A toddler without relatives is carried, given water and fed by the person who took them in.
  - A household with an orphaned toddler can move camp.
  - The parents' store goes along, to the kcal. Refused children are not fed as a duty.
  - Nobody acts on a death they have not seen or heard of.
  - `an_orphan_is_fed_by_the_campmate_they_know_best` (`tests/generations.rs:747`) changes: the child must be taken in first.
- **Explicitly Left Out:** Giving a child up later. Harming orphans, as reported for the Ache. Stepfathers and stepmothers. Children who move while their parents live. Relatives who come from another camp because they heard of a death. Grief. Telling stories about who took in whom.

## As built, 2026-12-26

Where the plan left something open or did not fit the code, the simplest reading was taken:

- **Milk (points 2 and 3).** A baby under six months lives on milk alone, so a house where nobody nurses says no and the next is asked. For any child under three the carer on record is the one of a couple who has milk. A woman has milk if she bore a child or nursed one within the last day.
- **A baby whose father lives** is nursed by a woman of their camp who knows the mother has died.
- **Who tells (boundary).** A child who can walk says so only if they themselves know of the deaths. If a parent's body is never found, nobody knows, with one exception: a child too small to walk who has cried for water for hours (3% of their weight, the existing mark for urgent thirst) is understood by any grown-up within talking distance, who can take them in without knowing of the death. Found by tracing 12 valleys: about eight children died of thirst among campmates who had not heard. The rule does not reach a child whose parent is alive but away.
- **More small children than a pair of arms.** Whoever carries lifts the thirstiest first. To fetch one lying elsewhere they first bring home those they carry, and leave there whoever they could not lift besides. Before this the same two were always lifted, and a third died of thirst while the carer walked to the water and back all day. It was so before this step too, for fathers alone with three.
- **Until somebody says yes** the eldest brother or sister at the same hearth who is strong enough carries a toddler, wherever they live. No other relative does.
- **Orphans nobody raises no longer found or join a camp by meeting somebody** (`social.rs`, `meet`). Two of them alone counted as strangers who met, and got a hearth each, so the elder left the toddler behind. They ask instead.
- **Children who set out alone** (point 9) go though they are not hungry, so the news has its own line for it.
- **Two older tests changed, not one.** `carrier_priority_and_non_walker_task_work` (`tests/generations.rs`) had a grandmother carry an orphan she had not taken in, which points 5 and 10 end.
- **The check on feeds** used to allow milk from the mother only. It now also allows a feed to a baby whose mother is dead, from a woman who has borne a child. It does not check that she is the carer or of the father's camp; the unit tests do.

## Sources, all opened

1. Hewlett and others, 2024: [stepfamilies, adoption and other forms of the family in hunter-gatherers](https://anthro.vancouver.wsu.edu/documents/772/Hewlett_et_al._intro_final.pdf). How common, who, treatment, children's say. It cites the Ache report from Hurtado and others, 1992, which was not read.
2. Sear and Mace, 2008: [who keeps children alive?](https://researchonline.lse.ac.uk/id/eprint/21225/1/Who_keeps_children_alive_%28LSERO%29.pdf) Mother's death by age, fathers among Ache and Hiwi.
3. Sear and others, 2002: [the effects of kin on child mortality in rural Gambia](https://researchonline.lse.ac.uk/id/eprint/247/1/Sear_Demography.pdf). Odds by age, and the Ache figures at second hand.
4. Scott and others, 2017: [maternal death and child survival in The Gambia](https://journals.plos.org/plosone/article?id=10.1371/journal.pone.0172286). Harm in the first two years, none found after.
5. [Record and abstract of source 2](https://researchonline.lse.ac.uk/id/eprint/21225/). Fathers matter in a third of studies.
6. Hewlett and Winn, 2014: [allomaternal nursing in humans](https://rex.libraries.wsu.edu/esploro/outputs/journalArticle/Allomaternal-nursing-in-humans/99900547851501842). Abstract only.

## Decided by the owner, 2026-12-26

1. **Everyone may say no.** Some orphans will be refused, and some of those will die.
2. **A woman who is already nursing may also nurse an orphaned baby**, and only then. The milk comes out of her own body, as it does now. A baby whose mother died and whose father lives stays his; a nursing woman of their camp who would take the child in may still nurse it.
3. **Brothers and sisters may be split up**, but only when nobody takes them all.
4. **Neighbours go below their ten days of food for a starving child** (point 7).
