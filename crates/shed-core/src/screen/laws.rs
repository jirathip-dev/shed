use super::grid::{Cells, Grid};

fn sane(cells: &Cells, rows: usize, cols: usize) -> bool {
    cells.len() == rows && cells.iter().all(|line| line.len() <= cols)
}

impl Grid {
    pub(super) fn cursor_holds(&self) -> bool {
        let sized = self.rows > 0 && self.cols > 0;
        let region = self.top <= self.bottom && self.bottom < self.rows;
        sized && self.row < self.rows && self.col < self.cols && region
    }

    pub(super) fn wrap_holds(&self) -> bool {
        !self.wrap_next || self.col + 1 == self.cols
    }

    pub(super) fn scrollback_holds(&self) -> bool {
        let (lines, bytes) = self.limit;
        let kept: usize = self.lens.iter().sum();
        let counted = u64::try_from(self.lens.len()).is_ok_and(|n| n <= self.scrolled);
        self.soft.len() == self.lens.len()
            && kept == self.history.len()
            && kept <= bytes
            && self.lens.len() <= lines
            && counted
    }

    pub(super) fn cells_hold(&self) -> bool {
        let primary = self.primary.as_ref();
        sane(&self.cells, self.rows, self.cols)
            && self.wraps.len() == self.rows
            && (primary.is_none() || self.primary_wraps.len() == self.rows)
            && primary.is_none_or(|(cells, _)| sane(cells, self.rows, self.cols))
    }
}

#[cfg(kani)]
mod proofs {
    use vte::Perform as _;

    use super::super::Pen;
    use super::*;

    fn below(end: usize) -> usize {
        kani::any_where(|n: &usize| *n < end)
    }

    fn any_grid(rows: usize, cols: usize) -> Grid {
        let bottom = below(rows);
        Grid {
            rows,
            cols,
            cells: Vec::new(),
            wraps: Vec::new(),
            soft: std::collections::VecDeque::new(),
            primary_wraps: Vec::new(),
            row: below(rows),
            col: below(cols),
            wrap_next: false,
            top: below(bottom + 1),
            bottom,
            saved: (kani::any(), kani::any()),
            history: std::collections::VecDeque::new(),
            lens: std::collections::VecDeque::new(),
            scrolled: 0,
            line: String::new(),
            limit: (0, 0),
            primary: None,
            replies: Vec::new(),
            answered: false,
            reports: Vec::new(),
            pen: Pen::default(),
            paste: false,
        }
    }

    fn any_side() -> usize {
        1 + below(usize::from(u16::MAX))
    }

    #[kani::proof]
    #[kani::unwind(3)]
    fn every_cursor_move_stays_on_the_screen_and_in_its_region() {
        let mut grid = any_grid(any_side(), any_side());
        grid.wrap_next = kani::any();
        kani::assume(grid.wrap_holds());
        let far = 2 * usize::from(u16::MAX);
        match kani::any_where(|op: &u8| *op < 6) {
            0 => grid.goto(below(far), below(far)),
            1 => grid.linefeed(),
            2 => grid.reverse_index(),
            3 => grid.margins(below(far), below(far)),
            4 => grid.execute(kani::any()),
            // TODO(#863): `ESC E` leaves a pending wrap
            _ => grid.esc_dispatch(&[], false, kani::any_where(|b| !b"cE".contains(b))),
        }
        assert!(grid.cursor_holds() && grid.wrap_holds());
        core::mem::forget(grid);
    }
}
