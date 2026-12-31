//! Size the whole scroll track but build widgets only for the current window.
//! Estimate unseen pages from page one, then correct each measured page without
//! moving the page at the top of the viewport.
use iced::Size;
use std::ops::Range;

pub const GAP: f32 = 16.;
pub const BASE: f32 = 816.;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zoom {
    Width,
    Page,
    Scale(f32),
}

pub struct Layout {
    pub size: Size,
    pub zoom: Zoom,
    pub width: f32,
    pub x: f32,
    pub y: f32,
    ratios: Vec<f32>,
    offsets: Vec<f32>,
}
impl Layout {
    pub fn new(count: usize, size: Size) -> Self {
        let mut layout = Self {
            size,
            zoom: Zoom::Width,
            width: 0.,
            x: 0.,
            y: 0.,
            ratios: vec![0.; count],
            offsets: vec![0.; count + 1],
        };
        layout.reflow();
        layout
    }
    pub fn count(&self) -> usize {
        self.ratios.len()
    }
    pub fn total(&self) -> f32 {
        self.offsets[self.count()] + GAP
    }
    pub fn top(&self, i: usize) -> f32 {
        self.offsets[i]
    }
    pub fn height(&self, i: usize) -> f32 {
        self.offsets[i + 1] - self.offsets[i] - GAP
    }
    fn ratio(&self, i: usize) -> f32 {
        if self.ratios[i] > 0. {
            self.ratios[i]
        } else if self.ratios[0] > 0. {
            self.ratios[0]
        } else {
            1.414
        }
    }
    pub fn page_width(&self, i: usize) -> f32 {
        self.width.min(self.height(i) / self.ratio(i))
    }
    pub fn zoom_to(&mut self, zoom: Zoom) {
        let page = self.current();
        let half = self.size.width * 0.5;
        let center = (self.x + half) / (self.width + 2. * GAP).max(self.size.width);
        self.zoom = zoom;
        self.reflow();
        if zoom == Zoom::Page {
            self.scroll(0., self.top(page));
        } else {
            self.scroll(
                center * (self.width + 2. * GAP).max(self.size.width) - half,
                self.y,
            );
        }
    }
    pub fn max_y(&self) -> f32 {
        (self.total() - self.size.height).max(0.)
    }
    pub fn max_x(&self) -> f32 {
        (self.width + GAP * 2. - self.size.width).max(0.)
    }
    fn at(&self, y: f32) -> usize {
        self.offsets
            .partition_point(|&v| v <= y)
            .saturating_sub(1)
            .min(self.count() - 1)
    }
    pub fn current(&self) -> usize {
        let top = self.at(self.y);
        let bottom = self.at(self.y + self.size.height);
        // Report the page occupying the most vertical space, even near a boundary.
        (top..=bottom)
            .max_by(|&a, &b| {
                let visible = |i: usize| {
                    (self.top(i + 1).min(self.y + self.size.height) - self.top(i).max(self.y))
                        .max(0.)
                };
                visible(a).total_cmp(&visible(b))
            })
            .unwrap_or(top)
    }
    pub fn visible(&self) -> Range<usize> {
        self.at(self.y)..(self.at(self.y + self.size.height) + 1)
    }
    pub fn nearby(&self) -> Range<usize> {
        let v = self.visible();
        v.start.saturating_sub(1)..(v.end + 1).min(self.count())
    }
    pub fn scroll(&mut self, x: f32, y: f32) {
        self.x = x.clamp(0., self.max_x());
        self.y = y.clamp(0., self.max_y());
    }
    pub fn measure(&mut self, index: usize, ratio: f32) -> bool {
        if self.ratios[index] == ratio {
            return false;
        }
        self.ratios[index] = ratio;
        let y = self.y;
        if self.zoom != Zoom::Page && (index == 0 || ratio != self.ratios[0]) {
            self.reflow();
        }
        (self.y - y).abs() > 0.1
    }
    pub fn reflow(&mut self) {
        let anchor = if self.width == 0. { 0 } else { self.at(self.y) };
        let fraction = (self.y - self.top(anchor)) / (self.height(anchor) + GAP).max(1.);
        let available = (self.size.width - 2. * GAP).max(1.);
        self.width = match self.zoom {
            Zoom::Scale(k) => BASE * k,
            _ => available,
        };
        let mut y = 0.;
        for i in 0..self.count() {
            self.offsets[i] = y;
            let ratio = self.ratio(i);
            let h = match self.zoom {
                Zoom::Page => (self.size.height - 2. * GAP).max(1.),
                // Very wide pages get a little extra whitespace to bound how
                // many decoded bitmaps can be live in a tall, zoomed-out view.
                _ => (self.width * ratio).max(self.size.height / 5.),
            };
            y += h + GAP;
        }
        let n = self.count();
        self.offsets[n] = y;
        self.scroll(
            self.x,
            self.top(anchor) + fraction * (self.height(anchor) + GAP),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scroll_track_keeps_only_visible_and_adjacent_pages() {
        let mut l = Layout::new(5000, Size::new(832., 610.));
        l.measure(0, 1.5);
        assert_eq!(l.nearby(), 0..2);
        l.scroll(0., l.top(2300) + 105.);
        assert_eq!(l.current(), 2300);
        assert_eq!(l.nearby(), 2299..2302);
        assert!(l.measure(2299, 0.7));
        assert_eq!(l.y - l.top(2300), 105.);
        l.zoom = Zoom::Scale(1.75);
        l.reflow();
        assert_eq!(l.current(), 2300);
        l.scroll(0., l.max_y());
        assert_eq!(l.current(), 4999);
        assert_eq!(l.nearby().end, 5000);
    }
    #[test]
    fn fit_page_aligns_the_most_visible_page_and_uses_its_actual_width() {
        let mut l = Layout::new(10, Size::new(832., 610.));
        l.measure(0, 1.5);
        l.scroll(0., l.top(1) - 120.);
        assert_eq!(l.current(), 1);
        l.zoom_to(Zoom::Page);
        assert_eq!(l.y, l.top(1));
        assert!(l.height(1) + 2. * GAP <= l.size.height);
        assert!(l.page_width(1) < l.width);
    }
    #[test]
    fn short_pages_and_zoom_are_bounded() {
        let mut l = Layout::new(10000, Size::new(700., 1600.));
        l.measure(0, 0.01);
        l.zoom = Zoom::Scale(0.25);
        l.reflow();
        l.scroll(0., 30000.);
        assert!(l.nearby().len() <= 8);
        l.zoom = Zoom::Page;
        l.reflow();
        assert!(l.nearby().len() <= 5);
        assert_eq!(l.max_x(), 0.);
    }
}
