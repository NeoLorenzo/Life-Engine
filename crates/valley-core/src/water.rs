//! Priority-Flood drainage, lakes, river reaches, and deterministic integer cell heap
//! ported from `archive/ts-browser-life19:src/valley/water.ts`.

use std::collections::BTreeSet;

use crate::banks::{BankGeometry, bank_violations};
use crate::units::Cm;

/// Kind of hydrology feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WaterBodyKind {
    Lake,
    River,
}

/// Immutable lake or river reach derived from terrain heights.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaterBody {
    pub id: i32,
    pub kind: WaterBodyKind,
    pub cells: Vec<usize>,
    pub area_m2: i64,
    pub max_depth_cm: Cm,
    pub outlet: i32,
}

/// Complete immutable drainage grid; cell IDs increase across rows and all boundary cells are open outlets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaterGrid {
    pub shore: Option<BankGeometry>,
    pub cells: usize,
    pub cell_cm: Cm,
    pub bed: Vec<i32>,
    /// Height each cell would fill to before spilling over; the water surface where `body` is wet.
    pub level: Vec<i32>,
    pub parent: Vec<i32>,
    pub rank: Vec<i32>,
    pub order: Vec<i32>,
    pub catchment_m2: Vec<i64>,
    /// Index into `bodies`, or `-1` for dry ground.
    pub body: Vec<i32>,
    pub bodies: Vec<WaterBody>,
}

impl WaterGrid {
    /// Empty placeholder grid used after immutable simulation navigation is extracted.
    pub fn empty() -> Self {
        Self {
            shore: None,
            cells: 0,
            cell_cm: Cm(0),
            bed: Vec::new(),
            level: Vec::new(),
            parent: Vec::new(),
            rank: Vec::new(),
            order: Vec::new(),
            catchment_m2: Vec::new(),
            body: Vec::new(),
            bodies: Vec::new(),
        }
    }

    /// Whether this cell is the floor of a pool that has dried up: a hollow with no water in it.
    #[inline]
    pub fn is_dry_pan(&self, cell: usize) -> bool {
        self.body[cell] < 0 && self.level[cell] > self.bed[cell]
    }
}

/// Validation failure when constructing a [`WaterGrid`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaterError(pub String);

impl core::fmt::Display for WaterError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}

/// A priority with the ID below it, so that one comparison settles both.
type HeapItem = i128;

#[inline]
fn heap_item(priority: i64, id: u32) -> HeapItem {
    i128::from(priority) << 32 | i128::from(id)
}

/// Stable integer-priority binary min-heap keyed by `(priority, id)`, shared by drainage and route search.
#[derive(Debug, Clone, Default)]
pub struct CellHeap {
    items: Vec<HeapItem>,
}

impl CellHeap {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            items: Vec::with_capacity(cap),
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    #[inline]
    pub fn min_priority(&self) -> Option<i64> {
        self.items.first().map(|&it| (it >> 32) as i64)
    }

    #[inline]
    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn reprioritize(&mut self, mut priority_of: impl FnMut(u32) -> Option<i64>) {
        let unique: BTreeSet<u32> = self.items.iter().map(|&it| it as u32).collect();
        self.clear();
        for id in unique {
            if let Some(priority) = priority_of(id) {
                self.push(id, priority);
            }
        }
    }

    #[inline]
    pub fn push(&mut self, id: u32, priority: i64) {
        let item = heap_item(priority, id);
        let mut i = self.items.len();
        self.items.push(item);
        while i > 0 {
            let p = (i - 1) >> 2;
            let parent = self.items[p];
            if item >= parent {
                break;
            }
            self.items[i] = parent;
            i = p;
        }
        self.items[i] = item;
    }

    #[inline]
    pub fn pop(&mut self) -> Option<(u32, i64)> {
        let prio = self.min_priority()?;
        Some((self.pop_id(), prio))
    }

    /// Pops the lowest `(priority, id)` entry. Panics if empty.
    #[inline]
    pub fn pop_id(&mut self) -> u32 {
        assert!(!self.items.is_empty(), "cannot pop an empty cell heap");
        let first = self.items[0] as u32;
        let last = self.items.pop().expect("non-empty heap");
        let items = self.items.as_mut_slice();
        let count = items.len();
        if count > 0 {
            let mut i = 0usize;
            loop {
                let c0 = (i << 2) + 1;
                if c0 >= count {
                    break;
                }
                let mut child = c0;
                let mut best = items[c0];
                let end = (c0 + 4).min(count);
                let mut c = c0 + 1;
                while c < end {
                    let v = items[c];
                    if v < best {
                        best = v;
                        child = c;
                    }
                    c += 1;
                }
                if best >= last {
                    break;
                }
                items[i] = best;
                i = child;
            }
            items[i] = last;
        }
        first
    }
}

/// Compact 4-ary min-heap packing non-negative 43-bit `priority` and 21-bit `id` into one `u64`.
#[derive(Debug, Clone, Default)]
pub(crate) struct FastHeap {
    items: Vec<u64>,
}

impl FastHeap {
    pub(crate) const ID_BITS: u32 = 21;
    pub(crate) const MAX_ID: usize = (1usize << Self::ID_BITS) - 1;
    pub(crate) const ID_MASK: u64 = Self::MAX_ID as u64;

    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    #[inline]
    pub(crate) fn clear(&mut self) {
        self.items.clear();
    }

    #[inline]
    pub(crate) fn push(&mut self, id: u32, priority: i64) {
        let item = ((priority as u64) << Self::ID_BITS) | u64::from(id);
        let mut i = self.items.len();
        self.items.push(item);
        while i > 0 {
            let p = (i - 1) >> 2;
            let parent = self.items[p];
            if item >= parent {
                break;
            }
            self.items[i] = parent;
            i = p;
        }
        self.items[i] = item;
    }

    #[inline]
    pub(crate) fn pop_id(&mut self) -> u32 {
        let first = (self.items[0] & Self::ID_MASK) as u32;
        let last = self.items.pop().expect("non-empty fast heap");
        let items = self.items.as_mut_slice();
        let count = items.len();
        if count > 0 {
            let mut i = 0usize;
            loop {
                let c0 = (i << 2) + 1;
                if c0 >= count {
                    break;
                }
                let mut child = c0;
                let mut best = items[c0];
                if c0 + 3 < count {
                    let v1 = items[c0 + 1];
                    let v2 = items[c0 + 2];
                    let v3 = items[c0 + 3];
                    if v1 < best {
                        best = v1;
                        child = c0 + 1;
                    }
                    if v2 < best {
                        best = v2;
                        child = c0 + 2;
                    }
                    if v3 < best {
                        best = v3;
                        child = c0 + 3;
                    }
                } else {
                    let mut c = c0 + 1;
                    while c < count {
                        let v = items[c];
                        if v < best {
                            best = v;
                            child = c;
                        }
                        c += 1;
                    }
                }
                if best >= last {
                    break;
                }
                items[i] = best;
                i = child;
            }
            items[i] = last;
        }
        first
    }
}

/// Zero-allocation stack container for the 2..=4 cardinal neighbours of a grid cell.
#[derive(Debug, Clone, Copy)]
pub struct CardinalNeighbors {
    items: [usize; 4],
    len: usize,
}

impl CardinalNeighbors {
    #[inline]
    pub fn as_slice(&self) -> &[usize] {
        &self.items[..self.len]
    }
}

/// Cardinal neighbours in exact Life 19 order: north, west, east, south.
#[inline]
pub fn cardinal_cells(cells: usize, id: usize) -> CardinalNeighbors {
    let mut items = [0usize; 4];
    let mut len = 0usize;
    let col = id % cells;
    if id >= cells {
        items[len] = id - cells;
        len += 1;
    }
    if col > 0 {
        items[len] = id - 1;
        len += 1;
    }
    if col + 1 < cells {
        items[len] = id + 1;
        len += 1;
    }
    if id + cells < cells * cells {
        items[len] = id + cells;
        len += 1;
    }
    CardinalNeighbors { items, len }
}

/// Runs Priority-Flood drainage, extracts lakes and river reaches, and cuts river channels.
pub fn derive_water(
    cells: usize,
    cell_cm: Cm,
    heights: &[i32],
    river_catchment_m2: i64,
    river_depth_cm: Cm,
) -> Result<WaterGrid, WaterError> {
    if !(1..=2_000).contains(&cells)
        || cell_cm.0 < 100
        || cell_cm.0 % 100 != 0
        || heights.len() != cells * cells
        || river_catchment_m2 <= 0
        || river_depth_cm.0 <= 0
        || heights
            .iter()
            .any(|&h| h.checked_sub(river_depth_cm.0).is_none())
    {
        return Err(WaterError(
            "unsupported water grid, catchment threshold or channel depth".to_string(),
        ));
    }

    let count = heights.len();
    let mut bed = heights.to_vec();
    let mut level = heights.to_vec();
    let mut parent = vec![-1i32; count];
    let mut rank = vec![0i32; count];
    let mut order = vec![0i32; count];
    let mut visited = vec![false; count];
    let mut heap = CellHeap::with_capacity(4 * cells);

    for id in 0..count {
        let on_edge =
            id < cells || id >= count - cells || id % cells == 0 || id % cells == cells - 1;
        if on_edge {
            visited[id] = true;
            heap.push(id as u32, i64::from(level[id]));
        }
    }

    let mut next_rank = 0i32;
    while !heap.is_empty() {
        let id = heap.pop_id() as usize;
        rank[id] = next_rank;
        order[next_rank as usize] = id as i32;
        next_rank += 1;
        for &neighbour in cardinal_cells(cells, id).as_slice() {
            if visited[neighbour] {
                continue;
            }
            visited[neighbour] = true;
            parent[neighbour] = id as i32;
            level[neighbour] = bed[neighbour].max(level[id]);
            heap.push(neighbour as u32, i64::from(level[neighbour]));
        }
    }

    let cell_side_m = i64::from(cell_cm.0 / 100);
    let cell_area = cell_side_m * cell_side_m;
    let mut catchment_m2 = vec![cell_area; count];
    for i in (0..count).rev() {
        let id = order[i] as usize;
        let p = parent[id];
        if p >= 0 {
            catchment_m2[p as usize] += catchment_m2[id];
        }
    }

    let mut body = vec![-1i32; count];
    let mut bodies = Vec::new();
    for id in 0..count {
        if level[id] <= bed[id] || body[id] >= 0 {
            continue;
        }
        let index = bodies.len() as i32;
        let mut members = vec![id];
        body[id] = index;
        let mut cursor = 0usize;
        while cursor < members.len() {
            let current = members[cursor];
            cursor += 1;
            for &neighbour in cardinal_cells(cells, current).as_slice() {
                if body[neighbour] < 0
                    && level[neighbour] == level[id]
                    && level[neighbour] > bed[neighbour]
                {
                    body[neighbour] = index;
                    members.push(neighbour);
                }
            }
        }
        let outlet_cell = *members
            .iter()
            .min_by_key(|&&cell| rank[cell])
            .expect("non-empty lake");
        let max_depth = members
            .iter()
            .map(|&cell| level[cell] - bed[cell])
            .max()
            .unwrap_or(0);
        bodies.push(WaterBody {
            id: id as i32,
            kind: WaterBodyKind::Lake,
            area_m2: (members.len() as i64) * cell_area,
            max_depth_cm: Cm(max_depth),
            outlet: parent[outlet_cell],
            cells: members,
        });
    }

    let mut river = vec![false; count];
    let mut incoming = vec![0u8; count];
    for id in 0..count {
        if body[id] < 0 && catchment_m2[id] >= river_catchment_m2 {
            river[id] = true;
        }
    }
    for id in 0..count {
        let downstream = parent[id];
        if river[id] && downstream >= 0 && river[downstream as usize] {
            incoming[downstream as usize] += 1;
        }
    }

    // A reach starts at a source, a lake exit, or a junction; junctions belong to their downstream reach.
    let mut reaches: Vec<Vec<usize>> = Vec::new();
    for id in 0..count {
        if !river[id] || incoming[id] == 1 {
            continue;
        }
        let mut members = Vec::new();
        let mut cursor = id as i32;
        while cursor >= 0 && river[cursor as usize] {
            let cu = cursor as usize;
            members.push(cu);
            let next = parent[cu];
            if next < 0 || !river[next as usize] || incoming[next as usize] != 1 {
                break;
            }
            cursor = next;
        }
        reaches.push(members);
    }
    reaches.sort_by_key(|members| *members.iter().min().unwrap_or(&usize::MAX));

    let first_reach_id = bodies.last().map_or(0, |last| last.id + 1);
    for (reach_id, members) in (first_reach_id..).zip(reaches) {
        let index = bodies.len() as i32;
        for &cell in &members {
            body[cell] = index;
            bed[cell] = level[cell] - river_depth_cm.0;
        }
        let last_cell = *members.last().expect("non-empty reach");
        bodies.push(WaterBody {
            id: reach_id,
            kind: WaterBodyKind::River,
            area_m2: (members.len() as i64) * cell_area,
            max_depth_cm: river_depth_cm,
            outlet: parent[last_cell],
            cells: members,
        });
    }

    Ok(WaterGrid {
        shore: None,
        cells,
        cell_cm,
        bed,
        level,
        parent,
        rank,
        order,
        catchment_m2,
        body,
        bodies,
    })
}

/// Dries up lakes smaller than `min_area_m2`, leaving their hollows as [`WaterGrid::is_dry_pan`].
///
/// `area2` is twice each body's surface in cm², as its banks measure it. A lake that a river runs
/// into or out of never dries. Two lakes never lie side by side: drainage gives such cells one level
/// and so one lake, and lakes that meet at a corner keep their own levels.
pub fn dry_small_pools(grid: &mut WaterGrid, area2: &[i128], min_area_m2: i64) {
    let on_river = |lake: &WaterBody| {
        lake.cells.iter().any(|&cell| {
            cardinal_cells(grid.cells, cell)
                .as_slice()
                .iter()
                .any(|&next| {
                    usize::try_from(grid.body[next])
                        .is_ok_and(|b| grid.bodies[b].kind == WaterBodyKind::River)
                })
        })
    };
    let mut kept = grid
        .bodies
        .iter()
        .zip(area2)
        .map(|(body, &area)| {
            area >= 20_000 * i128::from(min_area_m2)
                || body.kind == WaterBodyKind::River
                || on_river(body)
        })
        .collect::<Vec<_>>()
        .into_iter();
    grid.bodies.retain(|_| kept.next() == Some(true));
    grid.body.fill(-1);
    for (index, body) in grid.bodies.iter().enumerate() {
        for &cell in &body.cells {
            grid.body[cell] = index as i32;
        }
    }
}

/// Independent structural checks for an immutable [`WaterGrid`].
pub fn water_violations(grid: &WaterGrid) -> Vec<String> {
    let mut errors = match &grid.shore {
        Some(shore) => bank_violations(shore, grid),
        None => Vec::new(),
    };
    let count = grid.body.len();
    let cells = grid.cells;
    let cell_side_m = i64::from(grid.cell_cm.0 / 100);
    let cell_area = cell_side_m * cell_side_m;
    let mut membership = vec![-1i32; count];
    let mut seen_ranks = vec![false; count];
    let mut catchment = vec![cell_area; count];

    for index in (0..grid.order.len()).rev() {
        let cell = grid.order[index] as usize;
        if grid.rank[cell] != index as i32 || seen_ranks[cell] {
            errors.push("Drainage ranks are not a permutation".to_string());
        }
        seen_ranks[cell] = true;
        let p = grid.parent[cell];
        if p >= 0 && (p as usize) < count {
            catchment[p as usize] += catchment[cell];
        }
    }

    for i in 0..count {
        let p = grid.parent[i];
        if catchment[i] != grid.catchment_m2[i] {
            errors.push(format!("Invalid contributing area {i}"));
        }
        if p == -1 {
            let on_edge =
                i < cells || i >= cells * (cells - 1) || i % cells == 0 || i % cells == cells - 1;
            if !on_edge {
                errors.push(format!("Interior outlet {i}"));
            }
        } else {
            let valid_parent = p >= 0 && (p as usize) < count && {
                let pu = p as usize;
                cardinal_cells(cells, i).as_slice().contains(&pu)
                    && grid.rank[pu] < grid.rank[i]
                    && grid.level[pu] <= grid.level[i]
            };
            if !valid_parent {
                errors.push(format!("Invalid downstream edge {i}"));
            }
        }
    }

    let mut body_ids = BTreeSet::new();
    for (index, water) in grid.bodies.iter().enumerate() {
        if water.cells.is_empty() {
            errors.push(format!("Empty water body {}", water.id));
            continue;
        }
        let minimum = *water.cells.iter().min().expect("non-empty body");
        let depth = water
            .cells
            .iter()
            .map(|&cell| grid.level[cell] - grid.bed[cell])
            .max()
            .unwrap_or(0);
        if water.kind == WaterBodyKind::Lake && water.id != minimum as i32 {
            errors.push(format!("Invalid lake ID {}", water.id));
        }
        if water.max_depth_cm.0 != depth {
            errors.push(format!("Invalid depth {}", water.id));
        }
        if !body_ids.insert(water.id) {
            errors.push(format!("Duplicate body ID {}", water.id));
        }
        match water.kind {
            WaterBodyKind::Lake => {
                let first = *water
                    .cells
                    .iter()
                    .min_by_key(|&&cell| grid.rank[cell])
                    .expect("non-empty lake");
                if water.outlet != grid.parent[first]
                    || (water.outlet >= 0 && grid.body[water.outlet as usize] == index as i32)
                {
                    errors.push(format!("Invalid lake spill {}", water.id));
                }
            }
            WaterBodyKind::River => {
                let last = *water.cells.last().expect("non-empty reach");
                if water.outlet != grid.parent[last] {
                    errors.push(format!("Invalid reach outlet {}", water.id));
                }
                for pair in water.cells.windows(2) {
                    if grid.parent[pair[0]] != pair[1] as i32 {
                        errors.push(format!("Disconnected reach {}", water.id));
                    }
                }
            }
        }
        if grid.shore.is_none() && water.area_m2 != (water.cells.len() as i64) * cell_area {
            errors.push(format!("Invalid area {}", water.id));
        }
        let first_level = grid.level[water.cells[0]];
        for &cell in &water.cells {
            if membership[cell] != -1
                || grid.body[cell] != index as i32
                || grid.bed[cell] >= grid.level[cell]
            {
                errors.push(format!("Invalid wet membership {cell}"));
            }
            membership[cell] = index as i32;
            if water.kind == WaterBodyKind::Lake && grid.level[cell] != first_level {
                errors.push(format!("Uneven lake {}", water.id));
            }
        }
    }

    for (i, &mem) in membership.iter().enumerate() {
        if mem != grid.body[i] {
            errors.push(format!("Missing wet membership {i}"));
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_bowl_to_spill_with_acyclic_drainage_and_catches_corruption() {
        let heights = [
            10, 10, 10, 10, 10, 10, 2, 2, 2, 10, 10, 2, 0, 2, 5, 10, 2, 2, 2, 10, 10, 10, 10, 10,
            10,
        ];
        let grid = derive_water(5, Cm(500), &heights, 100_000, Cm(50)).expect("valid grid");
        assert!(water_violations(&grid).is_empty());
        assert_eq!(grid.bodies.len(), 1);
        assert_eq!(grid.bodies[0].id, 6);
        assert_eq!(grid.bodies[0].kind, WaterBodyKind::Lake);
        assert_eq!(grid.bodies[0].area_m2, 225);
        assert_eq!(grid.bodies[0].max_depth_cm, Cm(5));
        assert_eq!(grid.level[12], 5);
        assert_eq!(
            derive_water(5, Cm(500), &heights, 100_000, Cm(50)).expect("deterministic"),
            grid
        );

        let mut corrupt = grid.clone();
        corrupt.parent[12] = 12;
        assert!(
            water_violations(&corrupt)
                .iter()
                .any(|e| e == "Invalid downstream edge 12")
        );
    }

    #[test]
    fn small_lakes_dry_into_pans_unless_a_river_meets_them() {
        let heights = [
            10, 10, 10, 10, 10, 10, 2, 2, 2, 10, 10, 2, 0, 2, 5, 10, 2, 2, 2, 10, 10, 10, 10, 10,
            10,
        ];
        let lake = derive_water(5, Cm(500), &heights, 100_000, Cm(50)).expect("valid grid");
        let area2 = [225 * 20_000];
        let mut kept = lake.clone();
        dry_small_pools(&mut kept, &area2, 225);
        assert_eq!(kept, lake);

        let mut dried = lake.clone();
        dry_small_pools(&mut dried, &area2, 226);
        assert!(dried.bodies.is_empty());
        assert_eq!(dried.bed, lake.bed);
        for cell in 0..25 {
            assert!(dried.body[cell] < 0);
            assert_eq!(dried.is_dry_pan(cell), lake.body[cell] >= 0);
        }
        assert!(water_violations(&dried).is_empty());

        let fed = derive_water(5, Cm(500), &heights, 250, Cm(50)).expect("valid grid");
        assert_eq!(fed.bodies.len(), 2);
        let mut still = fed.clone();
        dry_small_pools(&mut still, &[225 * 20_000, 25 * 20_000], 1_000);
        assert_eq!(still, fed);
    }

    #[test]
    fn keeps_flats_dry_and_partitions_slope_reaches_without_overlap() {
        let flat = vec![0i32; 25];
        assert!(
            derive_water(5, Cm(500), &flat, 100_000, Cm(50))
                .expect("flat grid")
                .bodies
                .is_empty()
        );

        let slope: Vec<i32> = (0..25).map(|id| (id / 5) * 100).collect();
        let grid = derive_water(5, Cm(500), &slope, 50, Cm(50)).expect("slope grid");
        assert!(water_violations(&grid).is_empty());
        assert!(!grid.bodies.is_empty());
        assert!(grid.bodies.iter().all(|b| b.kind == WaterBodyKind::River));
        let total_area: i64 = grid.bodies.iter().map(|b| b.area_m2).sum();
        let wet_cells = grid.body.iter().filter(|&&id| id >= 0).count() as i64;
        assert_eq!(total_area, wet_cells * 25);
    }

    #[test]
    fn cell_heap_breaks_ties_by_ascending_id_and_reprioritizes() {
        let mut heap = CellHeap::default();
        heap.push(9, 10);
        heap.push(3, 10);
        heap.push(7, 5);
        heap.push(3, 10);
        assert_eq!(heap.pop(), Some((7, 5)));
        heap.reprioritize(|id| if id == 9 { Some(1) } else { Some(4) });
        assert_eq!(heap.pop(), Some((9, 1)));
        assert_eq!(heap.pop(), Some((3, 4)));
        assert_eq!(heap.pop(), None);
    }
}
