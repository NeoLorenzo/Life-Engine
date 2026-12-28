//! Hearth rings, group formation, joining, and dissolution
//! ported from `archive/ts-browser-life19:src/valley/social.ts`.

use std::sync::Arc;

use crate::config::ValleyConfig;
use crate::geometry::{distance, distance_sq, isqrt_u64, ring_offset};
use crate::huts::Hut;
use crate::mesh::{GroundMesh, footprint_slope_and_spread};
use crate::places::PlaceTable;
use crate::routes::{Knowledge, NavMap, circle_walkable, route_triangle};
use crate::units::{Cm, Kg, Minute, PointCm};

/// Hard horizontal clearance (cm) kept between a campfire flag and every plant and stone.
pub const CAMP_PLACE_CLEARANCE_CM: i32 = 300;
/// Hard horizontal clearance (cm) kept between a hut center and every plant and stone.
pub const HUT_PLACE_CLEARANCE_CM: i32 = 250;
/// Hard clearance (cm) from water/shoreline for a campfire flag.
pub const CAMP_SHORE_CLEARANCE_CM: i32 = 300;
/// Hard clearance (cm) from water/shoreline for a hut site.
pub const HUT_SHORE_CLEARANCE_CM: i32 = 250;
/// Minimum distance (cm) kept between two active group campfires.
pub const CAMP_MIN_SEPARATION_CM: i32 = 2_400;
/// Minimum safety clearance (cm) from a campfire flag to any hut center.
pub const HUT_FIRE_CLEARANCE_CM: i32 = 450;
/// Preferred minimum spacing (cm) between distinct huts.
pub const HUT_MIN_SPACING_CM: i32 = 420;
/// How far (cm) from the campfire people still live round it, unless it is very crowded.
pub const CAMP_REACH_CM: i32 = 2_100;
/// Fallback minimum spacing (cm) used only when a very crowded camp fills the preferred annulus.
pub const HUT_MIN_SPACING_FALLBACK_CM: i32 = 320;

/// Exact 1024-scaled integer unit circle directions (32 compass steps, zero floating point).
const DIR32: [(i32, i32); 32] = [
    (1024, 0),
    (1004, 200),
    (946, 392),
    (851, 569),
    (724, 724),
    (569, 851),
    (392, 946),
    (200, 1004),
    (0, 1024),
    (-200, 1004),
    (-392, 946),
    (-569, 851),
    (-724, 724),
    (-851, 569),
    (-946, 392),
    (-1004, 200),
    (-1024, 0),
    (-1004, -200),
    (-946, -392),
    (-851, -569),
    (-724, -724),
    (-569, -851),
    (-392, -946),
    (-200, -1004),
    (0, -1024),
    (200, -1004),
    (392, -946),
    (569, -851),
    (724, -724),
    (851, -569),
    (946, -392),
    (1004, -200),
];

#[inline]
fn mix_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

#[inline]
fn camp_site_score(slope_pm: i32, spread_cm: i32, dist_cm: i32) -> i64 {
    let steep_pen = if slope_pm > 250 {
        50_000
    } else if slope_pm > 150 {
        8_000
    } else {
        0
    };
    steep_pen + i64::from(slope_pm) * 20 + i64::from(spread_cm) * 5 + i64::from(dist_cm / 100) * 40
}

/// Searches walkable ground around `anchor` for a clear, flat campfire site clear of all
/// plants and stones, away from water/shoreline, and separated from active campfires.
#[allow(clippy::too_many_arguments)]
pub fn choose_camp_flag(
    config: &ValleyConfig,
    mesh: &GroundMesh,
    places: &PlaceTable,
    anchor: PointCm,
    active_flags: &[PointCm],
    extra_ok: &dyn Fn(PointCm) -> bool,
) -> Option<PointCm> {
    let limit = config.valley_size_cm.0;
    let margin = CAMP_SHORE_CLEARANCE_CM;
    let min_sep_sq = (i64::from(CAMP_MIN_SEPARATION_CM) * i64::from(CAMP_MIN_SEPARATION_CM)) as u64;
    let rings: [i32; 11] = [
        0, 400, 800, 1_200, 1_600, 2_000, 2_500, 3_000, 3_600, 4_200, 5_000,
    ];
    let mut best: Option<(i64, u64, PointCm)> = None;
    let dir_offset =
        (mix_u32((anchor.x.0 as u32) ^ (anchor.y.0 as u32).rotate_left(13)) & 31) as usize;

    for radius in rings {
        let step = if radius == 0 { 32 } else { 2 };
        let mut d_idx = 0usize;
        while d_idx < 32 {
            let (dx_u, dy_u) = DIR32[(d_idx + dir_offset) & 31];
            let p = if radius == 0 {
                PointCm::new(
                    Cm(anchor.x.0.clamp(margin, limit - margin)),
                    Cm(anchor.y.0.clamp(margin, limit - margin)),
                )
            } else {
                PointCm::new(
                    Cm(anchor.x.0 + ((i64::from(radius) * i64::from(dx_u)) / 1024) as i32),
                    Cm(anchor.y.0 + ((i64::from(radius) * i64::from(dy_u)) / 1024) as i32),
                )
            };
            d_idx += step;

            if p.x.0 < margin || p.y.0 < margin || p.x.0 > limit - margin || p.y.0 > limit - margin
            {
                continue;
            }
            if active_flags
                .iter()
                .any(|&other| distance_sq(p, other) < min_sep_sq)
            {
                continue;
            }
            if !circle_walkable(mesh, p, Cm(CAMP_SHORE_CLEARANCE_CM)) {
                continue;
            }
            if !places.is_clear(p, CAMP_PLACE_CLEARANCE_CM) {
                continue;
            }
            let Some((slope_pm, spread_cm)) =
                footprint_slope_and_spread(mesh, p, Cm(CAMP_SHORE_CLEARANCE_CM))
            else {
                continue;
            };
            if !extra_ok(p) {
                continue;
            }
            let d_sq = distance_sq(p, anchor);
            let dist_cm = isqrt_u64(d_sq) as i32;
            let score = camp_site_score(slope_pm, spread_cm, dist_cm);
            let better = match best {
                None => true,
                Some((bs, bd, bp)) => (score, d_sq, p.y.0, p.x.0) < (bs, bd, bp.y.0, bp.x.0),
            };
            if better {
                best = Some((score, d_sq, p));
            }
        }
    }
    best.map(|(_, _, p)| p)
}

/// Chooses an organic, clear, low-slope hut/hearth site near `flag` (5–18 m preferred),
/// avoiding water/shoreline, plants and stones, the campfire safety zone, and other huts.
#[allow(clippy::too_many_arguments)]
pub fn choose_hut_site(
    config: &ValleyConfig,
    mesh: &GroundMesh,
    places: &PlaceTable,
    flag: PointCm,
    group_id: usize,
    slot_seed: usize,
    existing_hearths: &[PointCm],
    can_route: &dyn Fn(PointCm) -> bool,
) -> Option<PointCm> {
    let limit = config.valley_size_cm.0;
    let margin = HUT_SHORE_CLEARANCE_CM;
    let fire_clear_sq =
        (i64::from(HUT_FIRE_CLEARANCE_CM) * i64::from(HUT_FIRE_CLEARANCE_CM)) as u64;
    let seed_base = mix_u32(
        (flag.x.0 as u32)
            ^ (flag.y.0 as u32).rotate_left(11)
            ^ (group_id as u32).wrapping_mul(0x9e37_79b9)
            ^ (slot_seed as u32).wrapping_mul(0x85eb_ca6b),
    );
    // Slot-specific preferred distance in [520..=980] cm so huts cluster organically right around
    // the warmth of the campfire (within talking distance across camp) rather than a rigid circle.
    let pref_r_cm = 520 + (seed_base % 461) as i32;
    let rot_off = ((seed_base >> 12) & 31) as usize;

    let passes: [(&[i32], i32); 3] = [
        (&[540, 680, 820, 960, 1_120, 1_320], HUT_MIN_SPACING_CM),
        (&[1_480, 1_750, 2_100], HUT_MIN_SPACING_CM),
        (
            &[560, 900, 1_300, 1_750, 2_300, 3_000],
            HUT_MIN_SPACING_FALLBACK_CM,
        ),
    ];

    for (radii, spacing_cm) in passes {
        let min_hut_sq = (i64::from(spacing_cm) * i64::from(spacing_cm)) as u64;
        let mut cands: Vec<(i64, u64, PointCm)> = Vec::new();
        for (ri, &base_r) in radii.iter().enumerate() {
            for d_step in 0..16usize {
                let d_idx = ((d_step * 2) + ((ri * 3 + rot_off) & 31)) & 31;
                let h = mix_u32(seed_base ^ ((ri as u32) << 8) ^ (d_step as u32));
                let jitter_r = (h % 261) as i32 - 130;
                let r = (base_r + jitter_r).max(HUT_FIRE_CLEARANCE_CM + 40);
                let (ux, uy) = DIR32[d_idx];
                let p = PointCm::new(
                    Cm(flag.x.0 + ((i64::from(r) * i64::from(ux)) / 1024) as i32),
                    Cm(flag.y.0 + ((i64::from(r) * i64::from(uy)) / 1024) as i32),
                );
                if p.x.0 < margin
                    || p.y.0 < margin
                    || p.x.0 > limit - margin
                    || p.y.0 > limit - margin
                {
                    continue;
                }
                let d_fire_sq = distance_sq(p, flag);
                if d_fire_sq < fire_clear_sq {
                    continue;
                }
                if existing_hearths
                    .iter()
                    .any(|&other| distance_sq(p, other) < min_hut_sq)
                {
                    continue;
                }
                if !circle_walkable(mesh, p, Cm(HUT_SHORE_CLEARANCE_CM)) {
                    continue;
                }
                if !places.is_clear(p, HUT_PLACE_CLEARANCE_CM) {
                    continue;
                }
                let Some((slope_pm, spread_cm)) = footprint_slope_and_spread(mesh, p, Cm(200))
                else {
                    continue;
                };
                let dist_cm = isqrt_u64(d_fire_sq) as i32;
                let r_diff_m = (dist_cm - pref_r_cm).abs() / 100;
                let steep_pen = if slope_pm > 200 {
                    40_000
                } else if slope_pm > 120 {
                    4_000
                } else {
                    0
                };
                let outer_pen = if dist_cm > 1_250 {
                    2_000 + i64::from((dist_cm - 1_250) / 2)
                } else {
                    0
                };
                let score = steep_pen
                    + outer_pen
                    + i64::from(slope_pm) * 30
                    + i64::from(spread_cm) * 8
                    + i64::from(r_diff_m) * 110
                    + i64::from(dist_cm / 100) * 18;
                cands.push((score, d_fire_sq, p));
            }
        }
        cands.sort_unstable_by_key(|&(score, d_sq, p)| (score, d_sq, p.y.0, p.x.0));
        for (_, _, p) in cands {
            if can_route(p) {
                return Some(p);
            }
        }
    }
    None
}

/// Whether a fire at `flag` would burn clear of every shelter that stands.
pub fn clear_of_huts(huts: &[Hut], flag: PointCm) -> bool {
    let near = i64::from(HUT_FIRE_CLEARANCE_CM);
    huts.iter()
        .all(|hut| !hut.stands() || distance_sq(hut.position, flag) >= (near * near) as u64)
}

/// Where those who live at `own` settle by the fire at `flag`: in their own shelter if it stands near
/// enough, or else an empty one, finished or not, which saves them building; or on clear ground away from every
/// shelter. `need` is how many of them need a place, and `lived_in` the hearths of everyone else.
#[allow(clippy::too_many_arguments)]
pub fn choose_home(
    config: &ValleyConfig,
    mesh: &GroundMesh,
    places: &PlaceTable,
    huts: &[Hut],
    flag: PointCm,
    group_id: usize,
    slot_seed: usize,
    own: PointCm,
    need: i32,
    lived_in: &[PointCm],
    can_route: &dyn Fn(PointCm) -> bool,
) -> Option<PointCm> {
    let sq = |cm: i32| (i64::from(cm) * i64::from(cm)) as u64;
    let mut empty: Vec<(bool, i32, u64, usize)> = huts
        .iter()
        .filter(|hut| hut.stands() && hut.position == hut.hearth)
        .filter(|hut| hut.sleeps.max(hut.planned) > 0)
        .filter(|hut| !lived_in.contains(&hut.hearth))
        .map(|hut| {
            let short = (need - hut.sleeps.max(hut.planned)).max(0);
            let from_fire = distance_sq(hut.hearth, flag);
            (hut.hearth != own, short, from_fire, hut.id)
        })
        .filter(|&(_, _, d, _)| d >= sq(HUT_FIRE_CLEARANCE_CM) && d <= sq(CAMP_REACH_CM))
        .collect();
    empty.sort_unstable();
    let home = empty.iter().map(|&(.., hut)| huts[hut].hearth);
    if let Some(home) = home.into_iter().find(|&p| can_route(p)) {
        return Some(home);
    }
    let mut taken = lived_in.to_vec();
    taken.extend(huts.iter().filter(|h| h.stands()).map(|h| h.position));
    choose_hut_site(
        config, mesh, places, flag, group_id, slot_seed, &taken, can_route,
    )
}

/// A group: its flag, founding/dissolution minutes, members in join order, hearth slots, and shared fire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub id: usize,
    pub flag: PointCm,
    pub founded_minute: Minute,
    pub dissolved_minute: Option<Minute>,
    /// Every member that ever joined, in order of joining; `hearth_slots[i]` belongs to `members[i]`.
    pub members: Vec<usize>,
    pub hearth_slots: Vec<usize>,
    pub fire_wood: Kg,
    pub fire_lit: bool,
    /// Cumulative firewood each member placed in the fire, aligned with `members`.
    pub given: Vec<i64>,
    pub fire_burned: i64,
    pub lit_hours: i64,
    pub dark_hours: i64,
    /// Cooking spits standing over the fire.
    pub spits: i32,
}

/// Two ungrouped people met and founded a new group at their midpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundEvent {
    pub minute: Minute,
    pub group_id: usize,
    pub flag: PointCm,
    pub founder_ids: [usize; 2],
    pub hearths: [PointCm; 2],
    pub children: Vec<usize>,
}

/// An ungrouped person met a group member and joined that group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinEvent {
    pub minute: Minute,
    pub group_id: usize,
    pub forager_id: usize,
    pub met_id: usize,
    pub hearth: PointCm,
    pub children: Vec<usize>,
}

/// A group left with one living member (or none) dissolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DissolveEvent {
    pub minute: Minute,
    pub group_id: usize,
    pub survivor_id: Option<usize>,
    pub fire_wood: Kg,
}

/// Event emitted by group formation, joining, or dissolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupEvent {
    Found(FoundEvent),
    Join(JoinEvent),
    Dissolve(DissolveEvent),
}

/// Mutable per-person social state used by group formation, joining, and dissolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SocialMember {
    pub id: usize,
    pub alive: bool,
    pub position: PointCm,
    pub hearth: PointCm,
    pub group_id: Option<usize>,
    pub joined_minute: Option<Minute>,
    pub wood: Kg,
    pub known_flags: Vec<usize>,
    pub met_minute: Vec<i64>,
    pub met_position: Vec<Option<PointCm>>,
    pub knowledge: Arc<Knowledge>,
}

/// Nearest living person within `radius` centimetres, breaking distance ties by lowest ID.
pub fn nearest_other(
    self_id: usize,
    origin: PointCm,
    others: &[(usize, bool, PointCm)],
    radius: Cm,
) -> Option<usize> {
    let mut best_id: Option<usize> = None;
    let r = i64::from(radius.0);
    let mut best_sq = (r * r) as u64;
    for &(id, alive, pos) in others {
        if !alive || id == self_id {
            continue;
        }
        let sq = distance_sq(origin, pos);
        if sq < best_sq || (sq == best_sq && best_id.is_none_or(|b| id < b)) {
            best_id = Some(id);
            best_sq = sq;
        }
    }
    best_id
}

/// Slot `slot` on the rings around `flag`, clamped into the valley square `[0, valley_size_cm]`.
pub fn hearth_around(config: &ValleyConfig, flag: PointCm, slot: usize) -> PointCm {
    let offset = ring_offset(config.hut_ring_cm, slot);
    let limit = config.valley_size_cm.0;
    PointCm::new(
        Cm((flag.x.0 + offset.x.0).clamp(0, limit)),
        Cm((flag.y.0 + offset.y.0).clamp(0, limit)),
    )
}

/// Constructs a freshly founded group with no members and an empty, unlit fire.
pub fn new_group(id: usize, flag: PointCm, minute: Minute) -> Group {
    Group {
        id,
        flag,
        founded_minute: minute,
        dissolved_minute: None,
        members: Vec::new(),
        hearth_slots: Vec::new(),
        fire_wood: Kg::ZERO,
        fire_lit: false,
        given: Vec::new(),
        fire_burned: 0,
        lit_hours: 0,
        dark_hours: 0,
        spits: 0,
    }
}

/// Groups created at valley start: none when `scattered`, else one group around `camp`.
pub fn starting_groups(
    config: &ValleyConfig,
    camp: PointCm,
    members: &mut [SocialMember],
) -> Vec<Group> {
    if config.scattered {
        return Vec::new();
    }
    let mut group = new_group(0, camp, Minute::ZERO);
    for member in members.iter_mut() {
        member.group_id = Some(0);
        member.joined_minute = Some(Minute::ZERO);
        member.known_flags = vec![0];
        group.members.push(member.id);
        group.hearth_slots.push(member.id);
        group.given.push(0);
    }
    vec![group]
}

fn next_slot_id(group: &Group) -> usize {
    group
        .hearth_slots
        .iter()
        .copied()
        .max()
        .map_or(0, |s| s + 1)
}

fn join_one_at(
    group: &mut Group,
    member: &mut SocialMember,
    minute: Minute,
    slot: usize,
    hearth: PointCm,
) {
    member.group_id = Some(group.id);
    member.joined_minute = Some(minute);
    member.hearth = hearth;
    group.hearth_slots.push(slot);
    group.members.push(member.id);
    group.given.push(0);
    if !member.known_flags.contains(&group.id) {
        member.known_flags.push(group.id);
    }
}

fn join_family_at(
    group: &mut Group,
    members: &mut [SocialMember],
    parent_idx: usize,
    minute: Minute,
    slot: usize,
    hearth: PointCm,
    children_at_home: &[usize],
) -> Vec<usize> {
    join_one_at(group, &mut members[parent_idx], minute, slot, hearth);
    let mut joined = Vec::new();
    for &child_id in children_at_home {
        if let Some(child_idx) = members
            .iter()
            .position(|m| m.id == child_id && m.group_id.is_none())
        {
            join_one_at(group, &mut members[child_idx], minute, slot, hearth);
            joined.push(child_id);
        }
    }
    joined
}

/// Family, place, and routing queries injected into [`meet`] so `social` stays decoupled from Stage F `kin`/`engine`.
pub struct MeetHooks<'a> {
    pub lives_with_parent: &'a dyn Fn(usize) -> bool,
    /// Whether someone is on the way to live elsewhere by choice, and nobody they meet holds them back.
    pub leaving: &'a dyn Fn(usize) -> bool,
    pub children_at_home: &'a dyn Fn(usize) -> Vec<usize>,
    pub can_route: &'a dyn Fn(usize, PointCm) -> bool,
    pub places: &'a PlaceTable,
    pub huts: &'a [Hut],
    /// What a fire at a spot would cost someone, in minutes of work.
    pub spot_cost: &'a dyn Fn(usize, PointCm) -> i64,
}

/// An ungrouped person meets the nearest living person within talking distance recorded at `minute`,
/// either joining their group or founding a new group on clear, flat walkable ground nearby.
pub fn meet(
    config: &ValleyConfig,
    nav: &NavMap,
    groups: &mut Vec<Group>,
    members: &mut [SocialMember],
    forager_idx: usize,
    minute: Minute,
    hooks: &MeetHooks<'_>,
) -> Option<GroupEvent> {
    let forager_id = members[forager_idx].id;
    let forager_pos = members[forager_idx].position;
    if members[forager_idx].group_id.is_some() || (hooks.lives_with_parent)(forager_id) {
        return None;
    }

    let seen: Vec<(usize, bool, PointCm)> = members
        .iter()
        .filter_map(|person| {
            let met_at = members[forager_idx].met_minute.get(person.id).copied()?;
            if met_at != minute.0 {
                return None;
            }
            if person.group_id.is_none()
                && ((hooks.lives_with_parent)(person.id) || (hooks.leaving)(person.id))
            {
                return None;
            }
            let pos = members[forager_idx]
                .met_position
                .get(person.id)
                .copied()
                .flatten()?;
            Some((person.id, person.alive, pos))
        })
        .collect();
    let other_id = nearest_other(forager_id, forager_pos, &seen, config.talk_radius_cm)?;
    let other_idx = members.iter().position(|m| m.id == other_id)?;

    let home_of = |idx: usize, kids: &[usize], members: &[SocialMember]| {
        let own = members[idx].hearth;
        let lived_in: Vec<PointCm> = members
            .iter()
            .filter(|m| m.alive && m.id != members[idx].id && !kids.contains(&m.id))
            .map(|m| m.hearth)
            .collect();
        (own, 1 + kids.len() as i32, lived_in)
    };

    if let Some(group_id) = members[other_idx].group_id {
        let slot = next_slot_id(&groups[group_id]);
        let flag = groups[group_id].flag;
        let can_forager_route = |p: PointCm| (hooks.can_route)(forager_id, p);
        let kids = (hooks.children_at_home)(forager_id);
        let (own, need, lived_in) = home_of(forager_idx, &kids, members);
        let hearth = choose_home(
            config,
            &nav.mesh,
            hooks.places,
            hooks.huts,
            flag,
            group_id,
            slot,
            own,
            need,
            &lived_in,
            &can_forager_route,
        )?;
        let children = join_family_at(
            &mut groups[group_id],
            members,
            forager_idx,
            minute,
            slot,
            hearth,
            &kids,
        );
        return Some(GroupEvent::Join(JoinEvent {
            minute,
            group_id,
            forager_id,
            met_id: other_id,
            hearth: members[forager_idx].hearth,
            children,
        }));
    }

    let observed = members[forager_idx]
        .met_position
        .get(other_id)
        .copied()
        .flatten()?;
    let midpoint = PointCm::new(
        Cm((forager_pos.x.0 + observed.x.0).div_euclid(2)),
        Cm((forager_pos.y.0 + observed.y.0).div_euclid(2)),
    );
    let active_flags: Vec<PointCm> = groups
        .iter()
        .filter(|g| g.dissolved_minute.is_none())
        .map(|g| g.flag)
        .collect();
    let k_a = &members[forager_idx].knowledge;
    let k_b = &members[other_idx].knowledge;
    let both_know = |p: PointCm| {
        clear_of_huts(hooks.huts, p)
            && route_triangle(nav, k_a, p, None).is_some()
            && route_triangle(nav, k_b, p, None).is_some()
    };
    let site = |near: PointCm, ok: &dyn Fn(PointCm) -> bool| {
        choose_camp_flag(config, &nav.mesh, hooks.places, near, &active_flags, ok)
    };
    // Where they met, or by a shelter that one of them has or has begun.
    let mut spots: Vec<PointCm> = site(midpoint, &both_know).into_iter().collect();
    let founders = [forager_idx, other_idx].map(|idx| members[idx].hearth);
    for hut in hooks.huts.iter().filter(|hut| hut.stands()) {
        if founders.contains(&hut.hearth) {
            let reach = |p: PointCm| distance(p, hut.hearth).0 <= CAMP_REACH_CM && both_know(p);
            spots.extend(site(hut.hearth, &reach));
        }
    }
    let flag = if spots.len() > 1 {
        let cost = |spot: &PointCm| -> i64 {
            let of = |id: usize| (hooks.spot_cost)(id, *spot);
            of(forager_id) + of(other_id)
        };
        spots.into_iter().min_by_key(cost)
    } else {
        spots.pop()
    }?;

    let group_id = groups.len();
    let mut group = new_group(group_id, flag, minute);
    let can_forager_route = |p: PointCm| (hooks.can_route)(forager_id, p);
    let kids_a = (hooks.children_at_home)(forager_id);
    let kids_b = (hooks.children_at_home)(other_id);
    let (own, need, lived_in) = home_of(forager_idx, &kids_a, members);
    let first_hearth = choose_home(
        config,
        &nav.mesh,
        hooks.places,
        hooks.huts,
        flag,
        group_id,
        0,
        own,
        need,
        &lived_in,
        &can_forager_route,
    )?;
    let (own, need, mut lived_in) = home_of(other_idx, &kids_b, members);
    lived_in.push(first_hearth);
    let can_other_route = |p: PointCm| (hooks.can_route)(other_id, p);
    let other_hearth = choose_home(
        config,
        &nav.mesh,
        hooks.places,
        hooks.huts,
        flag,
        group_id,
        1,
        own,
        need,
        &lived_in,
        &can_other_route,
    )?;

    let mut children = join_family_at(
        &mut group,
        members,
        forager_idx,
        minute,
        0,
        first_hearth,
        &kids_a,
    );
    children.extend(join_family_at(
        &mut group,
        members,
        other_idx,
        minute,
        1,
        other_hearth,
        &kids_b,
    ));
    let hearths = [members[forager_idx].hearth, members[other_idx].hearth];
    groups.push(group);

    Some(GroupEvent::Found(FoundEvent {
        minute,
        group_id,
        flag,
        founder_ids: [forager_id, other_id],
        hearths,
        children,
    }))
}

/// Members of `group` who are still alive and belong to it.
pub fn living_members(group: &Group, members: &[SocialMember]) -> Vec<usize> {
    group
        .members
        .iter()
        .copied()
        .filter(|&id| {
            members
                .iter()
                .any(|m| m.id == id && m.alive && m.group_id == Some(group.id))
        })
        .collect()
}

/// Dissolves a group left with one living member or none; a sole survivor reclaims the fire's wood.
pub fn dissolve_if_alone(
    groups: &mut [Group],
    members: &mut [SocialMember],
    group_id: usize,
    minute: Minute,
) -> Option<DissolveEvent> {
    if groups[group_id].dissolved_minute.is_some() {
        return None;
    }
    let living = living_members(&groups[group_id], members);
    if living.len() > 1 {
        return None;
    }
    groups[group_id].dissolved_minute = Some(minute);
    groups[group_id].fire_lit = false;
    let survivor_id = living.first().copied();
    let fire_wood = if survivor_id.is_some() {
        let w = groups[group_id].fire_wood;
        groups[group_id].fire_wood = Kg::ZERO;
        w
    } else {
        Kg::ZERO
    };
    if let Some(sid) = survivor_id
        && let Some(survivor) = members.iter_mut().find(|m| m.id == sid)
    {
        survivor.group_id = None;
        survivor.joined_minute = None;
        survivor.wood = Kg(survivor.wood.0 + fire_wood.0);
    }
    Some(DissolveEvent {
        minute,
        group_id,
        survivor_id,
        fire_wood,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::generate_layout;
    use crate::routes::nav_from_layout;

    fn make_member(id: usize, x: i32, tri_count: usize, people: usize) -> SocialMember {
        let pos = PointCm::new(Cm(x), Cm(40_000));
        let mut knowledge = Knowledge::new_empty(tri_count);
        knowledge.fill_all();
        SocialMember {
            id,
            alive: true,
            position: pos,
            hearth: pos,
            group_id: None,
            joined_minute: None,
            wood: Kg::ZERO,
            known_flags: Vec::new(),
            met_minute: vec![-1; people],
            met_position: vec![None; people],
            knowledge: Arc::new(knowledge),
        }
    }

    #[test]
    fn people_keep_their_shelter_or_move_into_an_empty_one_by_a_new_fire() {
        let mut c = ValleyConfig::flat_land();
        c.founders = 3;
        c.valley_size_cm = Cm(80_000);
        let layout = generate_layout(&c).expect("layout");
        let nav = nav_from_layout(&c, &layout);
        let tris = nav.mesh.triangles;
        let hut = |at: PointCm| Hut {
            tier: crate::huts::Tier::LeanTo,
            becomes: crate::huts::Tier::LeanTo,
            bark: Cm(0),
            logs: 0,
            id: 0,
            builder_id: 2,
            hearth: at,
            position: at,
            sleeps: 1,
            planned: 1,
            wood: Kg(14),
            ties: Cm(480),
            worked_minutes: 0,
            leaves: Kg(24),
            bracken: Kg(0),
            begun_minute: Minute::ZERO,
            abandoned_minute: None,
            worn: crate::wear::Stuff::default(),
            mending: None,
            renewed: crate::wear::Stuff::default(),
            fallen: None,
        };
        // Where the first two live once they have met, with `who` living at `home`.
        let settle = |huts: &[Hut], who: usize, home: Option<PointCm>| {
            let mut members: Vec<SocialMember> = [40_000, 41_000, 60_000]
                .into_iter()
                .enumerate()
                .map(|(id, x)| make_member(id, x, tris, 3))
                .collect();
            members[who].hearth = home.unwrap_or(members[who].hearth);
            members[0].met_minute[1] = 600;
            members[0].met_position[1] = Some(members[1].position);
            let hooks = MeetHooks {
                lives_with_parent: &|_| false,
                children_at_home: &|_| Vec::new(),
                can_route: &|_, _| true,
                places: &layout.places,
                huts,
                leaving: &|_| false,
                spot_cost: &|_, _| 0,
            };
            match meet(
                &c,
                &nav,
                &mut Vec::new(),
                &mut members,
                0,
                Minute(600),
                &hooks,
            ) {
                Some(GroupEvent::Found(f)) => (f.flag, f.hearths),
                other => panic!("expected Found, got {other:?}"),
            }
        };
        let (flag, open) = settle(&[], 0, None);
        let at = PointCm::new(Cm(flag.x.0 + 700), flag.y);
        let one = [hut(at)];
        assert_eq!(
            settle(&one, 0, None),
            (flag, [at, settle(&one, 0, None).1[1]])
        );
        assert_eq!(settle(&one, 1, Some(at)).1[1], at, "it is theirs");
        assert_ne!(settle(&one, 1, Some(at)).1[0], at, "and nobody else's");
        assert!(
            !settle(&one, 2, Some(at)).1.contains(&at),
            "somebody lives there"
        );
        // One that stands just where a hearth would go is kept clear of when it is lived in.
        let in_way = [hut(PointCm::new(Cm(open[0].x.0 + 60), open[0].y))];
        for h in settle(&in_way, 2, Some(in_way[0].hearth)).1 {
            assert!(distance(h, in_way[0].position).0 >= HUT_MIN_SPACING_FALLBACK_CM);
        }
        // Nor does a new fire burn against one.
        let burnt = [hut(PointCm::new(Cm(flag.x.0 + 60), flag.y))];
        let (moved, _) = settle(&burnt, 2, None);
        assert!(distance(moved, burnt[0].position).0 >= HUT_FIRE_CLEARANCE_CM - 1);
    }

    #[test]
    fn puts_eight_hearths_on_ring_one_and_sixteen_on_ring_two() {
        let c = ValleyConfig::flat_land();
        let flag = PointCm::new(Cm(40_000), Cm(40_000));
        for slot in 0..24 {
            let p = hearth_around(&c, flag, slot);
            let ring = (distance(flag, p).0 + c.hut_ring_cm.0 / 2) / c.hut_ring_cm.0;
            assert_eq!(ring, if slot < 8 { 1 } else { 2 }, "slot={slot}");
        }
    }

    #[test]
    fn meets_founds_joins_and_dissolves_groups_returning_fire_wood() {
        let mut c = ValleyConfig::flat_land();
        c.scattered = true;
        c.founders = 3;
        c.valley_size_cm = Cm(80_000);
        let layout = generate_layout(&c).expect("layout");
        let nav = nav_from_layout(&c, &layout);
        let tri_count = nav.mesh.triangles;

        let mut members = vec![
            make_member(0, 40_000, tri_count, 3),
            make_member(1, 41_000, tri_count, 3),
            make_member(2, 42_000, tri_count, 3),
        ];
        let mut groups = Vec::new();
        let no_parent = |_: usize| false;
        let no_kids = |_: usize| Vec::new();
        let always_route = |_: usize, _: PointCm| true;
        let hooks = MeetHooks {
            lives_with_parent: &no_parent,
            children_at_home: &no_kids,
            can_route: &always_route,
            places: &layout.places,
            huts: &[],
            leaving: &|_| false,
            spot_cost: &|_, _| 0,
        };

        // Nobody seen yet -> no group founded.
        assert!(meet(&c, &nav, &mut groups, &mut members, 0, Minute(600), &hooks).is_none());

        // Person 0 sees person 1 -> founds group 0 on clear walkable ground without moving either person.
        let m1_pos = members[1].position;
        members[0].met_minute[1] = 600;
        members[0].met_position[1] = Some(m1_pos);
        let founded =
            meet(&c, &nav, &mut groups, &mut members, 0, Minute(600), &hooks).expect("found");
        match founded {
            GroupEvent::Found(f) => {
                assert_eq!(f.group_id, 0);
                assert!(layout.places.is_clear(f.flag, CAMP_PLACE_CLEARANCE_CM));
                assert!(distance(f.flag, PointCm::new(Cm(40_500), Cm(40_000))).0 <= 5_000);
                assert_eq!(f.founder_ids, [0, 1]);
                for h in f.hearths {
                    assert!(layout.places.is_clear(h, HUT_PLACE_CLEARANCE_CM));
                    assert!(distance(h, f.flag).0 >= HUT_FIRE_CLEARANCE_CM);
                }
            }
            other => panic!("expected Found, got {other:?}"),
        }
        assert_eq!(members[0].position, PointCm::new(Cm(40_000), Cm(40_000)));
        assert_eq!(members[1].position, PointCm::new(Cm(41_000), Cm(40_000)));

        // Person 2 sees person 1 -> joins group 0.
        members[2].met_minute[1] = 600;
        members[2].met_position[1] = Some(m1_pos);
        let joined =
            meet(&c, &nav, &mut groups, &mut members, 2, Minute(600), &hooks).expect("join");
        assert!(matches!(joined, GroupEvent::Join(_)));
        assert_eq!(groups[0].members, vec![0, 1, 2]);

        // Already a member -> cannot found or switch groups.
        assert!(meet(&c, &nav, &mut groups, &mut members, 0, Minute(601), &hooks).is_none());

        // Two members die -> sole survivor gets fire wood without moving hearth.
        groups[0].fire_wood = Kg(7);
        members[0].wood = Kg(2);
        members[1].alive = false;
        members[2].alive = false;
        let saved_hearth = members[0].hearth;
        let dissolved =
            dissolve_if_alone(&mut groups, &mut members, 0, Minute(700)).expect("dissolve");
        assert_eq!(dissolved.survivor_id, Some(0));
        assert_eq!(dissolved.fire_wood, Kg(7));
        assert_eq!(members[0].wood, Kg(9));
        assert_eq!(members[0].group_id, None);
        assert_eq!(members[0].hearth, saved_hearth);
        assert_eq!(groups[0].dissolved_minute, Some(Minute(700)));
    }

    #[test]
    fn campfires_and_huts_avoid_all_place_kinds_prefer_flat_ground_and_cluster_organically() {
        use crate::places::build_places;
        use crate::view::PlaceKind;

        let mut c = ValleyConfig::flat_land();
        c.valley_size_cm = Cm(80_000);
        let layout = generate_layout(&c).expect("layout");
        let mut nav = nav_from_layout(&c, &layout);

        // Place one obstacle of each kind directly over the meeting spot (40000, 40000).
        let center = PointCm::new(Cm(40_000), Cm(40_000));
        let sites_per_kind = [
            vec![center],                               // BerryThicket
            vec![PointCm::new(Cm(40_400), Cm(40_200))], // HazelThicket
            vec![PointCm::new(Cm(39_400), Cm(39_600))], // WoodStand
            vec![PointCm::new(Cm(40_200), Cm(39_500))], // StoneOutcrop
        ];
        let places = build_places(
            c.valley_size_cm,
            [
                &sites_per_kind[0],
                &sites_per_kind[1],
                &sites_per_kind[2],
                &sites_per_kind[3],
            ],
            Vec::new(),
            &|_, _| Some(0),
        );
        assert_eq!(places.kind[0], PlaceKind::BerryThicket);
        assert_eq!(places.kind[1], PlaceKind::HazelThicket);
        assert_eq!(places.kind[2], PlaceKind::WoodStand);
        assert_eq!(places.kind[3], PlaceKind::StoneOutcrop);

        // Sculpt a steep ridge east of center (x > 40_000) so west is flat and east is steep.
        for v in 0..nav.mesh.vx.len() {
            let x = nav.mesh.vx[v];
            if x > 40_000 {
                nav.mesh.vh[v] = ((x - 40_000) * 35) / 100; // ~35% slope
            } else {
                nav.mesh.vh[v] = 0;
            }
        }

        let flag = choose_camp_flag(&c, &nav.mesh, &places, center, &[], &|_| true)
            .expect("found clear flat camp");
        assert!(places.is_clear(flag, CAMP_PLACE_CLEARANCE_CM));
        assert!(
            circle_walkable(&nav.mesh, flag, Cm(CAMP_SHORE_CLEARANCE_CM)),
            "campfire must stay on walkable dry ground"
        );
        // Must strongly prefer flat west terrain over the steep 35% east ridge.
        assert!(
            flag.x.0 <= 40_000,
            "expected camp on flat west ground, got x={}",
            flag.x.0
        );

        // Now place 8 huts around `flag` on flat terrain with obstacles nearby; verify:
        // - no hut overlaps any place + clearance margin
        // - no hut overlaps campfire safety zone or another hut
        // - huts stay on flat side rather than climbing the steep east slope
        // - radii vary organically (NOT all identical fixed circle radius)
        let mut hearths = Vec::new();
        for slot in 0..8usize {
            let h = choose_hut_site(&c, &nav.mesh, &places, flag, 0, slot, &hearths, &|_| true)
                .expect("hut site");
            assert!(places.is_clear(h, HUT_PLACE_CLEARANCE_CM));
            assert!(circle_walkable(&nav.mesh, h, Cm(HUT_SHORE_CLEARANCE_CM)));
            let df = distance(h, flag).0;
            assert!(
                (HUT_FIRE_CLEARANCE_CM..=1_900).contains(&df),
                "hut too far/close to fire: {df} cm"
            );
            for &prev in &hearths {
                assert!(
                    distance(h, prev).0 >= HUT_MIN_SPACING_CM,
                    "huts overlap: {} cm",
                    distance(h, prev).0
                );
            }
            assert!(
                h.x.0 <= 40_100,
                "expected hut on flat ground rather than 35% east slope, got x={}",
                h.x.0
            );
            hearths.push(h);
        }
        let dists: Vec<i32> = hearths.iter().map(|&h| distance(h, flag).0).collect();
        let min_d = *dists.iter().min().unwrap();
        let max_d = *dists.iter().max().unwrap();
        assert!(
            max_d - min_d >= 150,
            "expected organic varying distances from fire, got {dists:?}"
        );
    }
}
