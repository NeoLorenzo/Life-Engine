# Strength, quarrels and fights (talked through with the owner 2026-12-28, not to be built yet)

The owner decided on 2026-12-28 that quarrels may turn into fights, and that fights may, rarely, kill. This ends the "not yet" of 2026-12-23. It is built last, after [chiefs](DELTA_SPEC_CHIEFS.md) and after arguments and walking out, so that fighting is never the only way to settle something.

## What is there today

- Everybody has a height, a weight and a grip strength (men 38 kg and women 24 kg on average, spread 6 kg), which change with age (`nature.rs`). Strength only sets how much somebody can carry. The app does not show it.
- People remember grievances (`ties.rs`), but can do nothing with them except give less and live elsewhere.
- Only deer can be wounded (`wounds.rs`).

## Strength

- **Work:** the strong chop and haul heavy things faster.
- **Standing:** how strong somebody looks is part of how seriously others take them.
- **Fights:** strength and size count, and so do tiredness, hunger, injuries and who stands by whom.
- **It changes:** hard work builds it a little, hunger wears it down.
- The person's panel shows height, weight and strength.

## Quarrels, step by step

1. **Grumbling.**
2. **Shouting.** Those near may take a side or calm it down.
3. **Shoving and wrestling**, until somebody gives in.
4. **Blows with a stick or club**, which can injure.
5. **Killing**, very rarely. Nobody is meant to die by a set chance: it comes from how hard a blow was and where it fell.

At each step both weigh what is at stake, how strong the other looks and who is with them. Most stop early: they give in, walk off or are pulled apart. The disagreeable go further, the anxious give in sooner. The step before must have failed.

**Causes** are only things that really happened: food refused to the hungry, a broken deal, being ordered about, a partner lost to another, a death somebody is blamed for.

**What follows:** the injured cannot work, and their household feels it. Kin of the hurt and the dead hold a grudge. Those who saw it think differently of both. Somebody who hits may be feared, but people leave them or stand together against them. Somebody who parts others gains respect.

## Revenge

Allowed by the owner on 2026-12-28. Close kin and partners of somebody killed may go after the killer.

- **Who:** those who blame the killer, because they saw it or were told. Hearsay can be wrong, so the wrong person may be blamed.
- **Whether:** each weighs the grudge against the danger, as in any quarrel. Being close to the dead, disagreeable, strong or backed by others makes it likelier. Many never act.
- **How it ends:** the grudge fades like others, the killer moves away, or they are killed in turn, which can start the next round.
- **The risk:** a feud may empty a small camp. That is reported, and nothing in the code stops it. It counts as a fault only if people act senselessly, such as attacking when they expect to lose everything.

## What it is checked against

- Quarrels are common, injuries uncommon and killings rare.
- Of 148 killings in 21 mobile forager societies, most were personal and few were war; women did 4% [1]. One society gave nearly half of them, so rates differ widely.
- Healed blows to the head on Mesolithic skulls were probably from fights, and differed between men and women [2].
- A rate of killing with its source is still to be found before coding. The result is reported against it and never tuned to it.

## Explicitly Left Out

- war and raids between groups, which belong to steps 25 and 26
- attacks on children
- right and wrong: until morality is built, people judge a killer only by fear, grief and loss

## Sources

Known from search results only; to be read before coding.

1. Fry & Söderberg 2013. https://research.abo.fi/en/publications/lethal-aggression-in-mobile-forager-bands-and-implications-for-th/
2. Mesolithic skulls with healed injuries. https://www.cambridge.org/core/product/39BD3070DCC745A9CBAB1DF52FEC2782/core-reader
