//! [`Selection`]: the set of selected bands, the order they were clicked in
//! and the shift-range anchor. Low-level set operations only; the rules that
//! need the band list (which bands exist, display order) live on
//! [`EqState`](super::EqState).

use sauceeq_dsp::band::BandId;

/// Ordered set of selected bands (ascending [`BandId`], no duplicates), the
/// same bands in click order, and the anchor a Shift+click range extends from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    bands: Vec<BandId>,
    /// `bands` in the order they were selected (the panel shows the
    /// first-clicked band).
    clicked: Vec<BandId>,
    anchor: Option<BandId>,
}

impl Selection {
    /// The selected bands, ascending by id.
    pub fn bands(&self) -> &[BandId] {
        &self.bands
    }

    /// The anchor for range selection: the band last clicked without Shift.
    pub fn anchor(&self) -> Option<BandId> {
        self.anchor
    }

    /// The selected bands in the order they were clicked: [`Selection::set_only`]
    /// starts it, [`Selection::toggle`] appends or removes, a range
    /// ([`Selection::set_many`]) starts with its Shift+clicked band.
    pub fn clicked(&self) -> &[BandId] {
        &self.clicked
    }

    /// The selected band clicked first.
    pub fn first_clicked(&self) -> Option<BandId> {
        self.clicked.first().copied()
    }

    /// Whether `band` is selected.
    pub fn contains(&self, band: BandId) -> bool {
        self.bands.binary_search(&band).is_ok()
    }

    /// Number of selected bands.
    pub fn len(&self) -> usize {
        self.bands.len()
    }

    /// Whether nothing is selected.
    pub fn is_empty(&self) -> bool {
        self.bands.is_empty()
    }

    /// Selects only `band` and makes it the anchor.
    pub fn set_only(&mut self, band: BandId) {
        self.bands.clear();
        self.bands.push(band);
        self.clicked.clone_from(&self.bands);
        self.anchor = Some(band);
    }

    /// Adds `band` if absent (last in click order), removes it if present; it
    /// becomes the anchor either way. Returns `true` if it is now selected.
    pub fn toggle(&mut self, band: BandId) -> bool {
        self.anchor = Some(band);
        match self.bands.binary_search(&band) {
            Ok(i) => {
                self.bands.remove(i);
                self.clicked.retain(|&b| b != band);
                false
            }
            Err(i) => {
                self.bands.insert(i, band);
                self.clicked.push(band);
                true
            }
        }
    }

    /// Replaces the selected set with the Shift+click range `run`, keeping the
    /// anchor. `run` goes from one end to the other with the anchor at one end
    /// ([`EqState::select_range`](super::EqState::select_range): display order);
    /// the other end is the Shift+clicked band (with no anchor at the first
    /// end, the first band). Click order: that band first, so the panel shows
    /// it, then the rest by ascending number.
    // Click B1, Shift+click B3
    // → the knobs show B3, which is both the Shift+clicked band and the range's lowest frequency.
    // The order of the rest is SauceEQ's own rule.
    pub fn set_many(&mut self, run: impl IntoIterator<Item = BandId>) {
        self.bands.clear();
        self.bands.extend(run);
        let (first, last) = (self.bands.first().copied(), self.bands.last().copied());
        let clicked = if first == self.anchor { last } else { first };
        self.bands.sort_unstable();
        self.bands.dedup();
        self.clicked.clone_from(&self.bands);
        if let Some(i) = clicked.and_then(|c| self.clicked.iter().position(|&b| b == c)) {
            self.clicked[..=i].rotate_right(1);
        }
    }

    /// Replaces the selection with the bands of `clicked`, kept in that click order (so the
    /// panel shows its first); the first becomes the anchor. Duplicates after
    /// the first copy are dropped. The lasso's live selection.
    pub fn set_clicked(&mut self, clicked: &[BandId]) {
        self.clicked.clear();
        for &band in clicked {
            if !self.clicked.contains(&band) {
                self.clicked.push(band);
            }
        }
        self.bands.clone_from(&self.clicked);
        self.bands.sort_unstable();
        self.anchor = self.clicked.first().copied();
    }

    /// Deselects everything and drops the anchor.
    pub fn clear(&mut self) {
        self.bands.clear();
        self.clicked.clear();
        self.anchor = None;
    }

    /// Keeps only bands for which `keep` is true, in the same click order; the
    /// anchor is dropped if it fails `keep`.
    pub fn retain(&mut self, mut keep: impl FnMut(BandId) -> bool) {
        self.bands.retain(|&b| keep(b));
        let bands = &self.bands;
        self.clicked.retain(|b| bands.binary_search(b).is_ok());
        if self.anchor.is_some_and(|a| !keep(a)) {
            self.anchor = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(i: u8) -> BandId {
        BandId::new(i).expect("id")
    }

    #[test]
    fn stays_sorted_and_unique() {
        let mut s = Selection::default();
        assert!(s.toggle(b(5)));
        assert!(s.toggle(b(1)));
        assert!(s.toggle(b(3)));
        assert_eq!(s.bands(), &[b(1), b(3), b(5)]);
        assert_eq!(s.anchor(), Some(b(3)));
        assert!(!s.toggle(b(1)));
        assert_eq!(s.bands(), &[b(3), b(5)]);
        s.set_many([b(7), b(2), b(7)]);
        assert_eq!(s.bands(), &[b(2), b(7)]);
        assert_eq!(s.anchor(), Some(b(1)), "set_many keeps the anchor");
        s.retain(|x| x != b(1) && x != b(7));
        assert_eq!(s.bands(), &[b(2)]);
        assert_eq!(s.anchor(), None);
        s.set_only(b(4));
        assert!(s.contains(b(4)) && !s.contains(b(2)));
        assert_eq!(s.len(), 1);
        s.clear();
        assert!(s.is_empty());
        assert_eq!(s.anchor(), None);
    }

    /// The click order beside the sorted set, through every operation.
    #[test]
    fn selection_keeps_the_click_order() {
        let mut s = Selection::default();
        assert_eq!((s.clicked(), s.first_clicked()), (&[][..], None));
        s.set_only(b(4));
        s.toggle(b(1));
        s.toggle(b(6));
        assert_eq!(s.bands(), &[b(1), b(4), b(6)], "the set stays ascending");
        assert_eq!(s.clicked(), &[b(4), b(1), b(6)]);
        assert_eq!(s.first_clicked(), Some(b(4)));
        // Ctrl+click on the first-clicked band removes it; the next in click order leads.
        s.toggle(b(4));
        assert_eq!(
            (s.clicked(), s.first_clicked()),
            (&[b(1), b(6)][..], Some(b(1)))
        );
        // Re-adding a band puts it last.
        s.toggle(b(4));
        assert_eq!(s.clicked(), &[b(1), b(6), b(4)]);
        s.retain(|x| x != b(6));
        assert_eq!(s.clicked(), &[b(1), b(4)]);
        // A Shift range replaces the set. Its click order starts with the Shift+clicked band, the
        // run's end that is not the anchor, then the rest by ascending number; either
        // direction of the run (`EqState::select_range` passes it in display order).
        assert_eq!(s.anchor(), Some(b(4)));
        s.set_many([b(4), b(2), b(5), b(9)]);
        assert_eq!(s.bands(), &[b(2), b(4), b(5), b(9)]);
        assert_eq!(s.clicked(), &[b(9), b(2), b(4), b(5)]);
        assert_eq!(s.first_clicked(), Some(b(9)));
        s.set_many([b(9), b(5), b(2), b(4)]);
        assert_eq!(s.clicked(), &[b(9), b(2), b(4), b(5)]);
        // Ctrl+click on another band of the range keeps the Shift+clicked band first.
        s.toggle(b(2));
        assert_eq!(s.clicked(), &[b(9), b(4), b(5)]);
        // A Shift+click on the anchor (the Ctrl+clicked B2 now): a run of one band.
        assert_eq!(s.anchor(), Some(b(2)));
        s.set_many([b(2)]);
        assert_eq!((s.bands(), s.clicked()), (&[b(2)][..], &[b(2)][..]));
        s.set_only(b(7));
        assert_eq!(s.clicked(), &[b(7)]);
        s.clear();
        assert_eq!((s.clicked(), s.first_clicked()), (&[][..], None));
    }

    /// `set_clicked` replaces the set (sorted) and keeps the given click order,
    /// whose first band is shown and becomes the anchor; an empty order clears it all.
    #[test]
    fn set_clicked_keeps_the_given_order() {
        let mut s = Selection::default();
        s.set_only(b(3));
        s.set_clicked(&[b(5), b(0), b(5), b(2)]);
        assert_eq!(s.bands(), &[b(0), b(2), b(5)]);
        assert_eq!(s.clicked(), &[b(5), b(0), b(2)]);
        assert_eq!((s.first_clicked(), s.anchor()), (Some(b(5)), Some(b(5))));
        assert!(!s.contains(b(3)), "the earlier selection is replaced");
        s.set_clicked(&[]);
        assert!(s.is_empty() && s.clicked().is_empty() && s.anchor().is_none());
    }
}
