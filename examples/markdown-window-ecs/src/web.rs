#![cfg(target_arch = "wasm32")]

extern crate alloc;

#[path = "../../common/keys.rs"]
mod keys;
mod reader;

use {
    syna_host_web::{HtmlCanvasElement, Mount},
    wasm_bindgen::prelude::*,
};

#[wasm_bindgen]
pub fn mount(
    canvas: HtmlCanvasElement,
    source: String,
    reduced_motion: bool,
) -> Result<Mount, JsValue> {
    let mut app = reader::Reader::with_gender(source, markdown_common::EDITOR_GENDER);
    app.reduced = reduced_motion;
    syna_host_web::mount(canvas, app)
}
