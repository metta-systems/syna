//! Optional development resources for portable windows and custom event loops.
use alloc::{
    boxed::Box,
    format,
    string::{String, ToString},
    sync::Arc,
    vec::Vec,
};
use core::{cell::RefCell, fmt::Write};
use std::path::{Path, PathBuf};
use syna_assets::{Font, Fonts, Image};
#[cfg(test)]
use syna_core::PaintStyle;
use syna_core::{Bitmap, Entity};
use syna_l10n::{Catalog, Mapping};
use syna_messaging::{Handler, Looper};
use syna_reload::{Batch, Changed, HotPatched, Outcome, Patches, Session, Snapshot};
use syna_style::Style;
use syna_widgets::{Container, Ui};

type LayoutResult = Result<(Outcome, String), String>;
type Install<A> = Box<dyn FnOnce(&mut A, &mut String) + Send>;
type Reconcile<A> = Box<dyn Fn(&mut A, bool) -> LayoutResult + Send>;
type Loader<T> = Box<dyn Fn(&Snapshot) -> Result<T, String> + Send + Sync>;
struct Prepared<A> {
    layout: Option<Reconcile<A>>,
    installs: RefCell<Vec<Install<A>>>,
}
struct Sources<A> {
    paths: Vec<PathBuf>,
    layout: Option<Loader<Reconcile<A>>>,
    loaders: Vec<Loader<Install<A>>>,
}
impl<A> Sources<A> {
    fn prepare(&self, snapshot: &Snapshot) -> Result<Prepared<A>, String> {
        if snapshot.files.len() != self.paths.len() {
            return Err("Incomplete development snapshot".into());
        }
        Ok(Prepared {
            layout: self
                .layout
                .as_ref()
                .map(|load| load(snapshot))
                .transpose()?,
            installs: RefCell::new(
                self.loaders
                    .iter()
                    .map(|load| load(snapshot))
                    .collect::<Result<_, _>>()?,
            ),
        })
    }
}
fn source(snapshot: &Snapshot, index: usize) -> Result<(&Path, &str), String> {
    let (path, bytes) = binary(snapshot, index)?;
    Ok((
        path,
        core::str::from_utf8(bytes).map_err(|error| format!("{}: {error}", path.display()))?,
    ))
}
fn binary(snapshot: &Snapshot, index: usize) -> Result<(&Path, &[u8]), String> {
    let (path, text) = &snapshot.files[index];
    Ok((
        path,
        text.as_deref()
            .map_err(|error| format!("{}: {error}", path.display()))?,
    ))
}

#[cfg(feature = "patch")]
struct Rust<A> {
    path: PathBuf,
    module: syna_patch::Module,
    save: fn(&A) -> Result<Vec<u8>, String>,
    restore: fn(&mut A, &[u8]) -> Result<(), String>,
    session: Option<syna_patch::Session>,
}
type Delivery<A> = Changed<Batch<Prepared<A>, String>>;
/// Configure before starting the watcher. Each batch has at most one fallible
/// layout commit followed by infallible resource installations.
pub struct Development<A> {
    #[cfg(feature = "patch")]
    rust: Option<Rust<A>>,
    // Only registered apps need to satisfy the worker lifetime bound.
    launch: fn(&mut Self, &mut A, Arc<dyn Fn() + Send + Sync>),
    root: Entity,
    ui: fn(&mut A) -> &mut Ui,
    sources: Arc<Sources<A>>,
    session: Session<Prepared<A>, String>,
    inbox: Option<Looper<Delivery<A>>>,
    notice: Option<Entity>,
    diagnostics: Option<fn(&mut A, Option<&str>)>,
}
impl<A: 'static> Development<A> {
    pub fn new(root: Entity, ui: fn(&mut A) -> &mut Ui) -> Self {
        Self {
            #[cfg(feature = "patch")]
            rust: None,
            launch: Self::watch,
            root,
            ui,
            sources: Arc::new(Sources {
                paths: Vec::new(),
                layout: None,
                loaders: Vec::new(),
            }),
            session: Session::default(),
            inbox: None,
            notice: None,
            diagnostics: None,
        }
    }
    /// Register the binary's independent Rust module and its restart checkpoint.
    #[cfg(feature = "patch")]
    pub fn rust(
        &mut self,
        path: impl Into<PathBuf>,
        module: syna_patch::Module,
        save: fn(&A) -> Result<Vec<u8>, String>,
        restore: fn(&mut A, &[u8]) -> Result<(), String>,
    ) {
        assert!(self.rust.is_none(), "one Rust module per window");
        self.rust = Some(Rust {
            path: path.into(),
            module,
            save,
            restore,
            session: None,
        });
    }
    fn configure(&mut self) -> &mut Sources<A> {
        Arc::get_mut(&mut self.sources).expect("register development resources before starting")
    }
    pub fn paths(&self) -> &[PathBuf] {
        &self.sources.paths
    }
    pub fn diagnostics(&mut self, report: fn(&mut A, Option<&str>)) {
        self.diagnostics = Some(report);
    }
    /// Prepare a text resource on the worker. Installation runs on the window owner.
    pub fn resource<T: Send + 'static>(
        &mut self,
        path: impl Into<PathBuf>,
        parse: impl Fn(&Path, &str) -> Result<T, String> + Send + Sync + 'static,
        install: impl Fn(&mut A, &T) + Send + Sync + 'static,
    ) {
        let sources = self.configure();
        let index = sources.paths.len();
        sources.paths.push(path.into());
        let install = Arc::new(install);
        sources.loaders.push(Box::new(move |snapshot| {
            let (path, text) = source(snapshot, index)?;
            let value = parse(path, text)?;
            let install = install.clone();
            Ok(Box::new(move |app, _| install(app, &value)))
        }));
    }
    /// Bind one PNG override to all current and future users of the image.
    pub fn image(&mut self, path: impl Into<PathBuf>, image: Image) {
        let ui = self.ui;
        let sources = self.configure();
        let index = sources.paths.len();
        sources.paths.push(path.into());
        sources.loaders.push(Box::new(move |snapshot| {
            let (path, bytes) = binary(snapshot, index)?;
            let bitmap =
                decode_png(bytes).map_err(|error| format!("{}: {error}", path.display()))?;
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            Ok(Box::new(move |app, details| {
                let revision = image
                    .replace(&mut ui(app).world, bitmap)
                    .expect("validated PNG");
                let _ = write!(details, ", {name} r{revision}");
            }))
        }));
    }
    /// Validate every watched face together with the embedded fallback faces.
    pub fn fonts<const N: usize>(
        &mut self,
        stack: &Fonts,
        files: [(Font, PathBuf); N],
        budget: usize,
        scale: f32,
    ) {
        let ui = self.ui;
        let stack = stack.clone();
        let sources = self.configure();
        let start = sources.paths.len();
        sources
            .paths
            .extend(files.iter().map(|(_, path)| path.clone()));
        let files = Arc::new(files);
        sources.loaders.push(Box::new(move |snapshot| {
            let replacements = files
                .iter()
                .enumerate()
                .map(|(index, (font, _))| {
                    let (_, bytes) = binary(snapshot, start + index)?;
                    Ok((*font, Arc::from(bytes)))
                })
                .collect::<Result<Vec<_>, String>>()?;
            let prepared = stack
                .prepare(replacements, budget)
                .map_err(|error| format!("{files:?}: {error}"))?;
            let files = files.clone();
            Ok(Box::new(move |app, details| {
                let ui = ui(app);
                ui.assets.fonts.install(&mut ui.layout, prepared, scale);
                for (font, path) in files.iter() {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let _ = write!(details, ", {name} r{}", ui.assets.fonts.revision(*font));
                }
            }))
        }));
    }
    pub fn styles(&mut self, path: impl Into<PathBuf>) {
        self.styles_with(path, |_| {});
    }
    /// Refresh custom ECS paint properties after installing the style sheet.
    pub fn styles_with(&mut self, path: impl Into<PathBuf>, refresh: fn(&mut A)) {
        let (ui, root) = (self.ui, self.root);
        self.resource(
            path,
            |path, text| {
                let file = path.display().to_string();
                if file.ends_with(".scss") {
                    syna_style_css::scss(&file, text)
                } else {
                    syna_style_css::css(&file, text)
                }
            },
            move |app, sheet| {
                ui(app)
                    .world
                    .set(root, Style::SHEET, sheet.clone())
                    .expect("validated stylesheet");
                refresh(app)
            },
        );
    }
    pub fn catalogs<const N: usize>(
        &mut self,
        files: [(&'static str, PathBuf); N],
        keys: &'static [Mapping<'static>],
        install: fn(&mut A, [Option<Arc<Catalog>>; N]),
    ) {
        let sources = self.configure();
        let start = sources.paths.len();
        sources
            .paths
            .extend(files.iter().map(|(_, file)| file.clone()));
        sources.loaders.push(Box::new(move |snapshot| {
            let mut catalogs = core::array::from_fn(|_| None);
            for (index, (locale, _)) in files.iter().enumerate() {
                let (path, text) = source(snapshot, start + index)?;
                let catalog = Catalog::new(locale, text, keys)
                    .map_err(|error| format!("{}: {error}", path.display()))?;
                catalogs[index] = Some(Arc::new(catalog));
            }
            Ok(Box::new(move |app, _| install(app, catalogs)))
        }));
    }
    /// The adapter must leave live state untouched on rejection or protection.
    pub fn layout<T: Send + 'static>(
        &mut self,
        path: impl Into<PathBuf>,
        parse: fn(&Path, &str) -> Result<T, String>,
        apply: fn(&mut A, &T, bool) -> LayoutResult,
    ) {
        let sources = self.configure();
        assert!(sources.layout.is_none(), "one layout adapter per session");
        let index = sources.paths.len();
        sources.paths.push(path.into());
        sources.layout = Some(Box::new(move |snapshot| {
            let (path, text) = source(snapshot, index)?;
            let document = parse(path, text)?;
            Ok(Box::new(move |app, accept| apply(app, &document, accept)))
        }));
    }
    fn watch(&mut self, app: &mut A, wake: Arc<dyn Fn() + Send + Sync>) {
        #[cfg(feature = "patch")]
        if let Some(rust) = &mut self.rust
            && std::env::var_os("SYNA_DEV_DIR").is_some()
        {
            match syna_patch::Session::start(rust.module, &rust.path, wake.clone()) {
                Ok(session) => rust.session = Some(session),
                Err(error) => self.rust_status(app, Err(error)),
            }
        }
        let inbox = Looper::new(1, move || wake());
        let sources = self.sources.clone();
        match self
            .session
            .watch(sources.paths.clone(), inbox.messenger(), move |snapshot| {
                sources.prepare(snapshot)
            }) {
            Ok(()) => self.inbox = Some(inbox),
            Err(error) => self.publish(
                app,
                HotPatched {
                    revision: 0,
                    files: self.sources.paths.clone(),
                    outcome: Outcome::Rejected,
                    details: error,
                },
            ),
        }
    }
}
impl<A> Development<A> {
    pub fn enabled() -> bool {
        std::env::var_os("SYNA_DEV").as_deref() == Some(std::ffi::OsStr::new("1"))
    }
    pub(crate) fn start(&mut self, app: &mut A, wake: Arc<dyn Fn() + Send + Sync>) {
        (self.launch)(self, app, wake)
    }
    #[cfg(feature = "patch")]
    pub(crate) fn scope(&self) -> Option<syna_patch::Scope> {
        Some(self.rust.as_ref()?.session.as_ref()?.enter())
    }
    #[cfg(feature = "patch")]
    fn rust_status(&mut self, app: &mut A, result: Result<bool, String>) {
        let (outcome, details) = match result {
            Ok(false) => return,
            Ok(true) => (Outcome::Applied, "Rust rebuilt, checkpoint restored".into()),
            Err(error) => (Outcome::Rejected, error),
        };
        self.publish(
            app,
            HotPatched {
                revision: 0,
                files: Vec::new(),
                outcome,
                details,
            },
        );
    }
    #[cfg(feature = "patch")]
    pub(crate) fn restored_viewport(&mut self, app: &mut A) {
        if let Some(rust) = &mut self.rust
            && let Some(session) = &mut rust.session
        {
            let result = session.restore(|bytes| (rust.restore)(app, bytes));
            self.rust_status(app, result);
        }
    }
    #[cfg(feature = "patch")]
    pub(crate) fn presented(&mut self) {
        if let Some(rust) = &mut self.rust
            && let Some(session) = &mut rust.session
        {
            session.presented();
        }
    }
    #[cfg(feature = "patch")]
    pub(crate) fn patch(&mut self, app: &mut A) -> Option<bool> {
        let rust = self.rust.as_mut()?;
        let update = rust.session.as_mut()?.dispatch(|| (rust.save)(app))?;
        self.publish(app, update.event);
        Some(update.restart)
    }
    pub fn pending(&self) -> bool {
        #[cfg(feature = "patch")]
        if self
            .rust
            .as_ref()
            .and_then(|rust| rust.session.as_ref())
            .is_some_and(syna_patch::Session::pending)
        {
            return true;
        }
        self.inbox.as_ref().is_some_and(Looper::pending)
    }
    pub fn dispatch(&mut self, app: &mut A) -> bool {
        let mut next = Next(None);
        if let Some(inbox) = &mut self.inbox {
            inbox.dispatch(1, &mut next, &mut ());
        }
        next.0.is_some_and(|batch| self.process(app, Some(batch)))
    }
    /// Deterministic owner-thread path for tests and hosts that provide their own files.
    pub fn apply_snapshot(&mut self, app: &mut A, snapshot: Snapshot) -> bool {
        let result = self.sources.prepare(&snapshot);
        self.process(
            app,
            Some(Batch {
                revision: snapshot.revision,
                files: snapshot.changed,
                result,
            }),
        )
    }
    pub fn accept(&mut self, app: &mut A) -> bool {
        if self.inbox.as_ref().is_some_and(Looper::pending) {
            return self.dispatch(app);
        }
        self.process(app, None)
    }
    pub fn protected(&self) -> bool {
        self.session.pending()
    }
    fn process(&mut self, app: &mut A, batch: Option<Batch<Prepared<A>, String>>) -> bool {
        let Some((event, _)) = self.session.apply(batch, |ready, accept| {
            let mut result = match &ready.layout {
                Some(reconcile) => reconcile(app, accept)?,
                None => (
                    Outcome::Applied,
                    format!("{} resource groups updated", ready.installs.borrow().len()),
                ),
            };
            if result.0 == Outcome::Applied {
                for install in ready.installs.take() {
                    install(app, &mut result.1);
                }
            }
            Ok(result)
        }) else {
            return false;
        };
        self.publish(app, event);
        true
    }
    fn publish(&mut self, app: &mut A, event: HotPatched) {
        let message = (event.outcome != Outcome::Applied).then_some(event.details.as_str());
        if let Some(report) = self.diagnostics {
            report(app, message);
        } else {
            let ui = (self.ui)(app);
            if let Some(old) = self.notice.take() {
                ui.world.despawn(old);
            }
            if let Some(text) = message {
                self.notice = Some(Container(self.root).label(ui, text.to_string()).0);
            }
        }
        std::eprintln!(
            "Reload #{} {:?}: {}",
            event.revision,
            event.outcome,
            event.details
        );
        Patches::publish(&mut (self.ui)(app).world, self.root, event);
    }
}
struct Next<T>(Option<T>);
impl<T> Handler<Changed<T>, ()> for Next<T> {
    fn handle(&mut self, change: Changed<T>, _: &mut ()) {
        self.0 = change.take();
    }
}

#[cfg(test)]
#[test]
fn worker_wakes_the_owner_and_leaves_installation_to_dispatch() {
    use std::{fs, sync::mpsc, time::Duration};
    let mut ui = Ui::default();
    let root = ui.world.spawn();
    let path = std::env::temp_dir().join(format!("syna-host-{}.txt", std::process::id()));
    fs::write(&path, "1").unwrap();
    let mut app = (ui, 0u32);
    let mut development = Development::new(root, |app: &mut (Ui, u32)| &mut app.0);
    let owner = std::thread::current().id();
    development.resource(
        &path,
        move |_, text| {
            assert_ne!(std::thread::current().id(), owner);
            text.parse::<u32>().map_err(|error| error.to_string())
        },
        move |app, value| {
            assert_eq!(std::thread::current().id(), owner);
            app.1 = *value;
        },
    );
    let (wake, ready) = mpsc::channel();
    development.start(
        &mut app,
        Arc::new(move || {
            let _ = wake.send(());
        }),
    );
    for value in 1..=2 {
        if value == 2 {
            fs::write(&path, "2").unwrap();
        }
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(app.1, value - 1);
        assert!(development.pending());
        assert!(development.dispatch(&mut app));
        assert_eq!(app.1, value);
        assert_eq!(
            app.0
                .world
                .resolve(root, Patches::LATEST)
                .unwrap()
                .value
                .outcome,
            Outcome::Applied
        );
    }
    drop(development);
    fs::remove_file(path).unwrap();
}

fn decode_png(bytes: &[u8]) -> Result<Bitmap, String> {
    use png::{ColorType, Transformations};
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
    if reader.info().animation_control.is_some() {
        return Err("animated PNGs are unsupported".into());
    }
    let (width, height) = reader.info().size();
    let width = u16::try_from(width).map_err(|_| "PNG too wide")?;
    let height = u16::try_from(height).map_err(|_| "PNG too tall")?;
    let count = usize::from(width) * usize::from(height);
    if count > 16 * 1024 * 1024 {
        return Err("PNG exceeds 16 megapixels".into());
    }
    let mut data = alloc::vec![0; reader.output_buffer_size().ok_or("PNG too large")?];
    let frame = reader
        .next_frame(&mut data)
        .map_err(|error| error.to_string())?;
    reader.finish().map_err(|error| error.to_string())?;
    let pixels = if frame.color_type == ColorType::Rgba {
        data
    } else {
        let mut pixels = Vec::with_capacity(count * 4);
        for pixel in data.chunks_exact(frame.color_type.samples()) {
            pixels.extend_from_slice(&match *pixel {
                [gray] => [gray, gray, gray, 255],
                [gray, alpha] => [gray, gray, gray, alpha],
                [red, green, blue] => [red, green, blue, 255],
                _ => return Err("unsupported PNG".into()),
            });
        }
        pixels
    };
    Ok(Bitmap {
        width,
        height,
        pixels: pixels.into(),
    })
}

#[test]
fn binary_watcher_replaces_pixels_and_recovers_without_publishing_bad_data() {
    use std::{fs, sync::mpsc, time::Duration};
    let mut ui = Ui::default();
    let root = ui.world.spawn();
    let image = ui.assets.image(
        &mut ui.world,
        "sample",
        Bitmap {
            width: 1,
            height: 1,
            pixels: [0, 0, 0, 255].into(),
        },
    );
    image.bind(&mut ui.world, root).unwrap();
    let directory = std::env::temp_dir().join(format!("syna-png-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let path = directory.join("test.png");
    let png = |red: u8| {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&[red, 20, 30])
            .unwrap();
        bytes
    };
    fs::write(&path, png(110)).unwrap();
    let (wake, ready) = mpsc::channel();
    let mut dev = Development::new(root, |ui: &mut Ui| ui);
    dev.image(path.clone(), image);
    dev.start(
        &mut ui,
        Arc::new(move || {
            let _ = wake.send(());
        }),
    );
    for (change, revision, red, expected) in [
        (None, 2, 110, Outcome::Applied),
        (Some(alloc::vec![0xff, 0]), 2, 110, Outcome::Rejected),
        (Some(png(200)), 3, 200, Outcome::Applied),
    ] {
        if let Some(data) = change {
            let temporary = directory.join("replacement");
            fs::write(&temporary, data).unwrap();
            fs::rename(temporary, &path).unwrap();
        }
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(dev.dispatch(&mut ui));
        ui.world.commit().unwrap();
        let event = ui.world.resolve(root, Patches::LATEST).unwrap().value;
        assert_eq!(event.outcome, expected);
        assert!(event.details.contains("test.png"));
        assert_eq!(image.revision(&ui.world), revision);
        let bitmap = ui.world.resolve(root, PaintStyle::BITMAP).unwrap().value;
        assert_eq!(&*bitmap.pixels, &[red, 20, 30, 255]);
    }
    drop(dev);
    fs::remove_file(path).unwrap();
    fs::remove_dir(directory).unwrap();
}
