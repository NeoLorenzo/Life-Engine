//! Shared group campfires: hourly burning, remaining night hours, and member feeding
//! ported from `archive/ts-browser-life19:src/valley/fire.ts`.

use crate::calendar::{dawn_minute, dusk_minute, is_daylight, minute_of_day};
use crate::config::ValleyConfig;
use crate::nature::{Personality, trait_factor};
use crate::social::Group;
use crate::trade::wood_target;
use crate::units::{Kg, Minute, PerMille};

/// Event emitted for each standing group at the start of a night hour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FireEvent {
    pub minute: Minute,
    pub group_id: usize,
    pub burned: Kg,
    pub lit: bool,
    pub fire_wood_after: Kg,
}

/// Event emitted when a member at their hearth puts wood into their group's fire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeedEvent {
    pub minute: Minute,
    pub group_id: usize,
    pub forager_id: usize,
    pub wood: Kg,
    pub spare_wood: Kg,
    pub low: bool,
    pub wood_before: Kg,
    pub burn_per_hour: Kg,
    pub fire_wood_before: Kg,
    pub fire_wood_after: Kg,
}

/// Breakdown of wood offered by a member to a campfire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeedAmount {
    pub wood: Kg,
    pub spare_wood: Kg,
    pub low: bool,
}

/// Wood a group's shared fire burns in one night hour.
#[inline]
pub const fn campfire_burn(config: &ValleyConfig) -> Kg {
    config.campfire_wood_per_hour
}

/// Clock hours that strike in the dark after the one containing `minute`: those left of this
/// night, or all of the coming one during daylight.
#[inline]
pub const fn night_hours_left(config: &ValleyConfig, minute: Minute) -> i64 {
    let first = (dusk_minute(config, minute) + 59).div_euclid(60);
    let past = (dawn_minute(config, minute) + 59).div_euclid(60);
    if is_daylight(config, minute) {
        return 24 - first + past;
    }
    let hour = minute_of_day(minute).div_euclid(60);
    if minute_of_day(minute) >= dusk_minute(config, minute) {
        24 - hour - 1 + past
    } else {
        past - hour - 1
    }
}

/// Clock hours that strike in daylight after the one containing `minute`, before the night does.
#[inline]
pub const fn day_hours_left(config: &ValleyConfig, minute: Minute) -> i64 {
    if !is_daylight(config, minute) {
        return 0;
    }
    let first = (dusk_minute(config, minute) + 59).div_euclid(60);
    let left = first - 1 - minute_of_day(minute).div_euclid(60);
    if left > 0 { left } else { 0 }
}

/// Wood a member at their hearth puts into a fire burning `burn` per hour: spare wood above
/// `target`, plus stock wood up to what the fire still lacks of `care` times the rest of the night.
pub fn feed_amount(
    config: &ValleyConfig,
    wood: Kg,
    fire_wood: Kg,
    burn: Kg,
    minute: Minute,
    target: Kg,
    care: PerMille,
) -> FeedAmount {
    let need = i64::from(burn.0) * night_hours_left(config, minute) * i64::from(care.0) / 1_000;
    let spare = (i64::from(wood.0) - i64::from(target.0)).max(0);
    let fw = i64::from(fire_wood.0);
    let low = fw < need;
    let given = if low {
        spare.max(i64::from(wood.0).min(need - fw))
    } else {
        spare
    };
    FeedAmount {
        wood: Kg(given as i32),
        spare_wood: Kg(given.min(spare) as i32),
        low,
    }
}

/// The share of a night's wood someone sees to it the fire has: a worried or careful person feeds it
/// before it is low.
pub fn fire_care(config: &ValleyConfig, traits: &Personality) -> PerMille {
    let most = traits.neuroticism.max(traits.conscientiousness);
    PerMille(trait_factor(config.night_fire_rule, most))
}

/// Runs all standing groups' fires at the start of an hour. At night each burns `campfire_burn`
/// if stocked and stays lit, or goes out; during daylight all fires are unlit.
///
/// `drowned` are those that rain has put out.
pub fn burn_fires(
    config: &ValleyConfig,
    groups: &mut [Group],
    minute: Minute,
    drowned: &[usize],
) -> Vec<FireEvent> {
    let night = !is_daylight(config, minute);
    let mut events = Vec::new();
    for group in groups.iter_mut() {
        if group.dissolved_minute.is_some() {
            continue;
        }
        if !night {
            group.fire_lit = false;
            continue;
        }
        let burn = campfire_burn(config);
        let lit = !drowned.contains(&group.id) && group.fire_wood.0 >= burn.0;
        if lit {
            group.fire_wood = Kg(group.fire_wood.0 - burn.0);
            group.fire_burned += i64::from(burn.0);
            group.lit_hours += 1;
        } else {
            group.dark_hours += 1;
        }
        group.fire_lit = lit;
        events.push(FireEvent {
            minute,
            group_id: group.id,
            burned: if lit { burn } else { Kg::ZERO },
            lit,
            fire_wood_after: group.fire_wood,
        });
    }
    events
}

/// Moves firewood from a member at their hearth into their group's fire; returns `None` if nothing is given.
#[allow(clippy::too_many_arguments)]
pub fn feed_fire(
    config: &ValleyConfig,
    group: &mut Group,
    forager_id: usize,
    wood: &mut Kg,
    fire_given: &mut i64,
    wood_stock_target: Kg,
    care: PerMille,
    minute: Minute,
) -> Option<FeedEvent> {
    let burn_per_hour = campfire_burn(config);
    let amount = feed_amount(
        config,
        *wood,
        group.fire_wood,
        burn_per_hour,
        minute,
        wood_stock_target,
        care,
    );
    if amount.wood.0 <= 0 {
        return None;
    }
    let wood_before = *wood;
    let fire_wood_before = group.fire_wood;
    *wood = Kg(wood.0 - amount.wood.0);
    *fire_given += i64::from(amount.wood.0);
    group.fire_wood = Kg(group.fire_wood.0 + amount.wood.0);
    if let Some(slot) = group.members.iter().position(|&id| id == forager_id) {
        group.given[slot] += i64::from(amount.wood.0);
    }
    Some(FeedEvent {
        minute,
        group_id: group.id,
        forager_id,
        wood: amount.wood,
        spare_wood: amount.spare_wood,
        low: amount.low,
        wood_before,
        burn_per_hour,
        fire_wood_before,
        fire_wood_after: group.fire_wood,
    })
}

/// Whether a person sleeps by their group's fire rather than tending a personal one.
#[inline]
pub const fn sleeps_by_group_fire(group_id: Option<usize>) -> bool {
    group_id.is_some()
}

/// Convenience helper using default `wood_target(config)` when no personal target is supplied.
#[inline]
pub fn default_feed_amount(
    config: &ValleyConfig,
    wood: Kg,
    fire_wood: Kg,
    burn: Kg,
    minute: Minute,
) -> FeedAmount {
    feed_amount(
        config,
        wood,
        fire_wood,
        burn,
        minute,
        wood_target(config),
        PerMille(1_000),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::social::new_group;
    use crate::units::{Cm, PointCm};

    #[test]
    fn burns_shared_wood_by_night_and_goes_out_when_empty() {
        let c = ValleyConfig::flat_land();
        let mut groups = vec![new_group(
            0,
            PointCm::new(Cm(40_000), Cm(40_000)),
            Minute::ZERO,
        )];
        groups[0].fire_wood = Kg(12);
        for hour in 18..30 {
            let ev = burn_fires(&c, &mut groups, Minute(hour * 60), &[]);
            assert_eq!(ev.len(), 1);
            assert!(ev[0].lit);
        }
        assert_eq!(groups[0].fire_burned, 12);
        assert_eq!(groups[0].fire_wood, Kg::ZERO);

        let dark = burn_fires(&c, &mut groups, Minute(1_200), &[]);
        assert!(!dark[0].lit);
        assert_eq!(dark[0].burned, Kg::ZERO);
        assert_eq!(groups[0].dark_hours, 1);

        // Daylight turns fire off without burning.
        groups[0].fire_wood = Kg(3);
        groups[0].fire_lit = true;
        assert!(burn_fires(&c, &mut groups, Minute(600), &[]).is_empty());
        assert!(!groups[0].fire_lit);
        assert_eq!(groups[0].fire_wood, Kg(3));
    }

    #[test]
    fn night_hours_left_and_feed_amount_match_life11_rules() {
        let c = ValleyConfig::flat_land();
        assert_eq!(night_hours_left(&c, Minute(600)), 12);
        assert_eq!(night_hours_left(&c, Minute(1_080)), 11);
        assert_eq!(night_hours_left(&c, Minute(1_201)), 9);
        assert_eq!(night_hours_left(&c, Minute(300)), 0);

        assert_eq!(
            default_feed_amount(&c, Kg(40), Kg(20), Kg(1), Minute(1_201)),
            FeedAmount {
                wood: Kg(16),
                spare_wood: Kg(16),
                low: false
            }
        );
        assert_eq!(
            default_feed_amount(&c, Kg(10), Kg(3), Kg(1), Minute(1_201)),
            FeedAmount {
                wood: Kg(6),
                spare_wood: Kg(0),
                low: true
            }
        );
        assert_eq!(
            default_feed_amount(&c, Kg(30), Kg(0), Kg(1), Minute(1_201)),
            FeedAmount {
                wood: Kg(9),
                spare_wood: Kg(6),
                low: true
            }
        );
        assert_eq!(
            default_feed_amount(&c, Kg(4), Kg(0), Kg(1), Minute(1_201)),
            FeedAmount {
                wood: Kg(4),
                spare_wood: Kg(0),
                low: true
            }
        );
        assert_eq!(
            default_feed_amount(&c, Kg(20), Kg(20), Kg(1), Minute(600)).wood,
            Kg::ZERO
        );
    }

    #[test]
    fn feed_fire_transfers_wood_and_updates_member_given_total() {
        let c = ValleyConfig::flat_land();
        let mut group = new_group(0, PointCm::new(Cm(40_000), Cm(40_000)), Minute::ZERO);
        group.members.push(0);
        group.given.push(0);
        group.fire_wood = Kg(3);
        let mut wood = Kg(30);
        let mut given = 0i64;
        let event = feed_fire(
            &c,
            &mut group,
            0,
            &mut wood,
            &mut given,
            Kg(24),
            PerMille(1_000),
            Minute(1_201),
        )
        .expect("feed event");
        assert_eq!(event.wood, Kg(6));
        assert_eq!(event.spare_wood, Kg(6));
        assert!(event.low);
        assert_eq!(event.fire_wood_after, Kg(9));
        assert_eq!(wood, Kg(24));
        assert_eq!(given, 6);
        assert_eq!(group.given[0], 6);
        assert!(sleeps_by_group_fire(Some(0)));
        assert!(!sleeps_by_group_fire(None));
    }

    #[test]
    fn the_worried_feed_the_fire_beyond_the_night() {
        let c = ValleyConfig::flat_land();
        let given = |neuroticism: i32| {
            let traits = Personality {
                neuroticism,
                ..Personality::default()
            };
            let care = fire_care(&c, &traits);
            let burn = campfire_burn(&c);
            feed_amount(&c, Kg(40), Kg(4), burn, Minute(1_201), Kg(40), care)
                .wood
                .0
        };
        assert!(given(2_000) > given(0));
        assert_eq!(given(-2_000), given(0));
    }
}
