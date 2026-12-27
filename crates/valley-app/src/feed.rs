//! News from all over the valley: what the engine's events say happened, in words.

use std::collections::{BTreeMap, VecDeque};

use glam::Vec3;
use valley_core::asking::{PleaEvent, PleaNews};
use valley_core::calendar::{season_of, year_of};
use valley_core::clothes::{ClothesNews, Making};
use valley_core::cooking::Structure;
use valley_core::engine::{DeathCause, ValleyEvent, ValleyState};
use valley_core::hides::SkinWork;
use valley_core::hunting::HuntNews;
use valley_core::huts::Tier;
use valley_core::lore::{How, Skill};
use valley_core::mesh::mesh_height;
use valley_core::nature::Sex;
use valley_core::nets::{SetKind, SetNews};
use valley_core::tasks::ActionReason;
use valley_core::ties::GiftGood;
use valley_core::traps::TrapNews;
use valley_core::units::{MINUTES_PER_DAY, Minute, PointCm};
use valley_core::vessels::VesselNews;
use valley_core::weather::SkyNews;

use crate::badges::skill_icon;
use crate::camera::Camera;
use crate::camp_care::did_for_camp;
use crate::evening::told_of;
use crate::icons::Icon;
use crate::season::crop_name;
use crate::snapshot::{death_cause_label, reason_label};

/// Everyday events kept from one snapshot to the next; at high speed most go by unseen.
const MINOR_PER_STEP: usize = 60;
const KEPT: usize = 250;

/// A piece of a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Say(String),
    /// Someone's name, or a figure worth seeing first.
    Name(String),
    /// A group's name, shown in its colour.
    Camp(usize),
}

/// What [`big_news`] and [`small_news`] tell of an event.
struct Told {
    icon: Icon,
    text: Vec<Part>,
    /// The groups it happened to, where `None` is living alone. Empty when it concerns no one.
    camps: Vec<Option<usize>>,
    /// The person to go to.
    forager_id: Option<usize>,
    /// The place, if not where that person is.
    at: Option<PointCm>,
}

#[derive(Debug, Clone)]
pub struct News {
    pub minute: i64,
    /// Calendar year and season, both from 0.
    pub season: (i64, u8),
    pub icon: Icon,
    pub everyday: bool,
    pub text: Vec<Part>,
    pub camps: Vec<Option<usize>>,
    pub forager_id: Option<usize>,
    pub pos: Option<[f32; 3]>,
    /// What that person has just invented.
    pub invented: Option<Skill>,
}

/// Turns the events of each simulation step into [`News`].
#[derive(Debug, Default)]
pub struct Reporter {
    /// What each person was last reported doing.
    doing: BTreeMap<usize, ActionReason>,
    /// Each person's group as of the event being read.
    homes: Vec<Option<usize>>,
    news: Vec<News>,
}

pub fn say(text: impl Into<String>) -> Part {
    Part::Say(text.into())
}

pub fn who(id: usize) -> Part {
    Part::Name(format!("Forager {}", id + 1))
}

fn both(a: usize, b: usize) -> Part {
    Part::Name(format!("Foragers {} and {}", a + 1, b + 1))
}

/// The groups of the people named, each once.
fn camps_of(homes: &[Option<usize>], people: &[usize]) -> Vec<Option<usize>> {
    each_once(people.iter().filter_map(|&id| homes.get(id).copied()))
}

fn each_once(camps: impl IntoIterator<Item = Option<usize>>) -> Vec<Option<usize>> {
    let mut out = Vec::new();
    for camp in camps {
        if !out.contains(&camp) {
            out.push(camp);
        }
    }
    out
}

fn with_children(n: usize) -> String {
    match n {
        0 => String::new(),
        1 => ", with a child".to_string(),
        n => format!(", with {n} children"),
    }
}

fn anyone_in(state: &ValleyState, group: usize) -> bool {
    let mut people = state.foragers.iter();
    people.any(|p| p.alive && p.group_id == Some(group))
}

/// Whether some of those who lived in a camp are alive elsewhere.
fn moved_on(state: &ValleyState, group: usize) -> bool {
    let mut members = state.groups[group].members.iter();
    members.any(|&id| state.foragers[id].alive)
}

fn big_news(state: &ValleyState, homes: &[Option<usize>], event: &ValleyEvent) -> Option<Told> {
    Some(match event {
        ValleyEvent::GroupFounded(e) => {
            let [a, b] = e.founder_ids;
            Told {
                icon: Icon::Tent,
                text: vec![
                    both(a, b),
                    say(" formed "),
                    Part::Camp(e.group_id),
                    say(format!(
                        " and set up camp{}",
                        with_children(e.children.len())
                    )),
                ],
                camps: vec![Some(e.group_id)],
                forager_id: Some(a),
                at: Some(e.flag),
            }
        }
        ValleyEvent::GroupJoined(e) => Told {
            icon: Icon::Join,
            text: vec![
                who(e.forager_id),
                say(" joined "),
                Part::Camp(e.group_id),
                say(with_children(e.children.len())),
            ],
            camps: vec![Some(e.group_id)],
            forager_id: Some(e.forager_id),
            at: Some(e.hearth),
        },
        ValleyEvent::Moved(e) => {
            let party = Part::Name(match e.people.len() {
                1 => format!("Forager {}", e.proposer + 1),
                2 => format!("Forager {} and another", e.proposer + 1),
                n => format!("Forager {} and {} others", e.proposer + 1, n - 1),
            });
            let emptied = e.from_group.is_some_and(|g| !anyone_in(state, g));
            let all = Part::Name(e.people.len().to_string());
            use Part::Camp;
            let (icon, text) = match (e.from_group, e.to_group) {
                (Some(from), _) if e.whole_camp => (
                    Icon::TentMoved,
                    vec![Camp(from), say(" moved camp, all "), all, say(" of them")],
                ),
                (Some(from), Some(to)) if e.joins && emptied => (
                    Icon::Join,
                    vec![Camp(from), say(" merged into "), Camp(to), say(": "), party],
                ),
                (Some(from), Some(to)) if e.joins => (
                    Icon::Join,
                    vec![
                        party,
                        say(" left "),
                        Camp(from),
                        say(" to live with "),
                        Camp(to),
                    ],
                ),
                (None, Some(to)) if e.joins => (
                    Icon::Join,
                    vec![party, say(" went to live with "), Camp(to)],
                ),
                (Some(from), Some(to)) => (
                    Icon::Split,
                    vec![
                        Camp(from),
                        say(" split: "),
                        party,
                        say(" left to camp elsewhere as "),
                        Camp(to),
                    ],
                ),
                (None, Some(to)) => (
                    Icon::Tent,
                    vec![party, say(" settled elsewhere as "), Camp(to)],
                ),
                (Some(from), None) => (
                    Icon::Leave,
                    vec![party, say(" left "), Camp(from), say(" to live alone")],
                ),
                (None, None) => (
                    Icon::TentMoved,
                    vec![party, say(" moved, still living alone")],
                ),
            };
            let camps = match (e.from_group, e.to_group) {
                (None, to) => vec![to],
                (from, _) if e.whole_camp => vec![from],
                (from, to) => each_once([from, to]),
            };
            Told {
                icon,
                text,
                camps,
                forager_id: Some(e.proposer),
                at: Some(e.flag),
            }
        }
        ValleyEvent::Plea(e) => {
            let me = || who(e.forager_id);
            let there = e.group_id.map_or(say("others"), Part::Camp);
            let (icon, text) = match e.news {
                PleaNews::SetOut => (
                    Icon::Walk,
                    vec![
                        me(),
                        say(" is hungry and went to ask "),
                        there,
                        say(" for help"),
                    ],
                ),
                PleaNews::SetOutAlone => (
                    Icon::Walk,
                    vec![
                        me(),
                        say(" has nobody left and went to ask "),
                        there,
                        say(" for a home"),
                    ],
                ),
                PleaNews::TakenIn { host_id, .. } => (
                    Icon::Join,
                    vec![
                        who(host_id),
                        say(" took "),
                        me(),
                        say(" in as a guest at "),
                        there,
                    ],
                ),
                PleaNews::TurnedAway => (
                    Icon::Refused,
                    vec![
                        me(),
                        say(" left "),
                        there,
                        say(", where nobody took them in"),
                    ],
                ),
                PleaNews::Stays => (
                    Icon::Join,
                    vec![me(), say(" is no longer a guest and stays with "), there],
                ),
                PleaNews::GoesHome => (
                    Icon::Hut,
                    vec![
                        me(),
                        say(" has recovered and will leave "),
                        there,
                        say(" for home"),
                    ],
                ),
                PleaNews::Refused { .. } => return None,
            };
            Told {
                icon,
                text,
                camps: vec![e.group_id],
                forager_id: Some(e.forager_id),
                at: None,
            }
        }
        ValleyEvent::TookIn(e) => {
            let child = &state.foragers[e.child];
            let mut text = vec![who(e.by), say(" took in ")];
            // Children are known by their mother.
            if let Some(mother) = child.mother_id {
                text.extend([who(mother), say("'s child ")]);
            }
            text.push(who(e.child));
            Told {
                icon: Icon::Join,
                text,
                camps: vec![e.group_id],
                forager_id: Some(e.child),
                at: None,
            }
        }
        // Told as a move when they all went to live elsewhere.
        ValleyEvent::GroupDissolved(e)
            if e.survivor_id.is_none() && moved_on(state, e.group_id) =>
        {
            return None;
        }
        ValleyEvent::GroupDissolved(e) => {
            let mut text = vec![Part::Camp(e.group_id), say(" broke up: ")];
            match e.survivor_id {
                Some(id) => text.extend([say("only "), who(id), say(" is left")]),
                None => text.push(say("nobody is left")),
            }
            Told {
                icon: Icon::TentGone,
                text,
                camps: vec![Some(e.group_id)],
                forager_id: e.survivor_id,
                at: state.groups.get(e.group_id).map(|g| g.flag),
            }
        }
        ValleyEvent::Paired(e) => Told {
            icon: Icon::Heart,
            text: vec![both(e.forager_id, e.other_id), say(" became partners")],
            camps: camps_of(homes, &[e.forager_id, e.other_id]),
            forager_id: Some(e.forager_id),
            at: None,
        },
        ValleyEvent::Conceived(e) => Told {
            icon: Icon::Pregnant,
            text: vec![who(e.forager_id), say(" is pregnant")],
            camps: camps_of(homes, &[e.forager_id]),
            forager_id: Some(e.forager_id),
            at: None,
        },
        ValleyEvent::Born(e) => {
            let child = match e.sex {
                Sex::Female => "girl",
                Sex::Male => "boy",
            };
            Told {
                icon: Icon::Baby,
                text: vec![
                    say(format!("A {child}, ")),
                    who(e.forager_id),
                    say(", born to "),
                    both(e.mother_id, e.father_id),
                ],
                camps: vec![e.group_id],
                forager_id: Some(e.forager_id),
                at: Some(e.position),
            }
        }
        ValleyEvent::Death(e) => Told {
            icon: death_icon(e.cause),
            text: vec![
                who(e.forager_id),
                say(" died at "),
                Part::Name(age(e.age_milli)),
                say(format!(": {}", death_cause_label(e.cause).to_lowercase())),
            ],
            camps: camps_of(homes, &[e.forager_id]),
            forager_id: Some(e.forager_id),
            at: None,
        },
        ValleyEvent::Buried(e) => {
            let mut text = Vec::new();
            for (i, &id) in e.by.iter().enumerate() {
                match i {
                    0 => {}
                    _ if i + 1 == e.by.len() => text.push(say(" and ")),
                    _ => text.push(say(", ")),
                }
                text.push(who(id));
            }
            text.extend([say(" buried "), who(e.person)]);
            let camps = camps_of(homes, &e.by);
            Told {
                icon: Icon::Grave,
                text,
                camps,
                forager_id: e.by.first().copied(),
                at: state
                    .dead
                    .iter()
                    .find(|d| d.person == e.person)
                    .map(|d| d.at),
            }
        }
        ValleyEvent::Skill(e) if e.how == How::Invented && e.first => Told {
            icon: skill_icon(e.skill),
            text: vec![
                who(e.forager_id),
                say(" invented "),
                Part::Name(e.skill.name().to_string()),
                say(". Nobody here knew it before"),
            ],
            camps: camps_of(homes, &[e.forager_id]),
            forager_id: Some(e.forager_id),
            at: None,
        },
        ValleyEvent::Sky(e) => {
            let (icon, text) = sky_news(e.news);
            Told {
                icon,
                text,
                camps: Vec::new(),
                forager_id: None,
                at: None,
            }
        }
        ValleyEvent::Harvest(e) => {
            let crop = |c| Part::Name(crop_name(c).to_lowercase());
            Told {
                icon: Icon::Leaf,
                text: vec![
                    say("A new year. Hazelnuts: "),
                    crop(e.harvest.hazel),
                    say(", berries: "),
                    crop(e.harvest.berries),
                    say(", acorns: "),
                    crop(e.harvest.acorns),
                    say(", mushrooms: "),
                    crop(e.harvest.mushrooms),
                ],
                camps: Vec::new(),
                forager_id: None,
                at: None,
            }
        }
        _ => return None,
    })
}

pub const fn death_icon(cause: DeathCause) -> Icon {
    match cause {
        DeathCause::Starvation => Icon::Starved,
        DeathCause::Dehydration => Icon::Thirst,
        DeathCause::StarvationAndDehydration => Icon::StarvedAndThirst,
        DeathCause::Illness | DeathCause::Poisoning => Icon::Ill,
        DeathCause::Cold => Icon::Frozen,
    }
}

/// A temperature in whole degrees, as people write it.
pub fn degrees(celsius: f32) -> String {
    format!("{} °C", celsius.round() as i32).replace('-', "−")
}

fn sky_news(news: SkyNews) -> (Icon, Vec<Part>) {
    let figure = Part::Name;
    match news {
        SkyNews::SnowLies(mm) => {
            let deep = format!("{} cm", (mm + 5) / 10);
            (
                Icon::Snow,
                vec![say("Snow covers the valley: "), figure(deep)],
            )
        }
        SkyNews::LakesFroze => (Icon::Snow, vec![say("Ice closes the small lakes")]),
        SkyNews::IceGone => (Icon::Water, vec![say("The ice on the lakes is gone")]),
        SkyNews::HardFrost(low) => {
            let low = figure(degrees(low as f32 / 100.0));
            (
                Icon::Snow,
                vec![say("A hard frost: "), low, say(" in the night")],
            )
        }
        SkyNews::Heat(high) => (
            Icon::Sun,
            vec![say("A hot day: "), figure(degrees(high as f32 / 100.0))],
        ),
        SkyNews::Downpour(mm) => (
            Icon::Rain,
            vec![say("A very wet day: "), figure(format!("{mm} mm"))],
        ),
        SkyNews::Gale => (Icon::Rain, vec![say("A gale blows over the valley")]),
    }
}

const fn structure_icon(what: Structure) -> Icon {
    match what {
        Structure::Spit => Icon::Cook,
        Structure::Rack => Icon::Rack,
        Structure::Floor | Structure::Crib => Icon::Store,
        Structure::Hut => Icon::Hut,
        Structure::Tray => Icon::Tray,
        Structure::Bucket => Icon::Bucket,
        Structure::Strap => Icon::Strap,
        Structure::Spear => Icon::FishSpear,
        Structure::DiggingStick => Icon::DiggingStick,
    }
}

const fn set_icon(kind: SetKind) -> Icon {
    match kind {
        SetKind::Basket => Icon::Basket,
        SetKind::Net => Icon::Net,
        SetKind::Nooses => Icon::Duck,
    }
}

const fn task_icon(reason: ActionReason) -> Icon {
    use ActionReason as R;
    match reason {
        R::Drinking | R::SeekingWater | R::DrinkingFromABucket | R::GoingToSwim | R::Swimming => {
            Icon::Water
        }
        R::FetchingWater | R::FillingABucket | R::TakingWaterHome => Icon::Bucket,
        R::GoingHome => Icon::Hut,
        R::Sleepy | R::GoingHomeToRest => Icon::Moon,
        R::ByTheFire | R::GoingToTheFire | R::WarmingUp | R::GoingHomeToWarmUp => Icon::Fire,
        R::OutOfTheRain => Icon::Rain,
        R::Foraging
        | R::FillingALoad
        | R::TakingALoadHome
        | R::SeekingFood
        | R::PickingFoodToBuyAnAxe
        | R::TakingFoodHomeToBuyAnAxe
        | R::GatheringFoodForTheFamily
        | R::TakingFoodHomeToTheFamily => Icon::Berries,
        R::GatheringNuts
        | R::GatheringNutsForTheStore
        | R::TakingNutsHomeToStore
        | R::FetchingFoodLeftBehind => Icon::Nut,
        R::DiggingRoots => Icon::Root,
        R::PickingMushrooms => Icon::Mushroom,
        R::BeingIll => Icon::Ill,
        R::TakingEggs => Icon::Egg,
        R::Making(kind) | R::GoingToSet(kind) | R::Setting(kind) | R::Emptying(kind) => {
            set_icon(kind)
        }
        R::CheckingSets => Icon::Basket,
        R::GatheringAcorns | R::TakingAcornsToTheWater | R::LeachingAcorns => Icon::Acorn,
        R::Fishing | R::FishingToDry => Icon::Fish,
        R::Cooking | R::TakingFishHomeToCook | R::FetchingWoodToCook => Icon::Cook,
        R::HangingFish => Icon::Rack,
        R::GoingToBuildATrap | R::BuildingATrap | R::CheckingTraps | R::SettingATrap => Icon::Trap,
        R::SkinningAHare => Icon::Hare,
        R::ScrapingASkin | R::SofteningASkin | R::MakingClothes(_) => Icon::Skin,
        R::StackingWood | R::GoingToStackWood | R::LayingALog => Icon::Wood,
        R::ClearingTheCamp | R::GoingToCare => Icon::Leaf,
        R::RestingAtHome => Icon::Fire,
        R::BringingThingsIn => Icon::Rain,
        R::GatheringLeaves | R::TakingLeavesHome | R::MakingABed | R::CoveringTheHut => Icon::Leaf,
        R::Building(what) | R::GoingHomeToBuild(what) | R::FetchingWoodToBuild(what) => {
            structure_icon(what)
        }
        R::Gathering | R::SeekingWood | R::TakingALogHome | R::CuttingALog | R::SeekingATree => {
            Icon::Wood
        }
        R::SeekingCompany
        | R::WaitingForCompany
        | R::Visiting
        | R::GoingToAskForHelp
        | R::AskingForHelp => Icon::People,
        R::Exploring | R::Searching | R::OutForAWalk | R::WadingAshore => Icon::Walk,
        R::MakingAnAxe | R::GoingHomeToMakeAnAxe | R::Practising | R::GoingHomeToPractise => {
            Icon::Axe
        }
        R::FetchingAStone
        | R::PickingUpAStone
        | R::FetchingAStoneToPractise
        | R::FetchingAStoneForFlakes
        | R::StrikingAFlake => Icon::Stone,
        R::PeelingBark
        | R::PeelingBirch
        | R::PeelingSheets
        | R::TakingBarkHome
        | R::FetchingPolesToImprove(_)
        | R::FetchingPolesToMend(_) => Icon::Wood,
        R::ImprovingAShelter(_)
        | R::GoingHomeToImprove(_)
        | R::MendingAShelter(_)
        | R::GoingHomeToMend(_)
        | R::TakingApartAShelter
        | R::GoingToAnOldShelter => Icon::Hut,
        R::GoingToBuryTheDead
        | R::CarryingTheDead
        | R::DiggingAGrave
        | R::CoveringTheDead
        | R::GoingToAGrave
        | R::StandingAtAGrave => Icon::Grave,
        R::CuttingNettles | R::TwistingCord | R::GoingHomeToTwistCord => Icon::Leaf,
        R::EatingFromTheStore | R::GoingHomeToEatFromTheStore => Icon::Store,
        R::FetchingAChild | R::WaitingToBeCarried | R::Carried => Icon::Baby,
        R::WaitingToSetOff | R::MovingCamp => Icon::TentMoved,
        R::CuttingAPole
        | R::MakingASpear
        | R::GoingHomeToMakeASpear
        | R::ThrowingASpear
        | R::PractisingThrows
        | R::FetchingASpear => Icon::Spear,
        R::CuttingAStave
        | R::MakingABow
        | R::CuttingShafts
        | R::MakingAnArrow
        | R::GoingHomeToMakeABow
        | R::ShootingAnArrow
        | R::PractisingShooting
        | R::FetchingAnArrow => Icon::Bow,
        R::StalkingAHare | R::PickingUpAHare => Icon::Hare,
        R::LookingForDeer
        | R::StalkingDeer
        | R::GoingToWaitForDeer
        | R::WaitingForDeer
        | R::DrivingDeer
        | R::FollowingATrail
        | R::SearchingForATrail
        | R::GoingToACarcass
        | R::CuttingUpADeer
        | R::CarryingMeatHome => Icon::Deer,
        R::NoKnownRoute
        | R::Satiated
        | R::WaitingToSwap
        | R::TooLateToSetOut
        | R::WaitingForRegrowth
        | R::WaitingForAnAxeBeingMade
        | R::GoingHomeToWaitForAnAxe
        | R::WaitingToBuyAnAxe => Icon::Wait,
    }
}

fn age(milli: i32) -> String {
    if milli < 2_000 {
        format!("{} months", milli * 12 / 1_000)
    } else {
        (milli / 1_000).to_string()
    }
}

fn small_news(state: &ValleyState, homes: &[Option<usize>], event: &ValleyEvent) -> Option<Told> {
    let told = |icon, people: &[usize], text| Told {
        icon,
        text,
        camps: camps_of(homes, people),
        forager_id: people.first().copied(),
        at: None,
    };
    Some(match event {
        ValleyEvent::TaskStart(e) => {
            let doing = reason_label(Some(e.task.reason)).to_lowercase();
            told(
                task_icon(e.task.reason),
                &[e.forager_id],
                vec![who(e.forager_id), say(format!(": {doing}"))],
            )
        }
        ValleyEvent::Fed(e) => told(
            Icon::Baby,
            &[e.mother_id, e.forager_id],
            vec![who(e.mother_id), say(" nursed "), who(e.forager_id)],
        ),
        ValleyEvent::Gift(e) => {
            let (icon, amount, what) = match e.good {
                GiftGood::Food => (Icon::Food, format!("{} kcal", e.amount), " of food"),
                GiftGood::Wood => (Icon::Wood, format!("{} kg", e.amount), " of wood"),
            };
            told(
                icon,
                &[e.giver_id, e.receiver_id],
                vec![
                    who(e.giver_id),
                    say(if e.offered { " offered " } else { " gave " }),
                    who(e.receiver_id),
                    say(" "),
                    Part::Name(amount),
                    say(what),
                ],
            )
        }
        ValleyEvent::Refusal(e) => {
            let what = match e.good {
                GiftGood::Food => " food",
                GiftGood::Wood => " wood",
            };
            told(
                Icon::Refused,
                &[e.forager_id, e.asker_id],
                vec![
                    who(e.forager_id),
                    say(" refused "),
                    who(e.asker_id),
                    say(what),
                ],
            )
        }
        ValleyEvent::Plea(e) => {
            let PleaNews::Refused { host_id } = e.news else {
                return None;
            };
            told(
                Icon::Refused,
                &[host_id, e.forager_id],
                vec![
                    who(host_id),
                    say(" refused "),
                    who(e.forager_id),
                    say(" a place to stay"),
                ],
            )
        }
        ValleyEvent::Stored(e) => told(
            Icon::Store,
            &[e.forager_id],
            vec![who(e.forager_id), say(" put food in the store")],
        ),
        ValleyEvent::Built(e) => told(
            structure_icon(e.what),
            &[e.forager_id],
            vec![
                who(e.forager_id),
                say(match e.what {
                    Structure::Spit => " built a cooking spit",
                    Structure::Rack => " built a drying rack",
                    Structure::Floor => " laid a floor for their store",
                    Structure::Crib => " put walls round their store",
                    Structure::Hut => match sleepers_at(state, e.position) {
                        1 => " finished the frame of a shelter for one",
                        2 => " finished the frame of a shelter for two",
                        3 => " finished the frame of a shelter for three",
                        _ => " finished the frame of a shelter for four",
                    },
                    Structure::Tray => " folded a bark tray to carry food in",
                    Structure::Bucket => " folded a bucket of birch bark",
                    Structure::Strap => " knotted a strap to carry sticks with",
                    Structure::Spear => " made a fishing spear",
                    Structure::DiggingStick => " made a digging stick",
                }),
            ],
        ),
        ValleyEvent::Help(e) => told(
            Icon::Hut,
            &[e.helper_id, e.builder_id],
            vec![
                who(e.helper_id),
                say(" is helping "),
                who(e.builder_id),
                say(if e.kcal_per_hour > 0 {
                    " build a shelter in return for food"
                } else {
                    " build a shelter and wants nothing for it"
                }),
            ],
        ),
        ValleyEvent::HelpPaid(e) => told(
            Icon::Swap,
            &[e.helper_id, e.builder_id],
            vec![
                who(e.builder_id),
                say(" gave "),
                who(e.helper_id),
                say(" "),
                Part::Name(format!("{} kcal", e.kcal)),
                say(" of food for help with a shelter"),
            ],
        ),
        ValleyEvent::Fall(e) if !e.abandoned => Told {
            at: state.huts.get(e.hut_id).map(|h| h.position),
            ..told(
                Icon::Hut,
                &[e.builder_id],
                vec![
                    say("The old shelter of "),
                    who(e.builder_id),
                    say(" fell down"),
                ],
            )
        },
        ValleyEvent::Made(e) => told(
            Icon::Axe,
            &[e.forager_id],
            vec![who(e.forager_id), say(" made an axe")],
        ),
        ValleyEvent::Sale(e) => told(
            Icon::Swap,
            &[e.buyer_id, e.seller_id],
            vec![who(e.buyer_id), say(" got an axe from "), who(e.seller_id)],
        ),
        ValleyEvent::Skill(e) if !(e.how == How::Invented && e.first) => {
            let from = match (e.how, e.from) {
                (How::Invented, _) => vec![say(" by themselves")],
                (_, None) => vec![say(" from seeing one")],
                (How::Seen, Some(id)) => vec![say(" from watching "), who(id)],
                (How::Shown, Some(id)) => vec![say(" from "), who(id), say(" by the fire")],
                (_, Some(id)) => vec![say(" from their parent, "), who(id)],
            };
            let mut text = vec![
                who(e.forager_id),
                say(" learned "),
                Part::Name(e.skill.name().to_string()),
            ];
            text.extend(from);
            told(skill_icon(e.skill), &[e.forager_id], text)
        }
        ValleyEvent::Care(e) => {
            let icon = if e.log { Icon::Wood } else { Icon::Leaf };
            let text = vec![who(e.forager_id), say(did_for_camp(e))];
            told(icon, &[e.forager_id], text)
        }
        ValleyEvent::Swam(e) => {
            let mut text = vec![who(e.forager_id), say(" went for a swim")];
            match e.with[..] {
                [] => {}
                [one] => text.extend([say(" with "), who(one)]),
                [a, b] => text.extend([say(" with "), who(a), say(" and "), who(b)]),
                _ => text.push(say(format!(" with {} others", e.with.len()))),
            }
            let minutes = e.minute.0 - e.began.0;
            let water = f64::from(e.water) / 100.0;
            text.push(say(format!(
                ", {minutes} minutes in water of {water:.0} °C"
            )));
            told(Icon::Water, &[e.forager_id], text)
        }
        ValleyEvent::Told(e) => {
            let mut text = vec![who(e.forager_id), say(" told ")];
            match e.listeners[..] {
                [one] => text.push(who(one)),
                [a, b] => text.extend([who(a), say(" and "), who(b)]),
                _ => text.push(say(format!("{} others", e.listeners.len()))),
            }
            text.push(say(" by the fire of "));
            text.extend(told_of(state, &e.tale, e.minute));
            if let Some(from) = e.from {
                text.extend([say(", as heard from "), who(from)]);
            }
            told(Icon::People, &[e.forager_id], text)
        }
        ValleyEvent::Vessel(e) => match e.news {
            VesselNews::Filled { ml, .. } => told(
                Icon::Bucket,
                &[e.forager_id],
                vec![
                    who(e.forager_id),
                    say(" filled a bucket with "),
                    Part::Name(format!("{:.1} litres", ml.0 as f32 * 1e-3)),
                    say(" of water"),
                ],
            ),
            VesselNews::Drank {
                giver: Some(giver), ..
            } => told(
                Icon::Water,
                &[giver, e.forager_id],
                vec![
                    who(giver),
                    say(" gave "),
                    who(e.forager_id),
                    say(" water from the bucket"),
                ],
            ),
            // What someone sets about is told already.
            VesselNews::Drank { .. } => return None,
        },
        ValleyEvent::FellIll(e) => told(
            Icon::Mushroom,
            &[e.forager_id],
            vec![who(e.forager_id), say(" fell ill from bad mushrooms")],
        ),
        ValleyEvent::Trap(e) => {
            let (icon, text) = match e.news {
                TrapNews::Built => (Icon::Trap, " built a trap for hares"),
                TrapNews::SetAgain => (Icon::Trap, " set a trap again"),
                TrapNews::Skinned { killed: true, .. } => {
                    (Icon::Hare, " skinned a hare that a trap had killed")
                }
                TrapNews::Skinned { killed: false, .. } => {
                    (Icon::Hare, " killed and skinned a hare caught in a trap")
                }
            };
            told(icon, &[e.forager_id], vec![who(e.forager_id), say(text)])
        }
        ValleyEvent::Eggs(e) => told(
            Icon::Egg,
            &[e.forager_id],
            vec![
                who(e.forager_id),
                say(&match e.eggs {
                    1 => " took the egg of a duck's nest".to_string(),
                    n => format!(" took {n} eggs from a duck's nest"),
                }),
            ],
        ),
        ValleyEvent::Set(e) => {
            let (kind, text) = match e.news {
                SetNews::Made(kind) => {
                    let made = match kind {
                        SetKind::Basket => " wove a basket trap for fish",
                        SetKind::Net => " knotted a square metre of net",
                        SetKind::Nooses => " tied a row of nooses for ducks",
                    };
                    (kind, made.to_string())
                }
                SetNews::Set(kind) => {
                    let set = match kind {
                        SetKind::Basket => " sank a basket trap in the water",
                        SetKind::Net => " hung a net in the water",
                        SetKind::Nooses => " set nooses for ducks at the shore",
                    };
                    (kind, set.to_string())
                }
                SetNews::Emptied { kind, ducks, .. } if kind == SetKind::Nooses => {
                    let caught = match ducks {
                        0 => " found nothing in their nooses".to_string(),
                        1 => " took a duck out of their nooses".to_string(),
                        n => format!(" took {n} ducks out of their nooses"),
                    };
                    (kind, caught)
                }
                SetNews::Emptied { kind, kcal, .. } => {
                    let what = if kind == SetKind::Net {
                        "net"
                    } else {
                        "basket trap"
                    };
                    let caught = match kcal {
                        0 => format!(" found their {what} empty"),
                        _ => format!(" took {kcal} kcal of fish out of their {what}"),
                    };
                    (kind, caught)
                }
            };
            let line = vec![who(e.forager_id), say(&text)];
            told(set_icon(kind), &[e.forager_id], line)
        }
        ValleyEvent::Better(e) => {
            let text = match e.tier {
                Tier::LeanTo => " finished a shelter",
                Tier::BarkHut => " closed their shelter with bark",
                Tier::PostHouse => " finished a house on posts",
            };
            let line = vec![who(e.forager_id), say(text)];
            told(Icon::Hut, &[e.forager_id], line)
        }
        ValleyEvent::Mended(e) => Told {
            at: state.huts.get(e.hut_id).map(|h| h.position),
            ..told(
                Icon::Hut,
                &[e.forager_id],
                vec![who(e.forager_id), say(" mended their shelter")],
            )
        },
        ValleyEvent::TookApart(e) => {
            let text = match (e.wood.0 > 0, e.bark.0 > 0) {
                (true, true) => " took poles and bark out of an old shelter",
                (false, true) => " took the bark off an old shelter",
                _ => " took poles out of an old shelter",
            };
            Told {
                at: state.huts.get(e.hut_id).map(|h| h.position),
                ..told(
                    Icon::Hut,
                    &[e.forager_id],
                    vec![who(e.forager_id), say(text)],
                )
            }
        }
        ValleyEvent::Hunt(e) => {
            let (icon, text) = match e.news {
                // Told when they find it.
                HuntNews::Killed { .. } => return None,
                HuntNews::MadeASpear => (Icon::Spear, " made a spear".to_string()),
                HuntNews::MadeABow => (Icon::Bow, " made a bow".to_string()),
                HuntNews::MadeAnArrow => (Icon::Arrow, " made an arrow".to_string()),
                HuntNews::BrokeABow => (Icon::Bow, " broke their bow drawing it".to_string()),
                HuntNews::FoundADeer => {
                    (Icon::Deer, " found the deer they had hit, dead".to_string())
                }
                HuntNews::LostTheTrail => {
                    (Icon::Deer, " lost the trail of a wounded deer".to_string())
                }
                HuntNews::CutMeat { kcal } => {
                    (Icon::Deer, format!(" cut {kcal} kcal of meat off a deer"))
                }
            };
            told(icon, &[e.forager_id], vec![who(e.forager_id), say(text)])
        }
        ValleyEvent::Skin(e) => told(
            Icon::Skin,
            &[e.forager_id],
            vec![
                who(e.forager_id),
                say(match e.work {
                    SkinWork::Scraping => " stretched a scraped skin out to dry",
                    SkinWork::Softening => " finished a soft skin to sleep on",
                }),
            ],
        ),
        ValleyEvent::Clothes(e) => {
            let mut words = vec![who(e.forager_id)];
            let mut people = vec![e.forager_id];
            match e.news {
                ClothesNews::Made(making) => words.push(say(match making {
                    Making::CleanHide => " scraped a deer hide clean".to_string(),
                    Making::SoftHide => " rubbed a deer hide soft and smoked it".to_string(),
                    Making::Awl => " ground an awl out of bone".to_string(),
                    Making::Needle => " made a needle out of bone".to_string(),
                    Making::Thread => " rolled thread out of sinew".to_string(),
                    Making::Sew(garment, _) => format!(" made themselves {}", garment.name()),
                })),
                ClothesNews::MadeFor(garment, wearer) => {
                    words.push(say(format!(" made {} for ", garment.name())));
                    words.push(who(wearer));
                    people.push(wearer);
                }
                ClothesNews::WoreOut(garment) => {
                    words.push(say(format!(" wore out {}", garment.name())));
                }
            }
            told(Icon::Skin, &people, words)
        }
        _ => return None,
    })
}

/// Follows people from group to group, so that news read a day at a time still names the group
/// they were in when it happened.
pub fn follow_homes(homes: &mut Vec<Option<usize>>, event: &ValleyEvent) {
    let mut settle = |people: &[usize], group: Option<usize>| {
        for &id in people {
            if homes.len() <= id {
                homes.resize(id + 1, None);
            }
            homes[id] = group;
        }
    };
    match event {
        ValleyEvent::GroupFounded(e) => {
            settle(&e.founder_ids, Some(e.group_id));
            settle(&e.children, Some(e.group_id));
        }
        ValleyEvent::GroupJoined(e) => {
            settle(&[e.forager_id], Some(e.group_id));
            settle(&e.children, Some(e.group_id));
        }
        ValleyEvent::Moved(e) if !e.whole_camp => settle(&e.people, e.to_group),
        ValleyEvent::Plea(PleaEvent {
            forager_id,
            group_id,
            news: PleaNews::TakenIn { at_once: true, .. },
            ..
        }) => settle(&[*forager_id], *group_id),
        ValleyEvent::TookIn(e) => settle(&[e.child], e.group_id),
        ValleyEvent::GroupDissolved(e) => settle(e.survivor_id.as_slice(), None),
        ValleyEvent::Born(e) => settle(&[e.forager_id], e.group_id),
        _ => {}
    }
}

impl Reporter {
    pub fn new(state: &ValleyState) -> Self {
        Self {
            doing: BTreeMap::new(),
            homes: state.foragers.iter().map(|f| f.group_id).collect(),
            news: Vec::new(),
        }
    }

    /// Reads the events of the step that was just taken.
    pub fn read(&mut self, state: &ValleyState, half_cm: f32) {
        let start = self.news.len();
        let world = |p: PointCm| {
            let h = mesh_height(&state.nav.mesh, p.x.0, p.y.0);
            Camera::cm_to_world(p.x.0, h, p.y.0, half_cm).to_array()
        };
        let place = |id: usize| state.foragers.get(id).map(|f| f.position);
        let news = |minute: i64, everyday, told: Told| News {
            minute,
            season: (
                year_of(&state.config, Minute(minute)),
                season_of(&state.config, Minute(minute)),
            ),
            icon: told.icon,
            everyday,
            text: told.text,
            camps: told.camps,
            forager_id: told.forager_id,
            pos: told
                .at
                .or(told.forager_id.filter(|_| !everyday).and_then(place))
                .map(world),
            invented: None,
        };
        let mut small = VecDeque::new();
        let mut now = self.doing.clone();
        for event in &state.last_interval {
            let minute = event_minute(event, state);
            let doing = match event {
                ValleyEvent::TaskStart(e) => Some((e.forager_id, e.task.reason)),
                _ => None,
            };
            // People take up the same task again whenever something stirs them: tell only changes.
            let again = doing.is_some_and(|(id, reason)| now.insert(id, reason) == Some(reason));
            let invented = match event {
                ValleyEvent::Skill(e) if e.how == How::Invented => Some(e.skill),
                _ => None,
            };
            if !again && let Some(told) = small_news(state, &self.homes, event) {
                let mut told = news(minute, true, told);
                told.invented = invented;
                small.push_back((doing, told));
                if small.len() > MINOR_PER_STEP {
                    small.pop_front();
                }
            }
            if let Some(told) = big_news(state, &self.homes, event) {
                let mut told = news(minute, false, told);
                told.invented = invented;
                self.news.push(told);
            }
            follow_homes(&mut self.homes, event);
        }
        for (doing, item) in small {
            // What came between may have been too much to tell.
            let told = doing.is_some_and(|(id, r)| self.doing.insert(id, r) == Some(r));
            if !told {
                self.news.push(item);
            }
        }
        self.news[start..].sort_by_key(|n| n.minute);
    }

    pub fn take(&mut self) -> Vec<News> {
        std::mem::take(&mut self.news)
    }
}

/// Sleepers the shelter at a place covers.
fn sleepers_at(state: &ValleyState, at: PointCm) -> i32 {
    let here = state.huts.iter().filter(|h| h.position == at);
    here.map(|h| h.sleeps).max().unwrap_or(0)
}

fn event_minute(event: &ValleyEvent, state: &ValleyState) -> i64 {
    match event {
        ValleyEvent::GroupFounded(e) => e.minute,
        ValleyEvent::GroupJoined(e) => e.minute,
        ValleyEvent::GroupDissolved(e) => e.minute,
        ValleyEvent::Moved(e) => e.minute,
        ValleyEvent::Paired(e) => e.minute,
        ValleyEvent::Conceived(e) => e.minute,
        ValleyEvent::Born(e) => e.minute,
        ValleyEvent::Death(e) => e.minute,
        ValleyEvent::Harvest(e) => e.minute,
        ValleyEvent::Sky(e) => e.minute,
        ValleyEvent::TaskStart(e) => e.minute,
        ValleyEvent::Fed(e) => e.minute,
        ValleyEvent::Gift(e) => e.minute,
        ValleyEvent::Refusal(e) => e.minute,
        ValleyEvent::Plea(e) => e.minute,
        ValleyEvent::TookIn(e) => e.minute,
        ValleyEvent::Stored(e) => e.minute,
        ValleyEvent::Built(e) => e.minute,
        ValleyEvent::Help(e) => e.minute,
        ValleyEvent::HelpPaid(e) => e.minute,
        ValleyEvent::Fall(e) => e.minute,
        ValleyEvent::Made(e) => e.minute,
        ValleyEvent::Sale(e) => e.minute,
        ValleyEvent::Skill(e) => e.minute,
        ValleyEvent::Told(e) => e.minute,
        ValleyEvent::Swam(e) => e.minute,
        ValleyEvent::Care(e) => e.minute,
        ValleyEvent::Trap(e) => e.minute,
        ValleyEvent::FellIll(e) => e.minute,
        ValleyEvent::Vessel(e) => e.minute,
        ValleyEvent::Skin(e) => e.minute,
        ValleyEvent::Clothes(e) => e.minute,
        ValleyEvent::Better(e) => e.minute,
        ValleyEvent::Mended(e) => e.minute,
        ValleyEvent::TookApart(e) => e.minute,
        ValleyEvent::Buried(e) => e.minute,
        ValleyEvent::Hunt(e) => e.minute,
        ValleyEvent::Eggs(e) => e.minute,
        ValleyEvent::Set(e) => e.minute,
        _ => state.minute,
    }
    .0
}

/// The latest news. Big events are kept apart so that everyday ones never push them out.
#[derive(Debug, Default)]
pub struct Feed {
    big: VecDeque<News>,
    small: VecDeque<News>,
}

impl Feed {
    pub fn add(&mut self, news: Vec<News>) {
        for n in news {
            let list = if n.everyday {
                &mut self.small
            } else {
                &mut self.big
            };
            list.push_front(n);
            list.truncate(KEPT);
        }
    }

    pub fn clear(&mut self) {
        self.big.clear();
        self.small.clear();
    }

    /// Newest first.
    pub fn latest(&self, with_everyday: bool) -> Vec<&News> {
        let mut out: Vec<&News> = self.big.iter().collect();
        if with_everyday {
            out.extend(&self.small);
            out.sort_by_key(|n| std::cmp::Reverse(n.minute));
            out.truncate(KEPT);
        }
        out
    }
}

/// The day of the run, from 1, and the time of day.
pub fn time_label(minute: i64) -> String {
    let m = minute.rem_euclid(MINUTES_PER_DAY);
    let day = minute.div_euclid(MINUTES_PER_DAY) + 1;
    format!("Day {day} · {:02}:{:02}", m / 60, m % 60)
}

impl News {
    pub fn time_label(&self) -> String {
        time_label(self.minute)
    }

    /// The groups to name beside the time: those of the people in it, unless the text names them.
    pub fn camps_untold(&self) -> &[Option<usize>] {
        if self.text.iter().any(|p| matches!(p, Part::Camp(_))) {
            &[]
        } else {
            &self.camps
        }
    }

    pub fn place(&self) -> Option<Vec3> {
        self.pos.map(Vec3::from_array)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::settings::RunSettings;
    use valley_core::engine::{ValleyWorkspace, advance_valley_with_cache, create_valley};
    use valley_core::homes::MovedEvent;
    use valley_core::huts::{HelpEvent, HelpPaidEvent};
    use valley_core::lore::SkillEvent;
    use valley_core::ties::GiftEvent;
    use valley_core::units::Cm;

    fn words(news: &News) -> String {
        news.text
            .iter()
            .map(|part| match part {
                Part::Say(s) | Part::Name(s) => s.clone(),
                Part::Camp(id) => format!("Group {}", id + 1),
            })
            .collect()
    }

    #[test]
    fn big_events_survive_a_flood_of_small_ones_and_match_the_engine() {
        let settings = RunSettings {
            seed: 42,
            days_per_year: 8,
            world_km: 1,
            founders: 12,
            scattered: true,
        };
        let mut state = create_valley(settings.to_valley_config().unwrap()).unwrap();
        state.record_events = true;
        let mut ws = ValleyWorkspace::for_valley(&state);
        let mut reporter = Reporter::new(&state);
        let mut feed = Feed::default();
        let mut groups = 0;
        for hour in 1..=24 * 20 {
            advance_valley_with_cache(&mut state, Minute(hour * 60), &mut ws);
            groups += state
                .last_interval
                .iter()
                .filter(|e| matches!(e, ValleyEvent::GroupFounded(_)))
                .count();
            reporter.read(&state, 50_000.0);
            let homes: Vec<_> = state.foragers.iter().map(|f| f.group_id).collect();
            assert_eq!(reporter.homes, homes, "hour {hour}");
            feed.add(reporter.take());
        }
        let told = |part: &str| {
            let big = feed.latest(false);
            big.iter().filter(|n| words(n).contains(part)).count()
        };
        assert!(groups > 0);
        assert_eq!(told("set up camp"), groups);
        assert_eq!(
            told(" died at "),
            state.foragers.iter().filter(|p| !p.alive).count()
        );
        assert_eq!(feed.small.len(), KEPT);
        let doing: Vec<&News> = feed
            .small
            .iter()
            .filter(|n| words(n).contains(": "))
            .collect();
        for (i, n) in doing.iter().enumerate() {
            let before = doing[i + 1..].iter().find(|o| o.forager_id == n.forager_id);
            assert!(before.is_none_or(|o| o.text != n.text), "{n:?}");
        }
        assert!(feed.latest(false).iter().all(|n| !n.everyday));
        assert!(feed.latest(true).len() <= KEPT);
        let minutes: Vec<i64> = feed.latest(true).iter().map(|n| n.minute).collect();
        assert!(minutes.is_sorted_by(|a, b| a >= b));
    }

    fn four_people() -> ValleyState {
        let settings = RunSettings {
            seed: 42,
            days_per_year: 8,
            world_km: 1,
            founders: 4,
            scattered: true,
        };
        create_valley(settings.to_valley_config().unwrap()).unwrap()
    }

    #[test]
    fn a_move_shows_the_groups_it_was_between() {
        let state = four_people();
        let told = |from_group, to_group, whole_camp, joins| {
            let event = ValleyEvent::Moved(MovedEvent {
                minute: Minute(0),
                proposer: 0,
                from_group,
                to_group,
                flag: PointCm { x: Cm(0), y: Cm(0) },
                people: vec![0, 1],
                whole_camp,
                joins,
            });
            let told = big_news(&state, &[None; 4], &event).unwrap();
            (told.icon, told.camps)
        };
        let (a, b) = (Some(1), Some(2));
        assert_eq!(told(a, a, true, false), (Icon::TentMoved, vec![a]));
        assert_eq!(told(a, b, false, true), (Icon::Join, vec![a, b]));
        assert_eq!(told(a, b, false, false), (Icon::Split, vec![a, b]));
        assert_eq!(told(a, None, false, false), (Icon::Leave, vec![a, None]));
        assert_eq!(told(None, b, false, true), (Icon::Join, vec![b]));
        assert_eq!(told(None, b, false, false), (Icon::Tent, vec![b]));
        assert_eq!(
            told(None, None, false, false),
            (Icon::TentMoved, vec![None])
        );
    }

    #[test]
    fn asking_for_help_is_told_and_a_refusal_is_everyday_news() {
        let state = four_people();
        let homes = [None, Some(4)];
        let plea = |news| {
            ValleyEvent::Plea(PleaEvent {
                minute: Minute(0),
                forager_id: 0,
                group_id: Some(4),
                news,
            })
        };
        let big = |news| big_news(&state, &homes, &plea(news)).map(|t| (t.icon, t.camps));
        let taken_in = PleaNews::TakenIn {
            host_id: 1,
            at_once: true,
        };
        assert_eq!(big(PleaNews::SetOut), Some((Icon::Walk, vec![Some(4)])));
        assert_eq!(big(taken_in), Some((Icon::Join, vec![Some(4)])));
        let refused = PleaNews::Refused { host_id: 1 };
        assert_eq!(big(refused), None);
        let small = small_news(&state, &homes, &plea(refused)).unwrap();
        assert_eq!(
            (small.icon, small.camps),
            (Icon::Refused, vec![Some(4), None])
        );

        let mut homes = homes.to_vec();
        follow_homes(&mut homes, &plea(taken_in));
        assert_eq!(homes[0], Some(4));
    }

    #[test]
    fn everyday_news_shows_the_groups_of_the_people_in_it() {
        let state = four_people();
        let homes = [Some(4), Some(4), Some(7), None];
        let gift = |giver_id, receiver_id, good| {
            let event = ValleyEvent::Gift(GiftEvent {
                minute: Minute(0),
                giver_id,
                receiver_id,
                good,
                amount: 3,
                giver_credit: 0,
                receiver_credit: 0,
                kin_per_mille: 0,
                offered: false,
            });
            let told = small_news(&state, &homes, &event).unwrap();
            (told.icon, told.camps)
        };
        assert_eq!(gift(0, 1, GiftGood::Food), (Icon::Food, vec![Some(4)]));
        assert_eq!(
            gift(2, 0, GiftGood::Wood),
            (Icon::Wood, vec![Some(7), Some(4)])
        );
        assert_eq!(gift(3, 0, GiftGood::Food).1, vec![None, Some(4)]);
    }

    #[test]
    fn the_first_to_find_a_skill_is_big_news_and_who_learns_it_is_not() {
        let event = |how, from, first| {
            ValleyEvent::Skill(SkillEvent {
                minute: Minute(0),
                forager_id: 0,
                skill: Skill::Cord,
                how,
                from,
                first,
            })
        };
        let homes = [Some(4), Some(7)];
        let found = event(How::Invented, None, true);
        let state = create_valley(RunSettings::default().to_valley_config().unwrap()).unwrap();
        assert!(
            big_news(&state, &homes, &found).is_some()
                && small_news(&state, &homes, &found).is_none()
        );
        for (how, from) in [
            (How::Invented, None),
            (How::Seen, Some(1)),
            (How::Shown, Some(1)),
            (How::Parent, Some(1)),
        ] {
            let learned = event(how, from, false);
            assert!(big_news(&state, &homes, &learned).is_none(), "{how:?}");
            let told = small_news(&state, &homes, &learned).unwrap();
            assert_eq!(told.icon, Icon::Cord);
        }
    }

    #[test]
    fn news_of_help_with_a_shelter_says_what_it_costs() {
        let state = four_people();
        let words = |event: ValleyEvent| {
            let told = small_news(&state, &[None; 4], &event).unwrap();
            let part = |p: &Part| match p {
                Part::Say(s) | Part::Name(s) => s.clone(),
                Part::Camp(id) => id.to_string(),
            };
            told.text.iter().map(part).collect::<String>()
        };
        let help = |kcal_per_hour| {
            words(ValleyEvent::Help(HelpEvent {
                minute: Minute(0),
                helper_id: 1,
                builder_id: 2,
                hut_id: 0,
                kcal_per_hour,
            }))
        };
        assert!(help(0).ends_with("build a shelter and wants nothing for it"));
        assert!(help(300).ends_with("build a shelter in return for food"));
        let paid = words(ValleyEvent::HelpPaid(HelpPaidEvent {
            minute: Minute(0),
            helper_id: 1,
            builder_id: 2,
            kcal: 250,
            minutes: 50,
        }));
        assert!(paid.ends_with("250 kcal of food for help with a shelter"));
    }

    #[test]
    fn each_cause_of_death_has_its_own_icon() {
        let icons = BTreeSet::from([
            death_icon(DeathCause::Starvation),
            death_icon(DeathCause::Dehydration),
            death_icon(DeathCause::StarvationAndDehydration),
            death_icon(DeathCause::Illness),
            death_icon(DeathCause::Cold),
        ]);
        assert_eq!(icons.len(), 5);
    }
}
