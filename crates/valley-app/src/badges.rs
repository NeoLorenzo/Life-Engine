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
use crate::snapshot::LiveSnapshot;
use crate::tree::lay_out;
use crate::ui::{BORDER_COL, CARD_INNER, INK_MAIN, INK_MUTED};

pub const GOLD: Color32 = Color32::from_rgb(242, 196, 80);
const THREAD: Color32 = Color32::from_rgb(246, 238, 218);
/// The line between two skills that somebody found.
const WAY: Color32 = Color32::from_rgb(122, 138, 160);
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
        Skill::Fire => Icon::Fire,
        Skill::FishSpear => Icon::FishSpear,
        Skill::DiggingStick => Icon::DiggingStick,
        Skill::Leaching => Icon::Acorn,
        Skill::Mushrooms => Icon::Mushroom,
        Skill::Spear => Icon::Spear,
        Skill::Hunting => Icon::Deer,
        Skill::Bow => Icon::Bow,
        Skill::Arrows => Icon::Arrow,
        Skill::Shooting => Icon::Shooting,
        Skill::Spit => Icon::Cook,
        Skill::Flakes => Icon::Flake,
        Skill::Bark => Icon::Bark,
        Skill::Cord => Icon::Cord,
        Skill::Tray => Icon::Tray,
        Skill::Strap => Icon::Strap,
        Skill::Rack => Icon::Rack,
        Skill::Floor => Icon::Platform,
        Skill::Crib => Icon::Store,
        Skill::FlakedAxe => Icon::FlakedAxe,
        Skill::TranchetAxe => Icon::TranchetAxe,
        Skill::GroundAxe => Icon::GroundAxe,
        Skill::LeanTo => Icon::LeanTo,
        Skill::BarkHut => Icon::BarkHut,
        Skill::PostHouse => Icon::Hut,
        Skill::Traps => Icon::Trap,
        Skill::Baskets => Icon::Basket,
        Skill::Nets => Icon::Net,
        Skill::Nooses => Icon::Duck,
        Skill::SoftSkins => Icon::Skin,
        Skill::Cape => Icon::Cape,
        Skill::Awl => Icon::Awl,
        Skill::Sinew => Icon::Sinew,
        Skill::Leggings => Icon::Leggings,
        Skill::Shoes => Icon::Shoes,
        Skill::Needle => Icon::Needle,
        Skill::Tunic => Icon::Tunic,
        Skill::Bucket => Icon::Bucket,
    }
}

const fn cloth(skill: Skill) -> Color32 {
    match skill {
        Skill::FishSpear
        | Skill::DiggingStick
        | Skill::Leaching
        | Skill::Mushrooms
        | Skill::Traps
        | Skill::Baskets
        | Skill::Nets
        | Skill::Nooses
        | Skill::Spear
        | Skill::Hunting
        | Skill::Bow
        | Skill::Arrows
        | Skill::Shooting => FOOD,
        Skill::Fire | Skill::Spit | Skill::Rack => FIRE,
        Skill::Flakes | Skill::FlakedAxe | Skill::TranchetAxe | Skill::GroundAxe => STONE,
        Skill::Bark | Skill::Cord | Skill::Tray | Skill::Strap | Skill::Bucket => FIBRE,
        Skill::Floor
        | Skill::Crib
        | Skill::LeanTo
        | Skill::BarkHut
        | Skill::PostHouse
        | Skill::SoftSkins
        | Skill::Cape
        | Skill::Leggings
        | Skill::Shoes
        | Skill::Tunic => HOME,
        Skill::Awl | Skill::Sinew | Skill::Needle => FIBRE,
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
        (How::Start, _) => "Knows it from birth".to_string(),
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
    let known = lore.known_set();
    let next: Vec<Skill> = Skill::ALL
        .into_iter()
        .filter(|&s| !lore.has_idea(s) && known.allows(s))
        .collect();
    if next.is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.label(RichText::new("Could learn next").small().color(INK_MUTED));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
        for skill in next {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
            draw_badge(ui.painter(), rect.center(), 15.0, skill, Badge::Empty);
            response.on_hover_text(title(skill));
        }
    });
}

const CELL_H: f32 = 32.0;
const ROW_H: f32 = 37.0;
/// Room between two columns for the lines that join them.
const GUTTER: f32 = 30.0;

/// A skill as the tree shows it.
struct Node {
    skill: Skill,
    first: Option<(usize, Learned)>,
    knowers: usize,
    /// Where in the tree the skills stand that it needs.
    needs: Vec<usize>,
}

/// What leads to what, who found each skill first and when, and how many know it now. Returns the
/// finder of the one clicked.
pub fn draw_inventions_tab(ui: &mut Ui, snap: &LiveSnapshot) -> Option<usize> {
    let nodes: Vec<Node> = snap
        .skill_spread
        .iter()
        .map(|s| Node {
            skill: s.skill,
            first: s.first,
            knowers: s.knowers,
            needs: s.skill.needs().iter().map(|&n| n as usize).collect(),
        })
        .collect();
    let found = nodes.iter().filter(|n| n.first.is_some()).count();
    ui.horizontal(|ui| {
        let head = format!("{found} of {} skills found", nodes.len());
        ui.label(RichText::new(head).strong().color(INK_MAIN));
        let text = "Each leads to those on its right. From birth everyone can gather nuts and berries, catch fish by hand, eat raw food and sleep on leaves.";
        ui.label(RichText::new(text).small().color(INK_MUTED));
    });
    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| draw_tree(ui, &nodes, snap.living))
        .inner
}

fn draw_tree(ui: &mut Ui, nodes: &[Node], living: usize) -> Option<usize> {
    let needs: Vec<Vec<usize>> = nodes.iter().map(|n| n.needs.clone()).collect();
    let spots = lay_out(&needs);
    let columns = spots.iter().map(|s| s.column + 1).max().unwrap_or(1) as f32;
    let rows = spots.iter().map(|s| s.row + 1).max().unwrap_or(1) as f32;
    let width = ui.available_width() - 14.0;
    let cell_w = ((width - GUTTER * (columns - 1.0)) / columns).clamp(220.0, 300.0);
    let size = Vec2::new(
        columns * cell_w + (columns - 1.0) * GUTTER,
        rows * ROW_H - (ROW_H - CELL_H),
    );
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    let cells: Vec<Rect> = spots
        .iter()
        .map(|s| {
            let corner = Vec2::new(s.column as f32 * (cell_w + GUTTER), s.row as f32 * ROW_H);
            Rect::from_min_size(area.min + corner, Vec2::new(cell_w, CELL_H))
        })
        .collect();
    // The ways on to what nobody has found go under those already gone.
    for lit in [false, true] {
        for (i, spot) in spots.iter().enumerate() {
            if nodes[i].first.is_some() != lit {
                continue;
            }
            let stroke = if lit {
                Stroke::new(1.6, WAY)
            } else {
                Stroke::new(1.0, BORDER_COL)
            };
            if let Some(from) = spot.parent {
                join(ui.painter(), cells[from], cells[i], stroke);
            }
        }
    }
    let mut picked = None;
    for (i, node) in nodes.iter().enumerate() {
        let missing = node.needs.iter().find(|&&n| nodes[n].first.is_none());
        let missing = missing.map(|&n| nodes[n].skill);
        let next: Vec<&str> = (0..nodes.len())
            .filter(|&j| spots[j].parent == Some(i) || spots[j].also.contains(&i))
            .map(|j| nodes[j].skill.name())
            .collect();
        let also: Vec<Skill> = spots[i].also.iter().map(|&n| nodes[n].skill).collect();
        let id = ui.scope_id().with(("skill", i));
        if skill_cell(ui, id, cells[i], node, missing, &also, &next, living) {
            picked = node.first.map(|(id, _)| id);
        }
    }
    picked
}

/// The line from one skill to another it leads to: out, down and across.
fn join(painter: &Painter, from: Rect, to: Rect, stroke: Stroke) {
    const BEND: f32 = 6.0;
    let (a, b) = (from.right_center(), to.left_center());
    let x = b.x - GUTTER * 0.5;
    let down = b.y - a.y;
    if down.abs() < 1.0 {
        painter.line_segment([a, b], stroke);
        return;
    }
    let bend = BEND.min(down.abs() * 0.5) * down.signum();
    painter.line_segment([a, Pos2::new(x, a.y)], stroke);
    painter.line_segment([Pos2::new(x, a.y), Pos2::new(x, b.y - bend)], stroke);
    let corner = [
        Pos2::new(x, b.y - bend),
        Pos2::new(x, b.y),
        Pos2::new(x + BEND, b.y),
    ];
    painter.add(Shape::QuadraticBezier(
        egui::epaint::QuadraticBezierShape::from_points_stroke(
            corner,
            false,
            Color32::TRANSPARENT,
            stroke,
        ),
    ));
    painter.line_segment([Pos2::new(x + BEND, b.y), b], stroke);
}

/// One skill of the valley. `missing` is what somebody has to find before it, and `also` what it
/// needs besides the one it hangs from, shown by its picture. Returns whether it was clicked.
#[allow(clippy::too_many_arguments)]
fn skill_cell(
    ui: &Ui,
    id: egui::Id,
    rect: Rect,
    node: &Node,
    missing: Option<Skill>,
    also: &[Skill],
    next: &[&str],
    living: usize,
) -> bool {
    const R: f32 = 14.0;
    const TEXT_LEFT: f32 = 40.0;
    let first = node.first;
    let sense = if first.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    let edge = if response.hovered() {
        INK_MUTED
    } else {
        BORDER_COL
    };
    let ground = if first.is_some() {
        CARD_INNER
    } else {
        ui.visuals().panel_fill
    };
    painter.rect_filled(rect, CornerRadius::same(4), ground);
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    let badge = first.map_or(Badge::Empty, |(_, l)| Badge::of(l.how));
    let at = Pos2::new(rect.left() + 20.0, rect.center().y);
    draw_badge(&painter, at, R, node.skill, badge);
    let write = |y: f32, words: String, size: f32, colour: Color32| {
        let at = Pos2::new(rect.left() + TEXT_LEFT, rect.top() + y);
        painter.text(
            at,
            egui::Align2::LEFT_CENTER,
            words,
            FontId::proportional(size),
            colour,
        );
    };
    for (i, &skill) in also.iter().enumerate() {
        let at = rect.right_top() + Vec2::new(-14.0 - 15.0 * i as f32, 10.0);
        let box_ = Rect::from_center_size(at, Vec2::splat(12.0));
        draw_icon(&painter, box_, skill_icon(skill), INK_MUTED);
    }
    let head = if first.is_some() { INK_MAIN } else { INK_MUTED };
    write(10.5, title(node.skill), 12.5, head);
    let (below, colour) = match (first, missing) {
        (Some((_, l)), _) if l.how == How::Start => ("Known from birth".to_string(), INK_MUTED),
        (Some((id, l)), _) => {
            let day = time_label(l.minute.0);
            let day = day.split(" · ").next().unwrap_or_default().to_lowercase();
            (format!("{}, {day}", person(id)), GOLD)
        }
        (None, None) => ("Not found yet".to_string(), INK_MUTED),
        (None, Some(skill)) => (format!("Needs {} first", skill.name()), INK_MUTED),
    };
    write(23.0, below, 10.5, colour);
    if first.is_some() {
        let (count, colour) = match node.knowers {
            0 => ("Lost".to_string(), LOST),
            n => (format!("{n} of {living}"), INK_MAIN),
        };
        painter.text(
            Pos2::new(rect.right() - 8.0, rect.top() + 23.0),
            egui::Align2::RIGHT_CENTER,
            count,
            FontId::proportional(10.5),
            colour,
        );
    }
    response
        .on_hover_ui(|ui| {
            ui.label(RichText::new(title(node.skill)).strong().color(INK_MAIN));
            match first {
                Some((_, l)) if l.how == How::Start => {
                    ui.label(RichText::new("Everybody knows it from birth").color(INK_MAIN));
                }
                Some((id, l)) => {
                    let by = format!("{} invented it", person(id));
                    ui.label(RichText::new(by).color(INK_MAIN));
                    ui.label(RichText::new(time_label(l.minute.0)).color(INK_MUTED));
                    let now = format!("{} of {living} know it now", node.knowers);
                    ui.label(RichText::new(now).color(INK_MUTED));
                    if node.knowers == 0 {
                        ui.label(RichText::new("Nobody alive knows it any more").color(LOST));
                    }
                }
                None => {
                    ui.label(RichText::new("Nobody has found it yet").color(INK_MUTED));
                }
            }
            if !also.is_empty() {
                let names: Vec<&str> = also.iter().map(|s| s.name()).collect();
                let text = format!("Also needs {}", names.join(", "));
                ui.label(RichText::new(text).color(INK_MUTED));
            }
            if !next.is_empty() {
                let text = format!("Leads to {}", next.join(", "));
                ui.label(RichText::new(text).color(INK_MUTED));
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
