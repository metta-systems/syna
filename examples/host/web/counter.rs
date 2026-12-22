#![cfg(target_arch = "wasm32")]

mod editor;
use {
    host_demo::{Counter, Message},
    serde::{Deserialize, Serialize},
    syna_host_web::{HtmlCanvasElement, Mount, Sender},
    wasm_bindgen::prelude::*,
};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
enum Command {
    Increment { amount: u32 },
}

impl From<Command> for Message {
    fn from(Command::Increment { amount }: Command) -> Self {
        Message::Increment(amount)
    }
}

#[derive(Serialize)]
struct Changed {
    count: u64,
}

#[wasm_bindgen]
pub fn mount(canvas: HtmlCanvasElement) -> Result<Mount, JsValue> {
    syna_host_web::mount_with_messages::<_, Command, _>(canvas, |page: Sender<Changed>| {
        Counter::new(false).on_change(move |count| page.emit(Changed { count }).unwrap())
    })
}

#[wasm_bindgen]
pub fn mount_editor(canvas: HtmlCanvasElement) -> Result<Mount, JsValue> {
    syna_host_web::mount(canvas, editor::Notes::new())
}
