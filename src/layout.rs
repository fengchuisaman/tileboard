//! 磁贴网格布局算法：碰撞检测、让位、就近寻找空位

use crate::model::{Tile, TileSize};
use std::collections::{HashMap, HashSet};

pub fn tile_cells(s: TileSize) -> (u32, u32) {
    s.cells()
}

fn fits(occ: &HashSet<(u32, u32)>, c: u32, r: u32, w: u32, h: u32) -> bool {
    for x in c..c + w {
        for y in r..r + h {
            if occ.contains(&(x, y)) {
                return false;
            }
        }
    }
    true
}

fn mark(occ: &mut HashSet<(u32, u32)>, c: u32, r: u32, w: u32, h: u32) {
    for x in c..c + w {
        for y in r..r + h {
            occ.insert((x, y));
        }
    }
}

/// 从 (c0, r0) 出发按曼哈顿距离由近到远寻找能容纳 w×h 的空位
pub fn nearest_free(occ: &HashSet<(u32, u32)>, cols: u32, w: u32, h: u32, c0: u32, r0: u32) -> (u32, u32) {
    let cols = cols.max(w).max(1);
    let max_col = cols.saturating_sub(w);
    let c0 = c0.min(max_col);
    for radius in 0..120i32 {
        for dr in -radius..=radius {
            let rem = radius - dr.abs();
            let dcs: [i32; 2] = [rem, -rem];
            for (i, &dc) in dcs.iter().enumerate() {
                if rem == 0 && i == 1 {
                    continue;
                }
                let r = r0 as i32 + dr;
                let c = c0 as i32 + dc;
                if r < 0 || c < 0 || c as u32 > max_col {
                    continue;
                }
                let (c, r) = (c as u32, r as u32);
                if fits(occ, c, r, w, h) {
                    return (c, r);
                }
            }
        }
    }
    // 兜底：放到最底部
    let bottom = occ.iter().map(|(_, y)| *y + 1).max().unwrap_or(0);
    (0, bottom)
}

/// 对所有磁贴做一次排布：`moved` 指定的磁贴优先放到目标位置，其余磁贴保持原位，
/// 若被碰撞则就近让位。返回 id -> (col, row)。
pub fn layout_after_move(tiles: &[Tile], cols: u32, moved: Option<(&str, u32, u32)>) -> HashMap<String, (u32, u32)> {
    let cols = cols.max(4);
    let mut occ: HashSet<(u32, u32)> = HashSet::new();
    let mut pos: HashMap<String, (u32, u32)> = HashMap::new();
    let mut seq: Vec<(&Tile, u32, u32)> = Vec::with_capacity(tiles.len());

    if let Some((mid, mc, mr)) = moved {
        if let Some(t) = tiles.iter().find(|t| t.id == mid) {
            seq.push((t, mc, mr));
        }
    }
    for t in tiles {
        if let Some((mid, _, _)) = moved {
            if t.id == mid {
                continue;
            }
        }
        seq.push((t, t.col, t.row));
    }

    for (t, c0, r0) in seq {
        let (w, h) = t.size.cells();
        let w = w.min(cols);
        let c0 = c0.min(cols - w);
        let r0 = r0.min(60);
        let (c, r) = if fits(&occ, c0, r0, w, h) {
            (c0, r0)
        } else {
            nearest_free(&occ, cols, w, h, c0, r0)
        };
        mark(&mut occ, c, r, w, h);
        pos.insert(t.id.clone(), (c, r));
    }
    pos
}

/// 规范化布局：修复越界的自定义尺寸、消除重叠、超出列数、行号过大
pub fn normalize_tiles(tiles: &mut [Tile], cols: u32) {
    let cols = cols.max(4);
    for t in tiles.iter_mut() {
        let fixed = TileSize::new(t.size.w.min(cols), t.size.h);
        if fixed != t.size {
            t.size = fixed;
        }
    }
    let pos = layout_after_move(tiles, cols, None);
    for t in tiles.iter_mut() {
        if let Some((c, r)) = pos.get(&t.id) {
            t.col = *c;
            t.row = *r;
        }
    }
}

/// 寻找第一个能容纳 size 的空位（用于新增磁贴，按行优先从上到下、从左到右扫描）
pub fn first_free_slot(tiles: &[Tile], cols: u32, size: TileSize) -> (u32, u32) {
    let cols = cols.max(4);
    let (w, h) = size.cells();
    let w = w.min(cols);
    let mut occ: HashSet<(u32, u32)> = HashSet::new();
    for t in tiles {
        let (tw, th) = t.size.cells();
        mark(&mut occ, t.col, t.row, tw, th);
    }
    for r in 0..200u32 {
        for c in 0..=(cols - w) {
            if fits(&occ, c, r, w, h) {
                return (c, r);
            }
        }
    }
    nearest_free(&occ, cols, w, h, 0, 0)
}

/// 计算网格总行数
pub fn total_rows(tiles: &[Tile]) -> u32 {
    tiles
        .iter()
        .map(|t| t.row + t.size.cells().1)
        .max()
        .unwrap_or(0)
}

/// 自动整理：按当前 (行, 列) 顺序，从左到右、从上到下紧凑排布，不留空洞
pub fn compact_tiles(tiles: &mut [Tile], cols: u32) {
    let cols = cols.max(4);
    let mut order: Vec<usize> = (0..tiles.len()).collect();
    order.sort_by_key(|&i| (tiles[i].row, tiles[i].col, i));
    let mut occ: HashSet<(u32, u32)> = HashSet::new();
    for &i in &order {
        let (w0, h0) = tiles[i].size.cells();
        let w = w0.min(cols);
        let h = h0;
        let mut placed = None;
        'outer: for r in 0..200u32 {
            for c in 0..=(cols - w) {
                if fits(&occ, c, r, w, h) {
                    placed = Some((c, r));
                    break 'outer;
                }
            }
        }
        let (c, r) = placed.unwrap_or((0, 0));
        mark(&mut occ, c, r, w, h);
        tiles[i].col = c;
        tiles[i].row = r;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Tile, TileKind, TileSize};

    fn mk(id: &str, size: TileSize, col: u32, row: u32) -> Tile {
        Tile {
            id: id.into(),
            title: id.into(),
            kind: TileKind::Clock,
            size,
            col,
            row,
            color: String::new(),
            icon: None,
            custom_icon: false,
        }
    }

    fn assert_valid(tiles: &[Tile], cols: u32) {
        let mut occ = HashSet::new();
        for t in tiles {
            let (w, h) = t.size.cells();
            assert!(t.col + w <= cols, "{} 超出列数: col={} w={} cols={}", t.title, t.col, w, cols);
            for x in t.col..t.col + w {
                for y in t.row..t.row + h {
                    assert!(occ.insert((x, y)), "{} 在 ({x},{y}) 重叠", t.title);
                }
            }
        }
    }

    #[test]
    fn move_pushes_collided_tile() {
        let mut tiles = vec![
            mk("a", TileSize::MEDIUM, 0, 0),
            mk("b", TileSize::MEDIUM, 2, 0),
            mk("c", TileSize::MEDIUM, 4, 0),
        ];
        let pos = layout_after_move(&tiles, 6, Some(("a", 2, 0)));
        for t in tiles.iter_mut() {
            let (c, r) = pos[&t.id];
            t.col = c;
            t.row = r;
        }
        assert_eq!((tiles[0].col, tiles[0].row), (2, 0));
        assert_valid(&tiles, 6);
        // 被推开的 b 应该落在附近而不是远处
        let b = &tiles[1];
        assert!(b.col <= 6 && b.row <= 2, "b 落点过远: ({},{})", b.col, b.row);
    }

    #[test]
    fn move_into_empty_keeps_others() {
        let mut tiles = vec![
            mk("a", TileSize::SMALL, 0, 0),
            mk("b", TileSize::MEDIUM, 2, 0),
        ];
        let pos = layout_after_move(&tiles, 6, Some(("a", 4, 4)));
        assert_eq!(pos["a"], (4, 4));
        assert_eq!(pos["b"], (2, 0));
        for t in tiles.iter_mut() {
            let (c, r) = pos[&t.id];
            t.col = c;
            t.row = r;
        }
        assert_valid(&tiles, 6);
    }

    #[test]
    fn normalize_fixes_overlap_and_overflow() {
        let mut tiles = vec![
            mk("a", TileSize::MEDIUM, 5, 0), // 5+2>6 越界
            mk("b", TileSize::MEDIUM, 5, 0), // 与 a 重叠
            mk("c", TileSize::WIDE, 0, 999), // 行号过大
        ];
        normalize_tiles(&mut tiles, 6);
        assert_valid(&tiles, 6);
        assert!(tiles.iter().all(|t| t.row <= 60));
    }

    #[test]
    fn cols_shrink_keeps_valid() {
        let mut tiles = vec![
            mk("a", TileSize::WIDE, 0, 0),
            mk("b", TileSize::MEDIUM, 4, 0),
            mk("c", TileSize::MEDIUM, 2, 2),
        ];
        normalize_tiles(&mut tiles, 4);
        assert_valid(&tiles, 4);
    }

    #[test]
    fn compact_removes_holes() {
        let mut tiles = vec![
            mk("a", TileSize::MEDIUM, 4, 4),
            mk("b", TileSize::MEDIUM, 0, 0),
            mk("c", TileSize::MEDIUM, 2, 2),
        ];
        compact_tiles(&mut tiles, 6);
        assert_valid(&tiles, 6);
        let max_row = tiles.iter().map(|t| t.row + t.size.cells().1).max().unwrap();
        assert!(max_row <= 2, "紧凑后不应超过 2 行，实际 {max_row}");
    }

    #[test]
    fn first_free_slot_respects_occupancy() {
        let tiles = vec![mk("a", TileSize::MEDIUM, 0, 0), mk("b", TileSize::MEDIUM, 2, 0)];
        assert_eq!(first_free_slot(&tiles, 6, TileSize::MEDIUM), (4, 0));
        assert_eq!(first_free_slot(&tiles, 6, TileSize::SMALL), (4, 0));
        let full = vec![mk("a", TileSize::MEDIUM, 0, 0), mk("b", TileSize::MEDIUM, 2, 0), mk("c", TileSize::MEDIUM, 4, 0)];
        assert_eq!(first_free_slot(&full, 6, TileSize::MEDIUM), (0, 2));
    }
}

#[cfg(test)]
mod free_size_tests {
    use super::*;
    use crate::model::{Tile, TileKind};

    fn mk(id: &str, w: u32, h: u32, col: u32, row: u32) -> Tile {
        Tile {
            id: id.into(),
            title: id.into(),
            kind: TileKind::Clock,
            size: TileSize::new(w, h),
            col,
            row,
            color: String::new(),
            icon: None,
            custom_icon: false,
        }
    }

    fn assert_valid(tiles: &[Tile], cols: u32) {
        let mut occ = HashSet::new();
        for t in tiles {
            let (w, h) = t.size.cells();
            assert!(t.col + w <= cols, "{} 超出列数: col={} w={} cols={}", t.title, t.col, w, cols);
            assert!(w >= 1 && h >= 1);
            for x in t.col..t.col + w {
                for y in t.row..t.row + h {
                    assert!(occ.insert((x, y)), "{} 在 ({x},{y}) 重叠", t.title);
                }
            }
        }
    }

    #[test]
    fn arbitrary_sizes_layout_without_overlap() {
        let mut tiles = vec![
            mk("a", 3, 1, 0, 0),
            mk("b", 1, 3, 3, 0),
            mk("c", 2, 1, 4, 0),
            mk("d", 5, 2, 1, 1),
        ];
        normalize_tiles(&mut tiles, 6);
        assert_valid(&tiles, 6);
    }

    #[test]
    fn grow_tile_pushes_neighbors() {
        let mut tiles = vec![
            mk("a", 2, 2, 0, 0),
            mk("b", 2, 2, 2, 0),
            mk("c", 2, 2, 4, 0),
        ];
        // a 从 2×2 拉成 4×2，挤压 b/c
        tiles[0].size = TileSize::new(4, 2);
        let pos = layout_after_move(&tiles, 6, Some(("a", 0, 0)));
        for t in tiles.iter_mut() {
            let (c, r) = pos[&t.id];
            t.col = c;
            t.row = r;
        }
        assert_eq!((tiles[0].col, tiles[0].row), (0, 0));
        assert_valid(&tiles, 6);
    }

    #[test]
    fn oversized_tile_clamped_to_cols() {
        let mut tiles = vec![mk("a", 9, 8, 0, 0), mk("b", 2, 2, 0, 0)];
        normalize_tiles(&mut tiles, 6);
        assert_eq!(tiles[0].size.w, 6);
        assert_valid(&tiles, 6);
    }

    #[test]
    fn free_slot_finds_spot_for_custom_size() {
        let tiles = vec![mk("a", 2, 2, 0, 0), mk("b", 2, 2, 2, 0)];
        let (c, r) = first_free_slot(&tiles, 6, TileSize::new(3, 1));
        assert_eq!((c, r), (0, 2));
    }
}
