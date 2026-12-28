//! Small line drawings for the events list, made with egui's painter on a 16 by 16 grid.

use std::f32::consts::{PI, TAU};

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke};

pub const ICON_SIZE: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Icon {
    // Camps.
    Tent,
    TentMoved,
    TentGone,
    Split,
    Join,
    Leave,
    Hut,
    // Families.
    Heart,
    Pregnant,
    Baby,
    // Deaths, by cause.
    Starved,
    Thirst,
    StarvedAndThirst,
    Ill,
    Frozen,
    Grave,
    // The land.
    Leaf,
    // The sky.
    Snow,
    Rain,
    Sun,
    // Things made and traded.
    Axe,
    Swap,
    Food,
    Wood,
    Refused,
    Store,
    // What people set out to do.
    Water,
    Moon,
    Fire,
    Berries,
    Nut,
    Fish,
    Stone,
    People,
    Walk,
    Wait,
    Cook,
    Rack,
    Trap,
    Hare,
    Skin,
    // What people know how to do.
    FishSpear,
    Flake,
    Bark,
    Cord,
    Tray,
    Bucket,
    Strap,
    Platform,
    FlakedAxe,
    TranchetAxe,
    GroundAxe,
    LeanTo,
    BarkHut,
    Spear,
    Bow,
    Arrow,
    Shooting,
    Deer,
    DiggingStick,
    Root,
    Acorn,
    Mushroom,
    Egg,
    Duck,
    Basket,
    Net,
    Cape,
    Awl,
    Sinew,
    Leggings,
    Shoes,
    Needle,
    Tunic,
}

/// Draws on a 16 by 16 grid laid over a square of the screen.
struct Pen<'a> {
    painter: &'a Painter,
    at: Pos2,
    scale: f32,
    stroke: Stroke,
}

impl Pen<'_> {
    fn pos(&self, (x, y): (f32, f32)) -> Pos2 {
        Pos2::new(self.at.x + x * self.scale, self.at.y + y * self.scale)
    }

    fn points(&self, points: &[(f32, f32)]) -> Vec<Pos2> {
        points.iter().map(|&p| self.pos(p)).collect()
    }

    fn line(&self, points: &[(f32, f32)]) {
        self.painter
            .add(Shape::line(self.points(points), self.stroke));
    }

    fn outline(&self, points: &[(f32, f32)]) {
        self.painter
            .add(Shape::closed_line(self.points(points), self.stroke));
    }

    /// A filled shape without hollows.
    fn solid(&self, points: &[(f32, f32)]) {
        self.painter.add(Shape::convex_polygon(
            self.points(points),
            self.stroke.color,
            Stroke::NONE,
        ));
    }

    fn ring(&self, x: f32, y: f32, r: f32) {
        self.painter
            .circle_stroke(self.pos((x, y)), r * self.scale, self.stroke);
    }

    fn dot(&self, x: f32, y: f32, r: f32) {
        self.painter
            .circle_filled(self.pos((x, y)), r * self.scale, self.stroke.color);
    }

    /// An arrow from one point to another; the head's arms are `head` long.
    fn arrow(&self, from: (f32, f32), to: (f32, f32), head: f32) {
        self.line(&[from, to]);
        let back = (from.1 - to.1).atan2(from.0 - to.0);
        let arm = |turn: f32| {
            let a = back + turn;
            (to.0 + head * a.cos(), to.1 + head * a.sin())
        };
        self.line(&[arm(0.7), to, arm(-0.7)]);
    }

    /// A tent standing on `y`, `w` wide.
    fn tent(&self, x: f32, y: f32, w: f32) {
        let h = w * 0.82;
        self.outline(&[(x, y), (x + w * 0.5, y - h), (x + w, y)]);
        self.line(&[
            (x + w * 0.34, y),
            (x + w * 0.5, y - h * 0.42),
            (x + w * 0.66, y),
        ]);
    }

    /// A handle from the bottom left, for an axe head at the top.
    fn haft(&self) {
        self.line(&[(3.0, 15.0), (10.0, 2.0)]);
    }

    /// A small solid fish in the middle of `(x, y)`, its nose to the left.
    fn small_fish(&self, x: f32, y: f32) {
        self.solid(&[
            (x - 4.4, y),
            (x - 2.0, y - 2.0),
            (x + 0.8, y - 1.8),
            (x + 2.6, y),
            (x + 0.8, y + 1.8),
            (x - 2.0, y + 2.0),
        ]);
        self.solid(&[(x + 2.0, y), (x + 4.8, y - 2.3), (x + 4.8, y + 2.3)]);
    }

    /// An open bowl with its rim at `y`.
    fn bowl(&self, y: f32) {
        let mut side = arc(8.0, y, 6.0, 0.0, PI);
        for p in &mut side {
            p.1 = y + (p.1 - y) * 0.95;
        }
        self.outline(&side);
    }

    /// A drop of water with its tip at `(x, y)` and a round part of radius `r`.
    fn drop(&self, x: f32, y: f32, r: f32) {
        let mut points = arc(x, y + r * 1.95, r, -0.55, PI + 0.55);
        points.push((x, y));
        self.outline(&points);
    }
}

/// Points along part of a circle, from one angle to another, clockwise from the right.
fn arc(x: f32, y: f32, r: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    const STEPS: usize = 14;
    (0..=STEPS)
        .map(|i| {
            let a = from + (to - from) * i as f32 / STEPS as f32;
            (x + r * a.cos(), y + r * a.sin())
        })
        .collect()
}

pub fn draw_icon(painter: &Painter, rect: Rect, icon: Icon, colour: Color32) {
    let scale = rect.width() / 16.0;
    let pen = Pen {
        painter,
        at: rect.min,
        scale,
        stroke: Stroke::new(1.4 * scale, colour),
    };
    match icon {
        Icon::Tent => pen.tent(1.0, 13.5, 14.0),
        Icon::TentMoved => {
            pen.tent(0.5, 13.5, 9.5);
            pen.arrow((9.5, 5.5), (15.2, 5.5), 3.2);
        }
        Icon::TentGone => {
            pen.tent(1.0, 13.5, 14.0);
            pen.line(&[(2.0, 3.0), (14.0, 15.0)]);
        }
        Icon::Split => {
            pen.line(&[(1.5, 8.0), (6.0, 8.0)]);
            pen.arrow((6.0, 8.0), (14.0, 3.2), 3.4);
            pen.arrow((6.0, 8.0), (14.0, 12.8), 3.4);
        }
        Icon::Join => {
            pen.line(&[(1.5, 3.2), (7.5, 8.0), (1.5, 12.8)]);
            pen.arrow((7.5, 8.0), (14.5, 8.0), 3.4);
        }
        Icon::Leave => {
            pen.line(&[(7.5, 2.5), (2.0, 2.5), (2.0, 13.5), (7.5, 13.5)]);
            pen.arrow((6.0, 8.0), (14.5, 8.0), 3.4);
        }
        Icon::Hut => {
            pen.line(&[(3.2, 7.5), (3.2, 13.8), (12.8, 13.8), (12.8, 7.5)]);
            pen.line(&[(1.0, 8.8), (8.0, 2.2), (15.0, 8.8)]);
            pen.solid(&[(6.6, 9.4), (9.4, 9.4), (9.4, 13.8), (6.6, 13.8)]);
        }
        Icon::LeanTo => {
            pen.line(&[(1.0, 13.8), (12.2, 3.0), (12.2, 13.8)]);
            pen.line(&[(5.0, 10.0), (7.4, 13.8)]);
            pen.line(&[(8.6, 6.5), (11.0, 10.3)]);
            pen.line(&[(1.0, 13.8), (15.0, 13.8)]);
        }
        Icon::BarkHut => {
            pen.outline(&[
                (1.6, 13.8),
                (3.6, 6.2),
                (8.0, 2.6),
                (12.4, 6.2),
                (14.4, 13.8),
            ]);
            pen.line(&[(3.6, 6.2), (12.4, 6.2)]);
            pen.solid(&[(6.4, 9.2), (9.6, 9.2), (9.9, 13.8), (6.1, 13.8)]);
        }
        Icon::Heart => {
            let heart: Vec<(f32, f32)> = (0..28)
                .map(|i| {
                    // Half a step off, so that no point lands on the sharp tips.
                    let t = TAU * (i as f32 + 0.5) / 28.0;
                    let y = 13.0 * t.cos()
                        - 5.0 * (2.0 * t).cos()
                        - 2.0 * (3.0 * t).cos()
                        - (4.0 * t).cos();
                    (8.0 + 6.4 * t.sin().powi(3), 7.6 - 0.4 * y)
                })
                .collect();
            pen.outline(&heart);
        }
        Icon::Pregnant => {
            pen.ring(6.8, 3.2, 2.0);
            pen.line(&[(5.0, 7.0), (4.6, 10.5), (5.2, 15.0)]);
            let mut front = vec![(7.8, 7.0)];
            front.extend(arc(8.2, 10.2, 3.0, -1.1, 1.4));
            front.push((8.4, 15.0));
            pen.line(&front);
        }
        Icon::Baby => {
            pen.ring(8.0, 4.4, 2.8);
            pen.outline(&[
                (4.4, 8.4),
                (11.6, 8.4),
                (11.0, 12.0),
                (8.0, 15.0),
                (5.0, 12.0),
            ]);
            pen.line(&[(4.8, 8.8), (10.4, 12.4)]);
        }
        Icon::Starved => pen.bowl(7.0),
        Icon::Thirst => {
            pen.drop(8.0, 1.6, 4.4);
            pen.line(&[(2.2, 3.0), (13.8, 14.6)]);
        }
        Icon::StarvedAndThirst => {
            pen.bowl(8.6);
            pen.drop(8.0, 0.4, 2.0);
        }
        Icon::Ill => {
            pen.dot(4.6, 11.4, 2.9);
            pen.line(&[
                (4.0, 8.4),
                (10.4, 2.0),
                (13.2, 2.4),
                (13.8, 5.4),
                (7.4, 11.9),
            ]);
            pen.line(&[(4.6, 11.4), (10.4, 5.6)]);
        }
        Icon::Frozen => {
            // A thermometer with its bulb full and nothing above it.
            pen.dot(5.4, 12.6, 2.2);
            pen.line(&[(3.4, 11.0), (3.4, 2.6), (7.4, 2.6), (7.4, 11.0)]);
            pen.line(&[(10.0, 5.0), (14.6, 5.0)]);
            pen.line(&[(12.3, 2.7), (12.3, 7.3)]);
        }
        Icon::Snow => {
            for turn in 0..3 {
                let (y, x) = (turn as f32 * PI / 3.0 + PI / 6.0).sin_cos();
                let (dx, dy) = (x * 6.4, y * 6.4);
                pen.line(&[(8.0 - dx, 8.0 - dy), (8.0 + dx, 8.0 + dy)]);
            }
            pen.ring(8.0, 8.0, 2.4);
        }
        Icon::Rain => {
            let mut cloud = arc(5.0, 6.6, 2.8, 0.5 * PI, 1.4 * PI);
            cloud.extend(arc(8.6, 4.8, 3.4, 1.1 * PI, 1.9 * PI));
            cloud.extend(arc(11.6, 7.0, 2.4, 1.6 * PI, 2.5 * PI));
            pen.outline(&cloud);
            for x in [5.6, 9.0, 12.4] {
                pen.line(&[(x, 11.4), (x - 1.2, 14.6)]);
            }
        }
        Icon::Sun => {
            pen.ring(8.0, 8.0, 3.0);
            for ray in 0..8 {
                let (y, x) = (ray as f32 * PI / 4.0).sin_cos();
                pen.line(&[
                    (8.0 + x * 4.8, 8.0 + y * 4.8),
                    (8.0 + x * 6.8, 8.0 + y * 6.8),
                ]);
            }
        }
        Icon::Grave => {
            pen.line(&arc(8.0, 12.6, 5.4, PI, TAU));
            pen.line(&[(1.0, 12.6), (15.0, 12.6)]);
            pen.line(&[(8.0, 5.0), (8.0, 2.4)]);
        }
        Icon::Leaf => {
            let mut leaf = arc(12.6, 11.4, 9.6, PI, 1.5 * PI);
            leaf.extend(arc(3.0, 1.8, 9.6, 0.0, 0.5 * PI));
            pen.outline(&leaf);
            pen.line(&[(1.2, 13.2), (9.0, 5.4)]);
        }
        Icon::Axe => {
            pen.line(&[(2.6, 15.0), (10.4, 1.4)]);
            pen.solid(&[(8.1, 2.9), (10.7, 4.4), (9.5, 6.3), (6.9, 4.8)]);
            pen.solid(&[
                (10.7, 4.4),
                (15.2, 3.8),
                (14.4, 7.8),
                (11.4, 10.5),
                (9.5, 6.3),
            ]);
        }
        Icon::Swap => {
            pen.arrow((1.5, 5.0), (14.0, 5.0), 3.4);
            pen.arrow((14.5, 11.0), (2.0, 11.0), 3.4);
        }
        Icon::Food => {
            pen.bowl(8.0);
            pen.solid(&arc(8.0, 6.8, 4.4, PI, TAU));
        }
        Icon::Wood => {
            pen.ring(4.2, 8.0, 3.0);
            pen.dot(4.2, 8.0, 0.9);
            let mut side = vec![(4.2, 5.0)];
            side.extend(arc(12.0, 8.0, 3.0, -0.5 * PI, 0.5 * PI));
            side.push((4.2, 11.0));
            pen.line(&side);
        }
        Icon::Refused => {
            pen.ring(8.0, 8.0, 6.2);
            pen.line(&[(3.8, 3.8), (12.2, 12.2)]);
        }
        Icon::Store => {
            pen.outline(&[
                (5.2, 4.8),
                (2.6, 8.0),
                (3.0, 11.8),
                (5.2, 14.4),
                (10.8, 14.4),
                (13.0, 11.8),
                (13.4, 8.0),
                (10.8, 4.8),
            ]);
            pen.line(&[(4.4, 2.2), (11.6, 2.2)]);
        }
        Icon::Water => pen.drop(8.0, 1.6, 4.4),
        Icon::Moon => {
            let mut moon = arc(8.0, 8.0, 6.2, 0.05 * PI, 1.45 * PI);
            moon.extend(arc(10.4, 5.6, 4.6, 1.25 * PI, 0.25 * PI));
            pen.outline(&moon);
        }
        Icon::Fire => {
            pen.outline(&[
                (8.4, 1.2),
                (11.2, 4.8),
                (13.0, 8.6),
                (12.6, 11.8),
                (10.6, 14.2),
                (8.0, 15.0),
                (5.4, 14.2),
                (3.4, 11.8),
                (3.0, 8.8),
                (4.4, 5.8),
                (6.2, 7.4),
                (7.4, 4.8),
            ]);
            pen.solid(&[
                (8.0, 8.6),
                (10.0, 11.2),
                (9.4, 13.0),
                (6.6, 13.0),
                (6.0, 11.2),
            ]);
        }
        Icon::Cook => {
            // A fish on a stick over flames.
            pen.line(&[(0.8, 5.0), (15.2, 5.0)]);
            pen.solid(&[
                (3.6, 5.0),
                (6.2, 2.8),
                (9.4, 3.0),
                (11.2, 5.0),
                (9.4, 7.0),
                (6.2, 7.2),
            ]);
            pen.solid(&[(10.6, 5.0), (13.4, 2.8), (13.4, 7.2)]);
            pen.drop(8.0, 8.4, 2.5);
        }
        Icon::Rack => {
            pen.line(&[(1.0, 14.8), (3.0, 1.6), (5.0, 14.8)]);
            pen.line(&[(11.0, 14.8), (13.0, 1.6), (15.0, 14.8)]);
            pen.line(&[(1.0, 3.6), (15.0, 3.6)]);
            for x in [6.2, 9.8] {
                pen.solid(&[(x, 4.0), (x + 1.3, 6.4), (x, 9.0), (x - 1.3, 6.4)]);
                pen.solid(&[(x, 8.4), (x + 1.2, 10.4), (x - 1.2, 10.4)]);
            }
        }
        Icon::Trap => {
            // Logs propped up on a stick.
            pen.line(&[(0.8, 14.0), (15.2, 14.0)]);
            pen.solid(&[(1.2, 13.4), (13.6, 3.2), (15.4, 5.6), (4.6, 13.4)]);
            pen.line(&[(12.2, 7.6), (12.2, 14.0)]);
        }
        Icon::Hare => {
            pen.outline(&[
                (1.4, 12.6),
                (1.8, 9.4),
                (4.6, 7.4),
                (8.2, 7.8),
                (10.4, 6.4),
                (13.2, 7.0),
                (14.6, 9.0),
                (12.6, 10.4),
                (11.6, 14.0),
                (3.4, 14.0),
            ]);
            pen.line(&[(11.0, 6.6), (7.8, 1.6)]);
            pen.line(&[(12.2, 6.6), (10.8, 1.2)]);
        }
        Icon::Spear => {
            pen.line(&[(1.6, 14.4), (12.0, 4.0)]);
            pen.outline(&[(11.0, 3.0), (14.6, 1.4), (13.0, 5.0)]);
        }
        Icon::Bow => {
            pen.line(&[
                (4.0, 1.6),
                (8.6, 3.0),
                (11.4, 8.0),
                (8.6, 13.0),
                (4.0, 14.4),
            ]);
            pen.line(&[(4.0, 1.6), (4.0, 14.4)]);
            pen.line(&[(1.6, 8.0), (14.6, 8.0)]);
        }
        Icon::Arrow => {
            pen.line(&[(3.4, 12.6), (12.4, 3.6)]);
            pen.solid(&[(14.8, 1.2), (13.6, 5.6), (10.4, 2.4)]);
            pen.line(&[(1.2, 12.0), (3.4, 12.6), (4.0, 14.8)]);
            pen.line(&[(3.6, 9.6), (5.8, 10.2), (6.4, 12.4)]);
        }
        Icon::Shooting => {
            // An arrow in a mark on a trunk.
            pen.line(&[(9.4, 1.0), (9.4, 15.0)]);
            pen.line(&[(14.8, 1.0), (14.8, 15.0)]);
            pen.outline(&[(12.1, 4.6), (13.9, 8.0), (12.1, 11.4), (10.3, 8.0)]);
            pen.line(&[(2.4, 8.0), (12.1, 8.0)]);
            pen.line(&[(1.0, 6.0), (2.8, 8.0), (1.0, 10.0)]);
            pen.line(&[(3.4, 6.0), (5.2, 8.0), (3.4, 10.0)]);
        }
        Icon::Deer => {
            pen.outline(&[
                (5.4, 7.6),
                (10.6, 7.6),
                (9.4, 12.2),
                (8.0, 14.6),
                (6.6, 12.2),
            ]);
            pen.line(&[(6.2, 7.6), (3.6, 4.8), (4.0, 1.4)]);
            pen.line(&[(3.6, 4.8), (1.4, 3.4)]);
            pen.line(&[(9.8, 7.6), (12.4, 4.8), (12.0, 1.4)]);
            pen.line(&[(12.4, 4.8), (14.6, 3.4)]);
        }
        Icon::Cape => {
            // Tied at the neck, open in front.
            pen.outline(&[
                (6.0, 2.4),
                (10.0, 2.4),
                (12.6, 5.6),
                (14.2, 13.8),
                (9.2, 13.0),
                (8.0, 5.0),
                (6.8, 13.0),
                (1.8, 13.8),
                (3.4, 5.6),
            ]);
        }
        Icon::Awl => {
            // A splinter of bone, thick at one end.
            pen.outline(&[(2.0, 11.0), (5.0, 14.0), (14.2, 1.8)]);
            pen.line(&[(4.2, 8.8), (7.2, 11.4)]);
        }
        Icon::Sinew => {
            // Fibres that split at the end.
            pen.line(&[(1.8, 14.2), (8.0, 8.0), (12.0, 1.8)]);
            pen.line(&[(8.0, 8.0), (14.2, 4.0)]);
            pen.line(&[(8.0, 8.0), (14.2, 8.6)]);
        }
        Icon::Leggings => {
            pen.outline(&[
                (4.0, 1.8),
                (12.0, 1.8),
                (13.2, 14.2),
                (9.4, 14.2),
                (8.0, 6.0),
                (6.6, 14.2),
                (2.8, 14.2),
            ]);
        }
        Icon::Shoes => {
            // A low shoe, its opening drawn together.
            pen.outline(&[
                (2.0, 5.0),
                (6.4, 5.0),
                (9.0, 8.4),
                (13.0, 9.6),
                (14.4, 12.6),
                (2.0, 12.6),
            ]);
            pen.line(&[(6.4, 8.6), (8.4, 6.8)]);
        }
        Icon::Needle => {
            // The eye, and the thread through it.
            pen.outline(&[(1.8, 14.2), (10.4, 3.6), (12.4, 5.6)]);
            pen.line(&[(11.0, 5.0), (14.2, 2.0), (14.2, 8.0), (10.6, 11.0)]);
        }
        Icon::Tunic => {
            pen.outline(&[
                (5.8, 2.0),
                (10.2, 2.0),
                (14.6, 5.4),
                (12.8, 8.0),
                (11.4, 7.0),
                (12.0, 14.0),
                (4.0, 14.0),
                (4.6, 7.0),
                (3.2, 8.0),
                (1.4, 5.4),
            ]);
        }
        Icon::Skin => {
            pen.outline(&[
                (6.2, 1.8),
                (9.8, 1.8),
                (10.6, 4.4),
                (14.4, 3.8),
                (11.8, 7.2),
                (12.0, 10.4),
                (14.6, 14.2),
                (10.0, 12.8),
                (8.0, 15.0),
                (6.0, 12.8),
                (1.4, 14.2),
                (4.0, 10.4),
                (4.2, 7.2),
                (1.6, 3.8),
                (5.4, 4.4),
            ]);
        }
        Icon::DiggingStick => {
            // Pushed into the ground beside a root.
            pen.line(&[(1.0, 9.0), (15.0, 9.0)]);
            pen.line(&[(13.6, 0.8), (7.4, 9.0)]);
            pen.solid(&[(6.2, 8.4), (8.6, 9.8), (4.2, 14.4)]);
            pen.line(&[(11.6, 9.0), (11.2, 12.4), (12.0, 15.2)]);
        }
        Icon::Root => {
            pen.solid(&[
                (5.6, 6.4),
                (10.4, 6.4),
                (9.2, 11.6),
                (7.4, 15.4),
                (6.6, 11.6),
            ]);
            pen.line(&[(8.0, 6.2), (8.0, 1.0)]);
            pen.line(&[(7.0, 6.0), (3.2, 2.6)]);
            pen.line(&[(9.0, 6.0), (12.8, 2.6)]);
        }
        Icon::Egg => {
            // Two in a nest.
            pen.outline(&[(3.4, 9.4), (4.2, 5.6), (6.0, 3.6), (7.8, 5.6), (8.4, 9.4)]);
            pen.outline(&[
                (8.6, 9.4),
                (9.0, 6.4),
                (10.6, 4.4),
                (12.2, 6.4),
                (12.8, 9.4),
            ]);
            pen.solid(&[(0.8, 9.2), (15.2, 9.2), (12.6, 13.8), (3.4, 13.8)]);
        }
        Icon::Duck => {
            pen.solid(&[
                (0.8, 7.4),
                (4.6, 8.8),
                (9.4, 8.4),
                (10.6, 11.4),
                (8.4, 13.2),
                (3.8, 13.2),
            ]);
            pen.solid(&[
                (9.0, 9.6),
                (9.4, 4.8),
                (11.4, 3.4),
                (13.0, 5.0),
                (12.0, 7.6),
                (11.0, 11.0),
            ]);
            pen.line(&[(12.8, 5.4), (15.4, 6.0)]);
            pen.line(&[(0.8, 14.8), (15.2, 14.8)]);
        }
        Icon::Basket => {
            // A long funnel of rods with a fish at its mouth.
            pen.line(&[(0.8, 8.0), (10.0, 3.0)]);
            pen.line(&[(0.8, 8.0), (10.0, 13.0)]);
            pen.line(&[(0.8, 8.0), (9.4, 8.0)]);
            pen.outline(&[(10.0, 3.0), (11.6, 8.0), (10.0, 13.0), (8.6, 8.0)]);
            pen.line(&[(5.4, 5.5), (5.4, 10.5)]);
            pen.solid(&[(12.0, 8.0), (13.4, 6.8), (15.2, 8.0), (13.4, 9.2)]);
        }
        Icon::Net => {
            // Hanging from a line with floats.
            pen.line(&[(0.8, 3.4), (15.2, 3.4)]);
            for x in [3.0, 8.0, 13.0] {
                pen.solid(&[
                    (x - 1.2, 1.8),
                    (x + 1.2, 1.8),
                    (x + 1.2, 3.4),
                    (x - 1.2, 3.4),
                ]);
            }
            for x in [1.5, 5.8, 10.1] {
                pen.line(&[(x, 3.4), (x + 4.4, 8.6), (x, 13.8)]);
                pen.line(&[(x + 4.4, 3.4), (x, 8.6), (x + 4.4, 13.8)]);
            }
        }
        Icon::Mushroom => {
            pen.solid(&[
                (1.8, 8.0),
                (3.0, 4.6),
                (6.0, 2.4),
                (10.0, 2.4),
                (13.0, 4.6),
                (14.2, 8.0),
            ]);
            pen.line(&[(6.4, 8.4), (6.0, 14.4), (10.0, 14.4), (9.6, 8.4)]);
        }
        Icon::Acorn => {
            // In its cup on a twig, over water.
            pen.line(&[(8.0, 3.4), (9.6, 0.8)]);
            pen.solid(&[(4.2, 6.2), (5.2, 3.8), (8.0, 3.0), (10.8, 3.8), (11.8, 6.2)]);
            pen.line(&[
                (5.0, 7.0),
                (5.6, 9.6),
                (8.0, 12.2),
                (10.4, 9.6),
                (11.0, 7.0),
            ]);
            pen.line(&[
                (1.6, 14.6),
                (4.4, 13.8),
                (8.0, 14.8),
                (11.6, 13.8),
                (14.4, 14.6),
            ]);
        }
        Icon::FishSpear => {
            // Coming down on a fish.
            pen.line(&[(1.6, 0.6), (6.8, 7.0)]);
            pen.solid(&[(5.4, 7.0), (7.4, 5.4), (8.8, 9.6)]);
            pen.small_fish(8.4, 12.6);
        }
        Icon::Flake => {
            pen.outline(&[
                (6.0, 1.4),
                (10.4, 2.2),
                (12.8, 7.4),
                (8.6, 15.0),
                (3.6, 8.2),
            ]);
            pen.line(&[(6.0, 1.4), (7.6, 7.0), (8.6, 15.0)]);
            pen.line(&[(7.6, 7.0), (12.8, 7.4)]);
        }
        Icon::Bark => {
            // A strip coming off a trunk and curling over.
            pen.line(&[(2.0, 1.0), (2.0, 15.0)]);
            pen.line(&[(7.6, 1.0), (7.6, 15.0)]);
            pen.line(&[(4.8, 3.6), (4.8, 6.4)]);
            pen.line(&[(4.8, 9.2), (4.8, 12.4)]);
            let mut strip = vec![(7.6, 3.0), (10.4, 4.6), (12.0, 7.6)];
            strip.extend(arc(11.0, 10.8, 2.9, -0.9, 1.35 * PI));
            pen.line(&strip);
        }
        Icon::Cord => {
            // Two strands round each other.
            for turn in [0.0, PI] {
                let strand: Vec<(f32, f32)> = (0..=24)
                    .map(|i| {
                        let t = i as f32 / 24.0;
                        let off = 2.5 * (t * 2.5 * TAU + turn).sin();
                        let along = 1.6 + 12.8 * t;
                        (along + off * 0.7, 16.0 - along + off * 0.7)
                    })
                    .collect();
                pen.line(&strand);
            }
        }
        Icon::Tray => {
            pen.outline(&[(1.2, 7.4), (14.8, 7.4), (12.4, 13.6), (3.6, 13.6)]);
            pen.line(&[(4.6, 7.4), (5.6, 13.6)]);
            pen.line(&[(11.4, 7.4), (10.4, 13.6)]);
            pen.dot(5.4, 5.0, 1.5);
            pen.dot(8.4, 4.0, 1.5);
            pen.dot(11.0, 5.2, 1.5);
        }
        Icon::Bucket => {
            // Folded at its corners, with water in it and a cord to hold it by.
            pen.outline(&[(2.4, 7.2), (13.6, 7.2), (12.6, 14.6), (3.4, 14.6)]);
            pen.line(&[
                (2.8, 9.8),
                (5.4, 9.2),
                (8.0, 10.0),
                (10.6, 9.2),
                (13.2, 9.8),
            ]);
            pen.line(&arc(8.0, 7.2, 5.2, PI, TAU));
        }
        Icon::Strap => {
            // A bundle of sticks with a loop round it.
            for y in [9.6, 11.8, 14.0] {
                pen.line(&[(0.8, y), (15.2, y)]);
            }
            for x in [4.8, 11.2] {
                pen.line(&[(x, 14.6), (x, 8.6)]);
            }
            let mut loop_ = arc(8.0, 8.0, 3.2, PI, TAU);
            for p in &mut loop_ {
                p.1 = 8.6 + (p.1 - 8.0) * 2.1;
            }
            pen.line(&loop_);
        }
        Icon::Platform => {
            pen.solid(&arc(8.0, 9.0, 4.8, PI, TAU));
            pen.line(&[(1.0, 10.8), (15.0, 10.8)]);
            for x in [3.0, 13.0] {
                pen.line(&[(x, 10.8), (x, 14.8)]);
            }
        }
        Icon::FlakedAxe => {
            pen.haft();
            pen.solid(&[(7.4, 3.4), (9.6, 1.6), (12.8, 3.6), (14.8, 7.0), (9.4, 7.6)]);
        }
        Icon::TranchetAxe => {
            pen.haft();
            pen.solid(&[
                (7.8, 3.0),
                (10.4, 2.0),
                (15.2, 3.4),
                (12.6, 10.0),
                (7.4, 5.6),
            ]);
        }
        Icon::GroundAxe => {
            pen.haft();
            // A smooth head, over the stone it was ground on.
            pen.solid(&[
                (7.4, 4.6),
                (9.4, 1.6),
                (12.2, 1.8),
                (14.6, 3.6),
                (15.4, 6.2),
                (14.4, 8.6),
                (12.6, 9.4),
                (9.6, 7.4),
            ]);
            pen.line(&[(8.4, 14.6), (15.2, 14.6)]);
        }
        Icon::Berries => {
            pen.dot(4.4, 8.8, 2.7);
            pen.dot(11.6, 8.8, 2.7);
            pen.dot(8.0, 12.9, 2.7);
            pen.solid(&[(8.0, 6.6), (4.6, 4.4), (2.6, 1.6), (6.4, 2.4)]);
            pen.solid(&[(8.0, 6.6), (9.6, 2.4), (13.4, 1.6), (11.4, 4.4)]);
        }
        Icon::Nut => {
            let mut shell = arc(8.0, 7.4, 5.2, 0.0, PI);
            for p in &mut shell {
                p.1 = 7.4 + (p.1 - 7.4) * 1.35;
            }
            pen.line(&shell);
            let cap = arc(8.0, 7.4, 6.2, PI, TAU).into_iter();
            pen.solid(
                &cap.map(|(x, y)| (x, 7.4 + (y - 7.4) * 0.65))
                    .collect::<Vec<_>>(),
            );
            pen.line(&[(8.0, 3.6), (8.6, 1.2)]);
        }
        Icon::Fish => {
            let mut body = arc(6.4, 12.4, 6.9, 1.22 * PI, 1.78 * PI);
            body.extend(arc(6.4, 3.6, 6.9, 0.22 * PI, 0.78 * PI));
            pen.outline(&body);
            pen.line(&[(11.4, 8.0), (15.0, 4.8), (15.0, 11.2), (11.4, 8.0)]);
            pen.dot(4.4, 7.4, 0.9);
        }
        Icon::Stone => {
            pen.outline(&[
                (1.8, 12.6),
                (3.2, 6.8),
                (7.4, 3.6),
                (12.0, 5.2),
                (14.4, 10.0),
                (13.2, 12.6),
            ]);
            pen.line(&[(7.4, 3.6), (8.8, 8.0), (14.4, 10.0)]);
        }
        Icon::People => {
            for x in [4.6, 11.4] {
                pen.ring(x, 4.8, 2.2);
                pen.line(&arc(x, 13.0, 3.2, PI, TAU));
            }
        }
        Icon::Walk => {
            pen.dot(3.2, 13.0, 1.6);
            let path = [
                (5.4, 13.0),
                (10.6, 13.0),
                (12.4, 10.8),
                (10.6, 8.4),
                (5.4, 8.0),
                (3.8, 5.6),
                (5.6, 3.2),
                (9.6, 3.2),
            ];
            pen.line(&path);
            pen.ring(12.0, 3.2, 1.8);
        }
        Icon::Wait => {
            pen.ring(8.0, 8.0, 6.2);
            pen.line(&[(8.0, 4.4), (8.0, 8.2), (10.8, 9.6)]);
        }
    }
}
