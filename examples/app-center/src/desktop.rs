//! One live window per desktop session. Offline replays never acquire this name.
use {
    super::*,
    argh::FromArgs,
    std::{
        path::Path,
        sync::{Arc, Mutex},
    },
    syna::messaging::Messenger,
    zbus::{blocking::Connection, fdo},
};

const NAME: &str = "org.syna.AppCenter";
const PATH: &str = "/org/syna/AppCenter";

#[derive(Default)]
struct Inbox {
    address: Option<Messenger<Reply>>,
    initial: Option<Start>,
}

struct Launcher(Arc<Mutex<Inbox>>);

fn destination(args: &[String], cwd: &Path) -> Result<Option<Start>, String> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let options = Options::from_args(&["app-center"], &args).map_err(|e| e.output)?;
    if options.mock || options.smoke || options.fail_once {
        return Err("Offline sessions require their own window".into());
    }
    let mut start = options.start()?;
    if let Some(Page::Local(path)) = &mut start.page {
        if !cwd.is_absolute() {
            return Err("Expected absolute working directory".into());
        }
        *path = cwd
            .join(&*path)
            .to_str()
            .ok_or("Invalid package path")?
            .to_owned();
    }
    Ok(args
        .iter()
        .any(|arg| !matches!(*arg, "--unified-details" | "--"))
        .then_some(start))
}

#[zbus::interface(name = "org.syna.AppCenter")]
impl Launcher {
    fn open(&self, args: Vec<String>, cwd: &str) -> fdo::Result<()> {
        let start = destination(&args, Path::new(cwd)).map_err(fdo::Error::InvalidArgs)?;
        let mut inbox = self.0.lock().unwrap();
        if let Some(address) = &inbox.address {
            address
                .send(Reply::Activate(start))
                .map_err(|_| fdo::Error::Failed("Window unavailable".into()))?;
        } else if start.is_some() {
            // A second process can start while winit creates the first surface.
            inbox.initial = start;
        }
        Ok(())
    }
}

pub struct Desktop {
    _bus: Connection,
    inbox: Arc<Mutex<Inbox>>,
}

impl Desktop {
    pub fn register() -> Result<Option<Self>, String> {
        let inbox = Arc::default();
        let bus = Connection::session().map_err(|e| e.to_string())?;
        bus.object_server()
            .at(PATH, Launcher(Arc::clone(&inbox)))
            .map_err(|e| e.to_string())?;
        match bus.request_name_with_flags(NAME, fdo::RequestNameFlags::DoNotQueue.into()) {
            Ok(_) => Ok(Some(Self { _bus: bus, inbox })),
            Err(zbus::Error::NameTaken) => {
                let args: Vec<_> = std::env::args().skip(1).collect();
                let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
                bus.call_method(
                    Some(NAME),
                    PATH,
                    Some(NAME),
                    "Open",
                    &(args, cwd.to_str().ok_or("Invalid working directory")?),
                )
                .map_err(|e| e.to_string())?;
                Ok(None)
            }
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn attach(&self, address: Messenger<Reply>) -> Option<Start> {
        let mut inbox = self.inbox.lock().unwrap();
        inbox.address = Some(address);
        inbox.initial.take()
    }
}

#[test]
fn forwarding_respects_callers_directory_and_cannot_switch_backend() {
    let cwd = Path::new("/tmp/packages");
    let parse = |arg: &str| destination(&[arg.into()], cwd);
    assert_eq!(
        parse("a b.deb").unwrap().unwrap().page,
        Some(Page::Local("/tmp/packages/a b.deb".into()))
    );
    assert_eq!(
        parse("file:///tmp/a%20b.deb").unwrap().unwrap().page,
        Some(Page::Local("/tmp/a b.deb".into()))
    );
    assert!(parse("file://remote/tmp/a.deb").is_err());
    assert!(parse("file:///etc/passwd").is_err());
    assert!(parse("--mock").is_err());
    assert!(destination(&[], cwd).unwrap().is_none());
}
