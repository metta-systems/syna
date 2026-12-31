//! Opt-in, application-scoped MCP control. Only the UI owner executes requests.
mod live;
#[cfg(windows)]
mod security;
#[cfg(windows)]
mod windows_local;
pub use live::Live;
mod tools;
mod transport;

pub use transport::{Endpoint, Server};
use {
    base64::{Engine, engine::general_purpose::STANDARD},
    rmcp::model::{CallToolResult, ContentBlock},
    serde_json::{Value, json},
    syna_a11y::{Action, NodeId, Window},
    syna_core::Size,
    syna_host_headless::{HeadlessApp, Runner, Step, Target},
    tokio::sync::oneshot,
};

enum Command {
    Tree(usize),
    Screenshot,
    Action(NodeId, Action),
    Tap([f32; 2]),
    Key(String),
    Text(String),
    Scroll(f32),
}

/// UI-thread adapter. Coordinates and PNG dimensions use logical pixels.
trait Surface {
    fn size(&self) -> Size;
    fn semantics(&self) -> &Window;
    fn screenshot(&mut self) -> Result<RenderJob, String>;
    fn input(&mut self, step: Step) -> Result<(), String>;
}

type RenderJob = Box<dyn FnOnce() -> Result<Vec<u8>, String> + Send>;

enum Reply {
    Ready(CallToolResult),
    Render(RenderJob),
}

impl Reply {
    async fn finish(self) -> CallToolResult {
        match self {
            Self::Ready(result) => result,
            Self::Render(job) => tokio::task::spawn_blocking(move || match job() {
                Ok(bytes) => CallToolResult::success(vec![ContentBlock::image(
                    STANDARD.encode(bytes),
                    "image/png",
                )]),
                Err(message) => error(message),
            })
            .await
            .unwrap_or_else(|_| error("screenshot worker failed".into())),
        }
    }
}

/// A single UI-thread request from a connected client.
pub struct Request {
    command: Command,
    reply: oneshot::Sender<Reply>,
}

impl Request {
    fn handle(self, surface: &mut impl Surface) {
        if self.reply.is_closed() {
            return;
        }
        let result =
            execute(self.command, surface).unwrap_or_else(|message| Reply::Ready(error(message)));
        let _ = self.reply.send(result);
    }

    pub fn reject(self, message: &str) {
        let _ = self.reply.send(Reply::Ready(error(message.to_owned())));
    }
}

fn error(message: String) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(message)])
}

fn tree(window: &Window, size: Size, offset: usize) -> Value {
    const PAGE: usize = 80;
    let mut nodes = window.expanded_nodes().skip(offset);
    let page = nodes
        .by_ref()
        .take(PAGE)
        .map(|(id, node)| {
            let mut item = json!({
                "id": id.0.to_string(),
                "role": format!("{:?}", node.role),
                "label": node.label,
                "value": node.value,
                "tooltip": node.tooltip,
                "disabled": node.disabled,
                "checked": node.checked,
                "selected": node.selected,
                "pressed": node.pressed,
                "read_only": node.read_only,
                "level": node.level,
                "position": node.position,
                "total": node.total,
                "scroll": node.scroll,
                "row": node.row_index,
                "column": node.column_index,
                "rows": node.row_count,
                "columns": node.column_count,
                "bounds": node.bounds.map(|rect| [rect.x, rect.y, rect.size.width, rect.size.height]),
                "actions": node.actions.iter().filter_map(tools::action_name).collect::<Vec<_>>(),
                "children": node.children.iter().map(|child| child.0.to_string()).collect::<Vec<_>>(),
                "selection": node.selection.map(|selection| {
                    [selection.anchor, selection.focus].map(|point| {
                        json!({"node": point.node.0.to_string(), "character": point.character_index})
                    })
                }),
            });
            item.as_object_mut().unwrap().retain(|_, value| {
                !value.is_null() && value.as_array().is_none_or(|array| !array.is_empty())
            });
            item
        })
        .collect::<Vec<_>>();
    json!({
        "root": syna_a11y::ROOT.0.to_string(),
        "focus": window.focus().0.to_string(),
        "viewport": [size.width, size.height],
        "nodes": page,
        "next_offset": nodes.next().map(|_| offset + PAGE),
    })
}

fn execute(command: Command, surface: &mut impl Surface) -> Result<Reply, String> {
    let size = surface.size();
    let step = match command {
        Command::Tree(offset) => {
            let page = tree(surface.semantics(), size, offset);
            return Ok(Reply::Ready(CallToolResult::success(vec![
                ContentBlock::text(page.to_string()),
            ])));
        }
        Command::Screenshot => return Ok(Reply::Render(surface.screenshot()?)),
        Command::Action(id, action) => Step::Action(Target::Id(id), action),
        Command::Tap([x, y])
            if (0.0..size.width).contains(&x) && (0.0..size.height).contains(&y) =>
        {
            Step::Tap([x, y])
        }
        Command::Tap(_) => return Err("tap outside viewport".into()),
        Command::Key(key) => Step::Key(key),
        Command::Text(text) if text.len() <= 65536 => Step::Text(text),
        Command::Text(_) => return Err("text exceeds 65536 bytes".into()),
        Command::Scroll(dy) if dy.is_finite() && dy.abs() <= 100000. => Step::Scroll(dy.into()),
        Command::Scroll(_) => return Err("invalid scroll distance".into()),
    };
    surface.input(step)?;
    Ok(Reply::Ready(CallToolResult::success(vec![
        ContentBlock::text("Input dispatched"),
    ])))
}

/// Serve one persistent application with an in-memory clipboard and no native window.
pub fn headless(app: impl syna_host::Application, size: Size) -> Result<(), String> {
    let mut runner = Runner::new(syna_host_headless::Hosted::new(app));
    runner.step(&Step::Viewport { size, scale: 1. })?;
    let (sender, receiver) = std::sync::mpsc::sync_channel(8);
    let _server = Server::start(Endpoint::Stdio, move |request| {
        let _ = sender.send(request);
    })?;
    while let Ok(Some(request)) = receiver.recv() {
        request.handle(&mut runner);
    }
    Ok(())
}

impl<A: HeadlessApp> Surface for Runner<A> {
    fn size(&self) -> Size {
        self.viewport()
    }

    fn semantics(&self) -> &Window {
        self.window()
    }

    fn screenshot(&mut self) -> Result<RenderJob, String> {
        let image = self.image()?;
        Ok(Box::new(move || {
            image.into_png().map_err(|error| error.to_string())
        }))
    }

    fn input(&mut self, step: Step) -> Result<(), String> {
        self.step(&step)?;
        self.step(&Step::Advance(core::time::Duration::from_millis(16)))
    }
}
