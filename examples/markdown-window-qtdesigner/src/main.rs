extern crate alloc;

#[cfg(feature = "runtime")]
mod frontend;
#[path = "../../common/keys.rs"]
mod keys;

#[cfg(feature = "runtime")]
use syna::qtdesigner;
#[cfg(feature = "runtime")]
use syna_declarative::syntax;

#[path = "../../markdown-common/declarative/mod.rs"]
mod reader;
#[cfg(feature = "desktop")]
#[path = "../../markdown-common/checks/replay.rs"]
mod replay;

use {markdown_common::SAMPLE, reader::Reader};

#[path = "../../markdown-common/checks/cli.rs"]
mod cli;

include!("../../markdown-common/declarative/entry.rs");
