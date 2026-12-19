//! The vault's portal, after Vault Hunters' (its frame checks are the nether portal's): a frame of
//! blackstone or vault stone, 2 by 3 to 21 by 21 inside, filled by using a Vault Crystal on it.

use mod_api::{BlockClick, BlockUpdateFlags, LevelRef, ServerHost};

pub const PORTAL: &str = "kappa_tech:vault_portal";
const MOST: i32 = 21;
/// What its frame can be made of.
pub const FRAME: &[&str] = &[
    "minecraft:blackstone",
    "minecraft:polished_blackstone",
    "minecraft:polished_blackstone_bricks",
    "minecraft:cracked_polished_blackstone_bricks",
    "minecraft:chiseled_polished_blackstone",
    "kappa_tech:vault_stone",
    "kappa_tech:vault_cobblestone",
    "kappa_tech:polished_vault_stone",
    "kappa_tech:chiseled_vault_stone",
    "kappa_tech:vault_stone_bricks",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cell {
    Open,
    Frame,
    Other,
}

/// The cells inside the frame that `inside` is in, across x (`along_x`) or z.
pub fn find(inside: [i32; 3], along_x: bool, cell: &dyn Fn([i32; 3]) -> Cell) -> Option<Vec<[i32; 3]>> {
    let side = |p: [i32; 3], n: i32| if along_x { [p[0] + n, p[1], p[2]] } else { [p[0], p[1], p[2] + n] };
    let up = |p: [i32; 3], n: i32| [p[0], p[1] + n, p[2]];
    if cell(inside) != Cell::Open {
        return None;
    }
    let mut low = inside;
    while inside[1] - low[1] <= MOST && cell(up(low, -1)) == Cell::Open {
        low = up(low, -1);
    }
    while (inside[0] - low[0]) + (inside[2] - low[2]) <= MOST && cell(side(low, -1)) == Cell::Open {
        low = side(low, -1);
    }
    let width = (0..=MOST).find(|n| cell(side(low, *n)) != Cell::Open)?;
    let height = (0..=MOST).find(|n| cell(up(low, *n)) != Cell::Open)?;
    if !(2..=MOST).contains(&width) || !(3..=MOST).contains(&height) {
        return None;
    }
    let framed = (0..width).all(|n| cell(up(side(low, n), -1)) == Cell::Frame && cell(up(side(low, n), height)) == Cell::Frame)
        && (0..height).all(|n| cell(side(up(low, n), -1)) == Cell::Frame && cell(side(up(low, n), width)) == Cell::Frame);
    let cells: Vec<[i32; 3]> = (0..height).flat_map(|h| (0..width).map(move |w| (h, w))).map(|(h, w)| side(up(low, h), w)).collect();
    (framed && cells.iter().all(|c| cell(*c) == Cell::Open)).then_some(cells)
}

/// The portal a crystal used on `click` would fill, and whether it lies along x.
pub fn framed(host: &dyn ServerHost, level: LevelRef, click: &BlockClick<'_>) -> Option<(Vec<[i32; 3]>, bool)> {
    let cell = |p: [i32; 3]| match crate::block_at(host, level, p).as_deref() {
        Some("minecraft:air" | "minecraft:cave_air" | "minecraft:void_air") => Cell::Open,
        Some(b) if FRAME.contains(&b) => Cell::Frame,
        _ => Cell::Other,
    };
    let face = click.hit.face;
    let inside = std::array::from_fn(|i| click.pos[i] + face[i]);
    [true, false].into_iter().find_map(|along_x| Some((find(inside, along_x, &cell)?, along_x)))
}

pub fn fill(host: &mut dyn ServerHost, level: LevelRef, cells: &[[i32; 3]], along_x: bool) -> bool {
    let Some(state) = host.block_state_id(&format!("{PORTAL}[axis={}]", if along_x { "x" } else { "z" })) else { return false };
    let mut all = true;
    for c in cells {
        all &= level.set_block(host, *c, state, BlockUpdateFlags::CLIENTS).unwrap_or(false);
    }
    all
}

/// Takes down the portal with a cell at `pos`, and every cell joined to it.
pub fn take_down(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(air) = host.block_state_id("minecraft:air") else { return };
    let mut next = vec![pos];
    let mut gone = 0;
    while let Some(p) = next.pop() {
        if gone > MOST * MOST || crate::block_at(host, level, p).as_deref() != Some(PORTAL) {
            continue;
        }
        if !level.set_block(host, p, air, BlockUpdateFlags::CLIENTS).unwrap_or(false) {
            continue;
        }
        gone += 1;
        for (axis, n) in [(0, -1), (0, 1), (1, -1), (1, 1), (2, -1), (2, 1)] {
            let mut q = p;
            q[axis] += n;
            next.push(q);
        }
    }
    if gone > 0 {
        crate::sound(host, level, pos, "minecraft:block.glass.break", 1.0, 0.6);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame `w` by `h` inside with its lowest cell at (0, 1, 0), lying along x.
    fn frame(w: i32, h: i32) -> impl Fn([i32; 3]) -> Cell {
        move |[x, y, z]| {
            let inside = (0..w).contains(&x) && (1..=h).contains(&y) && z == 0;
            let edge = z == 0 && (-1..=w).contains(&x) && (0..=h + 1).contains(&y);
            let corner = (x == -1 || x == w) && (y == 0 || y == h + 1);
            match (inside, edge) {
                (true, _) => Cell::Open,
                (_, true) if !corner => Cell::Frame,
                _ => Cell::Other,
            }
        }
    }

    #[test]
    fn frames_of_every_size_fill_from_any_cell() {
        for (w, h) in [(2, 3), (3, 3), (4, 5), (21, 21)] {
            let f = frame(w, h);
            for at in [[0, 1, 0], [w - 1, h, 0]] {
                let cells = find(at, true, &f).unwrap_or_default();
                assert_eq!(cells.len() as i32, w * h, "{w}x{h}");
            }
            assert!(find([0, 1, 0], false, &f).is_none());
        }
    }

    #[test]
    fn small_open_and_broken_frames_do_not() {
        assert!(find([0, 1, 0], true, &frame(1, 3)).is_none());
        assert!(find([0, 1, 0], true, &frame(2, 2)).is_none());
        assert!(find([0, 1, 0], true, &|_| Cell::Open).is_none());
        let f = frame(3, 3);
        let broken = move |p: [i32; 3]| if p == [1, 4, 0] { Cell::Other } else { f(p) };
        assert!(find([0, 1, 0], true, &broken).is_none());
    }
}
