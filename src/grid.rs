//! OpenMU 2D 背包与公共仓库网格碰撞检测与批量分配引擎。

#[derive(Debug, Clone)]
pub struct GridPage {
    pub start_slot: u8,
    pub cols: u8,
    pub rows: u8,
}

#[derive(Debug, Clone)]
pub struct GridSpec {
    pub pages: Vec<GridPage>,
    pub ignore_slots_below: u8,
}

#[derive(Debug, Clone)]
pub struct OccupiedItem {
    pub slot: u8,
    pub width: u8,
    pub height: u8,
}

#[derive(Debug, Clone)]
pub struct ItemFootprint {
    pub width: u8,
    pub height: u8,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GridAllocError {
    #[error("物品尺寸无效：{0}")]
    InvalidSize(String),
    #[error("空间不足：无法放入「{failed_item}」（需 {width}×{height} 空位，已模拟放置 {allocated}/{total} 件）")]
    OutOfSpace {
        failed_item: String,
        width: u8,
        height: u8,
        allocated: usize,
        total: usize,
    },
}

impl GridSpec {
    pub fn vault(extended: bool) -> Self {
        let mut pages = vec![GridPage {
            start_slot: 0,
            cols: 8,
            rows: 15,
        }];
        if extended {
            pages.push(GridPage {
                start_slot: 120,
                cols: 8,
                rows: 15,
            });
        }
        Self {
            pages,
            ignore_slots_below: 0,
        }
    }

    pub fn inventory(extensions: u8) -> Self {
        let mut pages = vec![GridPage {
            start_slot: 12,
            cols: 8,
            rows: 8,
        }];
        let ext_count = extensions.min(4);
        for k in 0..ext_count {
            pages.push(GridPage {
                start_slot: 76 + k * 32,
                cols: 8,
                rows: 4,
            });
        }
        Self {
            pages,
            ignore_slots_below: 12,
        }
    }
}

struct PageBoard {
    start_slot: u8,
    cols: usize,
    rows: usize,
    occupied: Vec<bool>,
}

impl PageBoard {
    fn new(page: &GridPage) -> Self {
        let cols = page.cols as usize;
        let rows = page.rows as usize;
        Self {
            start_slot: page.start_slot,
            cols,
            rows,
            occupied: vec![false; cols * rows],
        }
    }

    fn contains_slot(&self, slot: u8) -> bool {
        let end = (self.start_slot as usize) + self.cols * self.rows;
        (slot as usize) >= (self.start_slot as usize) && (slot as usize) < end
    }

    fn mark_existing(&mut self, item: &OccupiedItem) {
        if !self.contains_slot(item.slot) {
            return;
        }
        let rel = (item.slot - self.start_slot) as usize;
        let x0 = rel % self.cols;
        let y0 = rel / self.cols;
        let w = (item.width.max(1) as usize).min(self.cols.saturating_sub(x0));
        let h = (item.height.max(1) as usize).min(self.rows.saturating_sub(y0));
        for dy in 0..h {
            for dx in 0..w {
                self.occupied[(y0 + dy) * self.cols + (x0 + dx)] = true;
            }
        }
    }

    fn try_place(&mut self, w: usize, h: usize) -> Option<u8> {
        if w == 0 || h == 0 || w > self.cols || h > self.rows {
            return None;
        }
        for y in 0..=(self.rows - h) {
            for x in 0..=(self.cols - w) {
                let mut fits = true;
                'check: for dy in 0..h {
                    for dx in 0..w {
                        if self.occupied[(y + dy) * self.cols + (x + dx)] {
                            fits = false;
                            break 'check;
                        }
                    }
                }
                if fits {
                    for dy in 0..h {
                        for dx in 0..w {
                            self.occupied[(y + dy) * self.cols + (x + dx)] = true;
                        }
                    }
                    let slot = (self.start_slot as usize) + y * self.cols + x;
                    return u8::try_from(slot).ok();
                }
            }
        }
        None
    }

    #[allow(dead_code)]
    fn free_cells(&self) -> usize {
        self.occupied.iter().filter(|&&used| !used).count()
    }
}

fn build_boards(spec: &GridSpec, existing: &[OccupiedItem]) -> Vec<PageBoard> {
    let mut boards: Vec<PageBoard> = spec.pages.iter().map(PageBoard::new).collect();
    for item in existing {
        if item.slot < spec.ignore_slots_below {
            continue;
        }
        for board in &mut boards {
            if board.contains_slot(item.slot) {
                board.mark_existing(item);
                break;
            }
        }
    }
    boards
}

pub fn allocate_slots(
    spec: &GridSpec,
    existing: &[OccupiedItem],
    incoming: &[ItemFootprint],
) -> Result<Vec<u8>, GridAllocError> {
    for fp in incoming {
        if fp.width == 0 || fp.height == 0 || fp.width > 8 || fp.height > 8 {
            return Err(GridAllocError::InvalidSize(format!(
                "{} ({}×{})",
                fp.label, fp.width, fp.height
            )));
        }
    }
    let mut boards = build_boards(spec, existing);
    let mut order: Vec<usize> = (0..incoming.len()).collect();
    // 面积大的物品优先排布，提高装填率，同时保留原始顺序返回槽位
    order.sort_by(|&a, &b| {
        let area_a = (incoming[a].width as usize) * (incoming[a].height as usize);
        let area_b = (incoming[b].width as usize) * (incoming[b].height as usize);
        area_b
            .cmp(&area_a)
            .then_with(|| incoming[b].height.cmp(&incoming[a].height))
            .then_with(|| a.cmp(&b))
    });

    let mut assigned = vec![0u8; incoming.len()];
    for (done, &orig_idx) in order.iter().enumerate() {
        let fp = &incoming[orig_idx];
        let mut placed = None;
        for board in &mut boards {
            if let Some(slot) = board.try_place(fp.width as usize, fp.height as usize) {
                placed = Some(slot);
                break;
            }
        }
        match placed {
            Some(slot) => assigned[orig_idx] = slot,
            None => {
                return Err(GridAllocError::OutOfSpace {
                    failed_item: fp.label.clone(),
                    width: fp.width,
                    height: fp.height,
                    allocated: done,
                    total: incoming.len(),
                });
            }
        }
    }
    Ok(assigned)
}

#[allow(dead_code)]
pub fn count_free_cells(spec: &GridSpec, existing: &[OccupiedItem]) -> usize {
    build_boards(spec, existing)
        .iter()
        .map(PageBoard::free_cells)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fp(w: u8, h: u8, name: &str) -> ItemFootprint {
        ItemFootprint { width: w, height: h, label: name.to_string() }
    }

    #[test]
    fn inventory_starts_at_slot_12_and_ignores_equipped_slots_0_to_11() {
        let spec = GridSpec::inventory(0);
        let existing = vec![
            OccupiedItem { slot: 0, width: 2, height: 4 },
            OccupiedItem { slot: 3, width: 2, height: 3 },
        ];
        assert_eq!(count_free_cells(&spec, &existing), 64);
        let slots = allocate_slots(&spec, &existing, &[fp(2, 3, "龙王之铠")]).unwrap();
        assert_eq!(slots, vec![12]);
    }

    #[test]
    fn vault_starts_at_slot_0_and_supports_extended_page_120_to_239() {
        let spec_base = GridSpec::vault(false);
        assert_eq!(count_free_cells(&spec_base, &[]), 120);
        let spec_ext = GridSpec::vault(true);
        assert_eq!(count_free_cells(&spec_ext, &[]), 240);
        let slots = allocate_slots(&spec_ext, &[], &[fp(1, 1, "祝福宝石"), fp(2, 2, "头盔")]).unwrap();
        assert_eq!(slots.len(), 2);
        assert_ne!(slots[0], slots[1]);
        assert!(slots[0] < 120 && slots[1] < 120);
    }

    #[test]
    fn does_not_cross_inventory_page_boundary() {
        let spec = GridSpec::inventory(1);
        // 填满基础背包前 7 行 (rows 0..7 => slots 12..68)，仅留第 8 行 (row 7, slots 68..76) 空余
        let mut existing = Vec::new();
        for row in 0..7u8 {
            for col in 0..8u8 {
                existing.push(OccupiedItem {
                    slot: 12 + row * 8 + col,
                    width: 1,
                    height: 1,
                });
            }
        }
        // 2x4 武器不能跨页放在 slot 68，必须跳到第 1 扩展页起始槽位 76
        let slots = allocate_slots(&spec, &existing, &[fp(2, 4, "大天使之剑")]).unwrap();
        assert_eq!(slots, vec![76]);
    }

    #[test]
    fn does_not_cross_vault_page_boundary() {
        let spec = GridSpec::vault(true);
        // 填满基础仓库前 14 行 (rows 0..14 => slots 0..112)，留第 15 行 (row 14, slots 112..120)
        let mut existing = Vec::new();
        for row in 0..14u8 {
            for col in 0..8u8 {
                existing.push(OccupiedItem {
                    slot: row * 8 + col,
                    width: 1,
                    height: 1,
                });
            }
        }
        // 1x2 物品不能跨页放在 slot 112，必须落到扩展仓起始槽位 120
        let slots = allocate_slots(&spec, &existing, &[fp(1, 2, "短剑")]).unwrap();
        assert_eq!(slots, vec![120]);
    }

    #[test]
    fn batch_allocation_packs_multiple_items_without_overlap_and_fails_atomically_when_full() {
        let spec = GridSpec::inventory(0);
        // 放 8 件 2x4 武器正好占满 8x8=64 格
        let incoming: Vec<_> = (0..8).map(|i| fp(2, 4, &format!("武器{i}"))).collect();
        let slots = allocate_slots(&spec, &[], &incoming).unwrap();
        assert_eq!(slots.len(), 8);
        // 9 件 2x4 必然失败
        let mut too_many = incoming;
        too_many.push(fp(2, 4, "溢出武器"));
        let err = allocate_slots(&spec, &[], &too_many).unwrap_err();
        assert!(matches!(err, GridAllocError::OutOfSpace { .. }));
    }
}
