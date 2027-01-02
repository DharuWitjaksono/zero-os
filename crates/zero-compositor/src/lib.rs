#![no_std]
#![forbid(unsafe_code)]

pub const MAX_LAYERS: usize = 16;

/// 32-bit `0x00RRGGBB` pixel color matching the GOP linear framebuffer layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u32);

impl Color {
    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self(((r as u32) << 16) | ((g as u32) << 8) | (b as u32))
    }

    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

/// Axis-aligned rectangle with signed logical origin so multi-display negative origins stay valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }

    pub const fn contains(&self, px: i32, py: i32) -> bool {
        if self.w == 0 || self.h == 0 || px < self.x || py < self.y {
            return false;
        }
        let dx = (px as i64) - (self.x as i64);
        let dy = (py as i64) - (self.y as i64);
        dx < (self.w as i64) && dy < (self.h as i64)
    }

    /// Clip this rectangle against `[0, max_w) x [0, max_h)`.
    /// Returns `None` when completely outside the destination viewport.
    pub fn clip_to_viewport(&self, max_w: u32, max_h: u32) -> Option<(u32, u32, u32, u32)> {
        if self.w == 0 || self.h == 0 || max_w == 0 || max_h == 0 {
            return None;
        }
        let x0 = (self.x as i64).max(0);
        let y0 = (self.y as i64).max(0);
        let x1 = ((self.x as i64).saturating_add(self.w as i64)).min(max_w as i64);
        let y1 = ((self.y as i64).saturating_add(self.h as i64)).min(max_h as i64);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some((x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32))
    }
}

/// Destination pixel sink abstracting volatile GOP MMIO or host test buffers.
pub trait PixelSink {
    fn width(&self) -> u32;
    fn height(&self) -> u32;
    fn fill_rect(&mut self, x: u32, y: u32, w: u32, h: u32, color: u32);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layer {
    pub rect: Rect,
    pub color: Color,
    pub z_index: i16,
    pub visible: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompositorError {
    LayerLimitReached,
}

/// Fixed-capacity, allocation-free software compositor designed to run in `< 50 MB RAM`
/// bare-metal/QEMU desktop profiles on top of GOP `fb.rs`.
pub struct Compositor {
    bg: Color,
    layers: [Option<Layer>; MAX_LAYERS],
    count: usize,
}

impl Compositor {
    pub const fn new(bg: Color) -> Self {
        Self {
            bg,
            layers: [None; MAX_LAYERS],
            count: 0,
        }
    }

    pub fn set_background(&mut self, bg: Color) {
        self.bg = bg;
    }

    pub fn layer_count(&self) -> usize {
        self.count
    }

    pub fn clear_layers(&mut self) {
        self.layers = [None; MAX_LAYERS];
        self.count = 0;
    }

    pub fn add_layer(&mut self, layer: Layer) -> Result<usize, CompositorError> {
        if self.count >= MAX_LAYERS {
            return Err(CompositorError::LayerLimitReached);
        }
        let idx = self.count;
        self.layers[idx] = Some(layer);
        self.count += 1;
        Ok(idx)
    }

    /// Return the index of the topmost visible layer containing `(px, py)`.
    pub fn hit_test(&self, px: i32, py: i32) -> Option<usize> {
        let mut best: Option<(usize, i16)> = None;
        for (idx, slot) in self.layers[..self.count].iter().enumerate() {
            if let Some(layer) = slot {
                if !layer.visible || !layer.rect.contains(px, py) {
                    continue;
                }
                match best {
                    None => best = Some((idx, layer.z_index)),
                    Some((_, best_z)) if layer.z_index >= best_z => {
                        best = Some((idx, layer.z_index));
                    }
                    _ => {}
                }
            }
        }
        best.map(|(idx, _)| idx)
    }

    /// Paint the background followed by visible layers in ascending `z_index` order.
    pub fn compose(&self, sink: &mut impl PixelSink) {
        let w = sink.width();
        let h = sink.height();
        if w == 0 || h == 0 {
            return;
        }
        sink.fill_rect(0, 0, w, h, self.bg.as_u32());

        let mut order = [0usize; MAX_LAYERS];
        let mut n = 0usize;
        for (idx, slot) in self.layers[..self.count].iter().enumerate() {
            if let Some(layer) = slot {
                if layer.visible {
                    order[n] = idx;
                    n += 1;
                }
            }
        }
        // Insertion sort keeps allocation zero and preserves insertion order for equal z_index.
        let mut i = 1usize;
        while i < n {
            let key = order[i];
            let key_z = self.layers[key].map_or(0, |l| l.z_index);
            let mut j = i;
            while j > 0 {
                let prev_z = self.layers[order[j - 1]].map_or(0, |l| l.z_index);
                if prev_z <= key_z {
                    break;
                }
                order[j] = order[j - 1];
                j -= 1;
            }
            order[j] = key;
            i += 1;
        }

        for &idx in &order[..n] {
            if let Some(layer) = self.layers[idx] {
                if let Some((x, y, cw, ch)) = layer.rect.clip_to_viewport(w, h) {
                    sink.fill_rect(x, y, cw, ch, layer.color.as_u32());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockSink {
        w: u32,
        h: u32,
        calls: [(u32, u32, u32, u32, u32); 32],
        len: usize,
    }

    impl MockSink {
        fn new(w: u32, h: u32) -> Self {
            Self {
                w,
                h,
                calls: [(0, 0, 0, 0, 0); 32],
                len: 0,
            }
        }
    }

    impl PixelSink for MockSink {
        fn width(&self) -> u32 {
            self.w
        }
        fn height(&self) -> u32 {
            self.h
        }
        fn fill_rect(&mut self, x: u32, y: u32, w: u32, h: u32, color: u32) {
            if self.len < self.calls.len() {
                self.calls[self.len] = (x, y, w, h, color);
                self.len += 1;
            }
        }
    }

    #[test]
    fn clip_handles_negative_origins_and_overflow() {
        let r = Rect::new(-10, 5, 30, 20);
        assert_eq!(r.clip_to_viewport(100, 100), Some((0, 5, 20, 20)));
        assert_eq!(Rect::new(-30, 0, 20, 10).clip_to_viewport(100, 100), None);
        assert_eq!(
            Rect::new(90, 95, 50, 50).clip_to_viewport(100, 100),
            Some((90, 95, 10, 5))
        );
    }

    #[test]
    fn compose_sorts_by_z_and_skips_hidden() {
        let mut comp = Compositor::new(Color::from_rgb(0x10, 0x20, 0x30));
        let top = comp
            .add_layer(Layer {
                rect: Rect::new(0, 0, 50, 50),
                color: Color(0x00FF_0000),
                z_index: 10,
                visible: true,
            })
            .unwrap();
        let _hidden = comp
            .add_layer(Layer {
                rect: Rect::new(0, 0, 50, 50),
                color: Color(0x0000_00FF),
                z_index: 20,
                visible: false,
            })
            .unwrap();
        let _bottom = comp
            .add_layer(Layer {
                rect: Rect::new(0, 0, 50, 50),
                color: Color(0x0000_FF00),
                z_index: 1,
                visible: true,
            })
            .unwrap();

        let mut sink = MockSink::new(100, 100);
        comp.compose(&mut sink);
        assert_eq!(sink.len, 3);
        assert_eq!(sink.calls[0].4, 0x0010_2030);
        assert_eq!(sink.calls[1].4, 0x0000_FF00);
        assert_eq!(sink.calls[2].4, 0x00FF_0000);
        assert_eq!(comp.hit_test(10, 10), Some(top));
    }
}
