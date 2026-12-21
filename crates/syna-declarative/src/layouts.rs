use {super::*, syntax::Expr, template::Fields};

/// Conversion happens during validation, before any entity is modified.
pub trait LayoutComponent: ComponentContract + LayoutAlgorithm + Clone {
    fn algorithm(name: &str, properties: &Fields) -> Result<Self, String>;

    fn placement(&self, _properties: &Fields) -> Result<Self::Item, String> {
        Ok(Default::default())
    }
}

pub(crate) type ApplyPlacement = std::rc::Rc<dyn Fn(&mut Ui, Entity)>;

#[derive(Clone)]
pub(crate) struct Layout {
    pub algorithm: Algorithm,
    pub mount: fn(&mut Ui, Container, &Algorithm) -> Entity,
    pub placement: fn(&Algorithm, &Fields) -> Result<Option<ApplyPlacement>, String>,
}

pub(crate) fn build<T: LayoutComponent>(name: &str, properties: &Fields) -> Result<Layout, String> {
    let layout = T::algorithm(name, properties)?;
    if !layout.valid() {
        return Err(format!("invalid {name} layout"));
    }
    Ok(Layout {
        algorithm: layout.into(),
        mount: |ui, parent, algorithm| parent.child(ui, algorithm.get::<T>().unwrap().clone()).0,
        placement: |algorithm, fields| {
            let item = algorithm.get::<T>().unwrap().placement(fields)?;
            if !item.valid() {
                return Err("invalid child placement".into());
            }
            Ok(Some(std::rc::Rc::new(move |ui, entity| {
                ui.world
                    .set(entity, Attached::<T::Item>::VALUE, item.clone())
                    .unwrap()
            })))
        },
    })
}

fn number(fields: &Fields, name: &str) -> Option<f32> {
    if let Some(Expr::Number(value)) = fields.get(name) {
        Some(*value)
    } else {
        None
    }
}

impl LayoutComponent for Stack {
    fn algorithm(_: &str, _: &Fields) -> Result<Self, String> {
        Ok(Self::default())
    }
}

impl LayoutComponent for Flex {
    fn algorithm(name: &str, fields: &Fields) -> Result<Self, String> {
        Ok(Self {
            axis: if name == "row" {
                Axis::Row
            } else {
                Axis::Column
            },
            padding: Insets {
                left: number(fields, "left").unwrap_or_default(),
                right: number(fields, "right").unwrap_or_default(),
                top: number(fields, "top").unwrap_or_default(),
                bottom: number(fields, "bottom").unwrap_or_default(),
            },
            align: if matches!(fields.get("center"), Some(Expr::Bool(true))) {
                Align::Center
            } else {
                Flex::default().align
            },
            justify: if matches!(fields.get("center"), Some(Expr::Bool(true))) {
                Justify::Center
            } else {
                Justify::Start
            },
            gap: number(fields, "gap").unwrap_or_default(),
        })
    }
}

impl LayoutComponent for Absolute {
    fn algorithm(_: &str, _: &Fields) -> Result<Self, String> {
        Ok(Self::default())
    }

    fn placement(&self, fields: &Fields) -> Result<AbsolutePlacement, String> {
        Ok(AbsolutePlacement {
            left: number(fields, "absolute.left"),
            right: number(fields, "absolute.right"),
            top: number(fields, "absolute.top"),
            bottom: number(fields, "absolute.bottom"),
            width: number(fields, "absolute.width"),
            height: number(fields, "absolute.height"),
        })
    }
}

pub(crate) fn tracks(value: &Expr) -> Result<Vec<Track>, String> {
    match value {
        Expr::Number(count) if (1.0..=1024.).contains(count) && count.fract() == 0. => {
            Ok(vec![Track::Fraction(1.); *count as usize])
        }
        Expr::Tracks(values) if (1..=1024).contains(&values.len()) => values
            .iter()
            .map(|track| match track {
                Expr::Number(size) if size.is_finite() && *size >= 0. => Ok(Track::Fixed(*size)),
                Expr::Fraction(weight) if weight.is_finite() && *weight > 0. => {
                    Ok(Track::Fraction(*weight))
                }
                _ => Err("expected a nonnegative length or positive fraction".into()),
            })
            .collect(),
        _ => Err("expected 1..=1024 tracks or a positive integer count".into()),
    }
}

impl LayoutComponent for Grid {
    fn algorithm(_: &str, fields: &Fields) -> Result<Self, String> {
        let mut grid = Grid::new(tracks(&fields["columns"])?, tracks(&fields["rows"])?);
        grid.gap = number(fields, "gap").unwrap_or_default();
        Ok(grid)
    }

    fn placement(&self, fields: &Fields) -> Result<GridPlacement, String> {
        let index = |name: &str, count: usize| {
            let value = number(fields, name).unwrap_or_default();
            if value.fract() != 0. || value < 0. || value >= count as f32 {
                return Err(format!("{name} requires an integer in 0..{count}"));
            }
            Ok(value as usize)
        };
        let mut cell = GridPlacement::cell(
            index("grid.row", self.rows.len())?,
            index("grid.column", self.columns.len())?,
        );
        let span = |name: &str, available: usize| {
            let value = number(fields, name).unwrap_or(1.);
            if value.fract() != 0. || value < 1. || value > available as f32 {
                return Err(format!("{name} exceeds the grid"));
            }
            Ok(value as usize)
        };
        cell.row_span = span("grid.row_span", self.rows.len() - cell.row)?;
        cell.column_span = span("grid.column_span", self.columns.len() - cell.column)?;
        Ok(cell)
    }
}
