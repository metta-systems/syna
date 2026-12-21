use {
    super::*,
    syna::layout::Measurement,
    syna_declarative::{
        LayoutComponent, Type,
        syntax::Expr,
        template::{Fields, Model},
    },
};

// Application-owned layout with a constrained slot. It delegates geometry to Stack.
#[derive(PartialEq, Clone)]
pub(super) struct Panel;

impl ComponentContract for Panel {
    fn describe() -> Descriptor {
        Descriptor::new("panel").slot("portrait", 1..=1, &["avatar"])
    }
}

impl LayoutAlgorithm for Panel {
    type Item = syna::stack::StackPlacement;

    fn arrange(
        &self,
        constraints: Constraints,
        items: &[Self::Item],
        measure: &mut dyn FnMut(usize, Constraints) -> Measurement,
    ) -> (Measurement, Vec<Rect>) {
        Stack::default().arrange(constraints, items, measure)
    }
}

impl LayoutComponent for Panel {
    fn algorithm(_: &str, _: &Fields) -> Result<Self, String> {
        Ok(Self)
    }
}

pub(super) fn install(registry: &mut Registry<Command<()>>, width: f32) -> Model {
    registry.layout::<Panel>();
    registry.outputs("viewport", &[("width", Type::Number)]);
    registry.outputs("document", &[("words", Type::Number)]);
    registry.collection("outline.rows", &[("id", Type::Id), ("title", Type::Text)]);
    registry.typed_command("navigate", &[Type::Id], Command::Custom(()));
    sample(width)
}

pub(super) fn heading(id: u64) -> Fields {
    Fields::from([
        ("id".into(), Expr::Id(id)),
        ("title".into(), Expr::Text(format!("Heading {id}"))),
    ])
}

fn sample(width: f32) -> Model {
    Model {
        values: [
            ("viewport.width".into(), Expr::Number(width)),
            ("document.words".into(), Expr::Number(3.)),
        ]
        .into(),
        collections: [("outline.rows".into(), vec![heading(2), heading(u64::MAX)])].into(),
    }
}
