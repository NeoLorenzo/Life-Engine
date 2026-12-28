//! What there is to say of the living: people, hares and deer, whole camps, and what is found in
//! the wild.

use glam::Vec2;
use valley_core::carcass::Carcass;
use valley_core::deer::{self, Species};
use valley_core::hares;
use valley_core::units::Minute;

use crate::inspect::{Facts, Found, Scene, capital, count, kilos};
use crate::plants::{PlantKind, PlantState};
use crate::snapshot::{age_label, task_label};

fn sex(female: bool) -> String {
    if female { "female" } else { "male" }.to_string()
}

/// An age in thousandths of a year, in months for the young.
fn age(milli: i32) -> String {
    if milli >= 1_000 {
        count(milli as usize / 1_000, "year", "years")
    } else {
        match milli.max(0) as usize * 12 / 1_000 {
            0 => "newborn".to_string(),
            months => count(months, "month", "months"),
        }
    }
}

/// "Red deer" and what the sexes and the young of it are called.
fn deer_name(species: Species, female: bool, calf: bool) -> &'static str {
    match (species, calf, female) {
        (Species::Red, true, _) => "Red deer calf",
        (Species::Red, _, true) => "Red deer hind",
        (Species::Red, _, false) => "Red deer stag",
        (Species::Roe, true, _) => "Roe deer fawn",
        (Species::Roe, _, true) => "Roe deer doe",
        (Species::Roe, _, false) => "Roe deer buck",
    }
}

fn deer_doing(doing: deer::Doing) -> &'static str {
    match doing {
        deer::Doing::Feeding => "feeding",
        deer::Doing::Walking => "walking",
        deer::Doing::Standing => "standing",
        deer::Doing::Watching => "watching somebody",
        deer::Doing::Lying => "lying down",
        deer::Doing::Chewing => "lying and chewing the cud",
        deer::Doing::Drinking => "drinking",
        deer::Doing::Trotting => "trotting",
        deer::Doing::Running => "running",
        deer::Doing::Dead => "dead",
    }
}

fn hare_doing(doing: hares::Doing) -> &'static str {
    match doing {
        hares::Doing::Resting => "resting",
        hares::Doing::Feeding => "feeding",
        hares::Doing::Hopping => "hopping along",
        hares::Doing::Running => "running",
        hares::Doing::Caught => "caught in a trap",
    }
}

impl Scene<'_> {
    pub fn carcass(&self, deer: u32) -> Option<&crate::hunt::Cut> {
        let mut all = self.snap.hunt.carcasses.iter();
        all.find(|c| c.carcass.deer == deer)
    }

    /// What there is to say of somebody, or nothing when they are gone or are no living thing.
    pub fn living(&self, who: Found) -> Option<Facts> {
        let config = &self.world.config;
        let second = self.second.floor() as i64;
        let minute = Minute(second.div_euclid(60));
        let milli = |birth: Minute| {
            let year = i64::from(config.days_per_year) * 1_440;
            ((minute.0 - birth.0) * 1_000 / year) as i32
        };
        let mut lines: Vec<(String, String)> = Vec::new();
        let mut line = |what: &str, much: String| lines.push((what.to_string(), much));
        let (title, short) = match who {
            Found::Person(id) => {
                let p = self.snap.persons.iter().find(|p| p.id == id)?;
                let kind = age_label(p.sex, (p.age_years * 1_000.0) as i32);
                let now = task_label(p.task).to_lowercase();
                line("Who", kind.to_string());
                line("Age", format!("{:.0} years", p.age_years.floor()));
                line("Now", now.clone());
                let years = p.age_years.floor();
                let short = format!("{}, {years:.0}, {now}", kind.to_lowercase());
                (format!("Forager {}", id + 1), short)
            }
            Found::Hare(id) => {
                let hare = self.snap.hares.get(id)?;
                let now = hare_doing(self.snap.hares.pose(config, hare, second).doing);
                let grown = hare.is_grown(config, minute);
                line("Sex", sex(hare.female));
                line("Age", age(milli(hare.birth)));
                line("Weight", kilos(hare.grams(config, minute) as f32 / 1_000.0));
                line("Now", now.to_string());
                let title = if grown { "Hare" } else { "Young hare" };
                (title.to_string(), now.to_string())
            }
            Found::Deer(id) => {
                let deer = self.snap.deer.get(id)?;
                let now = deer_doing(self.snap.deer.pose(deer, second).doing);
                let old = age(milli(deer.birth));
                line("Sex", sex(deer.female));
                line("Age", old.clone());
                line("Now", now.to_string());
                let group = self.snap.deer.herd_of(id).map_or(1, |h| h.members.len());
                let group = if group > 1 {
                    format!("{group} together")
                } else {
                    "on its own".to_string()
                };
                line("Group", group);
                if deer.wound.is_some() {
                    line("Wounded", "somebody hit it".to_string());
                }
                let calf = deer.is_calf(config, minute);
                let title = deer_name(deer.species, deer.female, calf);
                (title.to_string(), format!("{old}, {now}"))
            }
            Found::Carcass(id) => {
                let cut = self.carcass(id)?;
                let Carcass {
                    species,
                    female,
                    died,
                    ..
                } = cut.carcass;
                let name = deer_name(species, female, milli(cut.carcass.birth) < 1_000);
                let hours = (minute.0 - died.0).max(0) as usize / 60;
                let ago = match hours {
                    0 => "less than an hour ago".to_string(),
                    1..48 => format!("{} ago", count(hours, "hour", "hours")),
                    _ => format!("{} days ago", hours / 24),
                };
                line("Killed", ago.clone());
                line("Meat left", format!("{:.0}%", cut.left * 100.0));
                let hide = if cut.hide { "still on it" } else { "taken off" };
                line("Hide", hide.to_string());
                let hunters: Vec<_> = (cut.carcass.by.iter())
                    .map(|id| (id + 1).to_string())
                    .collect();
                if !hunters.is_empty() {
                    line("Hunted by foragers", hunters.join(", "));
                }
                (
                    format!("Carcass of a {}", lower(name)),
                    format!("killed {ago}"),
                )
            }
            Found::Camp(id) => {
                let group = self.snap.groups.iter().find(|g| g.id == id)?;
                let people = count(group.living_members, "person", "people");
                line("People", group.living_members.to_string());
                let fire = if group.fire_lit { "burning" } else { "out" };
                line("Fire", fire.to_string());
                line("Wood by the fire", kilos(group.fire_wood_kg.max(0) as f32));
                let at = Vec2::new(group.flag_pos[0], group.flag_pos[2]);
                if let Some(ground) = self.snap.grounds.iter().find(|g| g.at == at) {
                    line("Logs to sit on", ground.logs.len().to_string());
                    line("Ground cleared", format!("{:.0}%", ground.bare * 100.0));
                    line("Rubbish lying about", kilos(ground.rubbish_kg));
                    line("Rubbish heap", kilos(ground.heap_kg));
                }
                (format!("Camp of group {}", id + 1), people)
            }
            Found::Plant(i) => {
                let plant = self.world.plants.get(i)?;
                let state = self.works.plants.get(&i).copied().unwrap_or(plant.state);
                let PlantState::Stock(left) = state else {
                    return None;
                };
                let (title, what) = match plant.kind {
                    PlantKind::Hazel => ("Hazel", "nuts"),
                    PlantKind::Berry => ("Berry bush", "berries"),
                    PlantKind::Stone => ("Stone", "stone"),
                    PlantKind::Burdock => ("Burdock", "roots"),
                    PlantKind::Reedmace => ("Reedmace", "roots"),
                    PlantKind::Acorns => ("Ground under an oak", "acorns"),
                    PlantKind::Mushrooms => ("Mushrooms", "mushrooms"),
                    PlantKind::Bracken => ("Bracken", "fronds"),
                    PlantKind::Tree | PlantKind::WoodPile => return None,
                };
                let short = if left == 0 {
                    format!("no {what} now")
                } else {
                    format!("{left}% of its {what} left")
                };
                line(&capital(what), short.clone());
                (title.to_string(), short)
            }
            _ => return None,
        };
        Some(Facts {
            title,
            short,
            lines,
        })
    }
}

fn lower(what: &str) -> String {
    let (first, rest) = what.split_at(1);
    first.to_lowercase() + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_are_told_in_years_and_those_of_the_young_in_months() {
        assert_eq!(age(3_400), "3 years");
        assert_eq!(age(1_000), "1 year");
        assert_eq!(age(700), "8 months");
        assert_eq!(age(90), "1 month");
        assert_eq!(age(10), "newborn");
        assert_eq!(age(-5), "newborn");
    }
}
