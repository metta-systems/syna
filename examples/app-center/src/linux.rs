//! Linux catalog and snapd transport. D-Bus, snapd and metadata lookup stay off the UI owner.
use {
    crate::model::*,
    futures_util::StreamExt,
    packagekit_zbus::{package_kit::PackageKitProxy, transaction::TransactionProxy},
    snapd_rs_artie::client::SnapdClient,
    std::{collections::BTreeMap, process::Command, time::Duration},
};

type Result<T> = std::result::Result<T, String>;

fn output(program: &str, args: &[&str]) -> Result<String> {
    let mut command = Command::new("timeout");
    command.args(["12", program]);
    // The global AppStream cache is read-only under strict confinement.
    if program == "appstreamcli"
        && let Some(data) = std::env::var_os("SNAP_USER_DATA")
        && let Some((subcommand, options)) = args.split_first()
    {
        let cache = std::path::PathBuf::from(data).join("appstream");
        std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
        command
            .arg(subcommand)
            .arg("--cachepath")
            .arg(cache)
            .args(options);
    } else {
        command.args(args);
    }
    let output = command
        .env("LC_ALL", "C.UTF-8")
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!("{program}: {}", output.status));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn entry(id: Package, name: String, section: Section) -> Entry {
    Entry {
        id,
        name,
        category: section,
        summary: String::new(),
        publisher: String::new(),
        version: String::new(),
        channel: String::new(),
        icon: "packages-app",
        image: None,
        validation: None,
        icon_url: None,
        size: 0,
        updated_at: None,
        installed_bytes: None,
        desktop_file: None,
        third_party: false,
        installed: false,
        system: false,
    }
}

fn store_entry(snap: snapd_rs_artie::StoreSnap, section: Section, installed: bool) -> Entry {
    let mut item = entry(
        Package::Snap(snap.name.clone()),
        snap.title.unwrap_or(snap.name.clone()),
        section,
    );
    item.installed = installed;
    item.icon_url = snap.icon;
    item.validation = snap.publisher.as_ref().and_then(|p| p.validation.clone());
    item.publisher = snap
        .publisher
        .and_then(|p| p.display_name.or(p.username))
        .unwrap_or_default();
    item.summary = snap.summary.unwrap_or_default();
    item.version = snap.version.unwrap_or_default();
    item.size = (snap.download_size.unwrap_or_default().max(0) as u64).div_ceil(1_000_000) as u32;
    item
}

// Like Ubuntu's SnapdCache, keep public category metadata for a day.
// Never persist user queries, installed state, or transaction data.
fn category_file(section: Section) -> Option<std::path::PathBuf> {
    let directory = std::env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".cache"))
        })?;
    Some(
        directory
            .join("syna-app-center")
            .join(format!("{section:?}.json")),
    )
}

fn read_category(path: &std::path::Path) -> Option<Vec<snapd_rs_artie::StoreSnap>> {
    let metadata = path.metadata().ok()?;
    if !metadata.is_file()
        || metadata.len() > 8 * 1024 * 1024
        || metadata.modified().ok()?.elapsed().ok()? >= Duration::from_secs(86400)
    {
        return None;
    }
    let stored: Vec<snapd_rs_artie::StoreSnap> =
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    (!stored.is_empty()).then_some(stored)
}

fn write_category(
    path: &std::path::Path,
    snaps: &[snapd_rs_artie::StoreSnap],
) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(path.parent().unwrap())?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = std::fs::File::create_new(&temp)?;
    let result = (|| {
        serde_json::to_writer(&mut file, snaps)?;
        file.flush()?;
        std::fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    result
}

async fn snaps(term: &str, section: Section) -> Result<Vec<Entry>> {
    let client = SnapdClient::new();
    let local = client.list_snaps().await.map_err(|e| e.to_string())?;
    let mut list = Vec::new();
    if section != Section::Manage {
        // This client appends the argument verbatim after /v2/find?q=.
        // Only a fixed category may introduce a second query parameter.
        let q = if term.is_empty() {
            format!("&category={}", section.slug())
        } else {
            form_urlencoded::byte_serialize(term.as_bytes()).collect()
        };
        let cache = (term.is_empty() && section != Section::Explore)
            .then(|| category_file(section))
            .flatten();
        let snaps = if let Some(items) = cache.as_deref().and_then(read_category) {
            items
        } else {
            let items = if let Some(picks) = bundle(section) {
                let needle = term.to_ascii_lowercase();
                futures_util::stream::iter(
                    picks.iter().copied().filter(|name| name.contains(&needle)),
                )
                .map(|name| client.find_snap_by_name(name))
                .buffered(6)
                .filter_map(|r| async move { r.ok().flatten() })
                .collect()
                .await
            } else {
                client.find_snaps(&q).await.map_err(|e| e.to_string())?
            };
            if !items.is_empty()
                && let Some(path) = cache
            {
                let _ = write_category(&path, &items[..items.len().min(80)]);
            }
            items
        };
        for snap in snaps
            .into_iter()
            .take(if section == Section::Explore && term.is_empty() {
                9
            } else {
                80
            })
        {
            let installed = local.iter().any(|s| s.name == snap.name);
            list.push(store_entry(snap, section, installed));
        }
    } else {
        for snap in local {
            let mut item = entry(
                Package::Snap(snap.name.clone()),
                snap.title.unwrap_or(snap.name.clone()),
                section,
            );
            item.installed = true;
            item.system = snap.apps.is_empty();
            item.installed_bytes = snap.installed_size;
            item.updated_at = snap
                .install_date
                .as_deref()
                .and_then(|date| chrono::DateTime::parse_from_rfc3339(date).ok())
                .map(|date| date.timestamp());
            if snap.name != "snap-store"
                && matches!(snap.type_, Some(snapd_rs_artie::types::SnapType::App))
            {
                item.desktop_file = snap
                    .apps
                    .iter()
                    .filter_map(|app| app.desktop_file.as_ref())
                    .find(|file| {
                        let path = std::path::Path::new(file);
                        path.parent()
                            == Some(std::path::Path::new("/var/lib/snapd/desktop/applications"))
                            && file.ends_with(".desktop")
                            && path.is_file()
                    })
                    .cloned();
            }
            item.publisher = snap
                .publisher
                .and_then(|p| p.display_name.or(p.username))
                .unwrap_or_default();
            item.summary = snap.summary.unwrap_or_default();
            item.version = snap.version.unwrap_or_default();
            item.channel = snap.channel.or(snap.tracking_channel).unwrap_or_default();
            item.size =
                ((snap.installed_size.unwrap_or_default() as f64) / 1_000_000.).round() as u32;
            list.push(item);
        }
    }
    for item in &mut list {
        if let Package::Snap(name) = &item.id
            && item.installed
        {
            item.image = client
                .get_snap_icon(name)
                .await
                .ok()
                .and_then(|b| syna::assets::decode_png(&b).ok())
                .or_else(|| {
                    if !name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                    {
                        return None;
                    }
                    let bytes =
                        std::fs::read(format!("/snap/{name}/current/meta/gui/icon.png")).ok()?;
                    syna::assets::decode_png(&bytes).ok()
                });
        }
    }
    Ok(list)
}

fn field<'a>(record: &'a str, key: &str) -> Option<&'a str> {
    record
        .lines()
        .find_map(|line| line.strip_prefix(key))
        .map(str::trim)
}

fn metadata(term: &str, section: Section) -> Result<BTreeMap<String, Entry>> {
    let text = output("appstreamcli", &["search", "--", term])?;
    let roots = icon_roots();
    let mut apps = BTreeMap::new();
    for record in text.split("\n---\n") {
        if record.contains("[desktop-application]")
            && let Some(package) = field(record, "Package: ")
        {
            apps.insert(
                package.to_owned(),
                component(record, package, section, &roots),
            );
            if apps.len() == 80 {
                break;
            }
        }
    }
    Ok(apps)
}

fn icon_roots() -> Vec<std::path::PathBuf> {
    std::fs::read_dir("/var/lib/swcatalog/icons")
        .into_iter()
        .flatten()
        .flatten()
        .map(|d| d.path().join("64x64"))
        .collect()
}

fn component(record: &str, package: &str, section: Section, roots: &[std::path::PathBuf]) -> Entry {
    let mut item = entry(
        Package::Deb(package.into()),
        field(record, "Name: ").unwrap_or(package).into(),
        section,
    );
    item.summary = field(record, "Summary: ").unwrap_or_default().into();
    item.publisher = field(record, "Developer: ").unwrap_or("Ubuntu").into();
    if let Some(icon) = field(record, "Icon: ").filter(|icon| !icon.contains('/')) {
        // AppStream cached icons have a package prefix. Prefer the installed
        // stock icon before falling back to the catalog raster.
        let stock = icon.strip_suffix(".png").unwrap_or(icon);
        let stock = stock
            .strip_prefix(package)
            .and_then(|s| s.strip_prefix('_'))
            .unwrap_or(stock);
        static THEME: std::sync::OnceLock<syna_yaru::Icons> = std::sync::OnceLock::new();
        let theme = THEME.get_or_init(|| syna_yaru::Resources::installed().icons());
        item.image = theme
            .lookup(stock)
            .or_else(|| {
                let scalable = std::path::Path::new("/usr/share/icons/hicolor/scalable/apps")
                    .join(format!("{stock}.svg"));
                syna::assets::decode_svg_icon(&std::fs::read(scalable).ok()?, 40).ok()
            })
            .or_else(|| {
                roots.iter().find_map(|root| {
                    syna::assets::decode_png(&std::fs::read(root.join(icon)).ok()?).ok()
                })
            });
    }
    item
}

// A package can ship several launchers. Use the same deterministic
// component ID ordering as AppstreamService._index on GitHub main.
fn installed_components(text: &str) -> BTreeMap<&str, &str> {
    let mut records = BTreeMap::new();
    for record in text.split("\n---\n") {
        let Some(package) = field(record, "Package: ") else {
            continue;
        };
        let key = |record: &str| {
            field(record, "Identifier: ")
                .unwrap_or_default()
                .to_lowercase()
        };
        let current = records.entry(package).or_insert(record);
        if key(record) < key(current) {
            *current = record;
        }
    }
    records
}

async fn debs(term: &str, section: Section) -> Result<Vec<Entry>> {
    if section == Section::Manage {
        return installed_debs().await;
    }
    if term.is_empty() {
        // Category feeds contain only Snaps. Debs join explicit searches.
        return Ok(Vec::new());
    }
    let mut apps = metadata(term, section)?;
    if apps.is_empty() {
        return Ok(vec![]);
    }
    let names: Vec<_> = apps.keys().cloned().collect();
    let packages = resolve(&names, Query::Packages)
        .await
        .map_err(|e| e.to_string())?;
    for (name, version, installed) in packages {
        if let Some(item) = apps.get_mut(&name)
            && !item.installed
        {
            item.version = version;
            item.installed = installed;
        }
    }
    Ok(apps
        .into_values()
        .filter(|item| !item.version.is_empty())
        .collect())
}

fn manual_third_party(id: &str) -> bool {
    id.split(';')
        .nth(3)
        .and_then(|data| data.strip_prefix("manual:"))
        .is_some_and(|origin| !origin.starts_with("ubuntu"))
}

async fn installed_debs() -> Result<Vec<Entry>> {
    let components = output("appstreamcli", &["search", "--", "*"])?;
    let records = installed_components(&components);
    let releases = repository_releases().map_err(|e| e.to_string())?;
    let roots = icon_roots();
    let installed = query_kit(&[], Query::Installed)
        .await
        .map_err(|e| e.to_string())?;
    let mut candidates = Vec::new();
    let mut apps = BTreeMap::new();
    for (_, id, summary) in installed.packages {
        let Some((name, rest)) = id.split_once(';') else {
            continue;
        };
        let version = rest.split(';').next().unwrap_or_default();
        let mut item = if let Some(dates) = releases.get(name) {
            let Some(record) = records.get(name) else {
                continue;
            };
            let mut item = component(record, name, Section::Manage, &roots);
            item.updated_at = dates.get(version).or_else(|| dates.values().max()).copied();
            item
        } else if manual_third_party(&id) {
            candidates.push(id.clone());
            let mut item = entry(Package::Deb(name.into()), name.into(), Section::Manage);
            item.third_party = true;
            item
        } else {
            continue;
        };
        item.version = version.into();
        item.summary = summary;
        item.installed = true;
        apps.insert(id, item);
    }
    // A confined desktop app cannot inspect the host's dpkg file lists.
    if !candidates.is_empty() {
        let files = query_kit(&candidates, Query::Files)
            .await
            .map_err(|e| e.to_string())?;
        apps.retain(|id, entry| !entry.third_party || files.launchers.contains(id));
    }
    let ids: Vec<_> = apps.keys().cloned().collect();
    if !ids.is_empty() {
        let details = query_kit(&ids, Query::Details)
            .await
            .map_err(|e| e.to_string())?;
        for (id, bytes) in details.sizes {
            if let Some(item) = apps.get_mut(&id) {
                item.installed_bytes = Some(bytes);
                item.size = bytes.div_ceil(1_000_000) as u32;
            }
        }
    }
    Ok(apps.into_values().collect())
}

#[derive(Default)]
struct KitReply {
    packages: Vec<(u32, String, String)>,
    launchers: std::collections::HashSet<String>,
    sizes: BTreeMap<String, u64>,
    local: Option<String>,
}

enum Query {
    Installed,
    Files,
    Details,
    Local,
    Packages,
    Codecs,
    Updates,
}

async fn resolve(names: &[String], query: Query) -> zbus::Result<Vec<(String, String, bool)>> {
    let mut rows = vec![];
    for (info, id, _) in query_kit(names, query).await?.packages {
        // PK_INFO_ENUM_BLOCKED includes phased updates.
        if info != 9
            && let Some((name, version)) = id.split_once(';')
        {
            rows.push((
                name.into(),
                version.split(';').next().unwrap_or_default().into(),
                info == 1,
            ));
        }
    }
    rows.sort_unstable();
    rows.dedup();
    Ok(rows)
}

async fn query_kit(names: &[String], query: Query) -> zbus::Result<KitReply> {
    let bus = zbus::Connection::system().await?;
    let kit = PackageKitProxy::new(&bus).await?;
    let path = kit.create_transaction().await?;
    let transaction = TransactionProxy::builder(&bus)
        .destination("org.freedesktop.PackageKit")?
        .path(path)?
        .build()
        .await?;
    let mut signals = transaction.inner().receive_all_signals().await?;
    let values = names.iter().map(String::as_str).collect::<Vec<_>>();
    match query {
        // PK_FILTER_ENUM_INSTALLED and PK_FILTER_ENUM_ARCH.
        Query::Installed => transaction.get_packages((1 << 2) | (1 << 18)).await?,
        Query::Files => transaction.get_files(&values).await?,
        Query::Details => transaction.get_details(&values).await?,
        Query::Local => transaction.get_details_local(&values).await?,
        Query::Updates => transaction.get_updates(0).await?,
        Query::Codecs => transaction.what_provides(0, &values).await?,
        Query::Packages => transaction.resolve(0, &values).await?,
    }
    let mut reply = KitReply::default();
    while let Some(signal) = signals.next().await {
        match signal.header().member().map(|name| name.as_str()) {
            Some("Package") => reply.packages.push(signal.body().deserialize()?),
            Some("Packages") => {
                let rows: Vec<(u32, String, String)> = signal.body().deserialize()?;
                reply.packages.extend(rows);
            }
            Some("Files") => {
                let (id, files): (String, Vec<String>) = signal.body().deserialize()?;
                if files.iter().any(|path| {
                    path.starts_with("/usr/share/applications/") && path.ends_with(".desktop")
                }) {
                    reply.launchers.insert(id);
                }
            }
            Some("Details") => {
                let mut fields: std::collections::HashMap<String, zbus::zvariant::OwnedValue> =
                    signal.body().deserialize()?;
                if let Some(id) = fields
                    .remove("package-id")
                    .and_then(|v| String::try_from(v).ok())
                {
                    if matches!(query, Query::Local) {
                        let description = fields
                            .remove("description")
                            .and_then(|v| String::try_from(v).ok())
                            .unwrap_or_default();
                        let mut parts = id.split(';');
                        if let (Some(name), Some(version), Some(arch)) =
                            (parts.next(), parts.next(), parts.next())
                        {
                            reply.local = Some(format!(
                                "Package: {name}\nVersion: {version}\nArchitecture: {arch}\nDescription: {description}"
                            ));
                        }
                    }
                    if let Some(bytes) = fields.remove("size").and_then(|v| u64::try_from(v).ok()) {
                        reply.sizes.insert(id, bytes);
                    }
                }
            }
            Some("Finished") => {
                let (status, _): (u32, u32) = signal.body().deserialize()?;
                if status == 1 {
                    return Ok(reply);
                }
                break;
            }
            _ => {}
        }
    }
    Err(zbus::Error::Failure("PackageKit lookup failed".into()))
}

pub fn lookup(term: &str, section: Section) -> (Vec<Entry>, String) {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return (vec![], "Package services unavailable".into());
    };
    let mut items = Vec::new();
    let mut errors = Vec::new();
    runtime.block_on(async {
        let limit = Duration::from_secs(12);
        let (snap, deb) = futures_util::future::join(
            tokio::time::timeout(limit, snaps(term, section)),
            tokio::time::timeout(limit, debs(term, section)),
        )
        .await;
        for (source, result) in [("Snap", snap), ("Deb", deb)] {
            match result {
                Ok(Ok(entries)) => items.extend(entries),
                error => {
                    eprintln!("{source} lookup: {error:?}");
                    errors.push(format!("{source} unavailable"));
                }
            }
        }
    });
    (items, errors.join(" · "))
}

// Deep links use the component ID for a Deb and the store name for a Snap.
// Resolve them independently of the search text and the mounted result page.
pub fn detail(key: Package) -> Result<Entry> {
    let mut entry = lookup_detail(key)?;
    if entry.image.is_none()
        && let Some(url) = &entry.icon_url
    {
        entry.image = download_icon(&icon_agent(), url);
    }
    Ok(entry)
}

fn lookup_detail(key: Package) -> Result<Entry> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(12), async {
            let section = Section::Explore;
            match key {
                Package::Snap(name) => {
                    let client = SnapdClient::new();
                    let snap = client
                        .find_snap_by_name(&name)
                        .await
                        .map_err(|e| e.to_string())?
                        .ok_or("Unknown Snap")?;
                    let mut item = store_entry(snap, section, client.get_snap(&name).await.is_ok());
                    if item.installed {
                        item.image = client
                            .get_snap_icon(&name)
                            .await
                            .ok()
                            .and_then(|b| syna::assets::decode_png(&b).ok());
                    }
                    Ok(item)
                }
                Package::Deb(name) => {
                    let mut apps = metadata(&name, section)?;
                    let mut item = if let Some(item) = apps.remove(&name) {
                        item
                    } else {
                        let component = output("appstreamcli", &["get", "--", &name])?;
                        let pkg =
                            field(&component, "Package: ").ok_or("Unknown AppStream component")?;
                        metadata(pkg, section)?
                            .remove(pkg)
                            .ok_or("Unknown package")?
                    };
                    let Package::Deb(pkg) = &item.id else {
                        unreachable!()
                    };
                    let (_, version, installed) =
                        resolve(std::slice::from_ref(pkg), Query::Packages)
                            .await
                            .map_err(|e| e.to_string())?
                            .into_iter()
                            .max_by_key(|(_, _, installed)| *installed)
                            .ok_or("Package unavailable")?;
                    item.version = version;
                    item.installed = installed;
                    Ok(item)
                }
            }
        })
        .await
        .map_err(|_| "Package lookup timed out".to_string())?
    })
}

pub async fn local_deb(path: &str) -> Result<String> {
    let file = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
    if !file.is_file() {
        return Err("Expected a file".into());
    }
    let path = file.to_str().ok_or("Invalid path")?;
    if let Ok(metadata) = output(
        "dpkg-deb",
        &[
            "--field",
            path,
            "Package",
            "Version",
            "Architecture",
            "Maintainer",
            "Description",
        ],
    ) {
        return Ok(metadata);
    }
    kit_local_file(path).await
}

async fn kit_local_file(path: &str) -> Result<String> {
    tokio::time::timeout(
        Duration::from_secs(12),
        query_kit(&[path.into()], Query::Local),
    )
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?
    .local
    .ok_or_else(|| "No local package metadata".into())
}

#[path = "drivers.rs"]
mod drivers;

fn local_inspection(path: &str, mut text: String, installed: Option<&str>) -> Result<Inspection> {
    let name = field(&text, "Package: ").ok_or("Missing package name")?;
    let version = field(&text, "Version: ").ok_or("Missing package version")?;
    let mut changes = vec![];
    if installed != Some(version) {
        changes.push(Change::LocalDeb(path.to_owned()));
    }
    if let Some(current) = installed {
        changes.push(Change::Remove(Package::Deb(name.to_owned())));
        text.push_str(&format!("\nInstalled · {current}"));
    }
    Ok(Inspection { text, changes })
}

pub fn inspect_page(page: &Page) -> Result<Inspection> {
    match page {
        Page::Local(path) => {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?;
            let text = runtime.block_on(local_deb(path))?;
            let name = field(&text, "Package: ").ok_or("Missing package name")?;
            if !name.bytes().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'-' | b'+')
            }) || name.is_empty()
            {
                return Err("Invalid package name".into());
            }
            let status = runtime
                .block_on(async {
                    tokio::time::timeout(
                        Duration::from_secs(12),
                        resolve(&[name.into()], Query::Packages),
                    )
                    .await
                })
                .map_err(|e| e.to_string())?
                .map_err(|e| e.to_string())?;
            let installed = status
                .iter()
                .find(|row| row.0 == name && row.2)
                .map(|row| row.1.as_str());
            local_inspection(path, text, installed)
        }
        Page::Drivers => drivers::inspect(),
        Page::Tools => Ok(Inspection::default()),
        Page::Media | Page::Codecs(_) => {
            let resources = match page {
                Page::Codecs(items) => items.iter().map(|(_, id)| id.clone()).collect::<Vec<_>>(),
                _ => vec![
                    "ubuntu-restricted-addons".into(),
                    "gstreamer1.0-fdkaac".into(),
                ],
            };
            if resources.is_empty() {
                return Ok(Inspection::default());
            }
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?;
            let rows = runtime
                .block_on(async {
                    tokio::time::timeout(
                        Duration::from_secs(12),
                        resolve(
                            &resources,
                            if matches!(page, Page::Codecs(_)) {
                                Query::Codecs
                            } else {
                                Query::Packages
                            },
                        ),
                    )
                    .await
                })
                .map_err(|e| e.to_string())?
                .map_err(|e| e.to_string())?;
            let changes = rows
                .iter()
                .filter(|(_, _, installed)| !installed)
                .map(|(name, _, _)| Change::Install(Package::Deb(name.clone()), None))
                .collect();
            let text = rows
                .into_iter()
                .map(|(name, version, installed)| {
                    format!(
                        "{name} {version} · {}",
                        if installed { "Installed" } else { "Available" }
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Inspection { text, changes })
        }
    }
}

#[test]
#[ignore = "requires Ubuntu package services"]
fn ubuntu_catalog() {
    let (entries, error) = lookup("vlc", Section::Explore);
    println!("lookup: {error}");
    for entry in &entries {
        println!("{} {} {}", entry.id, entry.name, entry.version);
    }
    assert!(entries.iter().any(|e| e.id == Package::Deb("vlc".into())));
    assert!(entries.iter().any(|e| e.id == Package::Snap("vlc".into())));
    let deb = detail(Package::Deb("org.videolan.vlc".into())).unwrap();
    let snap = detail(Package::Snap("vlc".into())).unwrap();
    assert_eq!(deb.name, snap.name);
    assert_ne!(deb.id, snap.id);
    assert!(!deb.version.is_empty() && !snap.version.is_empty());
}

#[test]
#[ignore = "requires Ubuntu package services and ubuntu-drivers"]
fn ubuntu_inspections() {
    let media = inspect_page(&Page::Media).unwrap().text;
    let lines: std::collections::BTreeSet<_> = media.lines().collect();
    assert_eq!(lines.len(), media.lines().count());
    assert!(media.contains("ubuntu-restricted-addons") || media.contains("gstreamer1.0-fdkaac"));
    let drivers = inspect_page(&Page::Drivers).unwrap().text;
    println!(
        "Media packages {media}, driver output {} bytes",
        drivers.len()
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    assert!(runtime.block_on(local_deb("/dev/null")).is_err());
    if let Some(path) = std::env::var_os("SYNA_TEST_DEB") {
        let path = path.to_str().unwrap();
        let metadata = runtime.block_on(local_deb(path)).unwrap();
        let service = runtime.block_on(kit_local_file(path)).unwrap();
        for key in ["Package: ", "Version: ", "Architecture: "] {
            assert_eq!(field(&metadata, key), field(&service, key));
        }
        let _ = inspect_page(&Page::Local(path.into())).unwrap();
        assert!(metadata.contains("Package: ") && metadata.contains("Version: "));
    }
}

pub struct IconBatch {
    pub preload: bool,
    pub urls: Vec<String>,
}

fn icon_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(6)))
        .build()
        .into()
}

fn download_icon(agent: &ureq::Agent, url: &str) -> Option<syna::core::Bitmap> {
    if !url.starts_with("https://dashboard.snapcraft.io/site_media/appmedia/") {
        return None;
    }
    let bytes = agent
        .get(url)
        .call()
        .ok()?
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_vec()
        .ok()?;
    // Bound decoded memory independently of the compressed body size.
    let width = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
    let height = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
    if width.max(height) > 1024 {
        return None;
    }
    syna::assets::decode_png(&bytes).ok()
}

// Load artwork independently of search. Each lane drops its superseded queue
// after the current request and reuses connections and decoded icons.
pub fn icon_workers(
    address: syna::messaging::Messenger<crate::Reply>,
) -> [std::sync::mpsc::Sender<IconBatch>; 4] {
    let agent = icon_agent();
    std::array::from_fn(|_| {
        let agent = agent.clone();
        let address = address.clone();
        let (send, receive) = std::sync::mpsc::channel::<IconBatch>();
        std::thread::spawn(move || {
            let mut cache = syna::assets::BitmapCache::new(8 * 1024 * 1024);
            let mut active = std::collections::VecDeque::new();
            let mut preload = std::collections::VecDeque::new();
            loop {
                let batch = if active.is_empty() && preload.is_empty() {
                    match receive.recv() {
                        Ok(batch) => Some(batch),
                        Err(_) => return,
                    }
                } else {
                    match receive.try_recv() {
                        Ok(batch) => Some(batch),
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                        Err(std::sync::mpsc::TryRecvError::Empty) => None,
                    }
                };
                if let Some(batch) = batch {
                    if batch.preload {
                        preload.extend(batch.urls)
                    } else {
                        active = batch.urls.into();
                    }
                    continue;
                }
                let Some(url) = active.pop_front().or_else(|| preload.pop_front()) else {
                    continue;
                };
                let bitmap = cache.get(&url).cloned().or_else(|| {
                    let icon = download_icon(&agent, &url)?;
                    cache.insert(url.clone(), icon.clone()).ok()?;
                    Some(icon)
                });
                if let Some(icon) = bitmap
                    && address.send(crate::Reply::Icon(url, icon)).is_err()
                {
                    return;
                }
            }
        });
        send
    })
}

#[test]
#[ignore = "requires snapd and Snap Store artwork"]
fn ubuntu_featured() {
    let (entries, error) = lookup("", Section::Explore);
    assert!(error.is_empty(), "{error}");
    assert_eq!(entries.len(), 9);
    let agent = icon_agent();
    for entry in &entries {
        let url = entry.icon_url.as_deref().unwrap();
        println!("{} {:?} {url}", entry.name, entry.validation);
        assert!(download_icon(&agent, url).is_some());
    }
}

// Ubuntu's AppStream pool reads DEP-11 catalogs. appstreamcli also sees
// local metainfo, which belongs in Installed apps but not in distro updates.
type Releases = BTreeMap<String, BTreeMap<String, i64>>;

// Read only DEP-11 package names and release timestamps. AppStream handles
// the localized component data and icon selection separately.
fn read_releases(reader: impl std::io::BufRead, packages: &mut Releases) -> std::io::Result<()> {
    let mut package = None;
    let mut version = None;
    let mut releases = false;
    for line in reader.lines() {
        let line = line?;
        if line == "---" {
            releases = false;
            version = None;
            package = None;
        }
        if let Some(name) = line.strip_prefix("Package: ") {
            package = Some(name.trim().to_owned());
            packages.entry(name.trim().to_owned()).or_default();
        }
        if !line.starts_with([' ', '-']) {
            releases = line == "Releases:";
            version = None;
        }
        if !releases {
            continue;
        }
        if let Some(value) = line.strip_prefix("- version: ") {
            version = Some(value.trim_matches(['\'', '"']).to_owned());
        } else if let Some(value) = line.strip_prefix("  unix-timestamp: ")
            && let Some(name) = &package
            && let Some(version) = version.take()
            && let Ok(timestamp) = value.trim().parse::<i64>()
        {
            packages
                .get_mut(name)
                .unwrap()
                .entry(version)
                .and_modify(|t| *t = (*t).max(timestamp))
                .or_insert(timestamp);
        }
    }
    Ok(())
}

fn repository_releases() -> std::io::Result<Releases> {
    let mut packages = Releases::new();
    for file in std::fs::read_dir("/var/lib/swcatalog/yaml")? {
        let path = file?.path();
        if !path.to_string_lossy().ends_with(".yml.gz") {
            continue;
        }
        let reader = flate2::read::MultiGzDecoder::new(std::fs::File::open(path)?);
        read_releases(std::io::BufReader::new(reader), &mut packages)?;
    }
    Ok(packages)
}

pub fn updates_available() -> Offers {
    let mut report = Offers::default();
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        report.errors.push("Package services".into());
        return report;
    };
    let (snaps, debs) = runtime.block_on(async {
        let client = SnapdClient::new();
        let limit = Duration::from_secs(30);
        futures_util::future::join(
            tokio::time::timeout(limit, client.find_snaps("&select=refresh")),
            tokio::time::timeout(limit, resolve(&[], Query::Updates)),
        )
        .await
    });
    match snaps {
        Ok(Ok(snaps)) => {
            // The store cannot refresh itself while running.
            for snap in snaps {
                if snap.name != "snap-store"
                    && let Some(version) = snap.version
                {
                    report.versions.insert(Package::Snap(snap.name), version);
                }
            }
        }
        error => {
            eprintln!("Snap update check: {error:?}");
            report.errors.push("Snap".into());
        }
    }
    match debs {
        Ok(Ok(rows)) => {
            for (name, version, _) in rows {
                report.versions.insert(Package::Deb(name), version);
            }
        }
        error => {
            eprintln!("Deb update check: {error:?}");
            report.errors.push("Deb".into());
        }
    }
    report
}

#[test]
#[ignore = "requires Ubuntu package services"]
fn ubuntu_updates() {
    let report = updates_available();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let (inventory, error) = lookup("", Section::Manage);
    assert!(error.is_empty(), "{error}");
    let debs: Vec<_> = inventory
        .iter()
        .filter(|e| matches!(e.id, Package::Deb(_)))
        .collect();
    println!(
        "{} Debs, {} third-party, {} with sizes",
        debs.len(),
        debs.iter().filter(|e| e.third_party).count(),
        debs.iter().filter(|e| e.installed_bytes.is_some()).count()
    );
    assert!(debs.iter().any(|e| e.installed_bytes.is_some()));
    for entry in &inventory {
        if let Some(target) = report.versions.get(&entry.id) {
            println!(
                "{} {} {} → {}",
                entry.id, entry.channel, entry.version, target
            );
        }
    }
}

#[test]
fn category_cache_ignores_corruption_and_expiration() {
    let path = std::env::temp_dir().join(format!("syna-category-{}.json", std::process::id()));
    let snap = serde_json::from_str(r#"{"name":"sample"}"#).unwrap();
    write_category(&path, &[snap]).unwrap();
    assert_eq!(read_category(&path).unwrap()[0].name, "sample");
    std::fs::File::open(&path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH)
        .unwrap();
    assert!(read_category(&path).is_none());
    std::fs::write(&path, b"broken").unwrap();
    assert!(read_category(&path).is_none());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn installed_component_is_stable_across_launcher_order() {
    let main = "Identifier: org.example.Editor [desktop-application]\nPackage: editor";
    let extra = "Identifier: tools.desktop [desktop-application]\nPackage: editor";
    for pair in [[main, extra], [extra, main]] {
        assert_eq!(installed_components(&pair.join("\n---\n"))["editor"], main);
    }
}

#[test]
fn releases_stay_with_their_package_and_version() {
    let mut packages = Releases::new();
    read_releases("Package: editor\nReleases:\n- version: '1.0'\n  unix-timestamp: 10\n- version: 2.0\n  unix-timestamp: 20\n---\nPackage: fonts\n".as_bytes(),&mut packages).unwrap();
    assert_eq!(packages["editor"]["1.0"], 10);
    assert_eq!(packages["editor"]["2.0"], 20);
    assert!(packages["fonts"].is_empty());
}

fn screenshot(agent: &ureq::Agent, url: &str) -> Option<syna::core::Bitmap> {
    if !url.starts_with("https://dashboard.snapcraft.io/site_media/appmedia/")
        && !url.starts_with("https://appstream.ubuntu.com/media/")
    {
        return None;
    }
    let bytes = agent
        .get(url)
        .call()
        .ok()?
        .body_mut()
        .with_config()
        .limit(8 * 1024 * 1024)
        .read_to_vec()
        .ok()?;
    decode_screenshot(&bytes)
}

fn decode_screenshot(bytes: &[u8]) -> Option<syna::core::Bitmap> {
    use zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
    if bytes.starts_with(b"\x89PNG") {
        let width = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
        let height = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
        if width.max(height) > 2560 {
            return None;
        }
        return syna::assets::decode_png(bytes).ok();
    }
    let options = DecoderOptions::default()
        .set_max_width(2560)
        .set_max_height(2560)
        .jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut jpeg = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    let pixels = jpeg.decode().ok()?;
    let (width, height) = jpeg.dimensions()?;
    if pixels.len() != width * height * 4 {
        return None;
    }
    Some(syna::core::Bitmap {
        width: width as u16,
        height: height as u16,
        pixels: pixels.into(),
    })
}

fn snap_product(data: &serde_json::Value) -> (Product, Vec<String>) {
    let snap = &data["snap"];
    let mut product = Product {
        description: snap["description"]
            .as_str()
            .unwrap_or_default()
            .lines()
            .map(|line| {
                let text = line
                    .strip_prefix("* ")
                    .map_or_else(|| line.to_owned(), |body| format!("• {body}"));
                if text.matches("**").count() >= 2 {
                    text.replace("**", "")
                } else {
                    text
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        license: snap["license"].as_str().unwrap_or_default().into(),
        website: snap["website"].as_str().unwrap_or_default().into(),
        classic: snap["confinement"] == "classic",
        snap_id: data["snap-id"].as_str().unwrap_or_default().into(),
        ..Default::default()
    };
    for row in data["channel-map"].as_array().into_iter().flatten() {
        if let (Some(channel), Some(version)) =
            (row["channel"]["name"].as_str(), row["version"].as_str())
        {
            product.channels.push((channel.into(), version.into()));
        }
    }
    let urls = snap["media"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["type"] == "screenshot")
        .filter_map(|item| item["url"].as_str().map(String::from))
        .take(5)
        .collect();
    (product, urls)
}

fn deb_product(name: &str) -> Result<(Product, Vec<String>)> {
    let records = output("appstreamcli", &["search", "--details", "--", name])?;
    let record = *installed_components(&records)
        .get(name)
        .ok_or("Unknown package")?;
    let description = record
        .split_once("Description:")
        .map(|(_, text)| {
            text.lines()
                .skip(1)
                .take_while(|line| line.starts_with(' ') || line.is_empty())
                .map(str::trim)
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    let urls = record
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("https://appstream.ubuntu.com/media/"))
        .take(5)
        .map(String::from)
        .collect();
    Ok((
        Product {
            description,
            license: field(record, "License: ").unwrap_or_default().into(),
            website: field(record, "Homepage: ").unwrap_or_default().into(),
            ..Default::default()
        },
        urls,
    ))
}

pub fn product_info(key: &Package, mut publish: impl FnMut(Product) -> bool) -> Result<()> {
    let agent = icon_agent();
    let (mut product, urls) = match key {
        Package::Snap(name) => {
            let url = format!(
                "https://api.snapcraft.io/v2/snaps/info/{name}?fields=confinement,media,license,description,website,version,revision"
            );
            let body = agent
                .get(url)
                .header("Snap-Device-Series", "16")
                .call()
                .map_err(|e| e.to_string())?
                .body_mut()
                .with_config()
                .limit(2 * 1024 * 1024)
                .read_to_vec()
                .map_err(|e| e.to_string())?;
            let data = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
            let (mut product, urls) = snap_product(&data);
            if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                && let Ok(Ok(snap)) = runtime.block_on(async {
                    tokio::time::timeout(Duration::from_secs(3), SnapdClient::new().get_snap(name))
                        .await
                })
            {
                product.revision = snap.revision.and_then(|r| r.0.try_into().ok());
            }
            (product, urls)
        }
        Package::Deb(name) => deb_product(name)?,
    };
    if !publish(product.clone()) {
        return Ok(());
    }
    let mut bytes = 0;
    for url in urls {
        if let Some(bitmap) = screenshot(&agent, &url) {
            bytes += bitmap.pixels.len();
            if bytes > 48 * 1024 * 1024 {
                break;
            }
            product.images.push(bitmap);
            if !publish(product.clone()) {
                break;
            }
        }
    }
    Ok(())
}

#[test]
fn product_keeps_channel_versions_and_only_gallery_media() {
    let (product, urls) = snap_product(&serde_json::json!({
        "snap-id":"xyz",
        "snap":{"description":"* **Fast**\n\nOffline", "license":"MIT",
                "media":[{"type":"icon","url":"icon"},{"type":"screenshot","url":"screen"}]},
        "channel-map":[{"channel":{"name":"latest/stable"},"version":"2.0"},{}]
    }));
    assert_eq!(product.description, "• Fast\n\nOffline");
    assert_eq!(
        product.channels,
        [("latest/stable".to_owned(), "2.0".to_owned())]
    );
    assert_eq!(product.snap_id, "xyz");
    assert_eq!(urls, ["screen"]);
}

#[test]
fn local_deb_offers_removal_only_for_an_installed_package() {
    let inspect = |version| {
        local_inspection("sample.deb", "Package: test\nVersion: 2".into(), version)
            .unwrap()
            .changes
    };
    let install = Change::LocalDeb("sample.deb".into());
    let remove = Change::Remove(Package::Deb("test".into()));
    assert_eq!(inspect(None), std::slice::from_ref(&install));
    assert_eq!(inspect(Some("2")), std::slice::from_ref(&remove));
    assert_eq!(inspect(Some("1")), [install, remove]);
}

// snapd-rs-artie 0.2.2 cannot set the interaction header on POST.
// Use the same socket as the typed client. PolicyKit decides whether to prompt.
pub async fn snap_request(
    path: &str,
    body: Option<serde_json::Value>,
) -> Result<serde_json::Value> {
    use {
        http_body_util::{BodyExt, Full, Limited},
        hyper::body::Bytes,
    };
    let socket = tokio::net::UnixStream::connect("/run/snapd.socket")
        .await
        .map_err(|e| e.to_string())?;
    let (mut client, connection) =
        hyper::client::conn::http1::handshake(hyper_util::rt::TokioIo::new(socket))
            .await
            .map_err(|e| e.to_string())?;
    tokio::spawn(connection);
    let (builder, bytes) = match body {
        Some(body) => (
            hyper::Request::post(path).header("X-Allow-Interaction", "true"),
            Bytes::from(body.to_string()),
        ),
        None => (hyper::Request::get(path), Bytes::new()),
    };
    let request = builder
        .header("Host", "localhost")
        .header("Content-Type", "application/json")
        .body(Full::new(bytes))
        .map_err(|e| e.to_string())?;
    let response = client
        .send_request(request)
        .await
        .map_err(|e| e.to_string())?;
    let status = response.status();
    let data = Limited::new(response.into_body(), 4 * 1024 * 1024)
        .collect()
        .await
        .map_err(|e| e.to_string())?
        .to_bytes();
    let reply: serde_json::Value = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    if !status.is_success() || reply["type"] == "error" {
        return Err(format!(
            "snapd {status} · {}",
            reply["result"]["message"]
                .as_str()
                .unwrap_or("Request failed")
        ));
    }
    Ok(reply)
}

// StoreSnap omits common-ids. Ask snapd for AppStream IDs before falling
// back to the package name. Display titles alone do not identify packages.
fn snap_matches(field: &str, value: &str) -> Option<serde_json::Value> {
    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair(field, value)
        .finish();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    runtime.block_on(async {
        tokio::time::timeout(
            Duration::from_secs(8),
            snap_request(&format!("/v2/find?{query}"), None),
        )
        .await
        .ok()?
        .ok()
    })
}

pub fn alternate_format(key: &Package) -> Option<Entry> {
    match key {
        Package::Snap(name) => {
            if let Some(matches) = snap_matches("name", name)
                && let Some(snap) = matches["result"]
                    .as_array()?
                    .iter()
                    .find(|row| row["name"] == *name)
            {
                for id in snap["common-ids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|id| id.as_str())
                    .take(4)
                {
                    if let Ok(record) = output("appstreamcli", &["get", "--", id])
                        && record.contains("[desktop-application]")
                        && let Some(package) = field(&record, "Package: ")
                        && let Ok(entry) = detail(Package::Deb(package.into()))
                    {
                        return Some(entry);
                    }
                }
            }
            detail(Package::Deb(name.clone())).ok()
        }
        Package::Deb(name) => {
            let records = output("appstreamcli", &["search", "--", name]).ok()?;
            let record = *installed_components(&records).get(name.as_str())?;
            if !record.contains("[desktop-application]") {
                return None;
            }
            let id = field(record, "Identifier: ")?.split_whitespace().next()?;
            if let Some(matches) = snap_matches("common-id", id)
                && let Some(snap) = matches["result"]
                    .as_array()?
                    .iter()
                    .filter(|row| {
                        row["common-ids"]
                            .as_array()
                            .is_some_and(|ids| ids.iter().any(|v| v == id))
                    })
                    .filter_map(|row| row["name"].as_str())
                    .min()
            {
                return detail(Package::Snap(snap.into())).ok();
            }
            detail(Package::Snap(name.clone())).ok()
        }
    }
}

#[test]
#[ignore = "requires snapd and AppStream"]
fn ubuntu_format_switch_uses_package_identity() {
    let deb = Package::Deb("vlc".into());
    let snap = Package::Snap("vlc".into());
    assert_eq!(alternate_format(&snap).unwrap().id, deb);
    assert_eq!(alternate_format(&deb).unwrap().id, snap);
}

// Curated package IDs from Ubuntu snap_category_enum.dart at 2b5dab45.
fn bundle(section: Section) -> Option<&'static [&'static str]> {
    match section {
        Section::Category("game-dev") => Some(&["godot", "blender", "gimp", "krita", "inkscape"]),
        Section::Category("game-emulators") => Some(&[
            "retroarch",
            "dolphin-emulator",
            "citra-emu",
            "ppsspp-emu",
            "yuzu",
            "mupen64plus-gui",
            "dosbox-x",
            "mame",
            "mgba",
            "rpcs3-emu",
        ]),
        Section::Category("gnome-games") => Some(&[
            "gnome-sudoku",
            "gnome-mahjongg",
            "gnome-2048",
            "gnome-mines",
            "gnome-chess",
            "gnome-klotski",
            "gnome-tetravex",
            "gnome-robots",
            "gnome-nibbles",
            "gnome-hitori",
            "five-or-more",
            "quadrapassel",
        ]),
        Section::Category("kde-games") => Some(&[
            "bomber",
            "granatier",
            "kapman",
            "kblocks",
            "kbounce",
            "kbreakout",
            "kgoldrunner",
            "kolf",
            "kollision",
            "kspaceduel",
            "atlantik",
            "bovo",
            "kajongg",
            "kblackbox",
            "kfourinline",
            "kigo",
            "kiriki",
            "kmahjongg",
            "knights",
            "kreversi",
            "kshisen",
            "ksquares",
            "kpat",
            "lskat",
            "blinken",
            "gcompris",
            "kanagram",
            "khangman",
            "ktuberling",
            "kdiamond",
            "ksudoku",
            "kubrick",
            "palapeli",
            "picmi",
            "katomic",
            "killbots",
            "kjumpingcube",
            "klickety",
            "kmines",
            "knetwalk",
            "klines",
            "konquest",
            "ksirk",
            "knavalbattle",
        ]),
        Section::Category("game-launchers") => Some(&["steam", "heroic"]),
        Section::Category("game-content-creation") => Some(&["discord", "obs-studio", "kdenlive"]),
        Section::Category("ubuntu-desktop") => Some(&[
            "libreoffice",
            "thunderbird",
            "shotwell",
            "transmission",
            "cheese",
            "remmina",
            "gnome-calendar",
            "gnome-mahjongg",
            "gnome-mines",
            "gnome-sudoku",
        ]),
        _ => None,
    }
}

pub fn contributors() -> Result<Vec<String>> {
    let agent = icon_agent();
    let mut names = vec![
        "anasereijo".to_owned(),
        "elioqoshi".into(),
        "Zoospora".into(),
    ];
    for page in 1..=10 {
        let data = agent.get(format!("https://api.github.com/repos/ubuntu/app-center/contributors?per_page=100&page={page}"))
            .header("User-Agent","syna-app-center")
            .call().map_err(|e|e.to_string())?.body_mut().with_config().limit(2*1024*1024).read_to_vec().map_err(|e|e.to_string())?;
        let rows: Vec<serde_json::Value> =
            serde_json::from_slice(&data).map_err(|e| e.to_string())?;
        for row in &rows {
            if row["type"] == "User"
                && let Some(login) = row["login"].as_str()
                && !login.is_empty()
                && login != "weblate"
                && login
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            {
                names.push(login.to_owned());
            }
        }
        if rows.len() < 100 {
            break;
        }
    }
    names.sort_by_cached_key(|n| n.to_ascii_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    Ok(names)
}

// Yaru 12 uses success green for a suggested action on default Ubuntu
// orange. Colored variants use their own primary color.
pub fn suggested_action_color() -> u32 {
    let value = output(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "accent-color"],
    )
    .unwrap_or_default();
    match value.trim().trim_matches('\'') {
        "pink" => 0xb34cb3ff,
        "blue" => 0x0073e5ff,
        "teal" => 0x2190a4ff,
        "green" => 0x3a944aff,
        "yellow" => 0xc88800ff,
        "red" => 0xda3450ff,
        "purple" => 0x7764d8ff,
        "slate" => 0x6f8396ff,
        "brown" => 0x92714aff,
        _ => 0x0e8420ff,
    }
}

// A ratings chart can include games outside the category's first 80 results.
// Preserve service order even when the snapd lookups finish out of order.
pub fn ranked_games(names: Vec<String>) -> Result<Vec<Entry>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(async {
        let client = SnapdClient::new();
        tokio::time::timeout(Duration::from_secs(30), async {
            let local = client.list_snaps().await.map_err(|e| e.to_string())?;
            let mut seen = std::collections::HashSet::new();
            let games = futures_util::stream::iter(
                names
                    .into_iter()
                    .filter(|name| seen.insert(name.clone()))
                    .take(48),
            )
            .map(|name| async move {
                let query = form_urlencoded::Serializer::new(String::new())
                    .append_pair("name", &name)
                    .finish();
                let data = snap_request(&format!("/v2/find?{query}"), None)
                    .await
                    .ok()?;
                chart_snap(&name, data)
            })
            .buffered(4)
            .filter_map(|row| async move { row })
            .take(12)
            .map(|snap| {
                let installed = local.iter().any(|e| e.name == snap.name);
                store_entry(snap, Section::Games, installed)
            })
            .collect()
            .await;
            Ok(games)
        })
        .await
        .map_err(|e| e.to_string())?
    })
}

fn chart_snap(name: &str, data: serde_json::Value) -> Option<snapd_rs_artie::StoreSnap> {
    let rows = data["result"].as_array()?;
    let [snap] = rows.as_slice() else { return None };
    if snap["name"] != name
        || !snap["media"].as_array()?.iter().any(|item| {
            item["type"] == "screenshot" && item["url"].as_str().is_some_and(|s| !s.is_empty())
        })
    {
        return None;
    }
    serde_json::from_value(snap.clone()).ok()
}

#[test]
fn ranked_games_require_a_unique_matching_package_with_screenshots() {
    use serde_json::json;
    let item =
        json!({"name":"game", "media":[{"type":"screenshot","url":"https://example.org/a.png"}]});
    assert!(chart_snap("game", json!({"result":[item]})).is_some());
    assert!(chart_snap("other", json!({"result":[item]})).is_none());
    assert!(chart_snap("game", json!({"result":[item,item]})).is_none());
    assert!(chart_snap("game", json!({"result":[{"name":"game","media":[]}]})).is_none());
}

#[test]
fn only_manual_non_ubuntu_installs_qualify_for_launcher_lookup() {
    assert!(manual_third_party("example;1;amd64;manual:local"));
    assert!(!manual_third_party("example;1;amd64;auto:local"));
    assert!(!manual_third_party("example;1;amd64;manual:ubuntu-updates"));
    assert!(!manual_third_party("example;1;amd64;installed"));
}
