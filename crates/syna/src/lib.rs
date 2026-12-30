//! Build retained interfaces with a single Syna dependency.
//!
//! Applications should prefer this crate alone when its re-exports suffice.
//! Reusable `syna-*` libraries depend directly on the subcrates they use.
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

#[cfg(feature = "accesskit")]
pub use syna_a11y_accesskit as accesskit;
#[cfg(feature = "headless")]
pub use syna_host_headless as headless;
#[cfg(feature = "inspect")]
pub use syna_inspect as inspect;
#[cfg(feature = "patch")]
pub use syna_patch::{self as patch, patchable};
#[cfg(feature = "render")]
pub use syna_render as render;
#[cfg(feature = "css")]
pub use syna_style_css as css;
#[cfg(feature = "gtkbuilder")]
pub use syna_ui_gtkbuilder as gtkbuilder;
#[cfg(feature = "qml")]
pub use syna_ui_qml as qml;
#[cfg(feature = "qtdesigner")]
pub use syna_ui_qtdesigner as qtdesigner;
#[cfg(feature = "slint")]
pub use syna_ui_slint as slint;
#[cfg(feature = "wgpu")]
pub use syna_wgpu as wgpu;
pub use {
    syna_a11y as a11y, syna_animation as animation, syna_assets as assets,
    syna_commands as commands, syna_components as components, syna_contracts as contracts,
    syna_core as core, syna_edit as edit, syna_extract as extract, syna_host as host,
    syna_input as input,
    syna_l10n::{self as l10n, tr},
    syna_layout as layout, syna_layout_absolute as absolute, syna_layout_fit as fit,
    syna_layout_flex as flex, syna_layout_grid as grid, syna_layout_intrinsic as intrinsic,
    syna_layout_overflow as overflow, syna_layout_sizing as sizing, syna_layout_stack as stack,
    syna_layout_viewport as viewport, syna_layout_wrap as wrap, syna_messaging as messaging,
    syna_paint as paint, syna_reactive as reactive, syna_scene as scene, syna_style as style,
    syna_text as text, syna_theme as theme, syna_widgets as widgets, syna_world as world,
};

/// Common application types. [`Button`] is a widget and [`PointerButton`]
/// identifies a physical button. [`InputEvent`] carries window input.
pub mod prelude {
    pub use crate::{
        a11y::{AccessibilityPreferences, ScreenReader},
        absolute::{Absolute, AbsolutePlacement},
        commands::{Command, Responder},
        components::{Registration, Services},
        core::{
            Algorithm, Attached, Background, Component, Direction, Entity, ImageSource, Label,
            Layout, LayoutStyle, PaintStyle, Signal, TextStyle, Tooltip, WindowSize, World,
        },
        extract::Transitions,
        fit::{BoxFit, FittedBox},
        flex::{Axis, Flex, FlexItem, Justify},
        grid::{Grid, GridPlacement, Track},
        input::{
            Button as PointerButton, Event as InputEvent, Input, Key, Modifiers, PenData, PenTool,
            PointerChange, PointerKind,
        },
        intrinsic::{IntrinsicHeight, IntrinsicWidth},
        layout::{
            Align, Arrangement, ChildQuery, Constraints, Insets, IntrinsicQuery, LayoutAlgorithm,
            Placement, Rect, Size,
        },
        scene::Animate,
        sizing::{AspectRatio, FractionallySizedBox},
        stack::{Stack, StackPlacement},
        theme::{Colors, Theme},
        tr,
        widgets::{
            Action, Button, ButtonStyle, Column, Container, Flow, LabelHandle, Localization,
            Palette, Role, Semantics, Ui,
            list::{KeyedList, ListAction, ListAnchor, ListSemantics},
        },
    };
}

pub use prelude::*;

#[cfg(feature = "dioxus")]
pub use syna_ui_dioxus::rsx;
#[cfg(feature = "leptos")]
pub use syna_ui_leptos::view;
