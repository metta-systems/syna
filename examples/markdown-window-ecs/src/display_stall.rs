//! Native version of the Markdown producer-stall replay.
#[cfg(target_os = "macos")]
extern crate alloc;

#[cfg(target_os = "macos")]
#[path = "../../common/keys.rs"]
mod keys;
#[cfg(target_os = "macos")]
#[allow(dead_code)]
#[cfg_attr(feature = "live-inspector", allow(unused_imports))]
mod reader;

#[cfg(target_os = "macos")]
use markdown_common::SAMPLE;

#[cfg(target_os = "macos")]
#[path = "../../markdown-common/checks/stall.rs"]
mod stall;

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("This probe uses Metal drawable timestamps on macOS");
}

#[cfg(target_os = "macos")]
fn main() -> Result<(), &'static str> {
    metal::run(stall::run, interaction::run)
}

#[cfg(target_os = "macos")]
#[path = "../../common/metal_pacing.rs"]
mod metal;

#[cfg(target_os = "macos")]
#[path = "../../markdown-common/checks/interaction.rs"]
mod interaction;
