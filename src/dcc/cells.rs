const CELL_SIZE: i32 = 4;

/// Cell grid dimensions and cell sizes.
pub struct CellGrid {
    pub h_cells: usize,
    pub v_cells: usize,
    pub cell_widths: Vec<i32>,
    pub cell_heights: Vec<i32>,
}

/// Compute the direction-level cell grid from the direction bounding box size.
pub fn direction_cell_grid(dir_width: i32, dir_height: i32) -> CellGrid {
    let h_cells = if dir_width > 0 {
        1 + (dir_width - 1) / CELL_SIZE
    } else {
        0
    } as usize;
    let v_cells = if dir_height > 0 {
        1 + (dir_height - 1) / CELL_SIZE
    } else {
        0
    } as usize;

    let mut cell_widths = vec![CELL_SIZE; h_cells];
    if h_cells > 0 {
        cell_widths[h_cells - 1] = dir_width - (CELL_SIZE * (h_cells as i32 - 1));
    }

    let mut cell_heights = vec![CELL_SIZE; v_cells];
    if v_cells > 0 {
        cell_heights[v_cells - 1] = dir_height - (CELL_SIZE * (v_cells as i32 - 1));
    }

    CellGrid {
        h_cells,
        v_cells,
        cell_widths,
        cell_heights,
    }
}

/// Compute the first cell dimensions for a frame within a direction.
fn first_cell_dims(frame_min: i32, dir_min: i32) -> i32 {
    CELL_SIZE - ((frame_min - dir_min) % CELL_SIZE)
}

/// Compute cell count along one axis given frame size and first cell size.
fn cell_count(frame_size: i32, first: i32) -> usize {
    if frame_size <= first {
        return 1;
    }
    let remainder = frame_size - first - 1;
    let mut count = 2 + (remainder / CELL_SIZE) as usize;
    if remainder % CELL_SIZE == 0 {
        count -= 1;
    }
    count.max(1)
}

/// Compute the per-frame cell grid.
pub fn frame_cell_grid(
    frame_width: i32,
    frame_height: i32,
    frame_min_x: i32,
    frame_min_y: i32,
    dir_min_x: i32,
    dir_min_y: i32,
) -> CellGrid {
    let first_w = first_cell_dims(frame_min_x, dir_min_x);
    let first_h = first_cell_dims(frame_min_y, dir_min_y);

    let h_cells = cell_count(frame_width, first_w);
    let v_cells = cell_count(frame_height, first_h);

    let mut cell_widths = Vec::with_capacity(h_cells);
    let mut cell_heights = Vec::with_capacity(v_cells);

    if h_cells == 1 {
        cell_widths.push(frame_width);
    } else {
        cell_widths.push(first_w);
        cell_widths.extend(std::iter::repeat_n(CELL_SIZE, h_cells - 2));
        let last_w = frame_width - first_w - (CELL_SIZE * (h_cells as i32 - 2));
        cell_widths.push(last_w);
    }

    if v_cells == 1 {
        cell_heights.push(frame_height);
    } else {
        cell_heights.push(first_h);
        cell_heights.extend(std::iter::repeat_n(CELL_SIZE, v_cells - 2));
        let last_h = frame_height - first_h - (CELL_SIZE * (v_cells as i32 - 2));
        cell_heights.push(last_h);
    }

    CellGrid {
        h_cells,
        v_cells,
        cell_widths,
        cell_heights,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_grid_basic() {
        let grid = direction_cell_grid(16, 16);
        assert_eq!(grid.h_cells, 4);
        assert_eq!(grid.v_cells, 4);
        assert!(grid.cell_widths.iter().all(|&w| w == 4));
        assert!(grid.cell_heights.iter().all(|&h| h == 4));
    }

    #[test]
    fn direction_grid_remainder() {
        let grid = direction_cell_grid(10, 7);
        assert_eq!(grid.h_cells, 3); // 4+4+2
        assert_eq!(grid.v_cells, 2); // 4+3
        assert_eq!(grid.cell_widths, vec![4, 4, 2]);
        assert_eq!(grid.cell_heights, vec![4, 3]);
    }

    #[test]
    fn frame_grid_aligned() {
        let grid = frame_cell_grid(8, 8, 0, 0, 0, 0);
        assert_eq!(grid.h_cells, 2);
        assert_eq!(grid.v_cells, 2);
        assert_eq!(grid.cell_widths, vec![4, 4]);
        assert_eq!(grid.cell_heights, vec![4, 4]);
    }

    #[test]
    fn frame_grid_offset() {
        // frame starts 2 pixels into the direction grid
        let grid = frame_cell_grid(8, 8, 2, 2, 0, 0);
        // first cell: 4 - (2-0)%4 = 2, then need 6 more pixels: 4+2 -> 3 cells total
        assert_eq!(grid.h_cells, 3);
        assert_eq!(grid.cell_widths, vec![2, 4, 2]);
    }

    #[test]
    fn frame_grid_small() {
        let grid = frame_cell_grid(1, 1, 0, 0, 0, 0);
        assert_eq!(grid.h_cells, 1);
        assert_eq!(grid.v_cells, 1);
        assert_eq!(grid.cell_widths, vec![1]);
        assert_eq!(grid.cell_heights, vec![1]);
    }
}
