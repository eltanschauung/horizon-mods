//! A way through the air round what is in it, for shots that hunt. `open` says whether a shot can be
//! in a block.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use crate::vec::{V3, v3};

type Cell = [i32; 3];

pub fn cell(at: V3) -> Cell {
    [at.x.floor() as i32, at.y.floor() as i32, at.z.floor() as i32]
}

fn centre(c: Cell) -> V3 {
    v3(f64::from(c[0]) + 0.5, f64::from(c[1]) + 0.5, f64::from(c[2]) + 0.5)
}

/// Whether nothing is in the way from `a` to `b`; the block `b` is in doesn't count.
pub fn clear(open: &mut dyn FnMut(Cell) -> bool, a: V3, b: V3) -> bool {
    let way = b - a;
    let steps = (way.length() / 0.2).ceil().max(1.0) as i32;
    let (end, mut last) = (cell(b), None);
    (1..steps).all(|i| {
        let c = cell(a + way * (f64::from(i) / f64::from(steps)));
        if c == end || last == Some(c) {
            return true;
        }
        last = Some(c);
        open(c)
    })
}

/// The corners of a way from `from` to `to`, the last being `to`, looking into `most` blocks at the
/// most. It is short rather than the shortest, which would take far longer to find.
pub fn find(open: &mut dyn FnMut(Cell) -> bool, from: V3, to: V3, most: usize) -> Option<Vec<V3>> {
    let (start, goal) = (cell(from), cell(to));
    let far = |c: Cell| (0..3).map(|i| c[i].abs_diff(goal[i])).sum::<u32>();
    let mut came: HashMap<Cell, (Cell, u32)> = HashMap::from([(start, (start, 0))]);
    let mut next = BinaryHeap::from([Reverse((far(start) * 2, start))]);
    let mut looked = 0;
    while let Some(Reverse((_, at))) = next.pop() {
        if at == goal {
            let mut cells = vec![at];
            while let Some((before, _)) = came.get(cells.last()?).filter(|(b, _)| Some(b) != cells.last()) {
                cells.push(*before);
            }
            cells.reverse();
            let mut points: Vec<V3> = cells.into_iter().map(centre).collect();
            points[0] = from;
            *points.last_mut()? = to;
            return Some(corners(open, &points));
        }
        looked += 1;
        if looked > most {
            return None;
        }
        let gone = came[&at].1 + 1;
        for (axis, by) in [(1, 1), (0, 1), (0, -1), (2, 1), (2, -1), (1, -1)] {
            let mut c = at;
            c[axis] += by;
            if came.get(&c).is_some_and(|(_, g)| *g <= gone) || (c != goal && !open(c)) {
                continue;
            }
            came.insert(c, (at, gone));
            next.push(Reverse((gone + far(c) * 2, c)));
        }
    }
    None
}

/// Only the points where it must turn.
fn corners(open: &mut dyn FnMut(Cell) -> bool, points: &[V3]) -> Vec<V3> {
    let (mut out, mut at) = (Vec::new(), 0);
    while at + 1 < points.len() {
        let mut to = at + 1;
        while to + 1 < points.len() && clear(open, points[at], points[to + 1]) {
            to += 1;
        }
        out.push(points[to]);
        at = to;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wall across z = 5, eleven wide and six high.
    fn wall(c: Cell) -> bool {
        !(c[2] == 5 && (-5..=5).contains(&c[0]) && (0..6).contains(&c[1])) && c[1] >= 0
    }

    #[test]
    fn it_goes_round_a_wall() {
        let (from, to) = (v3(0.5, 1.5, 0.5), v3(0.5, 1.5, 10.5));
        assert!(!clear(&mut wall, from, to));
        let way = find(&mut wall, from, to, 2500).unwrap();
        assert_eq!(way.last(), Some(&to));
        let mut at = from;
        for p in &way {
            assert!(clear(&mut wall, at, *p));
            at = *p;
        }
        assert!(way.len() <= 6, "{way:?}");
    }

    #[test]
    fn it_gives_up_on_a_closed_room() {
        let mut room = |c: Cell| c.iter().map(|v| v.abs()).max() != Some(3);
        assert!(find(&mut room, v3(0.5, 0.5, 0.5), v3(9.5, 0.5, 0.5), 2500).is_none());
    }
}
