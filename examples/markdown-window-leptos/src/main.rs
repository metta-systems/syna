extern crate alloc;

mod frontend;
#[path = "../../common/keys.rs"]
mod keys;
#[path = "../../markdown-common/declarative/mod.rs"]
mod reader;
#[cfg(feature = "desktop")]
#[path = "../../markdown-common/checks/replay.rs"]
mod replay;

use {markdown_common::SAMPLE, reader::Reader};

#[path = "../../markdown-common/checks/cli.rs"]
mod cli;

include!("../../markdown-common/declarative/entry.rs");
