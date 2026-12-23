use {
    core::time::Duration,
    syna_flutters::EventContext,
    syna_providers::{AsyncValue, ProviderRef, provider},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    pub publisher: &'static str,
    pub icon: &'static str,
    pub category: Section,
    pub size: u32,
    pub installed: bool,
    pub system: bool,
}

impl Entry {
    pub fn format(&self) -> &'static str {
        if self.id.starts_with("deb-") {
            "Deb"
        } else {
            "Snap"
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Explore,
    Featured,
    Productivity,
    Development,
    Games,
    Manage,
    About,
}

pub fn fixtures() -> Vec<Entry> {
    use Section::*;
    [
        (
            "firefox",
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
            "libreoffice",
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
            "music",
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
            "terminal",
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
            "calendar",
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
            "games",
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
            "deb-clock",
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
            "weather",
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
            "deb-libreoffice",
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
            "mail",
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
            "camera",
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
            "gallery",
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
            "deb-store",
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
            name,
            summary,
            publisher,
            icon,
            category,
            size,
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
pub fn selected(_reference: &ProviderRef) -> Option<&'static str> {
    None
}

#[provider(keep_alive)]
pub fn app_details(_reference: &ProviderRef, _id: &'static str) -> AsyncValue<Entry> {
    AsyncValue::Loading
}

#[derive(Clone, Default)]
pub struct Filters {
    pub term: String,
    pub format: usize,
    pub reverse: bool,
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
    let filter = reference.watch(filters());
    let query = reference.watch(query());
    let needle = if manage { &filter.term } else { &query }
        .trim()
        .to_lowercase();
    let mut entries: Vec<_> = reference
        .watch(catalog())
        .into_iter()
        .filter(|entry| {
            let relevant = if manage {
                entry.installed && (!entry.system || filter.system)
            } else {
                !needle.is_empty()
                    || page == Section::Explore && entry.format() == "Snap"
                    || page == entry.category
            };
            relevant
                && entry.name.to_lowercase().contains(&needle)
                && (!(manage || !needle.is_empty())
                    || filter.format == 0
                    || entry.format() == ["All", "Snap", "Deb"][filter.format])
        })
        .collect();
    if manage || !needle.is_empty() {
        entries.sort_by_key(|entry| entry.name);
        if filter.reverse {
            entries.reverse()
        }
    }
    entries
}

#[provider(keep_alive)]
pub fn channel(_reference: &ProviderRef, _id: &'static str) -> usize {
    0
}

#[provider(keep_alive)]
pub fn updates(_reference: &ProviderRef) -> bool {
    false
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Job {
    Idle,
    Running(&'static str, u8),
    Failed(&'static str),
}

#[provider(keep_alive)]
pub fn job(_reference: &ProviderRef) -> Job {
    Job::Idle
}

pub fn toggle(context: &mut EventContext, entry: Entry) {
    match context.read(job()) {
        Job::Running(id, _) if id == entry.id => context.set(job(), Job::Idle),
        Job::Running(..) => {}
        _ => context.set(job(), Job::Running(entry.id, 0)),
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
            if id == "updates" {
                providers.override_with(world, updates(), false)
            } else {
                let mut entries = providers.read(world, catalog());
                if let Some(entry) = entries.iter_mut().find(|entry| entry.id == id) {
                    entry.installed = !entry.installed;
                    providers.override_with(world, app_details(id), AsyncValue::Data(*entry));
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
