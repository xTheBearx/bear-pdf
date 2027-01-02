//! Find visible rows in a variable-height egui scroll area.

use crate::tab::Revision;
use egui::{Rect, Ui};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Content {
    Thumbnails { label: f32 },
    Pages { scale: f32, turn: u8, across: usize },
}

impl Content {
    fn widgets(self) -> usize {
        match self {
            Self::Thumbnails { .. } => 2, // Picture and page number.
            Self::Pages { .. } => 1,      // The row. Sheets use explicit IDs.
        }
    }
}

#[derive(PartialEq)]
struct Key {
    revision: Revision,
    content: Content,
    origin: egui::Pos2,
    width: f32,
    spacing: f32,
    density: f32,
}

/// Keep one set of measurements. egui rounds absolute widget coordinates.
/// Rebuilding after a scroll avoids accumulating errors near the last page.
#[derive(Default)]
pub(crate) struct Rows {
    key: Option<Key>,
    tops: Vec<f32>,
    bounds: Option<Rect>,
}

impl Rows {
    /// Measure on the first pass. On subsequent passes preserve the scroll
    /// extent and automatic IDs while visiting just the clip and its neighbours.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        revision: Revision,
        content: Content,
        count: usize,
        full: bool,
        mut row: impl FnMut(&mut Ui, usize),
    ) {
        let key = Key {
            revision,
            content,
            origin: ui.cursor().min,
            width: ui.available_width(),
            spacing: ui.spacing().item_spacing.y,
            density: ui.ctx().pixels_per_point(),
        };
        if !full
            && self.key.as_ref() == Some(&key)
            && self.tops.len() == count
            && let Some(bounds) = self.bounds
        {
            let clip = ui.clip_rect();
            let start = self
                .tops
                .partition_point(|&y| y <= clip.top())
                .saturating_sub(2);
            let end = (self.tops.partition_point(|&y| y <= clip.bottom()) + 1).min(count);
            if start > 0 && start < end {
                let y = self.tops[start];
                ui.add_space(y - key.origin.y);
                // Restore any fraction lost when subtracting a deep offset.
                ui.add_space(y - ui.cursor().top());
            }
            ui.skip_ahead_auto_ids(start * content.widgets());
            for i in start..end {
                row(ui, i);
            }
            ui.skip_ahead_auto_ids((count - end) * content.widgets());
            ui.expand_to_include_rect(bounds);
            return;
        }

        self.tops.clear();
        for i in 0..count {
            self.tops.push(ui.cursor().top());
            row(ui, i);
        }
        self.bounds = Some(ui.min_rect());
        self.key = Some(key);
    }
}

#[cfg(test)]
mod tests;
