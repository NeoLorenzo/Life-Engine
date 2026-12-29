//! Analytics tabs: titled chart cards on a responsive grid, the skill strips and the
//! relationship graph. Every chart reads `LiveSnapshot`; nothing here touches the engine.

use std::collections::BTreeMap;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Frame as UiFrame, Margin, Pos2, Rect, RichText,
    Sense, Stroke, StrokeKind, Ui, Vec2,
};
use egui_plot::{Bar, BarChart, FilledArea, Line, Plot, PlotPoints, Points};
use valley_core::nature::Sex;

use crate::metrics::{lorenz_points, min_median_max};
use crate::season::group_rgb_u8;
use crate::snapshot::{LiveSnapshot, MacroDay, SkillPoint};
use crate::ui::{BORDER_COL, CARD_INNER, INK_MAIN, INK_MUTED};

// Categorical series colours in fixed order, checked for colour-blind separation on the plot
// background.
const BLUE: Color32 = Color32::from_rgb(0x39, 0x87, 0xe5);
const ORANGE: Color32 = Color32::from_rgb(0xd9, 0x59, 0x26);
const GREEN: Color32 = Color32::from_rgb(0x19, 0x9e, 0x70);
const AMBER: Color32 = Color32::from_rgb(0xc9, 0x85, 0x00);
const VIOLET: Color32 = Color32::from_rgb(0x90, 0x85, 0xe9);
const PINK: Color32 = Color32::from_rgb(0xd5, 0x51, 0x81);
const BROWN: Color32 = Color32::from_rgb(0xa0, 0x74, 0x4e);
const GREY: Color32 = Color32::from_rgb(0x8a, 0x90, 0x98);
const CREAM: Color32 = Color32::from_rgb(0xdc, 0xd0, 0xb4);
const TEAL: Color32 = Color32::from_rgb(0x3d, 0xb8, 0xb4);
const YELLOW: Color32 = Color32::from_rgb(0xec, 0xd1, 0x4c);
const SELECTED: Color32 = Color32::from_rgb(245, 195, 45);

const MIN_CHART_W: f32 = 300.0;
const MIN_CHART_H: f32 = 175.0;
const GAP: f32 = 8.0;
/// Longer runs are thinned to about this many points a line.
const MAX_POINTS: usize = 900;

type DayValue = fn(&MacroDay) -> f64;
type Series = (&'static str, Color32, DayValue);

/// Lays `count` cards out in as many columns as fit, filling the pane when it is tall enough
/// and scrolling when it is not.
fn chart_grid(ui: &mut Ui, count: usize, mut draw: impl FnMut(&mut Ui, usize, Vec2)) {
    let avail_h = ui.available_height();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(GAP);
            let width = ui.available_width();
            let most = if count.is_multiple_of(4) { 4 } else { 3 };
            let cols = ((width / MIN_CHART_W) as usize).clamp(1, most);
            let rows = count.div_ceil(cols);
            let w = (width - GAP * (cols - 1) as f32) / cols as f32;
            let h = (avail_h / rows as f32 - GAP).max(MIN_CHART_H);
            for row in 0..rows {
                ui.horizontal(|ui| {
                    for i in (row * cols)..((row + 1) * cols).min(count) {
                        draw(ui, i, Vec2::new(w, h));
                    }
                });
            }
        });
}

/// One card: title, unit, then whatever `body` draws in the remaining space.
fn chart_card(ui: &mut Ui, size: Vec2, title: &str, unit: &str, body: impl FnOnce(&mut Ui, Vec2)) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(4),
        CARD_INNER,
        Stroke::new(1.0, BORDER_COL),
        StrokeKind::Inside,
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(title)
            .layout(egui::Layout::top_down(egui::Align::Min))
            .max_rect(rect.shrink2(Vec2::new(8.0, 6.0))),
    );
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
    child.horizontal(|ui| {
        ui.label(RichText::new(title).small().strong().color(INK_MAIN));
        ui.label(RichText::new(unit).small().color(INK_MUTED));
    });
    let left = child.available_size();
    body(&mut child, left);
}

/// Series names under the title, clear of the data. Takes its height off the space left.
fn legend_row<'a>(
    ui: &mut Ui,
    left: Vec2,
    items: impl Iterator<Item = (&'a str, Color32)>,
) -> Vec2 {
    let row = ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 1.0);
        for (name, color) in items {
            let (dot, _) = ui.allocate_exact_size(Vec2::new(9.0, 10.0), Sense::hover());
            let swatch = Rect::from_center_size(dot.center(), Vec2::splat(8.0));
            ui.painter().rect_filled(swatch, 2.0, color);
            ui.label(RichText::new(name).small().color(INK_MAIN));
            ui.add_space(6.0);
        }
    });
    Vec2::new(left.x, left.y - row.response.rect.height() - 2.0)
}

fn base_plot(title: &str, size: Vec2) -> Plot<'static> {
    Plot::new(title.to_owned())
        .width(size.x)
        .height(size.y)
        .show_background(false)
        .grid_spacing(8.0..=110.0)
        // Leave the wheel to the pane's own scrolling; drag still pans, double-click resets.
        .allow_scroll(false)
}

fn day_points(h: &[MacroDay], get: DayValue) -> PlotPoints<'static> {
    let step = h.len() / MAX_POINTS + 1;
    let mut pts: Vec<[f64; 2]> = h.iter().step_by(step).map(|m| [m.day, get(m)]).collect();
    if step > 1
        && let Some(last) = h.last()
    {
        pts.push([last.day, get(last)]);
    }
    PlotPoints::from(pts)
}

/// The whole history, including the live point. For levels: people, stocks, shares.
fn level_chart(ui: &mut Ui, size: Vec2, title: &str, unit: &str, h: &[MacroDay], lines: &[Series]) {
    chart_card(ui, size, title, unit, |ui, mut left| {
        if lines.len() > 1 {
            left = legend_row(ui, left, lines.iter().map(|l| (l.0, l.1)));
        }
        base_plot(title, left).include_y(0.0).show(ui, |p| {
            for (name, color, get) in lines {
                p.line(
                    Line::new(*name, day_points(h, *get))
                        .color(*color)
                        .width(2.0),
                );
            }
        });
    });
}

/// Finished days only. A daily total that is still counting would show as a false drop.
fn flow_chart(ui: &mut Ui, size: Vec2, title: &str, unit: &str, h: &[MacroDay], lines: &[Series]) {
    level_chart(ui, size, title, unit, finished(h), lines);
}

fn finished(h: &[MacroDay]) -> &[MacroDay] {
    &h[..h.len().saturating_sub(1)]
}

/// Finished days as stacked bands, first series at the bottom.
fn stacked_chart(
    ui: &mut Ui,
    size: Vec2,
    title: &str,
    unit: &str,
    h: &[MacroDay],
    bands: &[Series],
) {
    let h = finished(h);
    chart_card(ui, size, title, unit, |ui, left| {
        let left = legend_row(ui, left, bands.iter().map(|b| (b.0, b.1)));
        base_plot(title, left).include_y(0.0).show(ui, |p| {
            if h.len() < 2 {
                return;
            }
            let days: Vec<&MacroDay> = h.iter().step_by(h.len() / MAX_POINTS + 1).collect();
            let xs: Vec<f64> = days.iter().map(|m| m.day).collect();
            let mut low = vec![0.0; xs.len()];
            for (name, color, get) in bands {
                let high: Vec<f64> = days.iter().zip(&low).map(|(m, l)| l + get(m)).collect();
                p.add(
                    FilledArea::new(*name, &xs, &low, &high)
                        .fill_color(color.gamma_multiply(0.85))
                        .stroke(Stroke::new(1.5, CARD_INNER)),
                );
                low = high;
            }
        });
    });
}

pub fn draw_macro_tab(ui: &mut Ui, snap: &LiveSnapshot) {
    ui.horizontal_wrapped(|ui| {
        kpi_chip(ui, "Store Gini", &format!("{:.2}", snap.latest_gini));
        kpi_chip(
            ui,
            "Buffer",
            &format!("{:.1} days", snap.latest_buffer_days),
        );
        kpi_chip(
            ui,
            "Stored",
            &format!("{}k kcal", snap.total_stored_kcal / 1_000),
        );
        kpi_chip(ui, "Swapped", &format!("{} kcal", snap.total_swaps));
        kpi_chip(ui, "Axe sales", &format!("{}", snap.total_axe_sales));
        let share = snap.latest_top_share * 100.0;
        kpi_chip(ui, "Largest camp", &format!("{share:.0}% of people"));
    });
    ui.add_space(4.0);
    let h = snap.history.as_slice();
    chart_grid(ui, 8, |ui, i, size| match i {
        0 => {
            let lines: [Series; 1] = [("Gini", BLUE, |m| m.store_gini)];
            let unit = "Gini, 0 is equal, 1 is one person with all of it";
            level_chart(ui, size, "Store inequality", unit, h, &lines);
        }
        1 => lorenz_chart(ui, size, snap),
        2 => {
            let lines: [Series; 1] = [("Buffer", BLUE, |m| m.buffer_days)];
            level_chart(ui, size, "Food buffer", "days stores would last", h, &lines);
        }
        3 => {
            let lines: [Series; 1] = [("Gifts", BLUE, |m| m.gift_kcal)];
            flow_chart(ui, size, "Food given away", "kcal a day", h, &lines);
        }
        4 => {
            let lines: [Series; 1] = [("Refusals", BLUE, |m| m.refusals)];
            flow_chart(ui, size, "Requests refused", "a day", h, &lines);
        }
        5 => {
            let lines: [Series; 1] = [("Wood", BLUE, |m| m.swapped_wood)];
            flow_chart(ui, size, "Firewood swapped", "kg a day", h, &lines);
        }
        6 => {
            let lines: [Series; 3] = [
                ("Flaked", BLUE, |m| m.cum_axes[0]),
                ("Tranchet", ORANGE, |m| m.cum_axes[1]),
                ("Ground", GREEN, |m| m.cum_axes[2]),
            ];
            level_chart(ui, size, "Axes made", "since the start", h, &lines);
        }
        _ => camp_sizes(ui, size, snap),
    });
}

fn lorenz_chart(ui: &mut Ui, size: Vec2, snap: &LiveSnapshot) {
    let title = "Who holds the stored food";
    chart_card(
        ui,
        size,
        title,
        "now, % of food by % of people",
        |ui, left| {
            let stores: Vec<f64> = snap.persons.iter().map(|q| q.store_kcal as f64).collect();
            let names = [("Equal shares", INK_MUTED), ("Stored food", BLUE)];
            let left = legend_row(ui, left, names.into_iter());
            base_plot(title, left).show(ui, |p| {
                let equal = vec![[0.0, 0.0], [100.0, 100.0]];
                p.line(Line::new("Equal shares", equal).color(INK_MUTED).width(1.0));
                p.line(
                    Line::new("Stored food", lorenz_points(&stores))
                        .color(BLUE)
                        .width(2.0),
                );
            });
        },
    );
}

fn camp_sizes(ui: &mut Ui, size: Vec2, snap: &LiveSnapshot) {
    let mut sizes: Vec<(usize, usize)> = snap
        .groups
        .iter()
        .map(|g| (g.living_members, g.id))
        .filter(|&(n, _)| n > 0)
        .collect();
    sizes.sort_by_key(|&(n, id)| (std::cmp::Reverse(n), id));
    chart_card(ui, size, "Camp sizes", "now, people a camp", |ui, left| {
        base_plot("Camp sizes", left)
            .show_axes([false, true])
            .show(ui, |p| {
                let bars = sizes
                    .iter()
                    .enumerate()
                    .map(|(i, &(n, id))| {
                        let [r, g, b] = group_rgb_u8(Some(id));
                        Bar::new(i as f64, n as f64)
                            .width(0.8)
                            .name(format!("Group {}: {n}", id + 1))
                            .fill(Color32::from_rgb(r, g, b))
                    })
                    .collect();
                p.bar_chart(
                    BarChart::new("People", bars)
                        .element_formatter(Box::new(|bar, _| bar.name.clone())),
                );
            });
    });
}

pub fn draw_food_tab(ui: &mut Ui, snap: &LiveSnapshot) {
    let h = snap.history.as_slice();
    chart_grid(ui, 6, |ui, i, size| match i {
        0 => {
            let bands: [Series; 11] = [
                ("Fish", BLUE, |m| m.eaten_fish / 1e3),
                ("Fresh nuts", ORANGE, |m| m.eaten_nuts / 1e3),
                ("Berries", GREEN, |m| m.eaten_berries / 1e3),
                ("Stored nuts", AMBER, |m| m.eaten_store / 1e3),
                ("Hare", VIOLET, |m| m.eaten_hare / 1e3),
                ("Venison", PINK, |m| m.eaten_venison / 1e3),
                ("Roots", BROWN, |m| m.eaten_roots / 1e3),
                ("Acorns", GREY, |m| m.eaten_acorns / 1e3),
                ("Mushrooms", CREAM, |m| m.eaten_mushrooms / 1e3),
                ("Duck", TEAL, |m| m.eaten_ducks / 1e3),
                ("Eggs", YELLOW, |m| m.eaten_eggs / 1e3),
            ];
            stacked_chart(ui, size, "Food eaten", "thousand kcal a day", h, &bands);
        }
        1 => {
            let lines: [Series; 2] = [
                ("Gathered", BLUE, |m| m.gathered_pp),
                ("Burned", ORANGE, |m| m.spent_pp),
            ];
            let unit = "kcal a person a day";
            flow_chart(ui, size, "Energy in and out", unit, h, &lines);
        }
        2 => energy_band(ui, size, h),
        3 => {
            let lines: [Series; 1] = [("Land", BLUE, |m| m.food_on_land / 1e6)];
            let unit = "million kcal, plants and fish";
            level_chart(ui, size, "Food on the land", unit, h, &lines);
        }
        4 => {
            let lines: [Series; 2] = [
                ("In stores", BLUE, |m| m.food_in_stores / 1e6),
                ("In bodies", ORANGE, |m| m.food_in_bodies / 1e6),
            ];
            level_chart(ui, size, "Food people hold", "million kcal", h, &lines);
        }
        _ => {
            let lines: [Series; 1] = [("Hungry", BLUE, |m| m.hungry)];
            let unit = "people with under a week of body energy";
            level_chart(ui, size, "Close to starving", unit, h, &lines);
        }
    });
}

fn energy_band(ui: &mut Ui, size: Vec2, h: &[MacroDay]) {
    let title = "Body energy reserves";
    chart_card(ui, size, title, "thousand kcal", |ui, left| {
        let names = [
            ("Lowest to highest", BLUE.gamma_multiply(0.4)),
            ("Median", BLUE),
        ];
        let left = legend_row(ui, left, names.into_iter());
        base_plot(title, left).include_y(0.0).show(ui, |p| {
            let days: Vec<&MacroDay> = h.iter().step_by(h.len() / MAX_POINTS + 1).collect();
            let xs: Vec<f64> = days.iter().map(|m| m.day).collect();
            let lo: Vec<f64> = days.iter().map(|m| m.energy_min / 1e3).collect();
            let hi: Vec<f64> = days.iter().map(|m| m.energy_max / 1e3).collect();
            if xs.len() >= 2 {
                p.add(
                    FilledArea::new("Lowest to highest", &xs, &lo, &hi)
                        .fill_color(BLUE.gamma_multiply(0.22))
                        .stroke(Stroke::new(1.0, BLUE.gamma_multiply(0.5))),
                );
            }
            p.line(
                Line::new("Median", day_points(h, |m| m.energy_median / 1e3))
                    .color(BLUE)
                    .width(2.0),
            );
        });
    });
}

pub fn draw_demographics_tab(ui: &mut Ui, snap: &LiveSnapshot) {
    let h = snap.history.as_slice();
    chart_grid(ui, 6, |ui, i, size| match i {
        0 => {
            let lines: [Series; 3] = [
                ("Living", BLUE, |m| m.alive),
                ("Adults", ORANGE, |m| m.adults),
                ("Under 15", GREEN, |m| m.under_15),
            ];
            level_chart(ui, size, "Population", "people", h, &lines);
        }
        1 => age_pyramid(ui, size, snap),
        2 => {
            let lines: [Series; 2] = [
                ("Births", BLUE, |m| m.cum_births),
                ("Deaths", ORANGE, |m| m.cum_deaths),
            ];
            level_chart(ui, size, "Births and deaths", "since the start", h, &lines);
        }
        3 => {
            let lines: [Series; 4] = [
                ("Starvation", BLUE, |m| m.cum_starved),
                ("Thirst", ORANGE, |m| m.cum_thirst),
                ("Illness", GREEN, |m| m.cum_illness),
                ("Cold", VIOLET, |m| m.cum_cold),
            ];
            level_chart(ui, size, "Causes of death", "since the start", h, &lines);
        }
        4 => {
            let lines: [Series; 2] = [
                ("In a couple", BLUE, |m| m.paired),
                ("Pregnant", ORANGE, |m| m.pregnant),
            ];
            flow_chart(ui, size, "Couples and pregnancies", "people", h, &lines);
        }
        _ => {
            let lines: [Series; 2] = [
                ("Camps", BLUE, |m| m.groups),
                ("Shelters", ORANGE, |m| m.huts_whole),
            ];
            level_chart(ui, size, "Camps and shelters", "count", h, &lines);
        }
    });
}

fn age_pyramid(ui: &mut Ui, size: Vec2, snap: &LiveSnapshot) {
    const BAND: f64 = 5.0;
    let mut counts = [[0.0_f64; 20]; 2];
    for p in &snap.persons {
        let band = ((f64::from(p.age_years) / BAND) as usize).min(19);
        counts[usize::from(p.sex == Sex::Male)][band] += 1.0;
    }
    chart_card(
        ui,
        size,
        "Ages",
        "now, men left, women right",
        |ui, left| {
            let left = legend_row(ui, left, [("Men", BLUE), ("Women", ORANGE)].into_iter());
            base_plot("Ages", left)
                .x_axis_formatter(|mark, _| format!("{:.0}", mark.value.abs()))
                .include_y(0.0)
                .include_y(60.0)
                .show(ui, |p| {
                    for (side, name, color, sign) in
                        [(1, "Men", BLUE, -1.0), (0, "Women", ORANGE, 1.0)]
                    {
                        let bars = counts[side]
                            .iter()
                            .enumerate()
                            .filter(|&(_, n)| *n > 0.0)
                            .map(|(i, n)| {
                                let from = i as f64 * BAND;
                                let to = from + BAND - 1.0;
                                Bar::new(from + BAND * 0.5, sign * n)
                                    .width(BAND * 0.86)
                                    .name(format!("{name} aged {from:.0} to {to:.0}: {n:.0}"))
                                    .fill(color)
                            })
                            .collect();
                        p.bar_chart(
                            BarChart::new(name, bars)
                                .horizontal()
                                .color(color)
                                .element_formatter(Box::new(|bar, _| bar.name.clone())),
                        );
                    }
                });
        },
    );
}

pub fn draw_work_tab(ui: &mut Ui, snap: &LiveSnapshot) {
    let h = snap.history.as_slice();
    chart_grid(ui, 8, |ui, i, size| match i {
        0 => {
            let bands: [Series; 6] = [
                ("Sleeping", BLUE, |m| m.hours[0]),
                ("Resting", ORANGE, |m| m.hours[1]),
                ("Walking", GREEN, |m| m.hours[2]),
                ("Getting food", AMBER, |m| m.hours[3]),
                ("Gathering wood", VIOLET, |m| m.hours[4]),
                ("Logs and tools", PINK, |m| m.hours[5]),
            ];
            let title = "How the day is spent";
            stacked_chart(ui, size, title, "hours a person", h, &bands);
        }
        1 => {
            let lines: [Series; 1] = [("Work", BLUE, |m| m.hours[2..].iter().sum())];
            let unit = "hours a person a day, walking included";
            flow_chart(ui, size, "Work", unit, h, &lines);
        }
        2 => {
            let lines: [Series; 2] = [
                ("Gathered", BLUE, |m| m.wood_gathered),
                ("Burned", ORANGE, |m| m.wood_burned),
            ];
            flow_chart(ui, size, "Firewood", "kg a day", h, &lines);
        }
        3 => {
            let lines: [Series; 1] = [("Cold sleep", BLUE, |m| m.cold_sleep_pct)];
            flow_chart(ui, size, "Sleeping cold", "% of all sleep", h, &lines);
        }
        4 => {
            let lines: [Series; 1] = [("Firewood", BLUE, |m| m.wood_on_land / 1e3)];
            let unit = "tonnes in thickets and stands";
            flow_chart(ui, size, "Firewood on the land", unit, h, &lines);
        }
        6 => {
            let lines: [Series; 3] = [
                ("Warmest hour", ORANGE, |m| m.air_high),
                ("Mean", AMBER, |m| m.air_mean),
                ("Coldest hour", BLUE, |m| m.air_low),
            ];
            let unit = "°C in the valley bottom";
            flow_chart(ui, size, "Temperature", unit, h, &lines);
        }
        7 => {
            let lines: [Series; 3] = [
                ("Rain, mm", BLUE, |m| m.rain_mm),
                ("Snow, mm of water", VIOLET, |m| m.snow_mm),
                ("Snow lying, cm", GREEN, |m| m.snow_lying_cm),
            ];
            flow_chart(ui, size, "Rain and snow", "a day", h, &lines);
        }
        _ => {
            let lines: [Series; 3] = [
                ("Flaked", BLUE, |m| m.known[0]),
                ("Tranchet", ORANGE, |m| m.known[1]),
                ("Ground", GREEN, |m| m.known[2]),
            ];
            let title = "Who knows each axe technique";
            level_chart(ui, size, title, "people", h, &lines);
        }
    });
}

/// Returns the person clicked in either the skill strips or the relationship graph.
pub fn draw_skills_relations_tab(
    ui: &mut Ui,
    snap: &LiveSnapshot,
    followed_id: Option<usize>,
) -> Option<usize> {
    let mut picked = None;
    chart_grid(ui, 3, |ui, i, size| {
        let hit = match i {
            0 => skill_strips(ui, size, snap, followed_id),
            1 => {
                skill_by_age(ui, size, snap);
                None
            }
            _ => relationship_graph(ui, size, snap, followed_id),
        };
        picked = picked.or(hit);
    });
    picked
}

/// The engine's skill floor and ceiling: 50 is untrained, 150 is the most anyone reaches.
const SKILL_MIN: f32 = 50.0;
const SKILL_MAX: f32 = 150.0;

type Skill = (&'static str, Color32, fn(&SkillPoint) -> f32);
const SKILLS: [Skill; 7] = [
    ("Picking", BLUE, |s| s.forage),
    ("Fishing", TEAL, |s| s.fish),
    ("Hunting", PINK, |s| s.hunt),
    ("Trapping", VIOLET, |s| s.trap),
    ("Building", AMBER, |s| s.build),
    ("Wood", ORANGE, |s| s.wood),
    ("Axes", GREEN, |s| s.craft),
];

/// Height (0 bottom, 1 top) of a skill on its strip. Each skill stands alone, so a person can be
/// high on all of them or low on all of them.
fn skill_height(value: f32) -> f32 {
    ((value - SKILL_MIN) / (SKILL_MAX - SKILL_MIN)).clamp(0.0, 1.0)
}

/// Side steps that keep equal values in a strip from covering each other: 0, 1, -1, 2, -2...
fn swarm_steps(heights_px: &[f32], dot: f32) -> Vec<i32> {
    let mut order: Vec<usize> = (0..heights_px.len()).collect();
    order.sort_by(|&a, &b| heights_px[a].total_cmp(&heights_px[b]).then(a.cmp(&b)));
    let mut steps = vec![0; heights_px.len()];
    let mut last: BTreeMap<i32, f32> = BTreeMap::new();
    for i in order {
        let y = heights_px[i];
        let mut n = 0;
        let step = loop {
            let s = if n % 2 == 1 { (n + 1) / 2 } else { -(n / 2) };
            if last.get(&s).is_none_or(|&below| y - below >= dot) {
                break s;
            }
            n += 1;
        };
        last.insert(step, y);
        steps[i] = step;
    }
    steps
}

fn skill_strips(
    ui: &mut Ui,
    size: Vec2,
    snap: &LiveSnapshot,
    followed_id: Option<usize>,
) -> Option<usize> {
    const DOT: f32 = 4.0;
    let mut picked = None;
    chart_card(
        ui,
        size,
        "Skills",
        "one dot a person in each column, with the median",
        |ui, left| {
            let (rect, resp) = ui.allocate_exact_size(left, Sense::click());
            let painter = ui.painter_at(rect);
            let small = FontId::proportional(10.5);
            let plot = Rect::from_min_max(
                rect.min + Vec2::new(72.0, 10.0),
                rect.max - Vec2::new(8.0, 32.0),
            );
            for (value, label) in [(150.0, "150 best"), (100.0, "100"), (50.0, "50 untrained")] {
                let y = plot.bottom() - skill_height(value) * plot.height();
                painter.hline(plot.x_range(), y, Stroke::new(1.0, BORDER_COL));
                let at = Pos2::new(plot.left() - 6.0, y);
                painter.text(at, Align2::RIGHT_CENTER, label, small.clone(), INK_MUTED);
            }
            let col_w = plot.width() / SKILLS.len() as f32;
            let people = &snap.skill_points;
            let mut dots = vec![[Pos2::ZERO; SKILLS.len()]; people.len()];
            for (k, (name, _, get)) in SKILLS.iter().enumerate() {
                let cx = plot.left() + col_w * (k as f32 + 0.5);
                let heights: Vec<f32> = people
                    .iter()
                    .map(|s| skill_height(get(s)) * plot.height())
                    .collect();
                let steps = swarm_steps(&heights, DOT * 2.0);
                let widest = steps.iter().map(|s| s.abs()).max().unwrap_or(0).max(1) as f32;
                let pitch = (DOT * 2.0 + 1.0).min(col_w * 0.45 / widest);
                for (i, (h, s)) in heights.iter().zip(&steps).enumerate() {
                    dots[i][k] = Pos2::new(cx + *s as f32 * pitch, plot.bottom() - h);
                }
                let values: Vec<f64> = people.iter().map(|s| f64::from(get(s))).collect();
                let (_, median, _) = min_median_max(&values);
                painter.text(
                    Pos2::new(cx, rect.bottom() - 14.0),
                    Align2::CENTER_CENTER,
                    format!("{name}\n{median:.0}"),
                    small.clone(),
                    INK_MAIN,
                );
                let y = plot.bottom() - skill_height(median as f32) * plot.height();
                let span = (cx - col_w * 0.45)..=(cx + col_w * 0.45);
                painter.hline(span, y, Stroke::new(1.5, INK_MUTED));
            }
            for (s, at) in people.iter().zip(&dots) {
                let [r, g, b] = group_rgb_u8(s.group_id);
                for &pos in at {
                    let edge = Stroke::new(1.0, CARD_INNER);
                    painter.circle(pos, DOT, Color32::from_rgb(r, g, b), edge);
                }
            }
            // One person's skills, joined, for the followed and the hovered person.
            let hovered = resp.hover_pos().and_then(|at| nearest_dot(&dots, at));
            let followed = people.iter().position(|s| Some(s.id) == followed_id);
            for (who, color) in [(followed, SELECTED), (hovered, Color32::WHITE)] {
                if let Some(i) = who {
                    painter.line(dots[i].to_vec(), Stroke::new(1.5, color));
                    for &pos in &dots[i] {
                        painter.circle_stroke(pos, DOT + 1.5, Stroke::new(1.5, color));
                    }
                }
            }
            if let Some(i) = hovered {
                let s = &people[i];
                if resp.clicked() {
                    picked = Some(s.id);
                }
                let each = SKILLS.map(|(name, _, get)| format!("{name} {:.0}", get(s)));
                resp.on_hover_text_at_pointer(format!(
                    "Forager {}, {:.0} years\n{}\nClick to follow",
                    s.id + 1,
                    s.age_years,
                    each.join("\n"),
                ));
            }
        },
    );
    picked
}

fn nearest_dot(dots: &[[Pos2; SKILLS.len()]], at: Pos2) -> Option<usize> {
    dots.iter()
        .enumerate()
        .flat_map(|(i, ps)| ps.iter().map(move |p| (i, p.distance_sq(at))))
        .filter(|&(_, d)| d <= 144.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

fn skill_by_age(ui: &mut Ui, size: Vec2, snap: &LiveSnapshot) {
    chart_card(ui, size, "Skill by age", "now, age in years", |ui, left| {
        let left = legend_row(ui, left, SKILLS.iter().map(|s| (s.0, s.1)));
        base_plot("Skill by age", left)
            .include_x(0.0)
            .include_y(f64::from(SKILL_MIN))
            .include_y(f64::from(SKILL_MAX))
            .show(ui, |p| {
                for (name, color, get) in SKILLS {
                    let pts: Vec<[f64; 2]> = snap
                        .skill_points
                        .iter()
                        .map(|s| [f64::from(s.age_years), f64::from(get(s))])
                        .collect();
                    p.points(Points::new(name, pts).color(color).radius(3.5));
                }
            });
    });
}

fn relationship_graph(
    ui: &mut Ui,
    size: Vec2,
    snap: &LiveSnapshot,
    followed_id: Option<usize>,
) -> Option<usize> {
    let mut picked = None;
    chart_card(
        ui,
        size,
        "Relationships",
        "by camp, thicker is closer, red is a grievance",
        |ui, left| {
            let (rect, resp) = ui.allocate_exact_size(left, Sense::click());
            let painter = ui.painter_at(rect);
            let mut ordered: Vec<(usize, usize, Option<usize>)> = snap
                .persons
                .iter()
                .map(|p| (p.group_id.unwrap_or(usize::MAX), p.id, p.group_id))
                .collect();
            ordered.sort_unstable();
            let n = ordered.len().max(1) as f32;
            let radius = (rect.width().min(rect.height()) * 0.5 - 12.0).max(20.0);
            let nodes: BTreeMap<usize, Pos2> = ordered
                .iter()
                .enumerate()
                .map(|(i, &(_, id, _))| {
                    let a = i as f32 / n * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                    (id, rect.center() + Vec2::angled(a) * radius)
                })
                .collect();
            let nearest = |at: Pos2| {
                nodes
                    .iter()
                    .map(|(&id, p)| (id, p.distance_sq(at)))
                    .filter(|&(_, d)| d <= 144.0)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(id, _)| id)
            };
            let hovered = resp.hover_pos().and_then(nearest);
            let focus = hovered.or(followed_id.filter(|id| nodes.contains_key(id)));
            for edge in &snap.tie_edges {
                let (Some(&a), Some(&b)) = (nodes.get(&edge.a), nodes.get(&edge.b)) else {
                    continue;
                };
                let thick = (0.6 + edge.familiarity as f32 / 180.0).clamp(0.6, 3.2);
                let g_t = (edge.grievance as f32 / 100.0).clamp(0.0, 1.0);
                let alpha = if focus.is_some_and(|f| f != edge.a && f != edge.b) {
                    22
                } else if g_t > 0.2 {
                    200
                } else {
                    120
                };
                let color = Color32::from_rgba_unmultiplied(
                    (70.0 + 165.0 * g_t) as u8,
                    (135.0 - 85.0 * g_t) as u8,
                    (145.0 - 95.0 * g_t) as u8,
                    alpha,
                );
                painter.line_segment([a, b], Stroke::new(thick, color));
            }
            for &(_, id, group) in &ordered {
                let pos = nodes[&id];
                let [r, g, b] = group_rgb_u8(group);
                let edge = Stroke::new(1.0, CARD_INNER);
                painter.circle(pos, 4.5, Color32::from_rgb(r, g, b), edge);
                if followed_id == Some(id) {
                    painter.circle_stroke(pos, 7.5, Stroke::new(1.6, SELECTED));
                }
            }
            if let Some(id) = hovered {
                if resp.clicked() {
                    picked = Some(id);
                }
                resp.on_hover_text_at_pointer(format!("Forager {}\nClick to follow", id + 1));
            }
        },
    );
    picked
}

fn kpi_chip(ui: &mut Ui, label: &str, value: &str) {
    UiFrame::new()
        .fill(CARD_INNER)
        .corner_radius(CornerRadius::same(4))
        .stroke(Stroke::new(1.0, BORDER_COL))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).small().color(INK_MUTED));
                ui.label(RichText::new(value).small().strong().color(INK_MAIN));
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skills_are_independent_heights_not_shares() {
        assert_eq!(skill_height(150.0), 1.0);
        assert_eq!(skill_height(100.0), 0.5);
        assert_eq!(skill_height(50.0), 0.0);
    }

    #[test]
    fn equal_skills_spread_sideways() {
        assert_eq!(swarm_steps(&[10.0, 10.0, 10.0, 40.0], 8.0), [0, 1, -1, 0]);
    }
}
