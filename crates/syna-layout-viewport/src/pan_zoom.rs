/// A bounded viewport. Content units are independent of logical screen units.
/// Each axis centers undersized content and otherwise clamps to its edges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanZoom {
    content: [f64; 2],
    extent: [f64; 2],
    origin: [f64; 2],
    scale: f64,
}

impl PanZoom {
    pub fn new(content: [f64; 2], extent: [f64; 2], scale: f64) -> Option<Self> {
        if !scale.is_finite()
            || scale <= 0.
            || !content
                .into_iter()
                .chain(extent)
                .all(|value| value.is_finite() && value >= 0.)
            || !content.iter().all(|length| (length * scale).is_finite())
        {
            return None;
        }
        let mut view = Self {
            content,
            extent,
            scale,
            origin: [0.; 2],
        };
        view.pan([0.; 2]);
        Some(view)
    }

    pub fn origin(self) -> [f64; 2] {
        self.origin
    }

    pub fn scale(self) -> f64 {
        self.scale
    }

    pub fn center(self) -> [f64; 2] {
        self.extent.map(|length| length / 2.)
    }

    pub fn content_at(self, point: [f64; 2]) -> [f64; 2] {
        core::array::from_fn(|axis| (self.origin[axis] + point[axis]) / self.scale)
    }

    pub fn screen_at(self, point: [f64; 2]) -> [f64; 2] {
        core::array::from_fn(|axis| point[axis] * self.scale - self.origin[axis])
    }

    /// Positive deltas move the viewport right and down.
    pub fn pan(&mut self, delta: [f64; 2]) {
        if !delta.into_iter().all(f64::is_finite) {
            return;
        }
        for (axis, distance) in delta.into_iter().enumerate() {
            let excess = self.content[axis] * self.scale - self.extent[axis];
            self.origin[axis] = if excess <= 0. {
                excess / 2.
            } else {
                (self.origin[axis] + distance).clamp(0., excess)
            };
        }
    }

    pub fn place(&mut self, content: [f64; 2], screen: [f64; 2]) {
        let current = self.screen_at(content);
        self.pan([current[0] - screen[0], current[1] - screen[1]]);
    }

    pub fn zoom_at(self, scale: f64, point: [f64; 2]) -> Option<Self> {
        if !point.into_iter().all(f64::is_finite) {
            return None;
        }
        let mut next = Self::new(self.content, self.extent, scale)?;
        next.place(self.content_at(point), point);
        Some(next)
    }

    pub fn resized(self, extent: [f64; 2], scale: f64) -> Option<Self> {
        let mut next = Self::new(self.content, extent, scale)?;
        next.place(self.content_at(self.center()), next.center());
        Some(next)
    }
}

#[test]
fn anchor_survives_zoom_and_resize_until_an_edge_intervenes() {
    let mut view = PanZoom::new([900., 1200.], [400., 300.], 1.).unwrap();
    view.pan([200., 100.]);
    let anchor = [50., 80.];
    let zoom = view.zoom_at(2., anchor).unwrap();
    assert_eq!(zoom.screen_at(view.content_at(anchor)), anchor);
    let mut resized = zoom.resized([500., 400.], 1.5).unwrap();
    assert_eq!(
        resized.content_at(resized.center()),
        zoom.content_at(zoom.center())
    );
    resized.pan([1e9, -1e9]);
    assert_eq!(resized.origin(), [850., 0.]);
    assert_eq!(
        resized.resized([1000., 1500.], 1.).unwrap().origin(),
        [-50., -150.]
    );
    assert!(view.zoom_at(0., anchor).is_none());
    assert!(view.zoom_at(1., [f64::NAN, 0.]).is_none());
}
