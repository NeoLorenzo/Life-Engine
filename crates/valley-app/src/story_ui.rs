//! The life stories on screen: one person's family, friends, grudges and biggest moments, and the
//! list of those who died.

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Pos2, Rect, Response,
    RichText, ScrollArea, Sense, Stroke, Ui, Vec2,
};
use glam::Vec3;
use valley_core::growth::age_years;

use crate::badges::GOLD;
use crate::feed::Part;
use crate::icons::{ICON_SIZE, Icon, draw_icon};
use crate::snapshot::age_label;
use crate::story::{
    Asked, Bond, Family, Gone, Page, Person, Row, Story, Told, Tone, at_age, death_words, when,
};
use crate::ui::{
    ACCENT_MOSS, ACCENT_RUST, BORDER_COL, FEED_SAY, INK_MAIN, INK_MUTED, camp_name, card,
    group_colour, season_heading,
};

/// Friends shown until all are asked for.
const FRIENDS: usize = 4;
/// Lines of a family tree beyond which grandchildren are only counted.
const TREE_ROWS: usize = 14;
const ROW_H: f32 = 23.0;
const CHIP_H: f32 = 19.0;
/// How far each generation stands in from the one above.
const STEP: f32 = 18.0;

/// Where a click in a story leads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Go {
    Person { id: usize, alive: bool },
    Place(Vec3),
}

/// The story that is open, if one is.
#[derive(Default)]
pub struct StoryView {
    asked: Asked,
    story: Option<Story>,
    all_family: bool,
    all_friends: bool,
    all_moments: bool,
}

impl StoryView {
    pub fn open(&mut self, asked: Asked) {
        if asked != self.asked {
            *self = Self {
                asked,
                ..Self::default()
            };
        }
    }

    pub fn asked(&self) -> Asked {
        self.asked
    }

    /// Takes a story from the simulation, unless another has been asked for since.
    pub fn receive(&mut self, story: Story) {
        let fits = match &story {
            Story::Life(page) => self.asked == Asked::Life(page.person.id),
            Story::Dead(_) => self.asked == Asked::Dead,
        };
        if fits {
            self.story = Some(story);
        }
    }

    pub fn is_here(&self) -> bool {
        self.story.is_some()
    }

    pub fn show(&mut self, ui: &mut Ui) -> Option<Go> {
        let story = self.story.take();
        let mut go = None;
        ScrollArea::vertical()
            .id_salt(self.asked)
            .auto_shrink([false, false])
            .show(ui, |ui| match &story {
                Some(Story::Life(page)) => self.life(ui, page, &mut go),
                Some(Story::Dead(dead)) => dead_list(ui, dead, &mut go),
                None => {
                    ui.label(RichText::new("Looking back...").color(INK_MUTED));
                }
            });
        self.story = story;
        go
    }

    fn life(&mut self, ui: &mut Ui, page: &Page, go: &mut Option<Go>) {
        heading(ui, page);
        ui.add_space(6.0);
        card(ui, |ui| {
            title(ui, "Family");
            let family = &page.family;
            let folds = family.rows.len() > TREE_ROWS;
            let own = family.rows.iter().find(|r| r.me).map_or(0, |r| r.depth);
            let deepest = if folds && !self.all_family {
                own + 1
            } else {
                usize::MAX
            };
            family_tree(ui, family, deepest, go);
            if folds && family.rows.iter().any(|r| r.depth > own + 1) {
                more(ui, &mut self.all_family, "Show every generation");
            }
        });
        ui.add_space(6.0);
        let alive = page.person.alive;
        card(ui, |ui| {
            title(
                ui,
                if alive {
                    "Closest to"
                } else {
                    "Was closest to"
                },
            );
            if page.friends.is_empty() {
                nothing(ui, "Nobody yet");
            }
            let all = page.friends.len();
            let shown = if self.all_friends { all } else { FRIENDS };
            for bond in page.friends.iter().take(shown) {
                bond_row(ui, bond, ACCENT_MOSS, "Time spent together", go);
            }
            if all > FRIENDS {
                more(ui, &mut self.all_friends, &format!("Show all {all}"));
            }
        });
        if !page.grudges.is_empty() || !page.against.is_empty() {
            ui.add_space(6.0);
            card(ui, |ui| {
                let titles = if alive {
                    ["Holds against others", "Held against them"]
                } else {
                    ["Held against others", "Still held against them"]
                };
                for (name, bonds) in titles.into_iter().zip([&page.grudges, &page.against]) {
                    if !bonds.is_empty() {
                        title(ui, name);
                    }
                    for bond in bonds {
                        bond_row(ui, bond, ACCENT_RUST, "How much of it is left", go);
                    }
                }
            });
        }
        ui.add_space(6.0);
        card(ui, |ui| {
            let all = page.moments.len();
            let told = page.moments.iter().filter(|m| m.telling).count();
            title(ui, "Biggest moments");
            let shown = page
                .moments
                .iter()
                .filter(|m| self.all_moments || m.telling);
            ui.spacing_mut().item_spacing.y = 2.0;
            let mut season = None;
            for moment in shown {
                if season != Some(moment.season) {
                    season = Some(moment.season);
                    season_heading(ui, moment.season);
                }
                if moment_row(ui, moment).clicked() {
                    *go = Some(Go::Place(Vec3::from_array(moment.place)));
                }
            }
            if all > told {
                more(
                    ui,
                    &mut self.all_moments,
                    &format!("Show all {all} moments"),
                );
            }
        });
    }
}

fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).strong().color(INK_MAIN));
}

fn nothing(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(INK_MUTED));
}

/// A button that shows the rest, or puts it away again.
fn more(ui: &mut Ui, open: &mut bool, text: &str) {
    let text = if *open { "Show less" } else { text };
    if ui.small_button(text).clicked() {
        *open = !*open;
    }
}

fn heading(ui: &mut Ui, page: &Page) {
    let p = &page.person;
    ui.horizontal(|ui| {
        let (dot, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        ui.painter()
            .circle_filled(dot.center(), 6.0, group_colour(p.camp));
        let name = format!("Forager {}", p.id + 1);
        ui.label(RichText::new(name).strong().size(16.0).color(INK_MAIN));
        let camp = RichText::new(camp_name(p.camp)).strong();
        ui.label(camp.color(group_colour(p.camp)));
    });
    let born = page.moments.first().map(|m| when(m.season));
    let start = match born {
        Some(born) if !page.founder => format!(", born in {born}"),
        _ => ", one of the first people here".to_string(),
    };
    let who = format!(
        "{}, {}{start}",
        age_label(p.sex, p.age_milli),
        at_age(p.age_milli)
    );
    ui.label(RichText::new(who).color(INK_MUTED));
    if let Some((_, season, cause)) = page.died {
        let text = format!("† {} in {}", capital(death_words(cause)), when(season));
        ui.label(RichText::new(text).color(ACCENT_RUST));
    }
    if page.deer > 1 {
        let text = format!("{} deer killed", page.deer);
        ui.label(RichText::new(text).color(INK_MUTED));
    }
    if let Some(say) = &page.say {
        ui.label(RichText::new(say.title()).strong().color(INK_MAIN));
        nothing(ui, &say.told());
    }
}

fn capital(text: &str) -> String {
    let (first, rest) = text.split_at(1);
    first.to_uppercase() + rest
}

/// Somebody's name with the colour of their group, to click. Returns how wide it is.
fn chip(ui: &Ui, at: Pos2, person: &Person, me: bool, go: &mut Option<Go>) -> f32 {
    let ink = match (me, person.alive) {
        (true, _) => Color32::WHITE,
        (_, true) => INK_MAIN,
        (_, false) => INK_MUTED,
    };
    let dead = if person.alive { "" } else { " †" };
    let name = format!("Forager {}{dead}", person.id + 1);
    let name = (ui.painter()).layout_no_wrap(name, FontId::proportional(12.0), ink);
    let width = name.size().x + 22.0;
    let rect = Rect::from_min_size(at, Vec2::new(width, CHIP_H));
    let id = ui
        .scope_id()
        .with(("chip", person.id, at.x as i32, at.y as i32));
    let response = ui.interact(rect, id, Sense::click());
    let edge = if me { INK_MUTED } else { BORDER_COL };
    let fill = if response.hovered() {
        BORDER_COL
    } else {
        Color32::from_rgb(26, 31, 39)
    };
    let round = CornerRadius::same(4);
    ui.painter().rect_filled(rect, round, fill);
    let line = Stroke::new(1.0, edge);
    (ui.painter()).rect_stroke(rect, round, line, eframe::egui::StrokeKind::Inside);
    let dot = Pos2::new(rect.left() + 9.0, rect.center().y);
    let colour = group_colour(person.camp);
    if person.alive {
        ui.painter().circle_filled(dot, 3.5, colour);
    } else {
        let line = Stroke::new(1.3, colour);
        ui.painter().circle_stroke(dot, 3.0, line);
    }
    let text_y = rect.center().y - name.size().y * 0.5;
    (ui.painter()).galley(Pos2::new(rect.left() + 16.0, text_y), name, ink);
    let age = at_age(person.age_milli);
    let about = format!(
        "{}, {}{age}, {}",
        age_label(person.sex, person.age_milli),
        if person.alive { "" } else { "died " },
        camp_name(person.camp)
    );
    let response = response.on_hover_text(about);
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        *go = Some(Go::Person {
            id: person.id,
            alive: person.alive,
        });
    }
    width
}

fn small_text(ui: &Ui, at: Pos2, text: &str, right: f32) {
    let mut job =
        LayoutJob::simple_singleline(text.to_string(), FontId::proportional(11.5), INK_MUTED);
    job.wrap.max_width = (right - at.x).max(0.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let text = ui.painter().layout_job(job);
    let y = at.y + (CHIP_H - text.size().y) * 0.5;
    ui.painter().galley(Pos2::new(at.x, y), text, INK_MUTED);
}

/// Grandparents over parents over brothers, sisters and descendants, with a line from each to
/// where they come from. Generations below `deepest` are only counted.
fn family_tree(ui: &mut Ui, family: &Family, deepest: usize, go: &mut Option<Go>) {
    let line = Stroke::new(1.2, Color32::from_rgb(86, 98, 118));
    let [mother, father] = family.parents;
    let width = ui.available_width();
    if mother.is_some() || father.is_some() {
        let older = family.grandparents.iter().flatten().any(Option::is_some);
        let top = if older { ROW_H + 24.0 } else { 0.0 };
        let (area, _) = ui.allocate_exact_size(Vec2::new(width, top + ROW_H), Sense::hover());
        let parents_y = area.top() + top;
        for (side, parent) in [mother, father].iter().enumerate() {
            let left = area.left() + side as f32 * (width * 0.5 + 4.0);
            let Some(parent) = parent else {
                continue;
            };
            let end = left + width * 0.5 - 8.0;
            let wide = chip(ui, Pos2::new(left, parents_y), parent, false, go);
            let role = ["mother", "father"][side];
            let text_at = Pos2::new(left + wide + 5.0, parents_y);
            small_text(ui, text_at, &role_and_age(role, parent), end);
            let mut x = left;
            let known = family.grandparents[side];
            for grandparent in known.iter().flatten() {
                let wide = chip(ui, Pos2::new(x, area.top()), grandparent, false, go);
                let from = Pos2::new(x + wide * 0.5, area.top() + CHIP_H);
                let bend = area.top() + CHIP_H + 13.0;
                ui.painter().vline(from.x, from.y..=bend, line);
                ui.painter()
                    .hline(left + 9.0..=from.x.max(left + 9.0), bend, line);
                x += wide + 4.0;
            }
            if known.iter().any(Option::is_some) {
                let bend = area.top() + CHIP_H + 13.0;
                ui.painter().vline(left + 9.0, bend..=parents_y, line);
            }
        }
    }
    // Where the line down from the last person of each generation starts.
    let mut above: Vec<Pos2> = Vec::new();
    let origin = ui.cursor().min;
    above.push(Pos2::new(origin.x + 9.0, origin.y - ROW_H + CHIP_H));
    let rows: Vec<&Row> = family.rows.iter().filter(|r| r.depth <= deepest).collect();
    for row in rows {
        let (area, _) = ui.allocate_exact_size(Vec2::new(width, ROW_H), Sense::hover());
        let left = area.left() + row.depth as f32 * STEP;
        let at = Pos2::new(left, area.top());
        let middle = area.top() + CHIP_H * 0.5;
        above.truncate(row.depth + 1);
        if row.depth > 0
            && let Some(from) = above.get_mut(row.depth - 1)
        {
            ui.painter().vline(from.x, from.y..=middle, line);
            ui.painter().hline(from.x..=left, middle, line);
            from.y = middle;
        }
        while above.len() <= row.depth {
            above.push(Pos2::ZERO);
        }
        above[row.depth] = Pos2::new(left + 9.0, area.top() + CHIP_H);
        let mut x = left + chip(ui, at, &row.person, row.me, go) + 4.0;
        if let Some(partner) = &row.partner {
            let icon = Rect::from_min_size(Pos2::new(x, middle - 5.5), Vec2::splat(11.0));
            draw_icon(ui.painter(), icon, Icon::Heart, INK_MUTED);
            x += 15.0 + chip(ui, Pos2::new(x + 15.0, area.top()), partner, false, go) + 4.0;
        }
        let mut about = match row.relation {
            Some(relation) => role_and_age(relation, &row.person),
            None => String::new(),
        };
        if row.depth == deepest && row.children > 0 {
            let children = if row.children == 1 {
                "child"
            } else {
                "children"
            };
            about += &format!(", {} {children}", row.children);
        }
        if let Some(by) = row.by {
            about += &format!(", with Forager {}", by + 1);
        }
        small_text(ui, Pos2::new(x + 2.0, area.top()), &about, area.right());
    }
}

fn role_and_age(role: &str, person: &Person) -> String {
    let years = age_years(person.age_milli);
    match (person.alive, years) {
        (true, 0) => format!("{role}, a baby"),
        (true, _) => format!("{role}, {years}"),
        (false, 0) => format!("{role}, died a baby"),
        (false, _) => format!("{role}, died at {years}"),
    }
}

/// Somebody, how strong the bond is and what it comes from.
fn bond_row(ui: &mut Ui, bond: &Bond, colour: Color32, what: &str, go: &mut Option<Go>) {
    let width = ui.available_width();
    let (area, _) = ui.allocate_exact_size(Vec2::new(width, CHIP_H), Sense::hover());
    let wide = chip(ui, area.min, &bond.person, false, go);
    let bar = Rect::from_min_max(
        Pos2::new(area.right() - 60.0, area.center().y - 2.0),
        Pos2::new(area.right(), area.center().y + 2.0),
    );
    if let Some(relation) = bond.relation {
        let at = Pos2::new(area.left() + wide + 6.0, area.top());
        small_text(ui, at, relation, bar.left() - 6.0);
    }
    ui.painter()
        .rect_filled(bar, CornerRadius::same(2), BORDER_COL);
    let full = Rect::from_min_size(bar.min, Vec2::new(60.0 * bond.much.max(0.05), 4.0));
    ui.painter()
        .rect_filled(full, CornerRadius::same(2), colour);
    let id = ui.scope_id().with(("bond", bond.person.id, what));
    ui.interact(bar.expand(6.0), id, Sense::hover())
        .on_hover_text(what);
    if !bond.why.is_empty() {
        ui.label(RichText::new(&bond.why).size(12.0).color(FEED_SAY));
    }
    ui.add_space(3.0);
}

/// A moment: its picture, the words, and the day. Clicking it goes to the place.
fn moment_row(ui: &mut Ui, moment: &Told) -> Response {
    const LEFT: f32 = 24.0;
    let colour = match moment.tone {
        Tone::Plain => FEED_SAY,
        Tone::Glad => ACCENT_MOSS,
        Tone::Grim => ACCENT_RUST,
        Tone::Gold => GOLD,
    };
    let width = ui.available_width();
    let painter = ui.painter().clone();
    let day = format!(
        "Day {}",
        moment.minute / valley_core::units::MINUTES_PER_DAY + 1
    );
    let day = painter.layout_no_wrap(day, FontId::proportional(11.0), INK_MUTED);
    let mut text = LayoutJob::default();
    text.wrap.max_width = width - LEFT - day.size().x - 10.0;
    for part in &moment.text {
        let (words, ink) = match part {
            Part::Say(words) => (words.clone(), FEED_SAY),
            Part::Name(name) => (name.clone(), Color32::WHITE),
            Part::Camp(id) => (camp_name(Some(*id)), group_colour(Some(*id))),
        };
        let font = FontId::proportional(12.5);
        text.append(&words, 0.0, TextFormat::simple(font, ink));
    }
    let text = painter.layout_job(text);
    let height = text.size().y.max(ICON_SIZE) + 6.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if response.hovered() {
        painter.rect_filled(
            rect.expand2(Vec2::new(4.0, 0.0)),
            CornerRadius::same(3),
            BORDER_COL,
        );
    }
    let icon = Rect::from_min_size(rect.min + Vec2::new(0.0, 2.0), Vec2::splat(ICON_SIZE));
    draw_icon(&painter, icon, moment.icon, colour);
    painter.galley(rect.min + Vec2::new(LEFT, 3.0), text, FEED_SAY);
    let day_at = Pos2::new(rect.right() - day.size().x, rect.top() + 4.0);
    painter.galley(day_at, day, INK_MUTED);
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Show where")
}

fn dead_list(ui: &mut Ui, dead: &[Gone], go: &mut Option<Go>) {
    if dead.is_empty() {
        nothing(ui, "Nobody has died yet.");
    }
    let mut season = None;
    for gone in dead {
        if season != Some(gone.season) {
            season = Some(gone.season);
            season_heading(ui, gone.season);
        }
        let size = Vec2::new(ui.available_width(), ROW_H);
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        let wide = chip(ui, area.min, &gone.person, false, go);
        let day = format!(
            "Day {}",
            gone.minute / valley_core::units::MINUTES_PER_DAY + 1
        );
        let at = Pos2::new(area.right(), area.top() + CHIP_H * 0.5);
        let font = FontId::proportional(11.0);
        let day = (ui.painter()).text(at, Align2::RIGHT_CENTER, day, font, INK_MUTED);
        let age = at_age(gone.person.age_milli);
        let about = format!("{}, {age}", death_words(gone.cause));
        let at = Pos2::new(area.left() + wide + 6.0, area.top());
        small_text(ui, at, &about, day.left() - 6.0);
    }
}

/// The line over a story. Returns whether to go back and whether to close.
pub fn top_line(ui: &mut Ui, asked: Asked) -> (bool, bool) {
    let mut pressed = (false, false);
    ui.horizontal(|ui| {
        let name = if asked == Asked::Dead {
            "Those who died"
        } else {
            "Life story"
        };
        ui.heading(RichText::new(name).color(INK_MAIN).size(16.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            pressed.1 = ui.small_button("×").clicked();
            pressed.0 = ui.small_button("Back").clicked();
        });
    });
    ui.separator();
    pressed
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use eframe::egui::{Context, Event, Modifiers, PointerButton, RawInput};
    use valley_core::units::MINUTES_PER_DAY;

    use super::*;
    use crate::story::tests::{live, valley};

    fn frame(ctx: &Context, view: &mut StoryView, width: f32, events: Vec<Event>) -> Option<Go> {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 3_000.0))),
            events,
            ..Default::default()
        };
        let mut go = None;
        let mut drawn = ctx.run_ui(input, |ui| go = view.show(ui));
        drawn.textures_delta.clear();
        ctx.tessellate(drawn.shapes, drawn.pixels_per_point);
        go
    }

    fn click(ctx: &Context, view: &mut StoryView, pos: Pos2) -> Option<Go> {
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(ctx, view, 380.0, vec![Event::PointerMoved(pos)]);
        frame(ctx, view, 380.0, vec![button(true)]);
        frame(ctx, view, 380.0, vec![button(false)])
    }

    #[test]
    fn a_click_on_a_moment_or_a_person_leads_there() {
        let (mut state, mut stories) = valley(8, 2, 20);
        // Until a while after somebody is born.
        let born = |state: &valley_core::engine::ValleyState| {
            state.foragers.iter().any(|p| p.mother_id.is_some())
        };
        for _ in 0..10 {
            let had_a_child = born(&state);
            live(&mut state, &mut stories, 20, MINUTES_PER_DAY, |_| {});
            if had_a_child {
                break;
            }
        }
        let child = (state.foragers.iter().rev()).find(|p| p.mother_id.is_some());
        let child = child.expect("somebody was born");
        let ctx = Context::default();
        let mut view = StoryView::default();
        let asked = Asked::Life(child.id);
        view.open(asked);
        view.receive(stories.tell_asked(&state, Asked::Life(0), 0.0).unwrap());
        assert!(!view.is_here(), "the story of somebody else");
        view.receive(stories.tell_asked(&state, asked, 0.0).unwrap());
        let Some(Story::Life(page)) = view.story.clone() else {
            panic!("a life was asked for");
        };
        frame(&ctx, &mut view, 380.0, vec![]);
        // Down the left side, where the chips and the pictures of the moments are.
        // Keep the fold buttons reset so toggling "Show all" / "Show less" mid-sweep does not
        // move "Biggest moments" above the cursor.
        let mut found = Vec::new();
        for y in (0..2_900).step_by(8) {
            view.all_family = false;
            view.all_friends = false;
            view.all_moments = false;
            found.extend(click(&ctx, &mut view, Pos2::new(24.0, y as f32)));
        }
        let mother = child.mother_id.unwrap();
        let alive = state.foragers[mother].alive;
        assert!(found.contains(&Go::Person { id: mother, alive }));
        let place = Vec3::from_array(page.moments[0].place);
        assert!(
            found.contains(&Go::Place(place)),
            "{place} not in {found:?}"
        );
    }

    /// What an open story takes of each frame, and of the simulation.
    /// `cargo test --release -p valley-app what_a_story_costs -- --ignored --nocapture`
    #[test]
    #[ignore = "measurement"]
    fn what_a_story_costs() {
        let (mut state, mut stories) = valley(90, 7, 40);
        live(&mut state, &mut stories, 360, MINUTES_PER_DAY, |_| {});
        let start = Instant::now();
        for _ in 0..100 {
            stories.tell_asked(&state, Asked::Life(0), 0.0);
        }
        println!("{:.1?} to write a page", start.elapsed() / 100);
        let ctx = Context::default();
        let mut view = StoryView::default();
        for (name, asked) in [("nothing", Asked::Nothing), ("a story", Asked::Life(0))] {
            view.open(asked);
            if let Some(story) = stories.tell_asked(&state, asked, 0.0) {
                view.receive(story);
            }
            view.all_moments = true;
            frame(&ctx, &mut view, 400.0, vec![]);
            let start = Instant::now();
            for _ in 0..300 {
                frame(&ctx, &mut view, 400.0, vec![]);
            }
            println!("{:.1?} to draw {name}", start.elapsed() / 300);
        }
        let events = state.last_interval.len();
        let start = Instant::now();
        stories.read(&state);
        println!(
            "{:.1?} to take down a day of {events} events",
            start.elapsed()
        );
    }
}
