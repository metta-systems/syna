//! Typed, independently inherited design tokens. Only consumers know which
//! resolved values affect layout, paint or interaction.
//!
//! ```
//! use syna_theme::{Colors, Theme};
//! use syna_world::World;
//! let mut world = World::new();
//! let panel = world.spawn();
//! Colors::DARK.apply(&mut world).unwrap();
//! world.set(panel, Theme::SELECTION, 0x37536aff).unwrap();
//! assert_eq!(Colors::resolve(&world, panel).selection, 0x37536aff);
//! ```
#![no_std]
use syna_world::{Component, Entity, Local, Property, PropertyError, PropertyRegistry, World};

// Generate the preset and its field descriptors together. An inherited token
// change has no visual pass until a consumer changes an effective property.
macro_rules! tokens {
    ($($name:ident $field:ident $light:literal $dark:literal),+ $(,)?) => {
        /// Independently inherited properties for subtrees and controls.
        #[derive(Default, Clone)]
        pub struct Theme {
            $($field: Local<u32>,)+
            scale: Local<f32>,
        }

        impl Component for Theme {
            fn register_properties(registry: &mut PropertyRegistry<Self>) {
                $(registry.register(Self::$name);)+
                registry.register(Self::SCALE);
            }
        }

        impl Theme {
            $(pub const $name: &'static Property<Self, u32> = &Property {
                name: stringify!($field),
                read: |theme| &theme.$field,
                write: |theme| &mut theme.$field,
                inherit: true,
                default: Some(|| $light),
                equal: PartialEq::eq,
                validate: |_| true,
                affects: 0,
            };)+
        }

        /// Resolved RGBA colors. A preset changes world defaults without
        /// modifying any subtree overrides or the user's text scale.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct Colors {
            $(pub $field: u32,)+
        }

        impl Colors {
            pub const LIGHT: Self = Self { $($field: $light,)+ };
            pub const DARK: Self = Self { $($field: $dark,)+ };

            pub fn apply(self, world: &mut World) -> Result<(), PropertyError> {
                $(world.set_theme(Theme::$name, Some(self.$field))?;)+
                Ok(())
            }

            /// Resolve at the owning control's live entity.
            pub fn resolve(world: &World, entity: Entity) -> Self {
                Self {
                    $($field: world.resolve(entity, Theme::$name).expect("live theme scope").value,)+
                }
            }
        }
    }
}

tokens! {
    SURFACE surface 0xfffcf5ff 0x171f24ff,
    TEXT text 0x203837ff 0xe7edeaff,
    PANEL panel 0xebece2ff 0x202c32ff,
    ACCENT accent 0x12665fff 0x74d9c6ff,
    EMPHASIS emphasis 0xa84825ff 0xffac83ff,
    SUBTLE subtle 0xf6f3ebff 0x1c272dff,
    TINT tint 0xeaf0e7ff 0x203935ff,
    CODE_SURFACE code_surface 0xeeeae2ff 0x102027ff,
    CODE_TEXT code_text 0x203837ff 0xb9e8ffff,
    SELECTION selection 0xb6dedcff 0x335d72ff,
    FOCUS focus 0x70e2ccff 0xffbb78ff,
    CONTROL control 0x274876ff 0x335d78ff,
    HOVER hover 0x3461a0ff 0x417795ff,
    PRESSED pressed 0x183359ff 0x23445bff,
    DISABLED disabled 0x202c3bff 0x26343aff,
    ON_CONTROL on_control 0xf4f7ffff 0xffffffff,
    ON_DISABLED on_disabled 0x8c9aadff 0x97a8afff,
}

impl Theme {
    /// Multiplier for a component's own type scale, in logical units.
    pub const SCALE: &'static Property<Self, f32> = &Property {
        name: "scale",
        read: |theme| &theme.scale,
        write: |theme| &mut theme.scale,
        inherit: true,
        default: Some(|| 1.),
        equal: PartialEq::eq,
        // Leave room to multiply any 16-bit logical font size.
        validate: |scale| {
            scale.is_finite() && *scale > 0. && (*scale * f32::from(u16::MAX)).is_finite()
        },
        affects: 0,
    };
}
