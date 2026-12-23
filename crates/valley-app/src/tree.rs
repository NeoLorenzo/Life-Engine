//! The tree of skills: what leads to what, from left to right. Whatever comes next stands to the
//! right of what it needs, and the first of its followers on the same line.

/// Where one skill stands in the tree.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Spot {
    pub column: usize,
    pub row: usize,
    /// What it hangs from: of all it needs, what itself needs most.
    pub parent: Option<usize>,
    /// What else it needs that `parent` does not bring with it.
    pub also: Vec<usize>,
}

/// Lays out skills, each given as what it needs. Everything stands after what it needs.
pub fn lay_out(needs: &[Vec<usize>]) -> Vec<Spot> {
    let mut spots: Vec<Spot> = vec![Spot::default(); needs.len()];
    // All that somebody has to know before each.
    let mut before: Vec<Vec<usize>> = Vec::with_capacity(needs.len());
    for (i, own) in needs.iter().enumerate() {
        let mut all = own.clone();
        for &n in own {
            all.extend(&before[n]);
        }
        all.sort_unstable();
        all.dedup();
        let direct = |&n: &usize| !own.iter().any(|&o| before[o].contains(&n));
        let parent = own.iter().copied().max_by_key(|&n| (spots[n].column, n));
        spots[i].column = parent.map_or(0, |p| spots[p].column + 1);
        spots[i].parent = parent;
        spots[i].also = own
            .iter()
            .copied()
            .filter(|n| Some(*n) != parent && direct(n))
            .collect();
        before.push(all);
    }
    // The next free line in each column.
    let mut free = vec![0; needs.len()];
    for root in 0..needs.len() {
        if spots[root].parent.is_none() {
            place(&mut spots, root, 0, &mut free);
        }
    }
    spots
}

/// Gives `node` the first line, from `above` down, where it and the first of its followers, and theirs, find room, and
/// the others lines below. So no line down from one skill ever runs along that of another.
fn place(spots: &mut [Spot], node: usize, above: usize, free: &mut [usize]) {
    let first = |of: usize| (0..spots.len()).find(|&i| spots[i].parent == Some(of));
    let chain = std::iter::successors(Some(node), |&n| first(n));
    let row = chain
        .map(|n| free[spots[n].column])
        .max()
        .unwrap_or(0)
        .max(above);
    spots[node].row = row;
    free[spots[node].column] = row + 1;
    for i in 0..spots.len() {
        if spots[i].parent == Some(node) {
            place(spots, i, row, free);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_comes_next_stands_to_the_right_of_what_it_needs() {
        // 0 leads to 1 and 2, 2 to 3, and 4 stands alone. 5 needs 3, with all before it, and 4.
        let needs = vec![
            vec![],
            vec![0],
            vec![0],
            vec![0, 2],
            vec![],
            vec![0, 2, 3, 4],
        ];
        let spots = lay_out(&needs);
        let at: Vec<_> = spots.iter().map(|s| (s.column, s.row)).collect();
        assert_eq!(at, [(0, 0), (1, 0), (1, 1), (2, 1), (0, 1), (3, 1)]);
        assert_eq!(spots[3].parent, Some(2));
        assert_eq!((spots[5].parent, spots[5].also.clone()), (Some(3), vec![4]));
    }

    #[test]
    fn no_two_skills_share_a_place() {
        // Forty skills, each needing one or two of those before it.
        let needs: Vec<Vec<usize>> = (0..40)
            .map(|i| match i {
                0..=2 => vec![],
                _ => vec![i / 3, i / 2],
            })
            .collect();
        let spots = lay_out(&needs);
        for (i, a) in spots.iter().enumerate() {
            for b in &spots[..i] {
                assert_ne!((a.column, a.row), (b.column, b.row));
            }
            for &n in &needs[i] {
                assert!(spots[n].column < a.column);
            }
            let first = (0..40).find(|&j| spots[j].parent == Some(i));
            assert!(first.is_none_or(|j| spots[j].row == a.row), "{i}");
            // Another's lines run between the same columns, but never beside its own.
            let last = |of: usize| {
                let rows = spots.iter().filter(|s| s.parent == Some(of));
                rows.map(|s| s.row).max()
            };
            for (j, b) in spots.iter().enumerate().skip(i + 1) {
                if let (Some(x), Some(y)) = (last(i), last(j))
                    && a.column == b.column
                {
                    assert!(x < b.row || y < a.row, "{i} and {j}");
                }
            }
        }
    }
}
