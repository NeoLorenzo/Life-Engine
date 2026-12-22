//! Skill badges: a round cloth patch with a picture for everything people know how to do. One that
//! somebody invented has a gold rim and a star, one they learned a stitched rim.

use std::f32::consts::{PI, TAU};

use eframe::egui::{
    self, Color32, CornerRadius, FontId, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui,
    Vec2,
};
use valley_core::lore::{How, Learned, Lore, Skill};

use crate::feed::time_label;
use crate::icons::{Icon, draw_icon};
use crate::snapshot::{LiveSnapshot, SkillSpread};
use crate::ui::{BORDER_COL, CARD_INNER, INK_MAIN, INK_MUTED};

pub const GOLD: Color32 = Color32::from_rgb(242, 196, 80);
const THREAD: Color32 = Color32::from_rgb(246, 238, 218);
const LOST: Color32 = Color32::from_rgb(228, 106, 112);

// The cloth, by what the skill is for.
const FOOD: Color32 = Color32::from_rgb(58, 112, 72);
const FIRE: Color32 = Color32::from_rgb(158, 70, 50);
const STONE: Color32 = Color32::from_rgb(62, 90, 138);
const FIBRE: Color32 = Color32::from_rgb(138, 98, 34);
const HOME: Color32 = Color32::from_rgb(112, 72, 118);

/// The picture for a skill.
pub const fn skill_icon(skill: Skill) -> Icon {
    match skill {
        Skill::Nuts => Icon::Nut,
        Skill::Fire => Icon::Fire,
        Skill::Berries => Icon::Berries,
        Skill::HandFishing => Icon::CaughtByHand,
        Skill::FishSpear => Icon::Spear,
        Skill::Spit => Icon::Cook,
        Skill::Flakes => Icon::Flake,
        Skill::Bark => Icon::Bark,
        Skill::Cord => Icon::Cord,
        Skill::Tray => Icon::Tray,
        Skill::Strap => Icon::Strap,
        Skill::Rack => Icon::Rack,
        Skill::Floor => Icon::Platform,
        Skill::LeafBed => Icon::LeafBed,
        Skill::FlakedAxe => Icon::FlakedAxe,
        Skill::TranchetAxe => Icon::TranchetAxe,
        Skill::GroundAxe => Icon::GroundAxe,
        Skill::Hut => Icon::Hut,
        Skill::Traps => Icon::Trap,
        Skill::SoftSkins => Icon::Skin,
    }
}

const fn cloth(skill: Skill) -> Color32 {
    match skill {
        Skill::Nuts | Skill::Berries | Skill::HandFishing | Skill::FishSpear | Skill::Traps => FOOD,
        Skill::Fire | Skill::Spit | Skill::Rack => FIRE,
        Skill::Flakes | Skill::FlakedAxe | Skill::TranchetAxe | Skill::GroundAxe => STONE,
        Skill::Bark | Skill::Cord | Skill::Tray | Skill::Strap => FIBRE,
        Skill::Floor | Skill::LeafBed | Skill::Hut | Skill::SoftSkins => HOME,
    }
}

/// How a badge is made up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Badge {
    Invented,
    Learned,
    /// Nobody has it, or they have no more than the idea.
    Empty,
}

impl Badge {
    const fn of(how: How) -> Self {
        match how {
            How::Invented => Self::Invented,
            How::Start | How::Seen | How::Shown | How::Parent => Self::Learned,
        }
    }
}

fn circle(at: Pos2, r: f32, a: f32) -> Pos2 {
    at + Vec2::new(a.sin(), -a.cos()) * r
}

/// Short stitches round a circle.
fn stitches(painter: &Painter, at: Pos2, r: f32, stroke: Stroke) {
    let n = (TAU * r / 5.0).round().max(8.0);
    for i in 0..n as usize {
        let a = i as f32 * TAU / n;
        painter.line_segment(
            [circle(at, r, a), circle(at, r, a + 0.55 * TAU / n)],
            stroke,
        );
    }
}

fn star(painter: &Painter, at: Pos2, r: f32, colour: Color32) {
    for i in 0..5 {
        let a = i as f32 * TAU / 5.0;
        let points = vec![
            at,
            circle(at, r * 0.45, a - PI / 5.0),
            circle(at, r, a),
            circle(at, r * 0.45, a + PI / 5.0),
        ];
        painter.add(Shape::convex_polygon(points, colour, Stroke::NONE));
    }
}

/// A badge `2 * r` wide, its star included.
pub fn draw_badge(painter: &Painter, at: Pos2, r: f32, skill: Skill, badge: Badge) {
    let icon = |colour| {
        let box_ = Rect::from_center_size(at, Vec2::splat(r * 1.1));
        draw_icon(painter, box_, skill_icon(skill), colour);
    };
    let k = r / 22.0;
    match badge {
        Badge::Empty => {
            stitches(painter, at, r - 1.5 * k, Stroke::new(1.0, BORDER_COL));
            icon(Color32::from_rgb(92, 103, 121));
        }
        Badge::Learned => {
            painter.circle_filled(at, r, cloth(skill));
            stitches(
                painter,
                at,
                r - 3.0 * k,
                Stroke::new(1.3 * k, THREAD.gamma_multiply(0.6)),
            );
            icon(THREAD);
        }
        Badge::Invented => {
            painter.circle_filled(at, r, cloth(skill));
            painter.circle_stroke(at, r - 1.5 * k, Stroke::new(3.0 * k, GOLD));
            icon(THREAD);
            let corner = circle(at, r * 0.92, 0.25 * PI);
            painter.circle_filled(corner, 7.6 * k, CARD_INNER);
            star(painter, corner, 7.0 * k, GOLD);
        }
    }
}

fn title(skill: Skill) -> String {
    let name = skill.name();
    name[..1].to_uppercase() + &name[1..]
}

fn person(id: usize) -> String {
    format!("Forager {}", id + 1)
}

/// How somebody came by a skill, in words.
fn told(l: &Learned) -> String {
    match (l.how, l.from) {
        (How::Start, _) => "Knew it on arrival".to_string(),
        (How::Invented, _) => "Invented it themselves".to_string(),
        (_, None) => "Learned it from seeing one".to_string(),
        (How::Seen, Some(id)) => format!("Learned it from watching {}", person(id)),
        (How::Shown, Some(id)) => format!("Shown how by {} at the fire", person(id)),
        (How::Parent, Some(id)) => format!("Learned it from their parent, {}", person(id)),
    }
}

/// The badges of one person, and below them how many of all there are.
pub fn person_badges(ui: &mut Ui, lore: &Lore) {
    const R: f32 = 21.0;
    let known = lore.known_set().iter().count();
    let invented = |s: &Skill| lore.learned(*s).is_some_and(|l| l.how == How::Invented);
    let own = Skill::ALL.iter().filter(|s| invented(s)).count();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Skills").strong().color(INK_MAIN));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if own > 0 {
                ui.label(RichText::new(format!("{own} invented")).small().color(GOLD));
            }
            let all = format!("{known} of {}", Skill::COUNT);
            ui.label(RichText::new(all).small().color(INK_MUTED));
        });
    });
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for skill in Skill::ALL.into_iter().filter(|&s| lore.has_idea(s)) {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(R * 2.0), Sense::hover());
            let learned = lore.learned(skill);
            let badge = learned.map_or(Badge::Empty, |l| Badge::of(l.how));
            draw_badge(ui.painter(), rect.center(), R, skill, badge);
            response.on_hover_ui(|ui| {
                ui.label(RichText::new(title(skill)).strong().color(INK_MAIN));
                match learned {
                    Some(l) => {
                        ui.label(RichText::new(told(&l)).color(INK_MAIN));
                        if l.how != How::Start {
                            ui.label(RichText::new(time_label(l.minute.0)).color(INK_MUTED));
                        }
                    }
                    None => {
                        let text = "Has the idea, but no try has worked yet";
                        ui.label(RichText::new(text).color(INK_MUTED));
                    }
                }
            });
        }
    });
}

const CELL_W: f32 = 250.0;
const CELL_H: f32 = 74.0;
const GAP: f32 = 8.0;

/// Every skill there is: who found it first and when, and how many know it now. Returns the finder
/// of the one clicked.
pub fn draw_inventions_tab(ui: &mut Ui, snap: &LiveSnapshot) -> Option<usize> {
    let mut picked = None;
    let found = snap
        .skill_spread
        .iter()
        .filter(|s| s.first.is_some())
        .count();
    ui.horizontal(|ui| {
        let head = format!("{found} of {} skills found", snap.skill_spread.len());
        ui.label(RichText::new(head).strong().color(INK_MAIN));
        let text = "A gold rim marks a skill somebody here invented. The bar shows how many of the living know it.";
        ui.label(RichText::new(text).small().color(INK_MUTED));
    });
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(GAP);
            let width = ui.available_width();
            let cols = (((width + GAP) / (CELL_W + GAP)) as usize).clamp(1, 5);
            let w = (width - GAP * (cols - 1) as f32) / cols as f32;
            for row in snap.skill_spread.chunks(cols) {
                ui.horizontal(|ui| {
                    for spread in row {
                        if skill_cell(ui, Vec2::new(w, CELL_H), spread, snap.living) {
                            picked = spread.first.map(|(id, _)| id);
                        }
                    }
                });
            }
        });
    picked
}

/// One skill of the valley. Returns whether it was clicked.
fn skill_cell(ui: &mut Ui, size: Vec2, spread: &SkillSpread, living: usize) -> bool {
    const R: f32 = 23.0;
    const TEXT_LEFT: f32 = 66.0;
    let first = spread.first;
    let sense = if first.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let edge = if first.is_some() && response.hovered() {
        INK_MUTED
    } else {
        BORDER_COL
    };
    if first.is_some() {
        painter.rect_filled(rect, CornerRadius::same(4), CARD_INNER);
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    let badge = first.map_or(Badge::Empty, |(_, l)| Badge::of(l.how));
    let at = Pos2::new(rect.left() + 34.0, rect.center().y);
    draw_badge(&painter, at, R, spread.skill, badge);
    let write = |y: f32, words: String, size: f32, colour: Color32| {
        let at = Pos2::new(rect.left() + TEXT_LEFT, rect.top() + y);
        painter.text(
            at,
            egui::Align2::LEFT_TOP,
            words,
            FontId::proportional(size),
            colour,
        );
    };
    let Some((id, l)) = first else {
        write(20.0, title(spread.skill), 13.5, INK_MUTED);
        write(39.0, "Not found yet".to_string(), 11.5, INK_MUTED);
        return false;
    };
    write(9.0, title(spread.skill), 13.5, INK_MAIN);
    let (by, colour) = match l.how {
        How::Start => ("Known on arrival".to_string(), INK_MUTED),
        _ => {
            let day = time_label(l.minute.0);
            let day = day.split(" · ").next().unwrap_or_default().to_lowercase();
            (format!("{}, {day}", person(id)), GOLD)
        }
    };
    write(27.0, by, 11.5, colour);
    let bar = Rect::from_min_max(
        Pos2::new(rect.left() + TEXT_LEFT, rect.bottom() - 21.0),
        Pos2::new(rect.right() - 62.0, rect.bottom() - 15.0),
    );
    painter.rect_filled(bar, CornerRadius::same(3), BORDER_COL);
    let share = spread.knowers as f32 / living.max(1) as f32;
    let mut filled = bar;
    filled.set_width(bar.width() * share);
    painter.rect_filled(filled, CornerRadius::same(3), INK_MAIN);
    let (count, colour) = match spread.knowers {
        0 => ("Lost".to_string(), LOST),
        n => (format!("{n} of {living}"), INK_MAIN),
    };
    painter.text(
        Pos2::new(rect.right() - 10.0, bar.center().y),
        egui::Align2::RIGHT_CENTER,
        count,
        FontId::proportional(11.5),
        colour,
    );
    response
        .on_hover_ui(|ui| {
            ui.label(RichText::new(title(spread.skill)).strong().color(INK_MAIN));
            let by = match l.how {
                How::Start => "Everybody knew it on arrival".to_string(),
                _ => format!("{} invented it", person(id)),
            };
            ui.label(RichText::new(by).color(INK_MAIN));
            if l.how != How::Start {
                ui.label(RichText::new(time_label(l.minute.0)).color(INK_MUTED));
            }
            if spread.knowers == 0 {
                ui.label(RichText::new("Nobody alive knows it any more").color(LOST));
            }
        })
        .clicked()
}

/// Somebody has just invented something.
#[derive(Debug, Clone, Copy)]
pub struct Mark {
    pub forager_id: usize,
    pub skill: Skill,
    pub minute: i64,
    /// When it came on the screen, on the app's clock.
    pub shown_s: f64,
}

/// How long a mark stays over someone's head, in seconds of watching.
pub const MARK_S: f64 = 8.0;

/// The badge of a new invention over the head at `head`, with what it is beside it from near by.
pub fn draw_mark(painter: &Painter, head: Pos2, mark: &Mark, age_s: f64, near: bool) {
    const R: f32 = 19.0;
    let up = (age_s as f32 / 0.35).clamp(0.0, 1.0);
    let seen = ((MARK_S - age_s) as f32 / 1.2).clamp(0.0, 1.0) * up;
    let at = head - Vec2::new(0.0, R + 12.0 + 10.0 * up);
    let mut painter = painter.clone();
    painter.multiply_opacity(seen);
    painter.add(Shape::convex_polygon(
        vec![
            at + Vec2::new(-5.0, R - 1.0),
            at + Vec2::new(5.0, R - 1.0),
            at + Vec2::new(0.0, R + 8.0),
        ],
        GOLD,
        Stroke::NONE,
    ));
    if near {
        let words = format!("Invented {}", mark.skill.name());
        let ink = painter.layout_no_wrap(words, FontId::proportional(13.0), INK_MAIN);
        let left = at + Vec2::new(R + 8.0, -ink.size().y * 0.5);
        let back = Rect::from_min_size(left, ink.size()).expand2(Vec2::new(8.0, 5.0));
        painter.rect_filled(back, CornerRadius::same(4), Color32::from_rgb(15, 18, 24));
        painter.galley(left, ink, INK_MAIN);
    }
    draw_badge(&painter, at, R, mark.skill, Badge::Invented);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_skill_has_a_picture_of_its_own() {
        let mut seen = Vec::new();
        for skill in Skill::ALL {
            let icon = skill_icon(skill);
            assert!(!seen.contains(&icon), "{skill:?}");
            seen.push(icon);
        }
    }
}
