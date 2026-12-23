#![cfg(target_os = "ios")]

extern crate alloc;

#[path = "../../common/keys.rs"]
mod keys;
mod reader;

syna_host_ios::export!(reader::Reader::with_gender(
    markdown_common::SAMPLE.to_owned(),
    markdown_common::EDITOR_GENDER,
));
