//! Present a subtree at a different scale without reflowing its contents.
use {
    syna_layout::{Arrangement, ChildQuery, Constraints, LayoutAlgorithm, Measurement, Rect, Size},
    syna_paint::Affine,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoxFit {
    Fill,
    #[default]
    Contain,
    Cover,
    FitWidth,
    FitHeight,
    None,
    ScaleDown,
}

impl BoxFit {
    /// Center the source in the destination. The parent clips any excess.
    pub fn transform(self, source: Size, destination: Size) -> Affine {
        if [
            source.width,
            source.height,
            destination.width,
            destination.height,
        ]
        .into_iter()
        .any(|length| length <= 0. || !length.is_finite())
        {
            return Affine::scale(0.);
        }
        let width = f64::from(destination.width) / f64::from(source.width);
        let height = f64::from(destination.height) / f64::from(source.height);
        let uniform = |factor| (factor, factor);
        let (horizontal, vertical) = match self {
            Self::Fill => (width, height),
            Self::Contain => uniform(width.min(height)),
            Self::Cover => uniform(width.max(height)),
            Self::FitWidth => uniform(width),
            Self::FitHeight => uniform(height),
            Self::None => uniform(1.),
            Self::ScaleDown => uniform(width.min(height).min(1.)),
        };
        Affine::new([
            horizontal,
            0.,
            0.,
            vertical,
            (f64::from(destination.width) - horizontal * f64::from(source.width)) / 2.,
            (f64::from(destination.height) - vertical * f64::from(source.height)) / 2.,
        ])
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FittedBox {
    pub fit: BoxFit,
    /// Supply the logical canvas size for content without intrinsic layout, such as a bitmap.
    pub source: Option<Size>,
}

impl FittedBox {
    pub fn new(fit: BoxFit) -> Self {
        Self { fit, source: None }
    }

    pub fn source(mut self, size: Size) -> Self {
        self.source = Some(size);
        self
    }
}

impl LayoutAlgorithm for FittedBox {
    type Item = ();

    fn valid(&self) -> bool {
        self.source.is_none_or(|size| {
            [size.width, size.height]
                .into_iter()
                .all(|extent| extent.is_finite() && extent >= 0.)
        })
    }

    fn arrange(
        &self,
        bounds: Constraints,
        items: &[()],
        measure: &mut dyn FnMut(usize, Constraints) -> Measurement,
    ) -> (Measurement, Vec<Rect>) {
        let mut natural = Size::default();
        let slots = (0..items.len())
            .map(|index| {
                let size = self
                    .source
                    .unwrap_or_else(|| measure(index, Constraints::default()).size);
                natural.width = natural.width.max(size.width);
                natural.height = natural.height.max(size.height);
                Rect {
                    size,
                    ..Default::default()
                }
            })
            .collect();
        let size = bounds.constrain(natural);
        (
            Measurement {
                size,
                baseline: None,
            },
            slots,
        )
    }

    fn arrange_with(
        &self,
        bounds: Constraints,
        items: &[()],
        query: &mut dyn FnMut(usize, ChildQuery) -> Measurement,
    ) -> Arrangement {
        let (measurement, slots) = self.arrange(bounds, items, &mut |index, limits| {
            query(index, ChildQuery::Measure(limits))
        });
        let transforms = slots
            .iter()
            .map(|slot| self.fit.transform(slot.size, measurement.size))
            .collect();
        Arrangement {
            measurement,
            slots,
            transforms,
        }
    }
}

impl syna_contracts::ComponentContract for FittedBox {
    fn describe() -> syna_contracts::Descriptor {
        syna_contracts::Descriptor::new("fitted-box")
            .children()
            .property("fit", syna_contracts::Kind::Text, false)
    }
}
