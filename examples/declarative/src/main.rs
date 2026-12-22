//! Exercise the same mounted UI with runtime parsing or generated Rust.
#[path = "../../common/avatar.rs"]
mod avatar;
mod composition;

use {
    avatar::Avatar,
    core::time::Duration,
    std::sync::Arc,
    syna::{animation::Frame, prelude::*, text::Text},
    syna_declarative::{
        ComponentContract, Descriptor, Input as Binding, Instance, Properties, Registry, Value,
        syntax::Document,
    },
};

#[cfg(not(any(feature = "generated", feature = "runtime")))]
compile_error!("choose runtime, generated or both");

#[cfg(feature = "generated")]
fn generated() -> Document {
    include!(concat!(env!("OUT_DIR"), "/toolbar.rs"))
}

/// Mount a declarative UI.
#[derive(argh::FromArgs)]
struct Options {
    /// use the generated composition example
    #[argh(switch)]
    composition: bool,
    /// runtime .syna file
    #[argh(positional)]
    path: Option<String>,
}

fn description(options: Options) -> Result<Document, Box<dyn core::error::Error>> {
    if options.composition && options.path.is_some() {
        return Err("choose --composition or a file".into());
    }
    if options.composition && !cfg!(feature = "generated") {
        return Err("--composition requires generated".into());
    }
    if options.path.is_some() && !cfg!(feature = "runtime") {
        return Err("file loading requires runtime".into());
    }
    #[cfg(feature = "generated")]
    if options.composition {
        return Ok(include!(concat!(env!("OUT_DIR"), "/composition.rs")));
    }
    #[cfg(feature = "runtime")]
    if let Some(path) = options.path {
        return Ok(syna_declarative::syntax::parse(
            &path,
            &std::fs::read_to_string(&path)?,
        )?);
    }
    #[cfg(feature = "generated")]
    return Ok(generated());
    #[cfg(not(feature = "generated"))]
    {
        let source =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/ui/toolbar.syna"))?;
        Ok(syna_declarative::syntax::parse("ui/toolbar.syna", &source)?)
    }
}

fn setup() -> (Ui, Container, Signal<String>, Signal<bool>) {
    let mut ui = Ui::default();
    ui.layout.set_text(
        Text::new([Arc::<[u8]>::from(dejavu::sans::regular())], 1024 * 1024).unwrap(),
        1.,
    );
    let parent = ui.container(Flex::default());
    let title = ui.world.signal(String::from("Field notes"));
    let dirty = ui.world.signal(false);
    (ui, parent, title, dirty)
}

fn registry(title: Signal<String>, dirty: Signal<bool>) -> Registry<Command<()>> {
    let mut registry = Registry::default();
    registry.input("document.title", Binding::Text(title));
    registry.input("document.dirty", Binding::Bool(dirty));
    registry.command("save", Command::Save);
    registry.component::<Avatar>();
    registry
}

impl ComponentContract for Avatar {
    fn describe() -> Descriptor {
        Descriptor::new("avatar").input::<String>("name")
    }
}

impl syna_declarative::Component for Avatar {
    fn mount(ui: &mut Ui, parent: Container, properties: &Properties) -> Self {
        let name = avatar_name(ui, properties);
        Avatar::mount(
            ui,
            parent,
            &name,
            0xffb392ff,
            Duration::ZERO,
            Duration::from_millis(480),
        )
    }
}

#[cfg(feature = "generated")]
include!(concat!(env!("OUT_DIR"), "/toolbar_exports.rs"));

fn bounds() -> Rect {
    Rect {
        size: Size {
            width: 320.,
            height: 240.,
        },
        ..Default::default()
    }
}

fn main() -> Result<(), Box<dyn core::error::Error>> {
    let document = description(argh::from_env())?;
    let (mut ui, parent, title, dirty) = setup();
    #[cfg(feature = "scss")]
    {
        let sheet = syna::css::scss("toolbar.scss", include_str!("../ui/toolbar.scss"))?;
        ui.world
            .set_theme(syna::style::Style::SHEET, Some(sheet))
            .expect("validated SCSS");
    }
    let mut registry = registry(title, dirty);
    registry.input("document.preview", Binding::Bool(ui.world.signal(true)));
    let model = composition::install(&mut registry, bounds().size.width);
    let mut screen =
        std::sync::Arc::new(registry).mount_with(&mut ui, parent, &document, &model)?;
    for changed in [false, true] {
        ui.world.set_signal(dirty, changed).unwrap();
        let frame = Frame::new(Duration::ZERO, true);
        screen.update_frame(&mut ui, bounds(), frame)?;
        let mut window = syna::a11y::Window::default();
        ui.accessibility(&mut window, "Toolbar", screen.providers(&ui));
        #[cfg(feature = "generated")]
        let save = screen.save_button();
        #[cfg(not(feature = "generated"))]
        let save = screen.export::<Button>("save");
        if let Ok(handle) = save {
            let button = handle.entity;
            let state = ui.semantics(button).unwrap();
            println!("{} enabled = {}", state.name, state.enabled);
        }
    }
    screen.unmount(&mut ui);
    Ok(())
}

#[cfg(test)]
mod tests;

fn avatar_name(ui: &Ui, properties: &Properties) -> String {
    match &properties["name"] {
        Value::Text(name) => name.clone(),
        Value::Binding(Binding::Text(signal)) => {
            ui.world.signal_value(*signal).cloned().unwrap_or_default()
        }
        _ => unreachable!("validated avatar name"),
    }
}

impl Instance for Avatar {
    fn root(&self) -> Entity {
        self.root
    }

    fn update(&mut self, ui: &mut Ui, properties: &Properties, frame: &mut Frame) {
        let name = avatar_name(ui, properties);
        self.set_name(ui, &name, frame.now);
        let style = syna::style::Style::resolve(&ui.world, self.root, "avatar", Default::default());
        let tokens = Colors::resolve(&ui.world, self.root);
        self.set_colors(
            ui,
            style
                .background
                .map_or(0xffb392ff, |color| color.resolve(&tokens)),
            style
                .color
                .map_or(0x142232ff, |color| color.resolve(&tokens)),
        );
        Avatar::update(*self, ui, frame);
    }
}
