//! Window-relative Markdown demo interaction, in logical pixels.
#[derive(Default)]
pub struct Divider {
    width: Option<f32>,
    grab: Option<f32>,
}

impl Divider {
    pub const THICKNESS: f32 = 8.;

    pub fn toggle(&mut self, window: f32) {
        self.cancel();
        self.width = self.width.is_none().then_some(window * 0.8);
    }

    pub fn resize(&mut self, window: f32) -> f32 {
        let Some(width) = &mut self.width else {
            return window;
        };
        let maximum = (window - Self::THICKNESS).max(0.);
        *width = width.clamp(maximum.min(340.), maximum);
        *width
    }

    pub fn press(&mut self, x: f32) -> bool {
        self.grab = self
            .width
            .filter(|&width| (width..width + Self::THICKNESS).contains(&x))
            .map(|width| x - width);
        self.grab.is_some()
    }

    pub fn drag(&mut self, x: f32) -> bool {
        let Some(grab) = self.grab else { return false };
        self.width = Some(x - grab);
        true
    }

    pub fn cancel(&mut self) {
        self.grab = None;
    }
}
