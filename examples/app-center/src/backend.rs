use {super::*, syna::messaging::Messenger};

#[derive(Debug)]
pub enum Reply {
    #[cfg(target_os = "linux")]
    Activate(Option<Start>),
    Tab(Section, Vec<Entry>, String),
    Updates(Offers),
    Catalog(u64, Vec<Entry>, String),
    Inspection(u64, Page, Result<Inspection, String>),
    Detail(u64, Box<Result<Entry, String>>),
    #[cfg(target_os = "linux")]
    Icon(String, syna::core::Bitmap),
    Transaction(Stage),
    Inventory(Vec<Entry>, String),
    Product(u64, Box<Product>),
    Alternate(u64, Box<Entry>),
    Chart(Result<Vec<Entry>, String>),
    Contributors(Result<Vec<String>, String>),
    Ratings(u64, Result<Option<Votes>, String>),
    SuggestedColor(u32),
    LaunchFailed,
}

#[derive(Default)]
pub struct Backend {
    address: Option<Messenger<Reply>>,
    last: Option<(String, Section, u64)>,
    generation: u64,
    tabs: std::collections::HashMap<Section, (Vec<Entry>, String)>,
    pending_tabs: std::collections::HashSet<Section>,
    #[cfg(target_os = "linux")]
    icons: Option<[std::sync::mpsc::Sender<linux::IconBatch>; 4]>,
    inspection_id: u64,
    detail_id: u64,
    product_key: Option<Package>,
    product_generation: u64,
    #[cfg(target_os = "linux")]
    product_active: std::sync::Arc<std::sync::atomic::AtomicU64>,
    detail: Option<Request<Entry>>,
    due: Option<Duration>,
    loading: bool,
    stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    inventory_busy: bool,
    reload_inventory: bool,
    pub lost_focus: bool,
    #[cfg(target_os = "linux")]
    worker: Option<std::sync::mpsc::Sender<(u64, String, Section)>>,
}

impl Handler<Reply, HostContext<'_>> for AppCenter {
    fn handle(&mut self, message: Reply, host: &mut HostContext) {
        let providers = self.tree.providers();
        let world = &mut self.ui.world;
        let message = match message {
            Reply::Tab(section, items, error) => {
                self.backend.pending_tabs.remove(&section);
                if DISCOVERY.contains(&section) || section == Section::Featured {
                    providers.set(
                        world,
                        feed(section),
                        items.iter().take(9).cloned().collect(),
                    );
                    host.request_redraw();
                }
                if section == Section::Manage && !self.backend.on_tab(section) {
                    providers.set(world, inventory(), items.clone());
                    host.request_redraw();
                } else if !matches!(section, Section::Explore | Section::Manage) {
                    self.backend.load_icons(&items, true);
                }
                self.backend
                    .tabs
                    .insert(section, (items.clone(), error.clone()));
                if !self.backend.on_tab(section) {
                    if self.backend.reload_inventory {
                        host.request_redraw();
                    }
                    return;
                }
                Reply::Catalog(self.backend.generation, items, error)
            }
            other => other,
        };
        match message {
            Reply::Tab(..) => unreachable!(),
            #[cfg(target_os = "linux")]
            Reply::Activate(start) => {
                host.window_action(syna::host::WindowAction::Present);
                if start.is_some() {
                    self.activation = start;
                }
            }
            Reply::Transaction(stage) => {
                let Some(mut tx) = providers.read(world, transaction()) else {
                    return;
                };
                if !matches!(
                    tx.stage,
                    Stage::Preparing | Stage::Running(_) | Stage::Cancelling
                ) {
                    return;
                }
                if matches!(stage, Stage::Running(_)) {
                    if !matches!(tx.stage, Stage::Running(_)) {
                        return;
                    }
                } else {
                    self.backend.stop = None;
                    self.backend.product_key = None;
                    if !matches!(stage, Stage::Review(_)) {
                        // A cancelled or failed batch can still have committed earlier items.
                        providers.set(world, check_updates(), true);
                        self.backend.reload_inventory = true;
                        if let Some(page) = providers.read(world, affected_page()) {
                            providers.set(world, inspect(), Some(page));
                        }
                    }
                }
                tx.stage = stage;
                providers.set(world, transaction(), Some(tx));
            }
            Reply::Inventory(items, error) => {
                let mut merged = items;
                // Keep the last known state for any unavailable service.
                let known = |key: &Package| {
                    !error.contains(match key {
                        Package::Snap(_) => "Snap",
                        Package::Deb(_) => "Deb",
                    })
                };
                merged.extend(
                    providers
                        .read(world, inventory())
                        .into_iter()
                        .filter(|e| !known(&e.id)),
                );
                let installed: std::collections::HashMap<_, _> =
                    merged.iter().map(|e| (&e.id, e)).collect();
                let reconcile = |e: &mut Entry| {
                    if !known(&e.id) {
                        return;
                    }
                    e.installed = installed.contains_key(&e.id);
                    if let Some(current) = installed.get(&e.id) {
                        e.version = current.version.clone();
                        e.desktop_file = current.desktop_file.clone();
                        e.installed_bytes = current.installed_bytes;
                        e.updated_at = current.updated_at;
                    } else {
                        e.desktop_file = None;
                        e.installed_bytes = None;
                        e.updated_at = None;
                    }
                };
                for (section, (entries, _)) in &mut self.backend.tabs {
                    entries.iter_mut().for_each(reconcile);
                    if DISCOVERY.contains(section) || *section == Section::Featured {
                        providers.set(
                            world,
                            feed(*section),
                            entries.iter().take(9).cloned().collect(),
                        );
                    }
                }
                if let Some(AsyncValue::Data(mut ranked)) = providers.read(world, game_chart()) {
                    ranked.iter_mut().for_each(reconcile);
                    providers.set(world, game_chart(), Some(AsyncValue::Data(ranked)));
                }
                if let Some(mut other) = providers.read(world, alternate()) {
                    reconcile(&mut other);
                    providers.set(world, alternate(), Some(other));
                }
                if let Some(key) = providers.read(world, selected())
                    && let AsyncValue::Data(mut entry) =
                        providers.read(world, app_details(key.clone()))
                {
                    reconcile(&mut entry);
                    providers.set(world, app_details(key), AsyncValue::Data(entry));
                }
                if self.backend.on_tab(Section::Manage) {
                    providers.set(world, catalog(), merged.clone());
                    providers.set(world, notice(), error.clone());
                } else {
                    let mut entries = providers.read(world, catalog());
                    entries.iter_mut().for_each(reconcile);
                    providers.set(world, catalog(), entries);
                }
                providers.set(world, inventory(), merged.clone());
                if !self.backend.loading {
                    let visible = providers.read(world, results());
                    providers.set(world, search_request(), AsyncValue::Data(visible));
                }
                self.backend.tabs.insert(Section::Manage, (merged, error));
                self.backend.inventory_busy = false;
            }
            Reply::Updates(report) => {
                providers.set(world, checking(), false);
                providers.set(world, offers(), Some(report));
            }
            Reply::Catalog(generation, items, error) => {
                if generation != self.backend.generation {
                    return;
                }
                self.backend.loading = false;
                if self.backend.on_tab(Section::Manage) {
                    providers.set(world, inventory(), items.clone());
                }
                if let Some((term, section, _)) = &self.backend.last
                    && term.is_empty()
                    && error.is_empty()
                {
                    self.backend
                        .tabs
                        .insert(*section, (items.clone(), String::new()));
                }
                self.backend.load_icons(&items, false);
                providers.set(world, catalog(), items);
                let visible = providers.read(world, results());
                providers.set(world, search_request(), AsyncValue::Data(visible));
                providers.set(world, notice(), error);
            }
            #[cfg(target_os = "linux")]
            Reply::Icon(url, bitmap) => {
                // Icon URLs are shared by Explore, Featured and search. Match
                // the current URL so an old reply cannot replace newer art.
                let matches_url =
                    |entry: &Entry| entry.image.is_none() && entry.icon_url.as_ref() == Some(&url);
                for (section, (items, _)) in self.backend.tabs.iter_mut() {
                    let mut changed = false;
                    for entry in items.iter_mut().take(12).filter(|e| matches_url(e)) {
                        entry.image = Some(bitmap.clone());
                        changed = true;
                    }
                    if changed && (DISCOVERY.contains(section) || *section == Section::Featured) {
                        providers.set(
                            world,
                            feed(*section),
                            items.iter().take(9).cloned().collect(),
                        );
                        host.request_redraw();
                    }
                }
                if let Some(AsyncValue::Data(mut ranked)) = providers.read(world, game_chart())
                    && let Some(game) = ranked.iter_mut().find(|e| matches_url(e))
                {
                    game.image = Some(bitmap.clone());
                    providers.set(world, game_chart(), Some(AsyncValue::Data(ranked)));
                }
                if self.backend.on_tab(Section::Manage) {
                    return;
                }
                let mut entries = providers.read(world, catalog());
                let Some(entry) = entries.iter_mut().find(|e| matches_url(e)) else {
                    return;
                };
                entry.image = Some(bitmap);
                let id = entry.id.clone();
                if providers.read(world, selected()).as_ref() == Some(&id)
                    && matches!(providers.read(world,app_details(id.clone())), AsyncValue::Data(current) if current.id == id)
                {
                    providers.set(world, app_details(id), AsyncValue::Data(entry.clone()));
                }
                providers.set(world, catalog(), entries);
            }
            Reply::Alternate(generation, entry) => {
                if generation != self.backend.product_generation {
                    return;
                }
                providers.set(world, alternate(), Some(*entry));
            }
            Reply::Product(generation, info) => {
                if generation != self.backend.product_generation {
                    return;
                }
                if let Some(key) = self.backend.product_key.clone() {
                    providers.set(world, product(), Some((key, *info)));
                }
            }
            Reply::Contributors(data) => providers.set(
                world,
                contributors(),
                Some(match data {
                    Ok(names) => AsyncValue::Data(names),
                    Err(message) => AsyncValue::Error(message),
                }),
            ),
            Reply::Chart(data) => {
                if let Ok(entries) = &data {
                    self.backend.load_icons(entries, false);
                }
                providers.set(
                    world,
                    game_chart(),
                    Some(match data {
                        Ok(names) => AsyncValue::Data(names),
                        Err(message) => AsyncValue::Error(message),
                    }),
                )
            }
            Reply::Ratings(generation, data) => {
                if generation != self.backend.product_generation {
                    return;
                }
                providers.set(world, confirm_delete(), false);
                providers.set(
                    world,
                    votes(),
                    match data {
                        Ok(data) => data.map(AsyncValue::Data),
                        Err(message) => Some(AsyncValue::Error(message)),
                    },
                );
            }
            Reply::Detail(generation, result) => {
                if generation != self.backend.detail_id {
                    return;
                }
                if let Some(request) = self.backend.detail.take() {
                    providers.complete(world, request, *result);
                }
            }
            Reply::Inspection(generation, page, result) => {
                if generation != self.backend.inspection_id {
                    return;
                }
                let value = match result {
                    Ok(text) => AsyncValue::Data(text),
                    Err(error) => AsyncValue::Error(error),
                };
                providers.set(world, inspection(page), value);
            }
            Reply::SuggestedColor(color) => providers.set(world, suggested_color(), color),
            Reply::LaunchFailed => providers.set(
                world,
                notice(),
                "Could not open the requested application".into(),
            ),
        }
        host.request_redraw();
    }
}

impl Backend {
    pub fn restart_lookup(&mut self) {
        self.last = None;
        self.due = None;
        self.generation += 1;
        self.detail_id += 1;
        self.detail = None;
        self.inspection_id += 1;
    }

    fn on_tab(&self, section: Section) -> bool {
        self.last
            .as_ref()
            .is_some_and(|(term, active, _)| term.is_empty() && *active == section)
    }

    fn load_icons(&self, _items: &[Entry], _preload: bool) {
        #[cfg(target_os = "linux")]
        if let Some(icons) = &self.icons {
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut queues: [Vec<String>; 4] = Default::default();
            for entry in _items.iter().take(if _preload { 12 } else { _items.len() }) {
                if entry.image.is_none()
                    && let Some(url) = &entry.icon_url
                {
                    let mut hasher = DefaultHasher::new();
                    url.hash(&mut hasher);
                    queues[hasher.finish() as usize % icons.len()].push(url.clone());
                }
            }
            for (sender, urls) in icons.iter().zip(queues) {
                let _ = sender.send(linux::IconBatch {
                    preload: _preload,
                    urls,
                });
            }
        }
    }
}

impl AppCenter {
    pub fn configure(&mut self, start: Start, use_live: bool) {
        let providers = self.tree.providers();
        let world = &mut self.ui.world;
        providers.set(world, live(), use_live);
        if use_live {
            providers.set(world, catalog(), vec![])
        }
        let reset = providers.read(world, search_reset());
        providers.set(world, search_reset(), reset + 1);
        providers.set(world, query(), start.query);
        providers.set(world, section(), start.section.unwrap_or(Section::Explore));
        providers.set(world, landing(), start.package.is_some());
        providers.set(world, selected(), start.package);
        providers.set(world, inspect(), start.page.clone());
        providers.set(world, direct(), start.page);
        self.rebuild = true;
    }

    pub fn connect(&mut self, address: Messenger<Reply>) {
        #[cfg(target_os = "linux")]
        if self.tree.providers().read(&mut self.ui.world, live()) {
            self.backend.address = Some(address.clone());
            let theme = address.clone();
            std::thread::spawn(move || {
                let _ = theme.send(Reply::SuggestedColor(linux::suggested_action_color()));
            });
            // A single worker bounds outstanding requests. Coalesce queued searches.
            let (send, recv) = std::sync::mpsc::channel::<(u64, String, Section)>();
            self.backend.worker = Some(send);
            self.backend.icons = Some(linux::icon_workers(address.clone()));
            // The first nine Featured snaps also populate Explore.
            for section in [
                Section::Featured,
                Section::Games,
                Section::Productivity,
                Section::Development,
                Section::Manage,
                Section::Category("art-and-design"),
                Section::Category("ubuntu-desktop"),
            ] {
                self.backend.pending_tabs.insert(section);
                if section == Section::Featured {
                    self.backend.pending_tabs.insert(Section::Explore);
                }
                let destination = address.clone();
                std::thread::spawn(move || {
                    let (items, error) = linux::lookup("", section);
                    if section == Section::Featured {
                        let mut explore: Vec<_> = items.iter().take(9).cloned().collect();
                        for entry in &mut explore {
                            entry.category = Section::Explore;
                        }
                        let _ =
                            destination.send(Reply::Tab(Section::Explore, explore, error.clone()));
                    }
                    let _ = destination.send(Reply::Tab(section, items, error));
                });
            }
            self.tree
                .providers()
                .set(&mut self.ui.world, check_updates(), true);
            std::thread::spawn(move || {
                while let Ok(next) = recv.recv() {
                    let (generation, term, section) = recv.try_iter().last().unwrap_or(next);
                    let (items, error) = linux::lookup(&term, section);
                    if address
                        .send(Reply::Catalog(generation, items, error))
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }
    }

    pub fn service(&mut self, host: &mut HostContext) {
        let providers = self.tree.providers();
        let world = &mut self.ui.world;
        let active = providers.read(world, live());
        if let Some(page) = providers.read(world, inspect()) {
            providers.set(world, inspect(), None);
            providers.set(world, inspection(page.clone()), AsyncValue::Loading);
            if active {
                #[cfg(target_os = "linux")]
                if let Some(address) = self.backend.address.clone() {
                    self.backend.inspection_id += 1;
                    let generation = self.backend.inspection_id;
                    std::thread::spawn(move || {
                        let result = linux::inspect_page(&page);
                        let _ = address.send(Reply::Inspection(generation, page, result));
                    });
                }
            } else {
                let value = match page.fixture() {
                    Ok(text) => AsyncValue::Data(Inspection {
                        text,
                        ..Default::default()
                    }),
                    Err(error) => AsyncValue::Error(error),
                };
                providers.set(world, inspection(page), value);
            }
        }
        if !active {
            self.mock_backend(host);
            return;
        }
        #[cfg(target_os = "linux")]
        {
            let key = providers.read(world, selected()).and_then(|route| {
                match providers.read(world, app_details(route)) {
                    AsyncValue::Data(entry) => Some(entry.id),
                    _ => None,
                }
            });
            if key != self.backend.product_key {
                self.backend.product_key = key.clone();
                self.backend.product_generation += 1;
                self.backend.product_active.store(
                    self.backend.product_generation,
                    std::sync::atomic::Ordering::Release,
                );
                providers.set(world, product(), None);
                providers.set(world, alternate(), None);
                providers.set(world, votes(), None);
                providers.set(world, confirm_delete(), false);
                providers.set(world, rating_request(), None);
                if let Some(key) = key
                    && let Some(address) = self.backend.address.clone()
                {
                    let generation = self.backend.product_generation;
                    let other = address.clone();
                    let source = key.clone();
                    std::thread::spawn(move || {
                        if let Some(entry) = linux::alternate_format(&source) {
                            let _ = other.send(Reply::Alternate(generation, Box::new(entry)));
                        }
                    });
                    let active = self.backend.product_active.clone();
                    std::thread::spawn(move || {
                        let publish = |info| {
                            active.load(std::sync::atomic::Ordering::Acquire) == generation
                                && address
                                    .send(Reply::Product(generation, Box::new(info)))
                                    .is_ok()
                        };
                        if linux::product_info(&key, publish).is_err() {
                            publish(Product::default());
                        }
                    });
                }
            }
            if providers.read(world, request_chart())
                && let Some(address) = self.backend.address.clone()
            {
                providers.set(world, request_chart(), false);
                providers.set(world, game_chart(), Some(AsyncValue::Loading));
                std::thread::spawn(move || {
                    let _ = address.send(Reply::Chart(
                        ratings::top_games().and_then(linux::ranked_games),
                    ));
                });
            }
            if let Some(action) = providers.read(world, rating_request())
                && let Some((Package::Snap(name), info)) = providers.read(world, product())
                && let Some(address) = self.backend.address.clone()
            {
                providers.set(world, rating_request(), None);
                providers.set(world, votes(), Some(AsyncValue::Loading));
                let generation = self.backend.product_generation;
                std::thread::spawn(move || {
                    let data = ratings::load(name, info.snap_id, info.revision, action);
                    let _ = address.send(Reply::Ratings(generation, data));
                });
            }
        }
        #[cfg(target_os = "linux")]
        if let Some(mut tx) = providers.read(world, transaction())
            && let Some(address) = self.backend.address.clone()
        {
            match tx.stage {
                Stage::Cancelling => {
                    if let Some(stop) = &self.backend.stop {
                        stop.store(true, std::sync::atomic::Ordering::Release);
                    }
                }
                Stage::Prepare | Stage::Apply(_) if self.backend.stop.is_none() => {
                    let approved = if let Stage::Apply(plan) = tx.stage {
                        Some(plan)
                    } else {
                        None
                    };
                    tx.stage = if approved.is_some() {
                        Stage::Running(String::new())
                    } else {
                        Stage::Preparing
                    };
                    providers.set(world, transaction(), Some(tx.clone()));
                    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                    self.backend.stop = Some(stop.clone());
                    std::thread::spawn(move || {
                        let progress = |status| {
                            let _ = address.send(Reply::Transaction(Stage::Running(status)));
                        };
                        let result =
                            transactions::run(&tx.change, approved.as_deref(), &stop, &progress);
                        let stage = match result {
                            Ok(_) if approved.is_some() => Stage::Complete,
                            Ok(plan) => Stage::Review(plan),
                            Err(message) => Stage::Failed(message),
                        };
                        let _ = address.send(Reply::Transaction(stage));
                    });
                }
                _ => {}
            }
        }
        #[cfg(target_os = "linux")]
        if providers.read(world, check_updates())
            && !providers.read(world, checking())
            && let Some(address) = self.backend.address.clone()
        {
            providers.set(world, check_updates(), false);
            if providers.read(world, offers()).is_some() && !self.backend.inventory_busy {
                self.backend.reload_inventory = true;
            }
            {
                providers.set(world, checking(), true);
                std::thread::spawn(move || {
                    let _ = address.send(Reply::Updates(linux::updates_available()));
                });
            }
        }
        #[cfg(target_os = "linux")]
        if self.backend.reload_inventory
            && !self.backend.inventory_busy
            && !self.backend.pending_tabs.contains(&Section::Manage)
            && let Some(address) = self.backend.address.clone()
        {
            self.backend.reload_inventory = false;
            self.backend.inventory_busy = true;
            std::thread::spawn(move || {
                let (entries, error) = linux::lookup("", Section::Manage);
                let _ = address.send(Reply::Inventory(entries, error));
            });
        }
        if let Some(path) = providers.read(world, launch_desktop()) {
            providers.set(world, launch_desktop(), None);
            if let Some(address) = self.backend.address.clone() {
                std::thread::spawn(move || {
                    if !std::process::Command::new("gio")
                        .args(["launch", &path])
                        .status()
                        .is_ok_and(|s| s.success())
                    {
                        let _ = address.send(Reply::LaunchFailed);
                    }
                });
            }
        }
        if let Some(url) = providers.read(world, destination()) {
            providers.set(world, destination(), None);
            if let Some(address) = self.backend.address.clone() {
                std::thread::spawn(move || {
                    let mut cmd = if url == "firmware-updater" {
                        std::process::Command::new("firmware-updater")
                    } else {
                        let mut cmd = std::process::Command::new("xdg-open");
                        cmd.arg(url);
                        cmd
                    };
                    if !cmd.status().is_ok_and(|s| s.success()) {
                        let _ = address.send(Reply::LaunchFailed);
                    }
                });
            }
        }
        if providers.read(world, landing())
            && let Some(id) = providers.read(world, selected())
        {
            #[cfg(target_os = "linux")]
            if self.backend.detail.is_none()
                && matches!(
                    providers.read(world, app_details(id.clone())),
                    AsyncValue::Loading
                )
                && let Some(address) = self.backend.address.clone()
            {
                self.backend.detail_id += 1;
                let generation = self.backend.detail_id;
                self.backend.detail = Some(providers.begin(world, app_details(id.clone())));
                std::thread::spawn(move || {
                    let _ = address.send(Reply::Detail(generation, Box::new(linux::detail(id))));
                });
            }
            return;
        }
        let section = providers.read(world, section());
        #[cfg(target_os = "linux")]
        if section == Section::About
            && providers.read(world, contributors()).is_none()
            && let Some(address) = self.backend.address.clone()
        {
            providers.set(world, contributors(), Some(AsyncValue::Loading));
            std::thread::spawn(move || {
                let _ = address.send(Reply::Contributors(linux::contributors()));
            });
        }
        if matches!(section, Section::Addons | Section::About)
            || providers.read(world, direct()).is_some()
        {
            if self.backend.last.take().is_some() {
                self.backend.generation += 1;
            }
            return;
        }
        let term = providers.read(world, query());
        let key = (term.clone(), section, providers.read(world, refresh()));
        let backend = &mut self.backend;
        if backend.last.as_ref() != Some(&key) {
            let retry = backend.on_tab(section)
                && backend
                    .last
                    .as_ref()
                    .is_some_and(|previous| previous.2 != key.2);
            backend.last = Some(key);
            backend.generation += 1;
            backend.loading = true;
            backend.due = Some(
                host.now
                    + if term.is_empty() {
                        Duration::ZERO
                    } else {
                        Duration::from_millis(220)
                    },
            );
            if term.is_empty() && !retry {
                if let Some((items, error)) = backend.tabs.get(&section) {
                    backend.loading = false;
                    backend.due = None;
                    backend.load_icons(items, false);
                    providers.set(world, catalog(), items.clone());
                    providers.set(world, notice(), error.clone());
                    let visible = providers.read(world, results());
                    providers.set(world, search_request(), AsyncValue::Data(visible));
                    return;
                }
                if backend.pending_tabs.contains(&section) {
                    backend.due = None;
                }
            }
            providers.set(world, catalog(), vec![]);
            providers.set(world, notice(), String::new());
            providers.set(world, search_request(), AsyncValue::Loading);
            if let Some(id) = providers.read(world, selected()) {
                providers.invalidate(world, app_details(id));
            }
        }
        if let Some(due) = backend.due {
            if host.now < due {
                host.request_frame_at(due);
                return;
            }
            backend.due = None;
            #[cfg(target_os = "linux")]
            if let Some(worker) = &backend.worker
                && worker
                    .send((backend.generation, term.trim().into(), section))
                    .is_err()
            {
                backend.loading = false;
                providers.set(world, notice(), "Service stopped".into());
            }
        }
        if !backend.loading
            && let Some(id) = providers.read(world, selected())
            && matches!(
                providers.read(world, app_details(id.clone())),
                AsyncValue::Loading
            )
        {
            let data = providers
                .read(world, catalog())
                .into_iter()
                .find(|e| e.id == id)
                .map(AsyncValue::Data)
                .unwrap_or_else(|| AsyncValue::Error("Package unavailable".into()));
            providers.set(world, app_details(id), data);
        }
    }
}
