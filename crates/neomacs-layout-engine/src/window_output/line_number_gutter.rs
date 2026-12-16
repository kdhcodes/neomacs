//! Line-number fields for rows prepared ahead of scrolling.
//!
//! A presented window already owns finished line-number cells. Point is always
//! on a presented row, so an off-screen row never needs the current-line face:
//! its field is an ordinary presented field with other digits. Copying those
//! cells keeps the face, advances and extent identical to canonical layout, and
//! makes it impossible for a prepared gutter to disagree with the visible one.

use crate::incremental_layout::RetainedWindowMatrix;
use neomacs_display_protocol::GlyphRowRole;
use neomacs_display_protocol::glyph_matrix::{Glyph, GlyphArea, GlyphRow, GlyphType};
use neomacs_display_protocol::types::FaceId;

#[derive(Clone, Debug)]
pub(crate) struct LineNumberGutter {
    /// One finished field, one glyph per column; only the characters vary.
    field: Vec<Glyph>,
    width_px: f32,
    /// Ascent and descent the line-number face contributes to a row.
    extents: Option<(f32, f32)>,
    /// Zero-based start of each numbered physical line.
    numbers: std::collections::BTreeMap<usize, i64>,
}

impl LineNumberGutter {
    /// Take the field from a presented row which does not hold point. Fields
    /// whose cells differ in anything but their character (proportional
    /// digits, padding fitted to another font, reordered rows) have no single
    /// template and are declined.
    pub(crate) fn from_presented(retained: &RetainedWindowMatrix) -> Option<Self> {
        let cols = usize::try_from(retained.display_snapshot.line_number_cols).ok()?;
        if cols < 2 {
            return None;
        }
        let point = usize::try_from(retained.key.point).ok()?;
        retained
            .matrix
            .rows
            .iter()
            .filter(|row| row.enabled && row.role == GlyphRowRole::Text)
            .filter(|row| !(row.start_charpos..=row.end_charpos).contains(&point))
            .find_map(|row| {
                let field = row.glyphs[GlyphArea::Text.index()].get(..cols)?;
                let text: String = field
                    .iter()
                    .map(|glyph| match glyph.glyph_type {
                        GlyphType::Char { ch } => Some(ch),
                        _ => None,
                    })
                    .collect::<Option<_>>()?;
                text.trim().parse::<u64>().ok()?;
                let cell = &field[0];
                let uniform = field.iter().all(|glyph| {
                    glyph.face_id == cell.face_id
                        && (glyph.pixel_width - cell.pixel_width).abs() < 0.01
                        && glyph.bidi_level == 0
                        && !glyph.wide
                        && !glyph.padding
                });
                (uniform && cell.pixel_width > 0.0).then(|| Self {
                    width_px: field.iter().map(|glyph| glyph.pixel_width).sum(),
                    field: field.to_vec(),
                    extents: None,
                    numbers: Default::default(),
                })
            })
    }

    pub(crate) fn face_id(&self) -> FaceId {
        self.field[0].face_id
    }

    pub(crate) fn cols(&self) -> usize {
        self.field.len()
    }

    pub(crate) fn width_px(&self) -> f32 {
        self.width_px
    }

    pub(crate) fn has_extents(&self) -> bool {
        self.extents.is_some()
    }

    pub(crate) fn set_extents(&mut self, height_px: f32, ascent_px: f32) {
        self.extents = Some((ascent_px, height_px - ascent_px));
    }

    /// Number the physical line starting at `start`. False when the number
    /// does not fit the presented field, which canonical layout would widen.
    pub(crate) fn number_line(&mut self, start: usize, number: i64) -> bool {
        if number.to_string().len() + 2 > self.cols() {
            return false;
        }
        self.numbers.insert(start, number);
        true
    }

    /// Prepend the field of the row starting at `start`. A row which does not
    /// begin a physical line is a continuation and gets a blank field.
    pub(crate) fn decorate(&self, start: usize, continuation: bool, row: &mut GlyphRow) {
        let number = (!continuation)
            .then(|| self.numbers.get(&start))
            .flatten()
            .map(i64::to_string)
            .unwrap_or_default();
        let text = if number.is_empty() {
            " ".repeat(self.cols())
        } else {
            format!("{number:>width$} ", width = self.cols() - 1)
        };
        let field = self.field.iter().zip(text.chars()).map(|(glyph, ch)| {
            let mut glyph = glyph.clone();
            glyph.glyph_type = GlyphType::Char { ch };
            glyph
        });
        row.glyphs[GlyphArea::Text.index()].splice(0..0, field);
        if let Some((ascent, descent)) = self.extents {
            let own_descent = row.height_px - row.ascent_px;
            row.ascent_px = row.ascent_px.max(ascent);
            row.height_px = row.ascent_px + own_descent.max(descent);
        }
    }
}
