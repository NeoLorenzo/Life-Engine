exec(open("C:/Econ-Engine/.claude/worktrees/wear-and-burial-533d4e/drafts/burial/sub.py", encoding="utf-8").read())
T = R + "tests/"

sub(S + "lib.rs", [("pub mod calendar;\n", "pub mod burial;\npub mod calendar;\n")])
sub(T + "all.rs", [("mod better_shelters;\n", "mod better_shelters;\nmod burial;\n")])

def timing(name, lo, hi, default, get):
    return f"""    TimingSpec {{
        name: "{name}",
        anchor: Anchor::Day,
        scale: TimingScale::FixedDays,
        min: {lo},
        max: {hi},
        default: {default},
        get: |c| i64::from(c.{name}),
    }},
"""

sub(S + "config.rs", [
    ("    pub hut_fall_per_mille: PerMille,\n", """    pub hut_fall_per_mille: PerMille,
    /// Work to dig a grave for a grown body with an antler, how much longer it takes with bare
    /// hands, and the work to heap branches and earth over one instead.
    pub grave_minutes: i32,
    pub grave_bare_hands_per_mille: PerMille,
    pub grave_cover_minutes: i32,
    pub grave_cover_wood: Kg,
    /// How far from where they live people bury their dead.
    pub grave_away_cm: Cm,
    /// A body nearer than this is bad to live beside, by so many minutes of work a day.
    pub body_near_cm: Cm,
    pub body_minutes_per_day: i32,
    /// Days in which someone who lost a person close to them keeps to themselves.
    pub mourning_days: i32,
    /// How long people stand at a grave.
    pub graveside_minutes: i32,
"""),
    ("            hut_fall_per_mille: PerMille(500),\n", """            hut_fall_per_mille: PerMille(500),
            grave_minutes: 240,
            grave_bare_hands_per_mille: PerMille(2_000),
            grave_cover_minutes: 120,
            grave_cover_wood: Kg(40),
            grave_away_cm: Cm(4_000),
            body_near_cm: Cm(6_000),
            body_minutes_per_day: 60,
            mourning_days: 7,
            graveside_minutes: 30,
"""),
    ("""    TimingSpec {
        name: "hut_days",
""", timing("grave_minutes", 30, 2_000, 240, "")
     + timing("grave_cover_minutes", 10, 1_000, 120, "")
     + timing("body_minutes_per_day", 0, 480, 60, "")
     + timing("mourning_days", 0, 60, 7, "")
     + timing("graveside_minutes", 0, 240, 30, "")
     + """    TimingSpec {
        name: "hut_days",
"""),
    ("""            ("hut_fall_per_mille",""", """            (
                "grave_bare_hands_per_mille",
                self.grave_bare_hands_per_mille.0,
                1_000,
                5_000,
            ),
            ("grave_cover_wood", self.grave_cover_wood.0, 1, 200),
            ("grave_away_cm", self.grave_away_cm.0, 500, 20_000),
            ("body_near_cm", self.body_near_cm.0, 500, 50_000),
            ("hut_fall_per_mille","""),
])

sub(S + "tasks.rs", [
    ("    FetchingPolesToMend(Tier),\n", """    FetchingPolesToMend(Tier),
    /// What people do for their dead.
    GoingToBuryTheDead,
    CarryingTheDead,
    DiggingAGrave,
    CoveringTheDead,
    GoingToAGrave,
    StandingAtAGrave,
"""),
    ("    pub const fn is_hunting(self) -> bool {\n", """    pub const fn is_burial(self) -> bool {
        matches!(
            self,
            Self::GoingToBuryTheDead
                | Self::CarryingTheDead
                | Self::DiggingAGrave
                | Self::CoveringTheDead
                | Self::GoingToAGrave
                | Self::StandingAtAGrave
        )
    }

    pub const fn is_hunting(self) -> bool {
"""),
])

sub(S + "engine.rs", [
    ("    Mended(crate::wear::MendedEvent),\n", "    Mended(crate::wear::MendedEvent),\n    Buried(crate::burial::BuriedEvent),\n"),
    ("            Self::Mended(e) => Some(e.forager_id),\n", "            Self::Mended(e) => Some(e.forager_id),\n            Self::Buried(e) => e.by.first().copied(),\n"),
    ("    pub carcasses: Carcasses,\n", "    pub carcasses: Carcasses,\n    /// People who died, in that order, and their graves.\n    pub dead: Vec<crate::burial::Dead>,\n"),
    ("        carcasses: Carcasses::default(),\n", "        carcasses: Carcasses::default(),\n        dead: Vec::new(),\n"),
    ("        .with_wear(mend_of(self, id, minute), old_poles(self, id))\n", "        .with_wear(mend_of(self, id, minute), old_poles(self, id))\n        .with_the_dead(duty_of(self, id, minute), mourns(self, id, minute))\n"),
    ("    state.carcasses.digest(&mut |v| combined_h.write_i64(v));\n", "    state.carcasses.digest(&mut |v| combined_h.write_i64(v));\n    crate::burial::digest(state, &mut |v| combined_h.write_i64(v));\n"),
    ("use crate::carcass::Carcasses;\n", "use crate::burial::{duty_of, mourns};\nuse crate::carcass::Carcasses;\n"),
])

sub(S + "carcass.rs", [
    ("""    for i in 0..4 {
        if c.had[i]""", """    owned[1] += antlers_in_graves(state);
    for i in 0..4 {
        if c.had[i]"""),
])
t = open(S + "carcass.rs", encoding="utf-8").read()
first = t.index("use crate::")
open(S + "carcass.rs", "w", encoding="utf-8", newline="").write(t[:first] + "use crate::burial::antlers_in_graves;\n" + t[first:])

sub(S + "invariants.rs", [
    ("hunting.into_iter().chain(crate::carcass::faults(state))", "hunting\n        .into_iter()\n        .chain(crate::carcass::faults(state))\n        .chain(crate::burial::faults(state))\n    "),
])

sub(S + "homes.rs", [
    ("        company - toil * (1_000 + hunger) / 1_000 - fire\n", """        let bodies: i64 = home
            .heads
            .iter()
            .map(|&id| bodies_near(state, id, place))
            .sum();
        let bodies = bodies * i64::from(state.config.body_minutes_per_day);
        company - toil * (1_000 + hunger) / 1_000 - fire - bodies
"""),
])
t = open(S + "homes.rs", encoding="utf-8").read()
first = t.index("use crate::")
open(S + "homes.rs", "w", encoding="utf-8", newline="").write(t[:first] + "use crate::burial::bodies_near;\n" + t[first:])

NEED = """    if !person.hungry
        && !person.short_of_wood
        && family == 0
        && !raw
"""
sub(S + "forager.rs", [
    ("    old_poles: Option<(PointCm, Kg)>,\n    ", "    old_poles: Option<(PointCm, Kg)>,\n    duty: Option<Duty>,\n    mourns: bool,\n    ") if False else
    ("    mend: Roof,\n    old_poles: Option<(PointCm, Kg)>,\n", "    mend: Roof,\n    old_poles: Option<(PointCm, Kg)>,\n    duty: Option<Duty>,\n    mourns: bool,\n"),
    ("            old_poles: None,\n", "            old_poles: None,\n            duty: None,\n            mourns: false,\n"),
    ("""    /// Whether a fire burns at their home to work by.
    #[inline]
    pub fn with_firelight""", """    /// What they mean to do for one of the dead, and whether they mourn someone.
    #[inline]
    pub fn with_the_dead(mut self, duty: Option<Duty>, mourns: bool) -> Self {
        (self.duty, self.mourns) = (duty, mourns);
        self
    }

    /// Whether a fire burns at their home to work by.
    #[inline]
    pub fn with_firelight"""),
    (NEED + "        && let Some(leaves) = leaf_work(", NEED + """        && let Some(duty) = for_the_dead(view, speed, &mut shared.height_cache)
    {
        return duty;
    }
""" + NEED + "        && let Some(leaves) = leaf_work("),
    ("        if let Some(mut visit) = visit_choice(", "        if !view.mourns\n            && let Some(mut visit) = visit_choice("),
    ("        if let Some(mut practice) = practice_choice(view, speed, kcache, shared, &mut first_tri) {\n", "        if !view.mourns\n            && let Some(mut practice) =\n                practice_choice(view, speed, kcache, shared, &mut first_tri)\n        {\n"),
    ("        if let Some(mut walk) = leisure_walk(view, speed, kcache, shared) {\n", "        if !view.mourns\n            && let Some(mut walk) = leisure_walk(view, speed, kcache, shared)\n        {\n"),
    ("/// Work someone gets done in a day on a thing that can wait", """/// What they do next for one of the dead, by daylight.
fn for_the_dead(
    view: &ForagerView<'_>,
    speed: i32,
    height_cache: &mut BTreeMap<(i32, i32), i32>,
) -> Option<TaskChoice> {
    let duty = view.duty?;
    if !can_visit(view, duty.at, speed, height_cache) {
        return None;
    }
    Some(if duty.walk {
        TaskChoice::walk_to(duty.at, duty.reason)
    } else {
        TaskChoice {
            kind: if duty.reason == ActionReason::StandingAtAGrave {
                TaskKind::Rest
            } else {
                TaskKind::Build
            },
            ..TaskChoice::rest(duty.reason)
        }
    })
}

/// Work someone gets done in a day on a thing that can wait"""),
])
t = open(S + "forager.rs", encoding="utf-8").read()
first = t.index("use crate::")
open(S + "forager.rs", "w", encoding="utf-8", newline="").write(t[:first] + "use crate::burial::Duty;\n" + t[first:])

sub(S + "wake.rs", [
    ("        leave_home_to_family(state, id, partner, minute);\n", "        leave_home_to_family(state, id, partner, minute);\n        dies(state, id, partner, minute);\n"),
    ("        if walk.is_none()\n            && let Some(out) = ashore(state, id)\n", """        if choice.reason.is_burial() {
            if (stuck || choice.target != Some(target)) && person_is_dry(state, id) {
                give_up(state, id, target);
            } else if choice.reason == ActionReason::CarryingTheDead {
                take_up_the_dead(state, id, target);
            }
        }
        if walk.is_none()
            && let Some(out) = ashore(state, id)
"""),
    ("    } else if let ActionReason::Building(what) = choice.reason {\n", """    } else if matches!(
        choice.reason,
        ActionReason::DiggingAGrave | ActionReason::CoveringTheDead
    ) {
        end = minute.0 + begin_grave(state, id);
    } else if choice.reason == ActionReason::StandingAtAGrave {
        end = minute.0 + i64::from(state.config.graveside_minutes);
    } else if let ActionReason::Building(what) = choice.reason {
"""),
    ("""    } else if task.kind == TaskKind::Build
        && task.reason != ActionReason::Building(Structure::Hut)
""", """    } else if task.reason.is_burial() {
        if task.kind != TaskKind::Walk {
            for other in work_at_grave(state, id, task, elapsed, minute, events) {
                address(state, other, minute);
            }
        }
    } else if task.kind == TaskKind::Build
        && task.reason != ActionReason::Building(Structure::Hut)
"""),
    ("    // At the end of their strength they eat what they have with them.\n", "    look_and_tell(state, id, minute);\n\n    // At the end of their strength they eat what they have with them.\n"),
    ("use crate::carcass::{cut_up, cutting_left};\n", "use crate::burial::{\n    begin_grave, dies, give_up, look_and_tell, take_up_the_dead, work_at_grave,\n};\nuse crate::carcass::{cut_up, cutting_left};\n"),
    (" && person_is_dry(state, id) {", " {"),
])
