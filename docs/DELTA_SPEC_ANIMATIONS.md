# Movements that look like the work

- **Mechanism & Why:** Somebody who cuts, scrapes, digs, drinks, builds or carries should be seen doing just that: tool and material in their hands, the body moving with the work. Today a pole is cut without a pole, a stave is scraped with a flake too small to see, the digging stick goes through the body, a half-built shelter begins with one pole that leans on nothing, and a spit under construction is not drawn at all. For each kind of work one function says where wood, tool and ground are at a moment of the movement; the pose reaches for those points and the things are drawn at the same points, so they cannot come apart.
- **Agent Boundary (`LocalView`):** Nothing. Only `valley-app` changes.
- **Config & Anchoring:** No parameters. How far a pole is cut through is the share of its task that is done.
- **Clock & Streams:** None. Movements keep the pace of life up to where the eye would lose them; from there they get faster only slowly.
- **Conservation & Invariants:** Things are drawn only when the simulation has them. The pole being cut is the one the task makes. The poles of a half-built shelter, rack or spit are as many as the work done so far has put up.
- **Pattern Checks:** Through every movement the hands are within a few centimetres of what they hold, nothing held passes through the trunk of the body, and knees, feet and hands stay above the ground. Every movement is looked at from near by and from two sides before and after (`movements_from_near`).
- **Explicitly Left Out:** Where people sit round the fire and what lies in camp, trees, the interface, and how long work takes: others are at those. Fingers.

## As built, 2026-12-26

- `people/craft.rs` holds every work done with both hands on something. `moment` gives the pose, the points where the hands go and the things drawn there. When a point is further than an arm reaches, the back bends until it does.
- `people/carry.rs` shares out the hands on the way: `Hands::of` says which hand has what, and what finds no hand hangs from the belt or is slung on the back. `carry_in_hand` is for anything carried in one hand.
- `grip.rs` finds where somebody can stand to work on the pole that comes next, for shelters, racks and spits alike. Poles go up in an order in which they stand: crossed legs in pairs, a rafter with its leg.
- A pole is cut from a stem that bends further as the cut deepens, and from 60 % of the task on it is trimmed over the knee. How it is cut through is drawn from the share of the task done; the simulation knows only the share.
- The digging stick was drawn as a bow because the list of meshes was not in the order of the parts. A test now compares the two.
- Cutting nettles is slowed down more than other work when time runs fast, since each turn of it is a whole stoop and rise.
- `Pose::looking_at` turns the head to the point the hands work on, for all handwork, as far as a neck goes. While walking people look ahead.
- Somebody building stands clear of the piles of material as well as of the finished parts.
- The wood on the back lies against it in two loops of cord. What hangs at the hip hangs from a belt, which is drawn only when something does.
- To look at them: `cargo test --release -p valley-app from_near -- --ignored`, with `FILMS=dig,wood` for only some. The sheets are in `target/films/near-*.png`.
