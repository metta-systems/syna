//! Measurements belong to individual samples, including stationary moves.
//! A missing axis is different from a measured zero.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PenTool {
    #[default]
    Pen,
    Eraser,
    Brush,
    Airbrush,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PenData {
    pub tool: PenTool,
    /// Contact [width, height] in logical surface units, when reported.
    pub contact: Option<[f32; 2]>,
    /// Normalized tip force, 0 to 1.
    pub pressure: Option<f32>,
    /// X and Y tilt from the surface normal in degrees, -90 to 90.
    /// Positive angles lean right and down in window coordinates.
    pub tilt: Option<[f32; 2]>,
    /// Clockwise barrel rotation in degrees, 0 to less than 360.
    pub twist: Option<f32>,
    /// Signed barrel pressure, -1 to 1.
    pub tangential_pressure: Option<f32>,
    /// Height above the surface in millimetres, if calibrated.
    pub distance: Option<f32>,
}

impl PenData {
    /// Altitude and clockwise azimuth from +X, in radians.
    /// A vertical pen has azimuth zero by convention.
    pub fn orientation(self) -> Option<[f32; 2]> {
        let [x, y] = self.tilt?;
        if !(x.abs() <= 90. && y.abs() <= 90.) {
            return None;
        }
        use core::f32::consts::{FRAC_PI_2, PI, TAU};
        if x.abs() == 90. || y.abs() == 90. {
            let azimuth = match (x, y) {
                (90. | -90., 90. | -90.) => 0.,
                (90., _) => 0.,
                (-90., _) => PI,
                (_, 90.) => FRAC_PI_2,
                _ => 3. * FRAC_PI_2,
            };
            return Some([0., azimuth]);
        }
        let horizontal = libm::tanf(x.to_radians());
        let vertical = libm::tanf(y.to_radians());
        let azimuth = libm::atan2f(vertical, horizontal);
        Some([
            libm::atan2f(1., libm::hypotf(horizontal, vertical)),
            if azimuth < 0. { azimuth + TAU } else { azimuth },
        ])
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PointerKind {
    #[default]
    Mouse,
    Touch {
        /// Contact [width, height] in logical surface units, when reported.
        contact: Option<[f32; 2]>,
        pressure: Option<f32>,
    },
    Pen(PenData),
    Unknown,
}

impl PointerKind {
    pub fn can_hover(self) -> bool {
        matches!(self, Self::Mouse | Self::Pen(_))
    }

    pub fn contact(self) -> Option<[f32; 2]> {
        match self {
            Self::Touch { contact, .. } | Self::Pen(PenData { contact, .. }) => contact,
            _ => None,
        }
    }

    pub fn pressure(self) -> Option<f32> {
        match self {
            Self::Touch { pressure, .. } | Self::Pen(PenData { pressure, .. }) => pressure,
            _ => None,
        }
    }
}
