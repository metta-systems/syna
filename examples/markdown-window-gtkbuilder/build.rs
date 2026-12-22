#[cfg(feature = "generated")]
#[path = "src/frontend.rs"]
mod frontend;

#[cfg(feature = "generated")]
use {syna_syntax as syntax, syna_ui_gtkbuilder as gtkbuilder};

include!("../markdown-common/declarative/generate.rs");
