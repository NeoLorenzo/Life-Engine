//! Every group of the valley at a glance, and the one that was chosen: who is in it, what each of
//! them does now, and where they are.

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, Ui, Vec2,
};
use valley_core::engine::{Forager, ValleyState};
use valley_core::growth::{age_milli, age_years};
use valley_core::household::day_need_kcal;
use valley_core::huts::hut_over;
use valley_core::mushrooms::is_ill;
use valley_core::nature::Sex;
use valley_core::stores::store_kcal;
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::units::MINUTES_PER_DAY;

use crate::following::Say;
use crate::inspect::count;
use crate::snapshot::{age_label, reason_label, task_label};
use crate::story::Stories;
use crate::ui::{
    ACCENT_MOSS, ACCENT_RUST, CARD_INNER, INK_MAIN, INK_MUTED, camp_name, group_colour,
};

/// A group by its number, or those who live in none.
pub type Camp = Option<usize>;

/// In windows narrower than this the panels on the two sides leave too little of the valley, so
/// only one of them is open.
pub const BOTH_FROM_W: f32 = 1_200.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub id: usize,
    pub sex: Sex,
    pub age_milli: i32,
    pub task: Option<TaskKind>,
    pub reason: Option<ActionReason>,
    pub hungry: bool,
    pub ill: bool,
    pub cold: bool,
}

/// A group as it is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupTold {
    pub camp: Camp,
    pub members: Vec<Member>,
    /// Days since it was founded.
    pub days: Option<i64>,
    /// Food in their stores at home, in tenths of a day of what all of them eat.
    pub food_tenths: i64,
    /// People there is room for in their shelters.
    pub places: usize,
    /// Members who have a place in one.
    pub roofed: usize,
    /// Whom most of them followed when they moved.
    pub listened: Option<(usize, Say)>,
}

impl Member {
    fn of(state: &ValleyState, p: &Forager) -> Self {
        Self {
            id: p.id,
            sex: p.nature.sex,
            age_milli: age_milli(&state.config, p.birth_minute, state.minute),
            task: p.task.as_ref().map(|t| t.kind),
            reason: p.task.as_ref().map(|t| t.reason),
            // What drives them to work longer and to ask others for food.
            hungry: p.hunger_per_mille(&state.config) > 0,
            ill: is_ill(p, state.minute),
            // Not only shivering: their body has cooled.
            cold: p.owes_heat() > 0,
        }
    }

    fn child(&self) -> bool {
        age_years(self.age_milli) < 15
    }

    fn troubles(&self) -> Vec<&'static str> {
        let all = [
            (self.hungry, "hungry"),
            (self.ill, "ill"),
            (self.cold, "cold"),
        ];
        all.into_iter().filter(|t| t.0).map(|t| t.1).collect()
    }

    /// What they are doing, and for a way they go or a wait, what for.
    fn doing(&self) -> String {
        let task = task_label(self.task);
        match self.task {
            Some(TaskKind::Walk | TaskKind::Rest | TaskKind::Wait) => {
                format!("{task}: {}", reason_label(self.reason).to_lowercase())
            }
            _ => task.to_string(),
        }
    }
}

impl GroupTold {
    fn children(&self) -> usize {
        self.members.iter().filter(|m| m.child()).count()
    }

    fn troubled(&self) -> usize {
        let all = self.members.iter();
        all.filter(|m| !m.troubles().is_empty()).count()
    }

    fn how(&self) -> String {
        let of = |is: fn(&Member) -> bool, what: &str| {
            let n = self.members.iter().filter(|m| is(m)).count();
            (n > 0).then(|| format!("{n} {what}"))
        };
        let all = [
            of(|m| m.hungry, "hungry"),
            of(|m| m.ill, "ill"),
            of(|m| m.cold, "cold"),
        ];
        let all: Vec<String> = all.into_iter().flatten().collect();
        if all.is_empty() {
            "Nobody hungry, ill or cold".to_string()
        } else {
            all.join(", ")
        }
    }
}

/// Every group that somebody lives in, and last those who live in none.
pub fn tell(state: &ValleyState, stories: &Stories) -> Vec<GroupTold> {
    let camps = state.groups.iter().filter(|g| g.dissolved_minute.is_none());
    let camps = camps.map(|g| Some(g.id)).chain([None]);
    camps
        .map(|camp| tell_one(state, stories, camp))
        .filter(|told| !told.members.is_empty())
        .collect()
}

fn tell_one(state: &ValleyState, stories: &Stories, camp: Camp) -> GroupTold {
    let people = state.foragers.iter();
    let here: Vec<&Forager> = people.filter(|p| p.alive && p.group_id == camp).collect();
    // Each household once, by whoever keeps its food.
    let mut homes: Vec<usize> = here.iter().map(|p| p.household).collect();
    homes.sort_unstable();
    homes.dedup();
    let food: i64 = (homes.iter())
        .map(|&h| store_kcal(&state.foragers[h].store))
        .sum();
    let eaten: i64 = homes.iter().map(|&h| day_need_kcal(state, h)).sum();
    let huts = state.huts.iter().filter(|h| {
        h.abandoned_minute.is_none() && h.sleeps > 0 && here.iter().any(|p| p.hearth == h.hearth)
    });
    let followed = here.iter().filter_map(|p| {
        let say = stories.say(state, p.id)?;
        say.title.map(|_| (p.id, say))
    });
    GroupTold {
        camp,
        members: here.iter().map(|p| Member::of(state, p)).collect(),
        days: camp.map(|id| (state.minute.0 - state.groups[id].founded_minute.0) / MINUTES_PER_DAY),
        food_tenths: food * 10 / eaten.max(1),
        places: huts.map(|h| h.sleeps.max(0) as usize).sum(),
        roofed: (here.iter())
            .filter(|p| hut_over(state, p.id).is_some())
            .count(),
        listened: camp.and_then(|_| followed.max_by_key(|(_, say)| say.households)),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum By {
    #[default]
    Size,
    Food,
    Trouble,
    Age,
}

const ORDERS: [(By, &str, &str); 4] = [
    (By::Size, "Size", "The largest first"),
    (By::Food, "Food", "Those with the least food first"),
    (
        By::Trouble,
        "Trouble",
        "Those with the most people hungry, ill or cold first",
    ),
    (By::Age, "Age", "The oldest first"),
];

/// What a click in the panel asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Go {
    /// Choose this one and go to its camp.
    Camp(Camp),
    Person(usize),
}

#[derive(Debug, Default)]
pub struct GroupsView {
    pub open: bool,
    by: By,
    chosen: Option<Camp>,
    told: Vec<GroupTold>,
    /// It was just chosen, so its line has to be in sight.
    show: bool,
}

impl GroupsView {
    pub fn new(open: bool) -> Self {
        Self {
            open,
            ..Self::default()
        }
    }

    /// The group whose people are marked.
    pub fn chosen(&self) -> Option<Camp> {
        self.chosen.filter(|_| self.open)
    }

    pub fn choose(&mut self, camp: Option<Camp>) {
        self.chosen = camp;
        self.show = camp.is_some();
    }

    /// Another run has begun.
    pub fn forget(&mut self) {
        self.chosen = None;
        self.told.clear();
    }

    pub fn receive(&mut self, mut told: Vec<GroupTold>) {
        // A group that broke up cannot stay chosen.
        self.chosen = self.chosen.filter(|c| told.iter().any(|t| t.camp == *c));
        sort(&mut told, self.by);
        self.told = told;
    }

    pub fn show(&mut self, ui: &mut Ui, followed: Option<usize>, days_per_year: i32) -> Option<Go> {
        ui.horizontal(|ui| {
            ui.label(RichText::new("First by").color(INK_MUTED).small());
            for (by, name, why) in ORDERS {
                let picked = ui.selectable_label(self.by == by, name).on_hover_text(why);
                if picked.clicked() {
                    self.by = by;
                    sort(&mut self.told, by);
                }
            }
        });
        if let Some(camp) = self.chosen {
            let words = match camp {
                Some(_) => format!("Stop marking {} (Esc)", camp_name(camp)),
                None => "Stop marking them (Esc)".to_string(),
            };
            let wide = Vec2::new(ui.available_width(), 22.0);
            if ui.add(egui::Button::new(words).min_size(wide)).clicked() {
                self.chosen = None;
            }
        }
        ui.add_space(2.0);
        let mut go = None;
        let show = std::mem::take(&mut self.show);
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                if self.told.is_empty() {
                    ui.label(RichText::new("Nobody lives here.").color(INK_MUTED));
                }
                for told in &self.told {
                    let chosen = self.chosen == Some(told.camp);
                    let line = group_row(ui, told, chosen, days_per_year);
                    if line.clicked() {
                        go = Some(Go::Camp(told.camp));
                    }
                    if chosen {
                        if show {
                            line.scroll_to_me(Some(egui::Align::Min));
                        }
                        for m in &told.members {
                            if member_row(ui, m, followed == Some(m.id)).clicked() {
                                go = Some(Go::Person(m.id));
                            }
                        }
                        ui.add_space(6.0);
                    }
                }
            });
        go
    }
}

/// Those without a group are no group, so they always come last.
fn sort(told: &mut [GroupTold], by: By) {
    told.sort_by_key(|t| {
        let first = match by {
            By::Size => -(t.members.len() as i64),
            By::Food => t.food_tenths,
            By::Trouble => -(t.troubled() as i64),
            By::Age => -t.days.unwrap_or(0),
        };
        (t.camp.is_none(), first, t.camp)
    });
}

/// "12 days" or "2 years, 5 days".
fn long(days: i64, days_per_year: i32) -> String {
    let year = i64::from(days_per_year.max(1));
    let day = |n: i64| count(n as usize, "day", "days");
    match (days / year, days % year) {
        (0, d) => day(d),
        (y, 0) => count(y as usize, "year", "years"),
        (y, d) => format!("{}, {}", count(y as usize, "year", "years"), day(d)),
    }
}

fn words(parts: &[(String, Color32)], size: f32, wide: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wide;
    for (text, colour) in parts {
        let format = TextFormat::simple(FontId::proportional(size), *colour);
        job.append(text, 0.0, format);
    }
    job
}

/// Lines of words one under another beside a bar, all of which can be clicked. Something small can
/// stand at the right end of the first.
fn block(
    ui: &mut Ui,
    bar: Option<Color32>,
    lit: bool,
    lines: Vec<LayoutJob>,
    right: (String, Color32),
) -> egui::Response {
    const LEFT: f32 = 12.0;
    const PAD: f32 = 4.0;
    let painter = ui.painter().clone();
    let lines: Vec<_> = lines.into_iter().map(|l| painter.layout_job(l)).collect();
    let high = lines.iter().map(|l| l.size().y).sum::<f32>() + 2.0 * PAD;
    let size = Vec2::new(ui.available_width(), high);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    if lit || response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(3), CARD_INNER);
    }
    if let Some(colour) = bar {
        let bar = Rect::from_min_size(rect.min, Vec2::new(4.0, high));
        painter.rect_filled(bar, CornerRadius::ZERO, colour);
    }
    let mut at = rect.min + Vec2::new(LEFT, PAD);
    let first = lines.first().map_or(0.0, |l| l.size().y);
    painter.text(
        Pos2::new(rect.right() - 6.0, at.y + first * 0.5),
        Align2::RIGHT_CENTER,
        right.0,
        FontId::proportional(12.0),
        right.1,
    );
    for line in lines {
        let high = line.size().y;
        painter.galley(at, line, INK_MAIN);
        at.y += high;
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn group_row(ui: &mut Ui, t: &GroupTold, chosen: bool, days_per_year: i32) -> egui::Response {
    let wide = ui.available_width() - 20.0;
    let (all, children) = (t.members.len(), t.children());
    let muted = |text: String| words(&[(text, INK_MUTED)], 11.5, wide);
    let mut who = count(all - children, "grown-up", "grown-ups");
    if children > 0 {
        who += &format!(", {}", count(children, "child", "children"));
    }
    if let Some(days) = t.days {
        who += &format!(" · camp for {}", long(days, days_per_year));
    }
    let food = format!(
        "Food for {}.{} days",
        t.food_tenths / 10,
        t.food_tenths % 10
    );
    let mut roofs = count(t.places, "shelter place", "shelter places");
    if t.roofed < all {
        roofs += &format!(", {} without", all - t.roofed);
    }
    let name = t.camp.map_or(INK_MUTED, |_| group_colour(t.camp));
    let mut lines = vec![
        words(&[(camp_name(t.camp), name)], 14.0, wide),
        muted(who),
        muted(format!("{food} · {roofs}")),
    ];
    if t.camp.is_some() {
        lines.push(match &t.listened {
            Some((id, say)) => words(
                &[
                    (format!("{}: ", say.title()), INK_MUTED),
                    (format!("Forager {}", id + 1), INK_MAIN),
                ],
                11.5,
                wide,
            ),
            None => muted("Nobody is listened to more than others".to_string()),
        });
    }
    let how = if t.troubled() > 0 {
        ACCENT_RUST
    } else {
        ACCENT_MOSS
    };
    lines.push(words(&[(t.how(), how)], 11.5, wide));
    let people = count(all, "person", "people");
    let row = block(
        ui,
        Some(group_colour(t.camp)),
        chosen,
        lines,
        (people, INK_MAIN),
    );
    row.on_hover_ui(|ui| {
        ui.label("Food: what is stored at home, by what they eat in a day.");
        ui.label("Hungry: less than 60% of their full body reserves left. Cold: their body has cooled below its normal warmth.");
        if let Some((_, say)) = &t.listened {
            ui.label(say.told());
        }
        ui.label(if t.camp.is_some() {
            "Click to go to the camp and mark its people."
        } else {
            "Click to mark them."
        });
    })
}

fn member_row(ui: &mut Ui, m: &Member, followed: bool) -> egui::Response {
    let wide = ui.available_width() - 20.0;
    let name = format!("Forager {}", m.id + 1);
    let years = age_years(m.age_milli);
    let who = format!(
        "  {}, {years}",
        age_label(m.sex, m.age_milli).to_lowercase()
    );
    let lines = vec![
        words(&[(name, INK_MAIN), (who, INK_MUTED)], 12.5, wide),
        words(&[(m.doing(), INK_MUTED)], 11.5, wide),
    ];
    let bar = followed.then_some(Color32::from_rgb(255, 214, 92));
    let trouble = (m.troubles().join(", "), ACCENT_RUST);
    block(ui, bar, followed, lines, trouble).on_hover_text("Click to follow them")
}

/// Names over heads, each moved up until it covers no other and tied to its head by a line. The
/// heads nearest to the eye come first, and so get the lowest places.
pub fn names(painter: &Painter, mut heads: Vec<(Pos2, usize)>, colour: Color32) {
    let font = FontId::proportional(11.0);
    let seen = painter.clip_rect();
    heads.retain(|(at, _)| seen.contains(*at));
    heads.sort_by(|a, b| b.0.y.total_cmp(&a.0.y));
    let mut taken: Vec<Rect> = Vec::new();
    for (head, id) in heads {
        let name = painter.layout_no_wrap((id + 1).to_string(), font.clone(), INK_MAIN);
        let back = free_place(head, name.size() + Vec2::new(10.0, 2.0), &taken);
        taken.push(back);
        painter.line_segment([back.center_bottom(), head], Stroke::new(1.0, colour));
        painter.rect_filled(back, CornerRadius::same(3), Color32::from_black_alpha(190));
        painter.rect_stroke(
            back,
            CornerRadius::same(3),
            Stroke::new(1.0, colour),
            egui::StrokeKind::Inside,
        );
        painter.galley(back.min + Vec2::new(5.0, 1.0), name, INK_MAIN);
    }
}

/// The lowest place above `head` for something of this size where nothing is yet.
fn free_place(head: Pos2, size: Vec2, taken: &[Rect]) -> Rect {
    let mut foot = head.y - 5.0;
    loop {
        let min = Pos2::new(head.x - size.x * 0.5, foot - size.y);
        let place = Rect::from_min_size(min, size);
        match taken.iter().find(|t| t.shrink(0.5).intersects(place)) {
            Some(other) => foot = other.top() - 1.0,
            None => return place,
        }
    }
}

pub const PANEL: &str = "groups-panel";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::story::tests::{live, valley};
    use valley_core::units::{Kcal, Minute};

    #[test]
    fn everybody_alive_is_in_one_group_or_none_and_every_group_is_told_truly() {
        let (mut state, mut stories) = valley(90, 2, 16);
        live(&mut state, &mut stories, 6, 60, |_| {});
        let told = tell(&state, &stories);
        let mut all: Vec<usize> = (told.iter())
            .flat_map(|t| t.members.iter().map(|m| m.id))
            .collect();
        all.sort_unstable();
        let alive = state.foragers.iter().filter(|p| p.alive).map(|p| p.id);
        assert_eq!(all, alive.collect::<Vec<_>>());
        assert!(
            told.iter().any(|t| t.camp.is_some()),
            "no group in six days"
        );
        for t in &told {
            for m in &t.members {
                let p = &state.foragers[m.id];
                assert_eq!(p.group_id, t.camp);
                assert_eq!(m.task, p.task.as_ref().map(|t| t.kind));
            }
            assert!(t.roofed <= t.members.len());
            if let Some(id) = t.camp {
                let since = state.minute.0 - state.groups[id].founded_minute.0;
                assert_eq!(t.days, Some(since / 1_440));
            }
        }
    }

    #[test]
    fn who_is_hungry_ill_or_cold_shows() {
        let (mut state, stories) = valley(90, 2, 3);
        let full = state.foragers[0].nature.reserve_max_kcal;
        for p in &mut state.foragers {
            p.energy_kcal = full;
            p.nature.reserve_max_kcal = full;
            p.ill_until = None;
            p.heat = Default::default();
        }
        state.foragers[0].energy_kcal = Kcal(full.0 / 2);
        state.foragers[1].ill_until = Some(Minute(state.minute.0 + 60));
        let told = tell(&state, &stories);
        let how: Vec<_> = (told.iter())
            .flat_map(|t| &t.members)
            .map(|m| (m.id, m.troubles().join(", ")))
            .collect();
        let of = |id: usize| how.iter().find(|h| h.0 == id).unwrap().1.clone();
        assert_eq!([of(0), of(1), of(2)], ["hungry", "ill", ""]);
    }

    fn group(camp: Camp, people: usize, food_tenths: i64, days: i64) -> GroupTold {
        let member = |id: usize| Member {
            id,
            sex: Sex::Female,
            age_milli: 30_000,
            task: None,
            reason: None,
            hungry: false,
            ill: false,
            cold: false,
        };
        GroupTold {
            camp,
            members: (0..people).map(member).collect(),
            days: Some(days),
            food_tenths,
            places: 0,
            roofed: 0,
            listened: None,
        }
    }

    #[test]
    fn the_largest_comes_first_and_those_without_a_group_last() {
        let mut all = vec![
            group(None, 9, 0, 0),
            group(Some(0), 2, 50, 9),
            group(Some(1), 5, 10, 3),
            group(Some(2), 5, 90, 20),
        ];
        let order = |all: &[GroupTold]| all.iter().map(|t| t.camp).collect::<Vec<_>>();
        sort(&mut all, By::default());
        assert_eq!(order(&all), [Some(1), Some(2), Some(0), None]);
        sort(&mut all, By::Food);
        assert_eq!(order(&all), [Some(1), Some(0), Some(2), None]);
        sort(&mut all, By::Age);
        assert_eq!(order(&all), [Some(2), Some(0), Some(1), None]);
    }

    #[test]
    fn a_group_that_broke_up_is_no_longer_chosen() {
        let mut view = GroupsView {
            open: true,
            ..Default::default()
        };
        view.receive(vec![group(Some(3), 2, 0, 0), group(None, 1, 0, 0)]);
        view.choose(Some(Some(3)));
        view.receive(vec![group(Some(3), 1, 0, 1)]);
        assert_eq!(view.chosen(), Some(Some(3)));
        view.receive(vec![group(None, 3, 0, 0)]);
        assert_eq!(view.chosen(), None);
    }

    #[test]
    fn names_cover_no_other_name() {
        let size = Vec2::new(24.0, 14.0);
        let mut taken: Vec<Rect> = Vec::new();
        for i in 0..20 {
            let head = Pos2::new(100.0 + (i % 5) as f32 * 7.0, 300.0 - (i / 5) as f32 * 4.0);
            let place = free_place(head, size, &taken);
            assert!(place.bottom() <= head.y);
            assert!(
                taken.iter().all(|t| !t.shrink(0.6).intersects(place)),
                "{i}"
            );
            taken.push(place);
        }
    }

    #[test]
    fn a_long_time_is_told_in_years() {
        assert_eq!(long(1, 90), "1 day");
        assert_eq!(long(90, 90), "1 year");
        assert_eq!(long(185, 90), "2 years, 5 days");
    }
}
