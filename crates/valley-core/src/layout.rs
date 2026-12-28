//! World layout builder: plant and stone positions, founder scattered/grouped starts, and founder
//! birth minutes.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::config::ValleyConfig;
use crate::geometry::{distance_sq, distance_sq_xy};
use crate::lore::Skill;
use crate::mesh::{
    ChunkLinks, GROUND_AREA, GroundMesh, MeshSettings, build_chunk_links, build_mesh,
    circle_walkable, footprint_slope_and_spread, on_walkable_ground, walkable_triangle,
};
use crate::nature::{NatureDraws, PersonNature, body_factor, draw_nature, personality_factor};
use crate::places::{PATCH_CM, PlaceTable, TreeKind, group_places, patches_across};
use crate::rng::{StreamKind, derive_stream_seed, random_int};
use crate::routes::bank_points;
use crate::terrain::{DIRT, GRASS, STONE, Terrain, cell_of, generate_terrain};
use crate::units::{Cm, MINUTES_PER_DAY, Minute, PointCm};

/// Maximum consecutive failed draws before layout placement fails.
pub const PLACEMENT_DRAWS: usize = 10_000;

/// Bitmask of ground surfaces plants and people settle on, and those loose stones lie on.
pub const BUSH_GROUNDS: u8 = (1 << GRASS) | (1 << DIRT);
pub const STONE_GROUNDS: u8 = (1 << GRASS) | (1 << DIRT) | (1 << STONE);

/// Side of the cells that hold at most one plant each.
const PLANT_CELL_CM: i32 = 500;
/// Plants keep this far inside their cell, so two are never closer than twice this.
const PLANT_INSET_CM: i32 = 100;

/// Complete immutable geography, navigation mesh, places, plants, and starting hearths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValleyLayout {
    pub places: Arc<PlaceTable>,
    pub mesh: GroundMesh,
    /// Ground class of each mesh triangle at its centroid.
    pub nav_ground: Vec<u8>,
    pub chunk_links: ChunkLinks,
    pub camp: PointCm,
    pub terrain: Terrain,
    /// Ground class of each terrain cell.
    pub ground: Vec<u8>,
    pub hearths: Vec<PointCm>,
}

/// Failure when terrain or layout entities cannot be placed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutError(pub String);

impl core::fmt::Display for LayoutError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}

struct Draws {
    state: u32,
}

impl Draws {
    fn new(state: u32) -> Self {
        Self { state }
    }

    #[inline]
    fn int(&mut self, max_exclusive: u32) -> i32 {
        let (val, next) = random_int(self.state, max_exclusive);
        self.state = next;
        val as i32
    }
}

/// Born talent z-scores for picking, wood, axes, fishing, hunting, and building with sticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Talents {
    pub forage: i32,
    pub wood: i32,
    pub craft: i32,
    pub fish: i32,
    pub hunt: i32,
    pub build: i32,
}

/// Drawn founder talents and known axe technique bitmask (`1` = flaked, `2` = tranchet, `4` = ground).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FounderTalent {
    pub talents: Talents,
    pub known: u8,
}

/// Draws every founder's talents and starting axe techniques from the `Talent` stream.
pub fn draw_talents(config: &ValleyConfig) -> Vec<FounderTalent> {
    let mut draws = NatureDraws::new(derive_stream_seed(config.seed, StreamKind::Talent));
    let mut more = NatureDraws::new(derive_stream_seed(config.seed, StreamKind::WorkTalent));
    let count = config.founders.max(0) as usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let talents = Talents {
            forage: draws.normal(),
            wood: draws.normal(),
            craft: draws.normal(),
            fish: more.normal(),
            hunt: more.normal(),
            build: more.normal(),
        };
        let tranchet = draws.int(1_000) < config.founder_tranchet_per_mille.0;
        let ground = draws.int(1_000) < config.founder_ground_per_mille.0;
        let flaked = config.founder_skills.has(Skill::FlakedAxe);
        let known = u8::from(flaked) | if tranchet { 2 } else { 0 } | if ground { 4 } else { 0 };
        out.push(FounderTalent { talents, known });
    }
    out
}

/// Draws every founder's correlated body, personality traits, and derived nature from
/// the independent `Body` and `Traits` streams. Missing ages default to `18_000` (18 years).
pub fn draw_natures(
    config: &ValleyConfig,
    ages_milli: &[i32],
) -> Result<Vec<PersonNature>, LayoutError> {
    let mut bodies = NatureDraws::new(derive_stream_seed(config.seed, StreamKind::Body));
    let mut traits = NatureDraws::new(derive_stream_seed(config.seed, StreamKind::Traits));
    let bf = body_factor(config).map_err(LayoutError)?;
    let tf = personality_factor(config).map_err(LayoutError)?;
    let count = config.founders.max(0) as usize;
    let mut out = Vec::with_capacity(count);
    for id in 0..count {
        let age = ages_milli.get(id).copied().unwrap_or(18_000);
        out.push(draw_nature(config, &mut bodies, &mut traits, &bf, &tf, age));
    }
    Ok(out)
}

/// Draws every founder's birth minute from the `Age` stream so at minute 0 they have exact drawn age.
pub fn draw_birth_minutes(config: &ValleyConfig) -> Vec<Minute> {
    let mut state = derive_stream_seed(config.seed, StreamKind::Age);
    let (first, last) = config.founder_age_years;
    let year_span = u32::try_from(last - first + 1).expect("founder_age_years min <= max");
    let dpy_u = u32::try_from(config.days_per_year).expect("positive days_per_year");
    let mut out = Vec::with_capacity(config.founders.max(0) as usize);
    for _ in 0..config.founders {
        let (years, s1) = random_int(state, year_span);
        let (day, s2) = random_int(s1, dpy_u);
        state = s2;
        let age_days = (i64::from(first) + i64::from(years)) * i64::from(config.days_per_year)
            + i64::from(day);
        out.push(Minute(-age_days * MINUTES_PER_DAY));
    }
    out
}

/// True when `p` stands in the mesh's largest walkable region.
#[inline]
pub fn on_main_land(mesh: &GroundMesh, p: PointCm) -> bool {
    walkable_triangle(mesh, p).is_some_and(|t| mesh.region[t] == mesh.main_region)
}

/// True when `p` stands on walkable ground and its terrain cell matches bitmask `grounds`.
#[inline]
pub fn on_ground(
    terrain: &Terrain,
    mesh: &GroundMesh,
    ground: &[u8],
    p: PointCm,
    grounds: u8,
) -> bool {
    on_walkable_ground(mesh, p) && ((grounds >> ground[cell_of(terrain, p.x.0, p.y.0)]) & 1) == 1
}

/// True when the disk of `radius` around `p` lies wholly on walkable ground matching `grounds`.
pub fn circle_on_ground(
    terrain: &Terrain,
    mesh: &GroundMesh,
    ground: &[u8],
    p: PointCm,
    radius: Cm,
    grounds: u8,
) -> bool {
    let r = radius.0;
    let size = (terrain.cells as i32) * terrain.cell_cm.0;
    if p.x.0 - r < 0 || p.y.0 - r < 0 || p.x.0 + r > size || p.y.0 + r > size {
        return false;
    }
    if !on_ground(terrain, mesh, ground, p, grounds) || !circle_walkable(mesh, p, radius) {
        return false;
    }
    let cell_cm = terrain.cell_cm.0;
    let cells = terrain.cells as i32;
    let i0 = 0.max((p.x.0 - r).div_euclid(cell_cm));
    let i1 = (cells - 1).min((p.x.0 + r).div_euclid(cell_cm));
    let j0 = 0.max((p.y.0 - r).div_euclid(cell_cm));
    let j1 = (cells - 1).min((p.y.0 + r).div_euclid(cell_cm));
    let r_sq = (i64::from(r) * i64::from(r)) as u64;
    for j in j0..=j1 {
        for i in i0..=i1 {
            let cx = p.x.0.clamp(i * cell_cm, (i + 1) * cell_cm);
            let cy = p.y.0.clamp(j * cell_cm, (j + 1) * cell_cm);
            if distance_sq_xy(cx, cy, p.x.0, p.y.0) <= r_sq
                && ((grounds >> ground[(j as usize) * terrain.cells + (i as usize)]) & 1) == 0
            {
                return false;
            }
        }
    }
    true
}

/// Draws scattered founder start points on the main land using independent per-founder streams.
pub fn draw_starts(
    config: &ValleyConfig,
    terrain: &Terrain,
    mesh: &GroundMesh,
    ground: &[u8],
) -> Result<Vec<PointCm>, LayoutError> {
    let mut draws = Draws::new(derive_stream_seed(
        config.seed,
        StreamKind::Start { forager_id: 0 },
    ));
    let origin = (config.valley_size_cm.0 - config.start_area_cm.0).div_euclid(2);
    let span = u32::try_from(config.start_area_cm.0 + 1).expect("positive start_area_cm");
    let min_spacing_sq =
        (i64::from(config.start_spacing_cm.0) * i64::from(config.start_spacing_cm.0)) as u64;
    let target = config.founders.max(0) as usize;
    let mut starts: Vec<PointCm> = Vec::with_capacity(target);
    let mut failed = 0usize;

    while starts.len() < target {
        let x = origin + draws.int(span);
        let y = origin + draws.int(span);
        let pt = PointCm::new(Cm(x), Cm(y));
        let habitable = circle_on_ground(terrain, mesh, ground, pt, Cm(40), BUSH_GROUNDS);
        let connected = on_main_land(mesh, pt);
        let spaced = starts
            .iter()
            .all(|&other| distance_sq_xy(x, y, other.x.0, other.y.0) >= min_spacing_sq);
        if habitable && connected && spaced {
            starts.push(pt);
            draws = Draws::new(derive_stream_seed(
                config.seed,
                StreamKind::Start {
                    forager_id: starts.len() as u32,
                },
            ));
            failed = 0;
        } else {
            failed += 1;
            if failed >= PLACEMENT_DRAWS {
                return Err(LayoutError(
                    "The foragers' starts cannot all be placed".to_string(),
                ));
            }
        }
    }
    Ok(starts)
}

#[inline]
fn ceil_isqrt_i32(n: i32) -> i32 {
    if n <= 0 {
        return 0;
    }
    let nu = n as u64;
    let r = nu.isqrt();
    if r * r == nu {
        r as i32
    } else {
        (r + 1) as i32
    }
}

/// Smooth noise in `0..=1_000` over a grid of points, one value for each plant cell.
fn patchy_ground(draws: &mut Draws, cells: usize, wavelength: usize) -> Vec<i32> {
    let nodes = cells / wavelength + 2;
    let values: Vec<i32> = (0..nodes * nodes).map(|_| draws.int(1_001)).collect();
    let w = wavelength as i32;
    (0..cells * cells)
        .map(|cell| {
            let (i, j) = (cell % cells, cell / cells);
            let (gi, gj) = (i / wavelength, j / wavelength);
            let (ti, tj) = ((i % wavelength) as i32, (j % wavelength) as i32);
            let along = |row: usize| {
                values[row * nodes + gi] * (w - ti) + values[row * nodes + gi + 1] * ti
            };
            (along(gj) * (w - tj) + along(gj + 1) * tj) / (w * w)
        })
        .collect()
}

/// Scatters berry clumps, hazels, trees, loose stones and roots over the walkable land.
///
/// The land is cut into 5 m cells that hold one plant at most. How likely each kind is in a cell
/// follows its ground, slope and wetness and how patchy that kind is: trees stand nearly everywhere
/// and thin out in glades, hazels and berries gather in patches, berries mostly where trees are
/// thin, and stones lie on steep and stony ground and along shores. The floor of a dried-up pool
/// stays a clearing: nothing grows or lies there. Nor does a tree grow where it would leave nobody
/// room to stand and drink or fish.
fn grow_plants(
    config: &ValleyConfig,
    terrain: &Terrain,
    mesh: &GroundMesh,
    draws: &mut Draws,
) -> PlaceTable {
    let size = config.valley_size_cm.0;
    let cells = (size / PLANT_CELL_CM) as usize;
    let woods = patchy_ground(draws, cells, 30);
    let hazel_ground = patchy_ground(draws, cells, 24);
    let berry_ground = patchy_ground(draws, cells, 16);
    let stony = patchy_ground(draws, cells, 20);
    let corner = |cell: usize| {
        (
            (cell % cells) as i32 * PLANT_CELL_CM,
            (cell / cells) as i32 * PLANT_CELL_CM,
        )
    };
    let near = |cell: usize, dx: i32, dy: i32| {
        let (x, y) = corner(cell);
        let c = PLANT_CELL_CM;
        cell_of(terrain, x + c / 2 + dx * c, y + c / 2 + dy * c)
    };
    let wet = |at: usize| terrain.water.body[at] >= 0;
    let weights_of = |cell: usize| -> [i64; 4] {
        let at = near(cell, 0, 0);
        if wet(at) || terrain.water.is_dry_pan(at) {
            return [0; 4];
        }
        let shore = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .any(|(dx, dy)| wet(near(cell, dx, dy)));
        let ground = terrain.ground[at];
        let wood = i64::from(woods[cell]);
        let patchy = |v: i32| (i64::from(v) - 450).max(0).pow(2) / 300;
        let cubed = i64::from(stony[cell]).pow(3) / 1_000_000 + 20;
        let stones = cubed
            * match ground {
                STONE => 8,
                DIRT => 3,
                _ => 1,
            }
            * if shore { 3 } else { 1 };
        if (BUSH_GROUNDS >> ground) & 1 == 0 {
            return [0, 0, 0, stones];
        }
        let damp = if shore { 2 } else { 1 };
        let open = (1_200 - wood).clamp(200, 1_000);
        [
            patchy(berry_ground[cell]) * open / 1_000,
            (60 + patchy(hazel_ground[cell])) / damp,
            (100 + 2 * wood).min(1_000) / damp,
            stones,
        ]
    };
    let mut sums = [0i64; 4];
    for cell in 0..cells * cells {
        for (sum, weight) in sums.iter_mut().zip(weights_of(cell)) {
            *sum += weight;
        }
    }
    let per_hectare = [
        config.berries_per_hectare,
        config.hazels_per_hectare,
        config.trees_per_hectare,
        config.stones_per_hectare,
    ];
    // Chance per million that a cell of weight 1 holds each kind, in thousandths.
    let hectares_e2 = (i64::from(size) / 1_000).pow(2);
    let scale: [i64; 4] = core::array::from_fn(|k| {
        i64::from(per_hectare[k]) * hectares_e2 * 10_000_000 / sums[k].max(1)
    });
    let mut plants: [Vec<PointCm>; 4] = Default::default();
    for cell in 0..cells * cells {
        let weights = weights_of(cell);
        if weights == [0; 4] {
            continue;
        }
        let drawn = i64::from(draws.int(1_000_000));
        // Trees come last, so it is they that give way where everything is dense.
        let mut reach = 0;
        let Some(kind) = [0, 1, 3, 2].into_iter().find(|&k| {
            reach += weights[k] * scale[k] / 1_000;
            drawn < reach
        }) else {
            continue;
        };
        let (x, y) = corner(cell);
        let span = (PLANT_CELL_CM - 2 * PLANT_INSET_CM + 1) as u32;
        let point = PointCm::new(
            Cm(x + PLANT_INSET_CM + draws.int(span)),
            Cm(y + PLANT_INSET_CM + draws.int(span)),
        );
        let grounds = if kind == 3 {
            STONE_GROUNDS
        } else {
            BUSH_GROUNDS
        };
        if on_ground(terrain, mesh, &terrain.ground, point, grounds)
            && !terrain
                .water
                .is_dry_pan(cell_of(terrain, point.x.0, point.y.0))
        {
            plants[kind].push(point);
        }
    }
    let clear = config.trunk_clearance_cm.0;
    let clear_sq = u64::from(clear.unsigned_abs()).pow(2);
    let bpoints = bank_points(config, terrain, mesh);
    if !bpoints.is_empty() && clear > 0 {
        // Flat CSR grid over 20 m cells replaces ~1.8M BTreeMap lookups on 7 km valleys.
        const STAND_CELL_CM: i32 = 2_000;
        let across = (size / STAND_CELL_CM + 2).max(1);
        let cell_of = |v: i32| v.div_euclid(STAND_CELL_CM).clamp(0, across - 1);
        let total = (across * across) as usize;
        let mut counts = vec![0u32; total];
        for &p in &bpoints {
            let idx = (cell_of(p.y.0) * across + cell_of(p.x.0)) as usize;
            counts[idx] += 1;
        }
        let mut starts = vec![0u32; total + 1];
        for i in 0..total {
            starts[i + 1] = starts[i] + counts[i];
        }
        let mut write = starts[..total].to_vec();
        let mut pts = vec![PointCm::new(Cm(0), Cm(0)); bpoints.len()];
        for p in bpoints {
            let idx = (cell_of(p.y.0) * across + cell_of(p.x.0)) as usize;
            pts[write[idx] as usize] = p;
            write[idx] += 1;
        }
        plants[2].retain(|&tree| {
            let c0 = cell_of(tree.x.0 - clear);
            let c1 = cell_of(tree.x.0 + clear);
            let r0 = cell_of(tree.y.0 - clear);
            let r1 = cell_of(tree.y.0 + clear);
            for r in r0..=r1 {
                let row = (r * across) as usize;
                for c in c0..=c1 {
                    let cell = row + c as usize;
                    let s = starts[cell] as usize;
                    let e = starts[cell + 1] as usize;
                    for &p in &pts[s..e] {
                        if distance_sq(p, tree) < clear_sq {
                            return false;
                        }
                    }
                }
            }
            true
        });
    }
    // Roots have draws of their own and stand only where nothing else does, so that nothing else
    // depends on them.
    let mut wild = Draws::new(derive_stream_seed(config.seed, StreamKind::WildPlants));
    let cell_at =
        |p: PointCm| (p.y.0 / PLANT_CELL_CM) as usize * cells + (p.x.0 / PLANT_CELL_CM) as usize;
    let mut bare = vec![true; cells * cells];
    for &p in plants.iter().flatten() {
        bare[cell_at(p)] = false;
    }
    let fertile = patchy_ground(&mut wild, cells, 12);
    // How likely burdock is in a cell, which thrives in glades, and whether it is beside water.
    let root_ground = |cell: usize| -> Option<(i64, bool)> {
        let at = near(cell, 0, 0);
        if !bare[cell]
            || wet(at)
            || terrain.water.is_dry_pan(at)
            || (BUSH_GROUNDS >> terrain.ground[at]) & 1 == 0
        {
            return None;
        }
        let shore = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .any(|(dx, dy)| wet(near(cell, dx, dy)));
        let open = (1_200 - i64::from(woods[cell])).clamp(200, 1_000);
        let patchy = (i64::from(fertile[cell]) - 400).max(0).pow(2) / 300;
        Some((patchy * open / 1_000, shore))
    };
    let all = (0..cells * cells)
        .filter_map(root_ground)
        .map(|(weight, _)| weight)
        .sum::<i64>();
    let each = i64::from(config.wild.burdock_per_hectare) * hectares_e2 * 10_000_000 / all.max(1);
    let (mut burdock, mut reedmace) = (Vec::new(), Vec::new());
    for cell in 0..cells * cells {
        let Some((weight, shore)) = root_ground(cell) else {
            continue;
        };
        let reeds = shore && wild.int(1_000) < config.wild.reedmace_per_mille.0;
        if !reeds && i64::from(wild.int(1_000_000)) >= weight * each / 1_000 {
            continue;
        }
        let (x, y) = corner(cell);
        let span = (PLANT_CELL_CM - 2 * PLANT_INSET_CM + 1) as u32;
        let point = PointCm::new(
            Cm(x + PLANT_INSET_CM + wild.int(span)),
            Cm(y + PLANT_INSET_CM + wild.int(span)),
        );
        if on_ground(terrain, mesh, &terrain.ground, point, BUSH_GROUNDS)
            && !terrain
                .water
                .is_dry_pan(cell_of(terrain, point.x.0, point.y.0))
        {
            if reeds { &mut reedmace } else { &mut burdock }.push(point);
        }
    }
    // Drawn last, so that where things stand does not depend on what sort of tree each one is.
    let soil = patchy_ground(draws, cells, 26);
    let scatter: Vec<i32> = (0..cells * cells).map(|_| draws.int(1_001)).collect();
    let tree_at = |p: PointCm| {
        let cell = cell_at(p);
        match (soil[cell] * 6 + scatter[cell] * 4) / 10 {
            ..460 => TreeKind::Pine,
            460..540 => TreeKind::Birch,
            _ => TreeKind::Broadleaf,
        }
    };
    let oaks: Vec<PointCm> = plants[2]
        .iter()
        .copied()
        .filter(|&p| {
            tree_at(p) == TreeKind::Broadleaf && wild.int(1_000) < config.wild.oak_per_mille.0
        })
        .collect();
    // Mushrooms come up among the trees, clear of everything else that is picked.
    for &p in burdock.iter().chain(&reedmace) {
        bare[cell_at(p)] = false;
    }
    let wooded = |cell: usize| {
        let at = near(cell, 0, 0);
        let grows = bare[cell]
            && !wet(at)
            && !terrain.water.is_dry_pan(at)
            && (BUSH_GROUNDS >> terrain.ground[at]) & 1 == 1;
        if grows {
            i64::from(woods[cell].max(0))
        } else {
            0
        }
    };
    let all = (0..cells * cells).map(wooded).sum::<i64>();
    let each = i64::from(config.wild.mushrooms_per_hectare) * hectares_e2 * 10_000_000 / all.max(1);
    let mut mushrooms = Vec::new();
    for cell in 0..cells * cells {
        let weight = wooded(cell);
        if weight == 0 || i64::from(wild.int(1_000_000)) >= weight * each / 1_000 {
            continue;
        }
        let (x, y) = corner(cell);
        let span = (PLANT_CELL_CM - 2 * PLANT_INSET_CM + 1) as u32;
        let point = PointCm::new(
            Cm(x + PLANT_INSET_CM + wild.int(span)),
            Cm(y + PLANT_INSET_CM + wild.int(span)),
        );
        if on_ground(terrain, mesh, &terrain.ground, point, BUSH_GROUNDS) {
            mushrooms.push(point);
        }
    }
    // Bracken stands where nothing else does, drawn last and from its own stream.
    for &p in &mushrooms {
        bare[cell_at(p)] = false;
    }
    let mut ferns = Draws::new(derive_stream_seed(config.seed, StreamKind::Bracken));
    let thick = patchy_ground(&mut ferns, cells, 14);
    let fern_ground = |cell: usize| {
        let at = near(cell, 0, 0);
        let dry = bare[cell]
            && (BUSH_GROUNDS >> terrain.ground[at]) & 1 == 1
            && !terrain.water.is_dry_pan(at)
            && [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
                .into_iter()
                .all(|(dx, dy)| !wet(near(cell, dx, dy)));
        if dry {
            crate::bracken::likes(thick[cell], woods[cell], soil[cell], steepness(terrain, at))
        } else {
            0
        }
    };
    let all = (0..cells * cells).map(fern_ground).sum::<i64>();
    let each = i64::from(config.bracken.clumps_per_hectare) * hectares_e2 * 10_000_000 / all.max(1);
    let mut bracken = Vec::new();
    for cell in 0..cells * cells {
        let weight = fern_ground(cell);
        if weight == 0 || i64::from(ferns.int(1_000_000)) >= weight * each / 1_000 {
            continue;
        }
        let (x, y) = corner(cell);
        let span = (PLANT_CELL_CM - 2 * PLANT_INSET_CM + 1) as u32;
        let point = PointCm::new(
            Cm(x + PLANT_INSET_CM + ferns.int(span)),
            Cm(y + PLANT_INSET_CM + ferns.int(span)),
        );
        if on_ground(terrain, mesh, &terrain.ground, point, BUSH_GROUNDS) {
            bracken.push(point);
        }
    }
    let (split, banks) = patch_banks(mesh, config.valley_size_cm);
    let mut places = group_places(
        config.valley_size_cm,
        [
            &plants[0], &plants[1], &plants[2], &plants[3], &burdock, &reedmace, &oaks, &mushrooms,
            &bracken,
        ],
        split,
        &|patch, p| {
            let Some(banks) = banks.get(&patch) else {
                return Some(0);
            };
            let t = walkable_triangle(mesh, p).filter(|&t| mesh.region[t] == mesh.main_region)?;
            banks.get(&t).copied().or(Some(t as i32))
        },
    );
    places.set_tree_kinds(tree_at);
    places.set_harmful(|| wild.int(1_000) < config.wild.harmful_per_mille.0);
    places.set_reed_waters(|p| {
        let water = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .map(|(dx, dy)| near(cell_at(p), dx, dy))
            .find(|&at| wet(at))?;
        Some(terrain.water.bodies[terrain.water.body[water] as usize].id)
    });
    places
}

/// Rise of the ground across one cell of the terrain, in thousandths of its side.
fn steepness(terrain: &Terrain, cell: usize) -> i32 {
    let (col, row) = (cell % terrain.cells, cell / terrain.cells);
    let first = row * (terrain.cells + 1) + col;
    let corners = [
        first,
        first + 1,
        first + terrain.cells + 1,
        first + terrain.cells + 2,
    ]
    .map(|i| terrain.height[i]);
    let rise = corners.iter().max().unwrap_or(&0) - corners.iter().min().unwrap_or(&0);
    (i64::from(rise) * 1_000 / i64::from(terrain.cell_cm.0)) as i32
}

/// Which patches water divides, and for those and any that touch land off the mainland, the bank
/// each of their ground triangles belongs to: ground connected without going round by another patch.
fn patch_banks(mesh: &GroundMesh, size: Cm) -> (Vec<bool>, BTreeMap<usize, BTreeMap<usize, i32>>) {
    let across = patches_across(size);
    let mut ground: Vec<Vec<usize>> = vec![Vec::new(); across * across];
    let cells = |of: &[i32], t: usize| {
        let v = [0, 1, 2].map(|i| of[mesh.tv[3 * t + i] as usize]);
        let cell = |cm: i32| cm.div_euclid(PATCH_CM).clamp(0, across as i32 - 1) as usize;
        let (low, high) = (v[0].min(v[1]).min(v[2]), v[0].max(v[1]).max(v[2]));
        cell(low)..=cell(high)
    };
    for t in (0..mesh.triangles).filter(|&t| mesh.area[t] == GROUND_AREA) {
        for row in cells(&mesh.vy, t) {
            for col in cells(&mesh.vx, t) {
                ground[row * across + col].push(t);
            }
        }
    }
    let mut split = vec![false; across * across];
    let mut banks = BTreeMap::new();
    for (patch, triangles) in ground.iter().enumerate() {
        let mut bank: BTreeMap<usize, i32> = BTreeMap::new();
        for &root in triangles {
            if bank.contains_key(&root) {
                continue;
            }
            split[patch] = !bank.is_empty();
            bank.insert(root, root as i32);
            let mut open = vec![root];
            while let Some(t) = open.pop() {
                for &next in &mesh.tn[3 * t..3 * t + 3] {
                    let Ok(next) = usize::try_from(next) else {
                        continue;
                    };
                    // `triangles` is in ascending order.
                    if triangles.binary_search(&next).is_ok() && !bank.contains_key(&next) {
                        bank.insert(next, root as i32);
                        open.push(next);
                    }
                }
            }
        }
        if split[patch]
            || triangles
                .iter()
                .any(|&t| mesh.region[t] != mesh.main_region)
        {
            banks.insert(patch, bank);
        }
    }
    (split, banks)
}

/// Generates terrain, constrained mesh, plants, loose stones, and starting hearths.
pub fn generate_layout(config: &ValleyConfig) -> Result<ValleyLayout, LayoutError> {
    let mut layout = generate_land(config)?;
    let (camp, hearths) = settle_land(config, &layout, &layout.terrain, &layout.mesh)?;
    layout.camp = camp;
    layout.hearths = hearths;
    Ok(layout)
}

/// Generates the land before anyone settles on it: the camp is its middle and there are no hearths.
pub(crate) fn generate_land(config: &ValleyConfig) -> Result<ValleyLayout, LayoutError> {
    let mut draws = Draws::new(derive_stream_seed(config.seed, StreamKind::Layout));
    let terrain = generate_terrain(config).map_err(|e| LayoutError(e.0))?;
    let mesh = build_mesh(&terrain, &MeshSettings::from_config(config));
    let places = grow_plants(config, &terrain, &mesh, &mut draws);
    let size = config.valley_size_cm.0;
    let ground = terrain.ground.clone();
    let cell_cm = terrain.cell_cm.0;
    let mut nav_ground = vec![0u8; mesh.triangles];
    for t in 0..mesh.triangles {
        let col = (terrain.cells - 1).min((mesh.cx[t] / cell_cm) as usize);
        let row = (terrain.cells - 1).min((mesh.cy[t] / cell_cm) as usize);
        nav_ground[t] = ground[row * terrain.cells + col];
    }
    let chunk_links = build_chunk_links(&mesh);
    Ok(ValleyLayout {
        places: Arc::new(places),
        mesh,
        nav_ground,
        chunk_links,
        camp: PointCm::new(Cm(size / 2), Cm(size / 2)),
        terrain,
        ground,
        hearths: Vec::new(),
    })
}

/// Picks the camp and each founder's hearth on land from [`generate_land`].
///
/// The terrain and mesh are passed on their own because a finished land keeps them elsewhere.
pub(crate) fn settle_land(
    config: &ValleyConfig,
    land: &ValleyLayout,
    terrain: &Terrain,
    mesh: &GroundMesh,
) -> Result<(PointCm, Vec<PointCm>), LayoutError> {
    let (places, ground) = (&land.places, &land.ground);
    let mut camp = land.camp;

    if !config.scattered {
        let half_cell = terrain.cell_cm.0 / 2;
        let cell_pt = |id: usize| {
            PointCm::new(
                Cm(((id % terrain.cells) as i32) * terrain.cell_cm.0 + half_cell),
                Cm(((id / terrain.cells) as i32) * terrain.cell_cm.0 + half_cell),
            )
        };
        let mut candidates: Vec<(u64, usize)> = (0..(terrain.cells * terrain.cells))
            .map(|id| {
                let p = cell_pt(id);
                (distance_sq_xy(p.x.0, p.y.0, camp.x.0, camp.y.0), id)
            })
            .collect();
        candidates.sort_unstable();
        let camp_radius = Cm(config.hut_ring_cm.0 * ceil_isqrt_i32(config.founders) + 200);
        let mut best_camp: Option<(i64, u64, PointCm)> = None;
        let mut checked = 0usize;
        for (_, id) in candidates {
            let p = cell_pt(id);
            if on_main_land(mesh, p)
                && places.is_clear(p, crate::social::CAMP_PLACE_CLEARANCE_CM)
                && circle_on_ground(terrain, mesh, ground, p, camp_radius, BUSH_GROUNDS)
            {
                let d_sq = distance_sq_xy(p.x.0, p.y.0, camp.x.0, camp.y.0);
                let (slope_pm, spread_cm) =
                    footprint_slope_and_spread(mesh, p, Cm(300)).unwrap_or((0, 0));
                let steep_pen = if slope_pm > 250 {
                    50_000
                } else if slope_pm > 150 {
                    8_000
                } else {
                    0
                };
                let dist_m = (d_sq.isqrt() as i64) / 100;
                let score =
                    steep_pen + i64::from(slope_pm) * 25 + i64::from(spread_cm) * 6 + dist_m * 15;
                if best_camp.is_none_or(|(bs, bd, bp)| {
                    (score, d_sq, p.y.0, p.x.0) < (bs, bd, bp.y.0, bp.x.0)
                }) {
                    best_camp = Some((score, d_sq, p));
                }
                checked += 1;
                if checked >= 64 {
                    break;
                }
            }
        }
        camp = best_camp.map(|(_, _, p)| p).ok_or_else(|| {
            LayoutError("No dry camp with room for the initial hearth slots".to_string())
        })?;
    }

    let hearths = if config.scattered {
        let mut starts = draw_starts(config, terrain, mesh, ground)?;
        for s in &mut starts {
            if !places.is_clear(*s, 100)
                && let Some(clear_pt) =
                    crate::social::choose_camp_flag(config, mesh, places, *s, &[], &|p| {
                        on_main_land(mesh, p) && circle_walkable(mesh, p, Cm(100))
                    })
            {
                *s = clear_pt;
            }
        }
        starts
    } else {
        let count = config.founders.max(0) as usize;
        let mut placed = Vec::with_capacity(count);
        for slot in 0..count {
            let h = crate::social::choose_hut_site(
                config,
                mesh,
                places,
                camp,
                0,
                slot,
                &placed,
                &|p| on_main_land(mesh, p) && circle_walkable(mesh, p, Cm(100)),
            )
            .ok_or_else(|| {
                LayoutError("No clear dry hut site available around initial camp".to_string())
            })?;
            placed.push(h);
        }
        placed
    };
    Ok((camp, hearths))
}

/// Returns the placement failure message, or `None` when a valid layout builds cleanly.
pub fn layout_error(config: &ValleyConfig) -> Option<String> {
    generate_layout(config).err().map(|e| e.0)
}

/// Ensures nav mesh ground slice has no water triangles classified as wrong ground region.
#[inline]
pub fn is_ground_triangle(mesh: &GroundMesh, t: usize) -> bool {
    mesh.area[t] == GROUND_AREA
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::distance;
    use crate::mesh::{MeshSettings, mesh_violations};
    use crate::view::PlaceKind;
    use crate::water::water_violations;
    use std::collections::BTreeSet;

    #[test]
    fn layout_is_deterministic_and_files_each_plant_under_its_patch() {
        let cfg = ValleyConfig::flat_land();
        let layout = generate_layout(&cfg).expect("flat layout");
        let again = generate_layout(&cfg).expect("repeat layout");
        assert_eq!(again.places, layout.places);

        let other = generate_layout(&ValleyConfig {
            seed: 1,
            ..cfg.clone()
        })
        .expect("seed 1");
        assert_ne!(other.places, layout.places);
        for id in 0..layout.places.count {
            for plant in layout.places.plants(id) {
                let p = layout.places.plant_point(plant);
                assert_eq!(
                    layout.places.patch_at(p.x.0, p.y.0),
                    layout.places.patch[id] as usize
                );
                for coord in [p.x.0, p.y.0] {
                    assert!((0..=cfg.valley_size_cm.0).contains(&coord));
                }
            }
        }
    }

    #[test]
    fn grouped_and_scattered_starts_preserve_plants_and_ring_geometry() {
        let cfg = ValleyConfig::flat_land();
        let scattered = generate_layout(&cfg).expect("scattered layout");
        let grouped = generate_layout(&ValleyConfig {
            scattered: false,
            ..cfg.clone()
        })
        .expect("grouped layout");

        assert_eq!(grouped.places, scattered.places);
        assert!(
            grouped
                .places
                .is_clear(grouped.camp, crate::social::CAMP_PLACE_CLEARANCE_CM)
        );
        let mut dists = Vec::new();
        for (i, &h) in grouped.hearths.iter().enumerate() {
            assert!(
                grouped
                    .places
                    .is_clear(h, crate::social::HUT_PLACE_CLEARANCE_CM)
            );
            let d = distance(h, grouped.camp).0;
            assert!(
                (crate::social::HUT_FIRE_CLEARANCE_CM..=1_900).contains(&d),
                "grouped hearth {i} out of cluster range: {d} cm"
            );
            for &prev in &grouped.hearths[..i] {
                assert!(distance(h, prev).0 >= crate::social::HUT_MIN_SPACING_CM);
            }
            dists.push(d);
        }
        let min_d = *dists.iter().min().unwrap();
        let max_d = *dists.iter().max().unwrap();
        assert!(
            max_d - min_d >= 150,
            "expected organic grouped hearth cluster, got {dists:?}"
        );

        let start_spacing_sq =
            (i64::from(cfg.start_spacing_cm.0) * i64::from(cfg.start_spacing_cm.0)) as u64;
        for (i, &s) in scattered.hearths.iter().enumerate() {
            assert!(s.x.0 >= 0 && s.y.0 <= cfg.valley_size_cm.0);
            for &prev in &scattered.hearths[..i] {
                assert!(distance_sq_xy(s.x.0, s.y.0, prev.x.0, prev.y.0) >= start_spacing_sq);
            }
        }

        let eight = draw_starts(
            &ValleyConfig {
                founders: 8,
                ..cfg.clone()
            },
            &scattered.terrain,
            &scattered.mesh,
            &scattered.ground,
        )
        .expect("8 starts");
        let nine = draw_starts(
            &ValleyConfig { founders: 9, ..cfg },
            &scattered.terrain,
            &scattered.mesh,
            &scattered.ground,
        )
        .expect("9 starts");
        assert_eq!(nine.len(), 9);
        assert_eq!(&nine[..8], &eight[..]);
    }

    #[test]
    fn small_moraine_layout_has_bare_stone_and_plants_only_where_they_can_grow() {
        let cfg = ValleyConfig {
            valley_size_cm: Cm(120_000),
            relief_wavelength_cm: Cm(60_000),
            start_area_cm: Cm(60_000),
            small_kettle_count: 6,
            large_kettle_count: 1,
            drumlin_count: 12,
            hummock_count: 30,
            ..ValleyConfig::default()
        };
        let layout = generate_layout(&cfg).expect("small moraine layout");
        assert!(water_violations(&layout.terrain.water).is_empty());
        assert_eq!(
            mesh_violations(
                &layout.mesh,
                &layout.terrain,
                &MeshSettings::from_config(&cfg)
            ),
            Vec::<String>::new()
        );
        let kinds: BTreeSet<u8> = layout.ground.iter().copied().collect();
        assert_eq!(kinds, BTreeSet::from([GRASS, DIRT, STONE]));
        for id in 0..layout.places.count {
            let grounds = if layout.places.kind[id] == PlaceKind::StoneOutcrop {
                STONE_GROUNDS
            } else {
                BUSH_GROUNDS
            };
            for plant in layout.places.plants(id) {
                assert!(on_ground(
                    &layout.terrain,
                    &layout.mesh,
                    &layout.ground,
                    layout.places.plant_point(plant),
                    grounds
                ));
            }
        }
        for &hearth in &layout.hearths {
            assert_ne!(
                layout.ground[cell_of(&layout.terrain, hearth.x.0, hearth.y.0)],
                STONE
            );
        }
    }

    #[test]
    fn canonical_default_valley_generates_clean_terrain_water_and_mesh() {
        let cfg = ValleyConfig::default();
        assert_eq!(cfg.validate(), Ok(()));
        let terrain = generate_terrain(&cfg).expect("canonical terrain");
        assert!(water_violations(&terrain.water).is_empty());
        let settings = MeshSettings::from_config(&cfg);
        let mesh = build_mesh(&terrain, &settings);
        assert_eq!(mesh.constraint_failures, 0);
        assert_eq!(
            mesh_violations(&mesh, &terrain, &settings),
            Vec::<String>::new()
        );
        assert_eq!(terrain.drumlins.len(), cfg.drumlin_count as usize);
        assert_eq!(terrain.moraines.len(), cfg.moraine_belt_count as usize);
        assert!(mesh.main_region >= 0);
    }

    #[test]
    fn birth_minutes_are_negative_and_deterministic() {
        let cfg = ValleyConfig::flat_land().skilled();
        let b1 = draw_birth_minutes(&cfg);
        let b2 = draw_birth_minutes(&cfg);
        assert_eq!(b1, b2);
        assert_eq!(b1.len(), cfg.founders as usize);
        assert!(b1.iter().all(|m| m.0 < 0));
    }

    #[test]
    fn draw_natures_and_talents_are_repeatable_prefix_stable_and_match_life13_vectors() {
        let cfg = ValleyConfig::default().skilled();
        let n1 = draw_natures(&cfg, &[]).expect("natures");
        let n2 = draw_natures(&cfg, &[]).expect("natures repeat");
        assert_eq!(n1, n2);
        let n8 = draw_natures(
            &ValleyConfig {
                founders: 8,
                ..cfg.clone()
            },
            &[],
        )
        .expect("8 natures");
        assert_eq!(n8, n1[..8]);

        let t3 = draw_talents(&ValleyConfig {
            founders: 3,
            ..cfg.clone()
        });
        assert_eq!(t3, draw_talents(&cfg)[..3]);

        // Exact vectors from `archive/ts-browser-life19:src/valley/life13-founders.json`.
        type TalentVector = (usize, i32, i32, i32, u8);
        let expected_seeds: &[(u32, &[TalentVector])] = &[
            (
                20_260_813,
                &[
                    (0, -824, -29, 240, 1),
                    (1, 437, 752, -762, 1),
                    (2, 621, -147, 1_113, 1),
                    (6, 1_553, 123, 1_098, 3),
                    (17, -2_072, -917, -292, 7),
                    (39, -212, 1_093, -1_054, 5),
                ],
            ),
            (
                1,
                &[
                    (0, 59, -277, 1_948, 3),
                    (1, -808, -89, -807, 3),
                    (2, 1_693, 628, -19, 1),
                    (6, 712, 1_425, 158, 5),
                    (17, -814, 2_254, 1_031, 1),
                    (39, 873, -902, 362, 3),
                ],
            ),
            (
                2,
                &[
                    (0, 377, 1_016, -798, 1),
                    (1, -854, 1_259, 202, 1),
                    (2, 331, -392, -846, 1),
                    (6, -178, -1_558, -600, 1),
                    (17, -367, 504, -127, 1),
                    (39, 1_663, -201, 1_897, 1),
                ],
            ),
        ];
        for &(seed, checks) in expected_seeds {
            let talents = draw_talents(&ValleyConfig {
                seed,
                ..cfg.clone()
            });
            for &(idx, forage, wood, craft, known) in checks {
                assert_eq!(
                    talents[idx],
                    FounderTalent {
                        talents: Talents {
                            forage,
                            wood,
                            craft,
                            ..talents[idx].talents
                        },
                        known,
                    },
                    "seed={seed} idx={idx}"
                );
            }
        }
    }
}
