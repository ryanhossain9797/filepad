use std::ops::Range;

#[derive(Clone, Copy)]
pub(crate) struct Layout {
    cols: usize,
    actions: usize,
    total: usize,
}

impl Layout {
    pub(crate) fn new(cols: usize, actions: usize, total: usize) -> Self {
        Self {
            cols,
            actions,
            total,
        }
    }

    fn action_rows(&self) -> usize {
        self.actions.div_ceil(self.cols)
    }

    pub(crate) fn rows(&self) -> usize {
        self.action_rows() + (self.total - self.actions).div_ceil(self.cols)
    }

    pub(crate) fn row(&self, index: usize) -> usize {
        if index < self.actions {
            index / self.cols
        } else {
            self.action_rows() + (index - self.actions) / self.cols
        }
    }

    pub(crate) fn items(&self, row: usize) -> Range<usize> {
        if row < self.action_rows() {
            let start = row * self.cols;
            start..(start + self.cols).min(self.actions)
        } else {
            let start = self.actions + (row - self.action_rows()) * self.cols;
            start..(start + self.cols).min(self.total)
        }
    }

    pub(crate) fn column(&self, index: usize) -> usize {
        index - self.items(self.row(index)).start
    }

    pub(crate) fn vertical(&self, index: usize, down: bool) -> usize {
        let row = self.row(index);
        let target = if down {
            (row + 1).min(self.rows() - 1)
        } else {
            row.saturating_sub(1)
        };
        let items = self.items(target);
        (items.start + self.column(index)).min(items.end - 1)
    }
}

pub(crate) fn columns(width: f32, min_tile: f32, gap: f32) -> (usize, f32) {
    let cols = (((width + gap) / (min_tile + gap)).floor() as usize).max(1);
    let tile = ((width - gap * (cols - 1) as f32) / cols as f32).max(min_tile);
    (cols, tile)
}

#[cfg(test)]
mod tests;
