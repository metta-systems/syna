//! Build retained interfaces with a single Syna dependency.
//!
//! Import [`prelude`] for application code or select individual types such
//! as [`Ui`] and [`Flex`] from the crate root. Each subsystem is also
//! available under its short name, for example [`animation::Transition`]
//! and [`extract::Extractor`]. See the [component authoring guide](../../../doc/component-authoring.md).
//!
//! ```
//! use core::time::Duration;
//! use syna::prelude::*;
//!
//! let mut ui = Ui::default();
//! let column = ui.column();
//! let label = column.label(&mut ui, "Ready");
//! let button = column.button(&mut ui, "Start");
//! let bounds = Rect {
//!     size: Size { width: 320., height: 180. },
//!     ..Default::default()
//! };
//! ui.update(bounds, Duration::ZERO).unwrap();
//! assert_eq!(ui.semantics(label.0).unwrap().name, "Ready");
//! assert_eq!(ui.semantics(button.0).unwrap().action, Some(Action::Activate(button)));
//! ```
//!
//! Set the parent algorithm and the child's placement independently. Moving
//! the child keeps the property available for any future grid parent.
//!
//! ```
//! use syna::prelude::*;
//! let mut world = World::new();
//! let panel = world.spawn();
//! let child = world.spawn();
//! world.attach(panel, child).unwrap();
//! let grid = Grid::new([Track::Auto, Track::Fraction(1.)], [Track::Auto]);
//! world.set(panel, LayoutStyle::CONTAINER, grid.into()).unwrap();
//! world.set(child, Attached::<GridPlacement>::VALUE, GridPlacement::cell(0, 1)).unwrap();
//! world.set(child, LayoutStyle::CONTAINER, Flex::default().into()).unwrap();
//! ```
//!
//! The default API includes scene extraction. Enable `render` for the CPU
//! renderer and worker, or `wgpu` for both renderers. The application owns
//! the windowing backend.

pub use syna_a11y as a11y;
#[cfg(feature = "accesskit")]
pub use syna_a11y_accesskit as accesskit;
pub use syna_animation as animation;
pub use syna_assets as assets;
pub use syna_commands as commands;
pub use syna_components as components;
pub use syna_contracts as contracts;
pub use syna_core as core;
pub use syna_edit as edit;
pub use syna_extract as extract;
pub use syna_host as host;
#[cfg(feature = "headless")]
pub use syna_host_headless as headless;
pub use syna_input as input;
#[cfg(feature = "inspect")]
pub use syna_inspect as inspect;
pub use syna_l10n as l10n;
pub use syna_l10n::tr;
pub use syna_layout as layout;
pub use syna_layout_absolute as absolute;
pub use syna_layout_flex as flex;
pub use syna_layout_grid as grid;
pub use syna_layout_stack as stack;
pub use syna_messaging as messaging;
pub use syna_paint as paint;
#[cfg(feature = "patch")]
pub use syna_patch::{self as patch, patchable};
pub use syna_reactive as reactive;
#[cfg(feature = "render")]
pub use syna_render as render;
pub use syna_scene as scene;
#[cfg(feature = "slint")]
pub use syna_slint as slint;
pub use syna_style as style;
#[cfg(feature = "css")]
pub use syna_style_css as css;
pub use syna_text as text;
pub use syna_theme as theme;
#[cfg(feature = "wgpu")]
pub use syna_wgpu as wgpu;
pub use syna_widgets as widgets;
pub use syna_world as world;

/// Common application types. [`Button`] is a widget and [`PointerButton`]
/// identifies a physical button. [`InputEvent`] carries window input.
pub mod prelude {
    pub use crate::a11y::{AccessibilityPreferences, ScreenReader};
    pub use crate::absolute::{Absolute, AbsolutePlacement};
    pub use crate::commands::{Command, Responder};
    pub use crate::components::{Registration, Services};
    pub use crate::core::{Algorithm, Attached};
    pub use crate::core::{
        Background, Component, Direction, Entity, Label, Layout, LayoutStyle, PaintStyle, Signal,
        TextStyle, WindowSize, World,
    };
    pub use crate::extract::Transitions;
    pub use crate::flex::{Axis, Flex, FlexItem, Justify};
    pub use crate::grid::{Grid, GridPlacement, Track};
    pub use crate::input::{
        Button as PointerButton, Event as InputEvent, Input, Key, Modifiers, PointerChange,
    };
    pub use crate::layout::{Align, Constraints, Insets, LayoutAlgorithm, Placement, Rect, Size};
    pub use crate::scene::Animate;
    pub use crate::stack::{Stack, StackPlacement};
    pub use crate::theme::{Colors, Theme};
    pub use crate::tr;
    pub use crate::widgets::list::{KeyedList, ListAction, ListAnchor, ListSemantics};
    pub use crate::widgets::{
        Action, Button, ButtonStyle, Column, Container, LabelHandle, Localization, Palette, Role,
        Semantics, Ui,
    };
}

pub use prelude::*;
