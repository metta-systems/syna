use {
    core::time::Duration,
    syna_flutters::EventContext,
    syna_providers::{AsyncValue, ProviderRef, provider},
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Package {
    Snap(String),
    Deb(String),
}

impl std::fmt::Display for Package {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Snap(name) => write!(out, "snap-{name}"),
            Self::Deb(name) => write!(out, "deb-{name}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: Package,
    pub name: String,
    pub summary: String,
    pub publisher: String,
    pub version: String,
    pub channel: String,
    pub image: Option<syna::core::Bitmap>,
    pub icon_url: Option<String>,
    pub validation: Option<String>,
    pub icon: &'static str,
    pub category: Section,
    pub size: u32,
    pub installed_bytes: Option<u64>,
    pub updated_at: Option<i64>,
    pub desktop_file: Option<String>,
    pub third_party: bool,
    pub installed: bool,
    pub system: bool,
}

impl Entry {
    pub fn size_label(&self) -> String {
        let Some(bytes) = self.installed_bytes else {
            return String::new();
        };
        let (unit, divisor) = match bytes {
            0..1000 => ("B", 1),
            1000..1_000_000 => ("kB", 1000),
            1_000_000..1_000_000_000 => ("MB", 1_000_000),
            _ => ("GB", 1_000_000_000),
        };
        format!("{} {unit}", bytes.saturating_add(divisor / 2) / divisor)
    }

    pub fn format(&self) -> &'static str {
        match self.id {
            Package::Deb(_) => "Deb",
            Package::Snap(_) => "Snap",
        }
    }
}

#[provider(keep_alive)]
pub fn live(_reference: &ProviderRef) -> bool {
    false
}

#[provider(keep_alive)]
pub fn notice(_reference: &ProviderRef) -> String {
    String::new()
}

#[provider(keep_alive)]
pub fn refresh(_reference: &ProviderRef) -> u64 {
    0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Explore,
    Featured,
    Productivity,
    Development,
    Games,
    Manage,
    Addons,
    About,
    Category(&'static str),
}

pub fn fixtures() -> Vec<Entry> {
    use Section::*;
    [
        (
            Package::Snap("firefox".into()),
            "Firefox",
            "Fast, private web browsing",
            "Mozilla",
            "webbrowser-app",
            Productivity,
            268,
            false,
            false,
        ),
        (
            Package::Snap("libreoffice".into()),
            "LibreOffice",
            "Write, calculate and present",
            "Canonical",
            "libreoffice-main",
            Productivity,
            1240,
            false,
            false,
        ),
        (
            Package::Snap("music".into()),
            "Music",
            "Organize your music collection",
            "GNOME",
            "music-app",
            Featured,
            78,
            true,
            false,
        ),
        (
            Package::Snap("terminal".into()),
            "Terminal",
            "A command line for your desktop",
            "Canonical",
            "terminal-app",
            Development,
            23,
            true,
            true,
        ),
        (
            Package::Snap("calendar".into()),
            "Calendar",
            "Keep track of events",
            "GNOME",
            "calendar-app",
            Productivity,
            41,
            true,
            false,
        ),
        (
            Package::Snap("games".into()),
            "Games",
            "Find and play local games",
            "GNOME",
            "games-app",
            Games,
            128,
            false,
            false,
        ),
        (
            Package::Deb("clock".into()),
            "Clocks",
            "Alarms, timers and world clocks",
            "Ubuntu",
            "clock-app",
            Productivity,
            16,
            true,
            false,
        ),
        (
            Package::Snap("weather".into()),
            "Weather",
            "Local forecasts at a glance",
            "GNOME",
            "weather-app",
            Featured,
            56,
            true,
            false,
        ),
        (
            Package::Deb("libreoffice".into()),
            "LibreOffice",
            "Office suite from Ubuntu archives",
            "Ubuntu",
            "libreoffice-main",
            Productivity,
            640,
            true,
            false,
        ),
        (
            Package::Snap("mail".into()),
            "Mail",
            "Inbox and messages",
            "Canonical",
            "mail-app",
            Productivity,
            84,
            true,
            false,
        ),
        (
            Package::Snap("camera".into()),
            "Camera",
            "Take photos and videos",
            "GNOME",
            "camera-app",
            Featured,
            63,
            true,
            false,
        ),
        (
            Package::Snap("gallery".into()),
            "Gallery",
            "View photos",
            "Canonical",
            "gallery-app",
            Featured,
            39,
            true,
            false,
        ),
        (
            Package::Deb("store".into()),
            "App Center",
            "Discover applications",
            "Ubuntu",
            "app-center",
            Development,
            87,
            true,
            true,
        ),
    ]
    .into_iter()
    .map(
        |(id, name, summary, publisher, icon, category, size, installed, system)| Entry {
            id,
            name: name.into(),
            summary: summary.into(),
            publisher: publisher.into(),
            channel: "latest/stable".into(),
            version: if name == "LibreOffice" {
                "25.8.2"
            } else {
                "1.0"
            }
            .into(),
            image: None,
            validation: None,
            icon_url: None,
            icon,
            category,
            size,
            installed_bytes: Some(u64::from(size) * 1_000_000),
            updated_at: None,
            desktop_file: None,
            third_party: false,
            installed,
            system,
        },
    )
    .collect()
}

#[provider(keep_alive)]
pub fn catalog(_reference: &ProviderRef) -> Vec<Entry> {
    Vec::new()
}

#[provider(keep_alive)]
pub fn section(_reference: &ProviderRef) -> Section {
    Section::Explore
}

#[provider(keep_alive)]
pub fn query(_reference: &ProviderRef) -> String {
    String::new()
}

#[provider(keep_alive)]
pub fn selected(_reference: &ProviderRef) -> Option<Package> {
    None
}

#[provider(keep_alive)]
pub fn app_details(_reference: &ProviderRef, _id: Package) -> AsyncValue<Entry> {
    AsyncValue::Loading
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum InstalledOrder {
    #[default]
    Name,
    NameDescending,
    Oldest,
    Newest,
    Smallest,
    Largest,
}

impl InstalledOrder {
    pub fn sort(self, entries: &mut [Entry]) {
        use {InstalledOrder::*, std::cmp::Reverse};
        // Put unknown dates and sizes last in both directions.
        match self {
            Name => entries.sort_by_cached_key(|e| e.name.to_lowercase()),
            NameDescending => entries.sort_by_cached_key(|e| Reverse(e.name.to_lowercase())),
            Oldest => entries.sort_by_key(|e| (e.updated_at.is_none(), e.updated_at)),
            Newest => entries.sort_by_key(|e| Reverse(e.updated_at)),
            Smallest => entries.sort_by_key(|e| (e.installed_bytes.is_none(), e.installed_bytes)),
            Largest => entries.sort_by_key(|e| Reverse(e.installed_bytes)),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchOrder {
    #[default]
    Relevance,
    Name,
    NameDescending,
    Smallest,
    Largest,
}

#[derive(Clone, Default)]
pub struct Filters {
    pub term: String,
    pub format: usize,
    pub reverse: bool,
    pub search_order: SearchOrder,
    pub installed_order: InstalledOrder,
    pub system: bool,
}

#[provider(keep_alive)]
pub fn filters(_reference: &ProviderRef) -> Filters {
    Filters::default()
}

#[provider]
pub fn results(reference: &ProviderRef) -> Vec<Entry> {
    let page = reference.watch(section());
    let manage = page == Section::Manage;
    let remote = reference.watch(live());
    let filter = reference.watch(filters());
    let query = reference.watch(query());
    let pending = if manage {
        reference.watch(pending_updates())
    } else {
        Vec::new()
    };
    let needle = if manage { &filter.term } else { &query }
        .trim()
        .to_lowercase();
    let mut entries: Vec<_> = reference
        .watch(catalog())
        .into_iter()
        .filter(|entry| {
            let relevant = if manage {
                entry.installed
                    && (!entry.system || filter.system)
                    && !pending.iter().any(|u| u.entry.id == entry.id)
            } else {
                remote
                    || !needle.is_empty()
                    || page == Section::Explore && entry.format() == "Snap"
                    || page == entry.category
            };
            relevant
                && (remote && !manage || entry.name.to_lowercase().contains(&needle))
                && (!(manage || !needle.is_empty())
                    || filter.format == 0
                    || entry.format() == ["All", "Snap", "Deb"][filter.format])
        })
        .collect();
    if manage {
        filter.installed_order.sort(&mut entries);
    } else if remote && !needle.is_empty() {
        use SearchOrder::*;
        match filter.search_order {
            Relevance => {}
            Name => entries.sort_by_cached_key(|e| e.name.to_lowercase()),
            NameDescending => {
                entries.sort_by_cached_key(|e| std::cmp::Reverse(e.name.to_lowercase()))
            }
            Smallest => entries.sort_by_key(|e| (e.size == 0, e.size)),
            Largest => entries.sort_by_key(|e| std::cmp::Reverse(e.size)),
        }
    } else if !needle.is_empty() {
        entries.sort_by_cached_key(|e| e.name.to_lowercase());
        if filter.reverse {
            entries.reverse()
        }
    }
    entries
}

#[provider(keep_alive)]
pub fn channel(_reference: &ProviderRef, _id: Package) -> usize {
    0
}

#[provider(keep_alive)]
pub fn updates(_reference: &ProviderRef) -> bool {
    false
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    Install(Package),
    Remove(Package),
    UpdateAll,
}

impl Entry {
    pub fn operation(&self) -> Operation {
        if self.installed {
            Operation::Remove(self.id.clone())
        } else {
            Operation::Install(self.id.clone())
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Idle,
    Running(Operation, u8),
    Failed(Operation),
}

#[provider(keep_alive)]
pub fn job(_reference: &ProviderRef) -> Job {
    Job::Idle
}

pub fn toggle(context: &mut EventContext, op: &Operation) {
    if context.read(live()) {
        return;
    }
    match context.read(job()) {
        Job::Running(current, _) if current == *op => context.set(job(), Job::Idle),
        Job::Running(..) => {}
        _ => context.set(job(), Job::Running(op.clone(), 0)),
    }
}

#[derive(Default)]
pub struct Installer {
    pub deadline: Option<Duration>,
    pub fail_once: bool,
}

impl Installer {
    pub fn advance(
        &mut self,
        providers: &mut syna_providers::ProviderScope,
        world: &mut syna::World,
        host: &mut syna::host::HostContext,
    ) {
        let Job::Running(id, progress) = providers.read(world, job()) else {
            self.deadline = None;
            return;
        };
        let deadline = *self
            .deadline
            .get_or_insert(host.now + Duration::from_millis(120));
        if host.now < deadline {
            host.request_frame_at(deadline);
            return;
        }
        self.deadline = None;
        let next = if progress < 80 {
            let deadline = host.now + Duration::from_millis(120);
            host.request_frame_at(deadline);
            self.deadline = Some(deadline);
            Job::Running(id, progress + 20)
        } else if core::mem::take(&mut self.fail_once) {
            Job::Failed(id)
        } else {
            if id == Operation::UpdateAll {
                providers.override_with(world, updates(), false)
            } else {
                let installed = matches!(id, Operation::Install(_));
                let (Operation::Install(id) | Operation::Remove(id)) = id else {
                    unreachable!()
                };
                let mut entries = providers.read(world, catalog());
                if let Some(entry) = entries.iter_mut().find(|entry| entry.id == id) {
                    entry.installed = installed;
                    providers.override_with(
                        world,
                        app_details(id),
                        AsyncValue::Data(entry.clone()),
                    );
                    providers.override_with(world, catalog(), entries);
                }
            }
            Job::Idle
        };
        providers.override_with(world, job(), next)
    }
}

#[provider(keep_alive)]
pub fn search_request(_reference: &ProviderRef) -> AsyncValue<Vec<Entry>> {
    AsyncValue::Loading
}

/// Short queries finish later, making out-of-order completion reproducible.
#[derive(Default)]
pub struct Search {
    last: Option<(String, usize, bool)>,
    pending: Vec<(Duration, syna_providers::Request<Vec<Entry>>, Vec<Entry>)>,
}

impl Search {
    pub fn advance(
        &mut self,
        providers: &mut syna_providers::ProviderScope,
        world: &mut syna::World,
        host: &mut syna::host::HostContext,
    ) {
        let term = providers.read(world, query());
        let filter = providers.read(world, filters());
        let key = (term, filter.format, filter.reverse);
        if key.0.is_empty() {
            if self.last.take().is_some() {
                providers.invalidate(world, search_request());
                self.pending.clear();
            }
        } else if self.last.as_ref() != Some(&key) {
            let due = host.now + Duration::from_millis(if key.0.len() < 3 { 180 } else { 45 });
            let request = providers.begin(world, search_request());
            self.pending
                .push((due, request, providers.read(world, results())));
            self.last = Some(key);
        }
        let mut index = 0;
        while index < self.pending.len() {
            let due = self.pending[index].0;
            if host.now >= due {
                let (_, request, entries) = self.pending.swap_remove(index);
                providers.complete(world, request, Ok(entries));
            } else {
                host.request_frame_at(due);
                index += 1;
            }
        }
    }
}

#[provider(keep_alive)]
pub fn search_reset(_reference: &ProviderRef) -> u64 {
    0
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Tools,
    Drivers,
    Media,
    Local(String),
    Codecs(Vec<(String, String)>),
}

#[provider(keep_alive)]
pub fn direct(_reference: &ProviderRef) -> Option<Page> {
    None
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inspection {
    pub text: String,
    pub changes: Vec<Change>,
}

#[provider(keep_alive)]
pub fn inspection(_reference: &ProviderRef, _page: Page) -> AsyncValue<Inspection> {
    AsyncValue::Loading
}

#[provider(keep_alive)]
pub fn inspect(_reference: &ProviderRef) -> Option<Page> {
    None
}

#[provider(keep_alive)]
pub fn destination(_reference: &ProviderRef) -> Option<String> {
    None
}

#[derive(Default, Debug)]
pub struct Start {
    pub page: Option<Page>,
    pub section: Option<Section>,
    pub query: String,
    pub package: Option<Package>,
}

impl Start {
    pub fn parse(route: &str) -> Result<Self, String> {
        let (path, args) = route.split_once('?').unwrap_or((route, ""));
        let args: Vec<_> = form_urlencoded::parse(args.as_bytes()).collect();
        let param = |key: &str| {
            args.iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.to_string())
                .filter(|v| !v.is_empty())
                .ok_or_else(|| format!("Missing {key}"))
        };
        let mut start = Self::default();
        if matches!(path, "/snap" | "/deb" | "/search") {
            start.query = param("query").unwrap_or_default();
            start.section = Some(match param("category").unwrap_or_default().as_str() {
                "" => Section::Explore,
                "featured" => Section::Featured,
                "productivity" => Section::Productivity,
                "development" => Section::Development,
                "games" => Section::Games,
                category => {
                    if let Some(section) = CATEGORIES
                        .iter()
                        .chain(DISCOVERY.iter())
                        .chain(BUNDLES.iter())
                        .find(|s| s.slug() == category)
                    {
                        *section
                    } else {
                        if start.query.is_empty() {
                            start.query = category.replace('-', " ");
                        }
                        Section::Explore
                    }
                }
            });
        }
        match path {
            "/explore" => start.section = Some(Section::Explore),
            "/manage" => start.section = Some(Section::Manage),
            "/addons" => start.section = Some(Section::Addons),
            "/search" => {}
            "/snap" | "/deb" => {
                let name = param(&path[1..])?;
                if !name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c))
                    || !name.starts_with(|c: char| c.is_ascii_alphanumeric())
                {
                    return Err("Invalid package name".into());
                }
                start.package = Some(if path == "/snap" {
                    Package::Snap(name.clone())
                } else {
                    Package::Deb(name.clone())
                });
                if start.query.is_empty() && start.section == Some(Section::Explore) {
                    start.query = name;
                }
            }
            "/externalTools" => start.page = Some(Page::Tools),
            "/additionalDrivers" => start.page = Some(Page::Drivers),
            "/mediaSupport" => start.page = Some(Page::Media),
            "/local-deb" => start.page = Some(Page::Local(param("local-deb")?)),
            "/gstreamer" => {
                start.page = Some(Page::Codecs(
                    args.iter()
                        .filter(|(k, _)| k == "resources")
                        .filter_map(|(_, v)| {
                            let mut parts = v.split('|');
                            Some((parts.next()?, parts.next()?))
                        })
                        .filter(|(n, id)| !n.is_empty() && !id.is_empty())
                        .map(|(n, id)| (n.into(), id.into()))
                        .collect(),
                ))
            }
            _ => return Err(format!("Unknown route {path}")),
        }
        Ok(start)
    }
}

#[provider(keep_alive)]
pub fn landing(_reference: &ProviderRef) -> bool {
    false
}

impl Page {
    pub fn fixture(&self) -> Result<String, String> {
        match self {
            Self::Local(path) if path == "sample.deb" => {
                Ok("Package: example\nVersion: 1.0\nArchitecture: amd64".into())
            }
            Self::Local(_) => Err("Invalid Debian package".into()),
            Self::Drivers => Ok(
                "Graphics adapter\nOpen source driver · Installed\nVendor driver · Available"
                    .into(),
            ),
            Self::Media => {
                Ok("ubuntu-restricted-addons · Installed\ngstreamer1.0-fdkaac · Available".into())
            }
            Self::Codecs(items) => Ok(items
                .iter()
                .filter(|(_, id)| id.contains("h264"))
                .map(|_| "gstreamer1.0-libav · Available")
                .collect::<Vec<_>>()
                .join("\n")),
            Self::Tools => Ok(String::new()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PendingUpdate {
    pub entry: Entry,
    pub target: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offers {
    pub versions: std::collections::HashMap<Package, String>,
    pub errors: Vec<String>,
}

#[provider(keep_alive)]
pub fn offers(_reference: &ProviderRef) -> Option<Offers> {
    None
}

#[provider(keep_alive)]
pub fn inventory(_reference: &ProviderRef) -> Vec<Entry> {
    vec![]
}

#[provider]
pub fn pending_updates(reference: &ProviderRef) -> Vec<PendingUpdate> {
    let (installed, versions) = if reference.watch(live()) {
        let Some(report) = reference.watch(offers()) else {
            return vec![];
        };
        (reference.watch(inventory()), report.versions)
    } else if reference.watch(updates()) {
        (
            reference.watch(catalog()),
            std::collections::HashMap::from([(Package::Snap("music".into()), "1.1".into())]),
        )
    } else {
        return vec![];
    };
    let mut rows: Vec<_> = installed
        .into_iter()
        .filter(|e| e.installed && !e.third_party)
        .filter_map(|entry| {
            let target = versions.get(&entry.id)?.clone();
            Some(PendingUpdate { entry, target })
        })
        .collect();
    rows.sort_by_cached_key(|u| u.entry.name.to_lowercase());
    rows
}

#[provider(keep_alive)]
pub fn checking(_reference: &ProviderRef) -> bool {
    false
}

#[derive(Clone, Copy)]
pub enum TitleButton {
    Minimize,
    Maximize,
    Close,
}

#[provider(keep_alive)]
pub fn title_button(_reference: &ProviderRef) -> Option<TitleButton> {
    None
}

#[provider(keep_alive)]
pub fn maximized(_reference: &ProviderRef) -> bool {
    false
}

#[provider(keep_alive)]
pub fn check_updates(_reference: &ProviderRef) -> bool {
    false
}

#[provider(keep_alive)]
pub fn launch_desktop(_reference: &ProviderRef) -> Option<String> {
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriverAction {
    Install,
    Switch,
    Remove,
    Update,
}

// A batch is frozen when the user opens the review. In particular Update all
// never expands to include offers that arrived after the review opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Driver(DriverAction, String, Vec<String>),
    Install(Package, Option<String>),
    Classic(Package, Option<String>),
    InstallBundle(Vec<Package>),
    Remove(Package),
    Refresh(Vec<Package>),
    LocalDeb(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    Prepare,
    Preparing,
    Review(Vec<String>),
    Apply(Vec<String>),
    Running(String),
    Cancelling,
    Failed(String),
    Complete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transaction {
    pub change: Change,
    pub stage: Stage,
}

#[provider(keep_alive)]
pub fn transaction(_reference: &ProviderRef) -> Option<Transaction> {
    None
}

#[provider(keep_alive)]
pub fn affected_page(_reference: &ProviderRef) -> Option<Page> {
    None
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Product {
    pub description: String,
    pub license: String,
    pub website: String,
    pub channels: Vec<(String, String)>,
    pub snap_id: String,
    pub classic: bool,
    pub revision: Option<i32>,
    pub images: Vec<syna::core::Bitmap>,
}

#[provider(keep_alive)]
pub fn product(_reference: &ProviderRef) -> Option<(Package, Product)> {
    None
}

#[derive(Clone, Debug, PartialEq)]
pub struct Votes {
    pub count: u64,
    pub band: i32,
    pub previous: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RatingRequest {
    Fetch,
    Vote(bool),
    Delete,
}

#[provider(keep_alive)]
pub fn rating_request(_reference: &ProviderRef) -> Option<RatingRequest> {
    None
}

#[provider(keep_alive)]
pub fn votes(_reference: &ProviderRef) -> Option<AsyncValue<Votes>> {
    None
}

pub const CATEGORIES: &[Section] = &[
    Section::Category("art-and-design"),
    Section::Category("books-and-reference"),
    Section::Development,
    Section::Category("devices-and-iot"),
    Section::Category("education"),
    Section::Category("entertainment"),
    Section::Featured,
    Section::Category("finance"),
    Section::Games,
    Section::Category("health-and-fitness"),
    Section::Category("music-and-audio"),
    Section::Category("news-and-weather"),
    Section::Category("personalisation"),
    Section::Category("photo-and-video"),
    Section::Productivity,
    Section::Category("science"),
    Section::Category("security"),
    Section::Category("server-and-cloud"),
    Section::Category("social"),
    Section::Category("utilities"),
];

impl Section {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Games => "games",
            Self::Productivity => "productivity",
            Self::Development => "development",
            Self::Category(name) => name,
            _ => "featured",
        }
    }
}

pub const DISCOVERY: [Section; 5] = [
    Section::Games,
    Section::Category("art-and-design"),
    Section::Development,
    Section::Category("ubuntu-desktop"),
    Section::Productivity,
];

#[provider(keep_alive)]
pub fn feed(_reference: &ProviderRef, _section: Section) -> Vec<Entry> {
    Vec::new()
}

#[provider(keep_alive)]
pub fn suggesting(_reference: &ProviderRef) -> bool {
    false
}

#[provider]
pub fn suggestions(reference: &ProviderRef) -> Vec<Entry> {
    let needle = reference.watch(query()).trim().to_lowercase();
    if needle.is_empty() || !reference.watch(suggesting()) {
        return vec![];
    }
    let mut list = reference.watch(catalog());
    list.extend(reference.watch(inventory()));
    for section in DISCOVERY.into_iter().chain([Section::Featured]) {
        list.extend(reference.watch(feed(section)));
    }
    let mut seen = std::collections::HashSet::new();
    list.retain(|entry| {
        entry.name.to_lowercase().contains(&needle) && seen.insert(entry.id.clone())
    });
    list.sort_by_cached_key(|e| (!e.name.to_lowercase().starts_with(&needle), e.name.len()));
    list.truncate(5);
    list
}

#[provider(keep_alive)]
pub fn alternate(_reference: &ProviderRef) -> Option<Entry> {
    None
}

pub const BUNDLES: &[Section] = &[
    Section::Category("game-dev"),
    Section::Category("game-emulators"),
    Section::Category("gnome-games"),
    Section::Category("kde-games"),
    Section::Category("game-launchers"),
    Section::Category("game-content-creation"),
];

#[provider(keep_alive)]
pub fn game_chart(_reference: &ProviderRef) -> Option<AsyncValue<Vec<Entry>>> {
    None
}

#[provider(keep_alive)]
pub fn request_chart(_reference: &ProviderRef) -> bool {
    false
}

#[provider(keep_alive)]
pub fn spotlight(_reference: &ProviderRef) -> usize {
    0
}

#[provider(keep_alive)]
pub fn contributors(_reference: &ProviderRef) -> Option<AsyncValue<Vec<String>>> {
    None
}

#[provider(keep_alive)]
pub fn suggested_color(_reference: &ProviderRef) -> u32 {
    0x0e8420ff
}
