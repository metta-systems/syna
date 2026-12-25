//! Linux-only package jobs. All D-Bus and socket work runs on a worker.
//! The caller must explicitly supply the plan shown on the review screen.
use {
    crate::model::{Change, DriverAction, Package},
    futures_util::StreamExt,
    packagekit_zbus::{package_kit::PackageKitProxy, transaction::TransactionProxy},
    snapd_rs_artie::{client::SnapdClient, types::ChangeStatus},
    std::{
        sync::atomic::{AtomicBool, Ordering},
        time::Duration,
    },
};

type Result<T> = std::result::Result<T, String>;
const INTERVAL: Duration = Duration::from_millis(250);
const TRUSTED: u64 = 1 << 1;
const SIMULATE: u64 = 1 << 2;
const INSTALLED: u64 = 1 << 2;
const NOT_INSTALLED: u64 = 1 << 3;
const NEWEST: u64 = 1 << 16;
const ARCH: u64 = 1 << 18;

#[derive(Debug)]
enum Request {
    Resolve(Vec<String>, bool),
    Updates,
    Install(Vec<String>),
    File(String),
    Remove(Vec<String>),
    Update(Vec<String>),
}

impl Request {
    async fn start(&self, tx: &TransactionProxy<'_>, preview: bool) -> zbus::Result<()> {
        let flags = if preview { SIMULATE } else { TRUSTED };
        match self {
            Self::Resolve(names, installed) => {
                tx.resolve(
                    ARCH | if *installed {
                        INSTALLED
                    } else {
                        NOT_INSTALLED | NEWEST
                    },
                    &names.iter().map(String::as_str).collect::<Vec<_>>(),
                )
                .await
            }
            Self::Updates => tx.get_updates(0).await,
            Self::Install(ids) => {
                tx.install_packages(flags, &ids.iter().map(String::as_str).collect::<Vec<_>>())
                    .await
            }
            Self::Update(ids) => {
                tx.update_packages(flags, &ids.iter().map(String::as_str).collect::<Vec<_>>())
                    .await
            }
            Self::File(path) => {
                tx.install_files(if preview { SIMULATE } else { 0 }, &[path])
                    .await
            }
            Self::Remove(ids) => {
                tx.remove_packages(
                    if preview { SIMULATE } else { 0 },
                    &ids.iter().map(String::as_str).collect::<Vec<_>>(),
                    true,
                    false,
                )
                .await
            }
        }
    }
}

async fn snap_post(path: &str, body: serde_json::Value) -> Result<serde_json::Value> {
    crate::linux::snap_request(path, Some(body)).await
}

struct Worker<'a> {
    stop: &'a AtomicBool,
    progress: &'a dyn Fn(String),
}

impl Worker<'_> {
    fn check(&self) -> Result<()> {
        if self.stop.load(Ordering::Acquire) {
            Err("Cancelled".into())
        } else {
            Ok(())
        }
    }

    async fn packagekit(&self, request: &Request, preview: bool) -> Result<Vec<(u32, String)>> {
        self.check()?;
        let bus = zbus::Connection::system().await.map_err(err)?;
        let kit = PackageKitProxy::new(&bus).await.map_err(err)?;
        let path = kit.create_transaction().await.map_err(err)?;
        let tx = TransactionProxy::builder(&bus)
            .destination("org.freedesktop.PackageKit")
            .map_err(err)?
            .cache_properties(zbus::proxy::CacheProperties::No)
            .path(path)
            .map_err(err)?
            .build()
            .await
            .map_err(err)?;
        let mut signals = tx.inner().receive_all_signals().await.map_err(err)?;
        tx.set_hints(&["interactive=true"]).await.map_err(err)?;
        self.check()?;
        request.start(&tx, preview).await.map_err(err)?;
        let mut packages = Vec::new();
        let mut error = None;
        let mut cancelling = false;
        let mut previous = None;
        loop {
            if self.stop.load(Ordering::Acquire) && !cancelling {
                cancelling = true;
                if let Err(e) = tx.cancel().await {
                    error = Some(err(e));
                }
            }
            let signal = match tokio::time::timeout(INTERVAL, signals.next()).await {
                Err(_) => {
                    if !preview
                        && let Ok(p) = tx.percentage().await
                        && p <= 100
                        && previous != Some(p)
                    {
                        (self.progress)(format!("{p}%"));
                        previous = Some(p);
                    }
                    continue;
                }
                Ok(None) => return Err("Lost PackageKit transaction".into()),
                Ok(Some(signal)) => signal,
            };
            match signal.header().member().map(|m| m.as_str()) {
                Some("Package") => {
                    let (info, id, _): (u32, String, String) =
                        signal.body().deserialize().map_err(err)?;
                    if info & 0xffff != 9 {
                        packages.push((info & 0xffff, id));
                    }
                }
                Some("ErrorCode") => {
                    let (code, message): (u32, String) =
                        signal.body().deserialize().map_err(err)?;
                    error = Some(format!("PackageKit {code} · {message}"));
                }
                Some("Finished") => {
                    let (status, _): (u32, u32) = signal.body().deserialize().map_err(err)?;
                    if status != 1 {
                        return Err(
                            error.unwrap_or_else(|| format!("PackageKit stopped ({status})"))
                        );
                    }
                    packages.sort();
                    packages.dedup();
                    return Ok(packages);
                }
                _ => {}
            }
        }
    }

    async fn deb_request(&self, change: &Change) -> Result<Option<Request>> {
        match change {
            Change::Driver(action, _, names) => {
                if names.is_empty() {
                    return Err("No driver packages selected".into());
                }
                let query = match action {
                    DriverAction::Update => Request::Updates,
                    _ => Request::Resolve(names.clone(), *action == DriverAction::Remove),
                };
                let rows = self.packagekit(&query, true).await?;
                let ids = names
                    .iter()
                    .map(|name| select_id(&rows, name))
                    .collect::<Result<_>>()?;
                Ok(Some(match action {
                    DriverAction::Install | DriverAction::Switch => Request::Install(ids),
                    DriverAction::Update => Request::Update(ids),
                    DriverAction::Remove => Request::Remove(ids),
                }))
            }
            Change::LocalDeb(path) => {
                let file = std::fs::canonicalize(path).map_err(err)?;
                if !file.is_file() {
                    return Err("Choose a local Deb file".into());
                }
                Ok(Some(Request::File(
                    file.into_os_string()
                        .into_string()
                        .map_err(|_| "Invalid path")?,
                )))
            }
            Change::Remove(Package::Deb(name)) | Change::Install(Package::Deb(name), _) => {
                let installed = matches!(change, Change::Remove(_));
                let rows = self
                    .packagekit(&Request::Resolve(vec![name.clone()], installed), true)
                    .await?;
                let id = select_id(&rows, name)?;
                Ok(Some(if installed {
                    Request::Remove(vec![id])
                } else {
                    Request::Install(vec![id])
                }))
            }
            Change::Refresh(keys) => {
                let names: Vec<_> = keys
                    .iter()
                    .filter_map(|k| {
                        if let Package::Deb(n) = k {
                            Some(n)
                        } else {
                            None
                        }
                    })
                    .collect();
                if names.is_empty() {
                    return Ok(None);
                }
                let rows = self.packagekit(&Request::Updates, true).await?;
                let ids = names
                    .into_iter()
                    .map(|name| select_id(&rows, name))
                    .collect::<Result<_>>()?;
                Ok(Some(Request::Update(ids)))
            }
            _ => Ok(None),
        }
    }

    async fn snap(&self, name: &str, change: &Change) -> Result<()> {
        self.check()?;
        let client = SnapdClient::new();
        let body = match change {
            Change::Install(_, channel) | Change::Classic(_, channel) => serde_json::json!({
                "action":"install", "channel":channel, "classic": matches!(change,Change::Classic(..))
            }),
            Change::InstallBundle(_) => serde_json::json!({"action":"install"}),
            Change::Remove(_) => serde_json::json!({"action":"remove"}),
            Change::Refresh(_) => serde_json::json!({"action":"refresh"}),
            Change::LocalDeb(_) | Change::Driver(..) => unreachable!(),
        };
        let response = snap_post(&format!("/v2/snaps/{name}"), body).await?;
        let id = response["change"]
            .as_str()
            .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
            .ok_or("Missing snapd change ID")?;
        let mut cancelling = false;
        let mut previous = None;
        let mut retries = 0;
        loop {
            if self.stop.load(Ordering::Acquire) && !cancelling {
                cancelling = true;
                snap_post(
                    &format!("/v2/changes/{id}"),
                    serde_json::json!({"action":"abort"}),
                )
                .await?;
            }
            let result = client.get_change(id).await;
            let state = match result {
                Ok(state) => state,
                // snapd-rs-artie 0.2.2 lacks the transient Undo task status.
                // Never repeat the mutation. Wait for the daemon to settle.
                Err(snapd_rs_artie::error::Error::Json(e))
                    if e.to_string().contains("unknown variant `Undo`") && retries < 120 =>
                {
                    retries += 1;
                    tokio::time::sleep(INTERVAL).await;
                    continue;
                }
                Err(e) => return Err(err(e)),
            };
            if state.ready {
                if cancelling
                    && state.tasks.iter().any(|task| {
                        matches!(task.status, ChangeStatus::Hold | ChangeStatus::Undone)
                    })
                {
                    return Err("Cancelled".into());
                }
                return if state.status == ChangeStatus::Done {
                    Ok(())
                } else {
                    Err(state
                        .err
                        .unwrap_or_else(|| format!("{} · {:?}", state.summary, state.status)))
                };
            }
            let done = state
                .tasks
                .iter()
                .filter(|t| t.status == ChangeStatus::Done)
                .count();
            if previous != Some(done) {
                (self.progress)(format!("{name} · {done}/{}", state.tasks.len()));
                previous = Some(done);
            }
            tokio::time::sleep(INTERVAL).await;
        }
    }

    async fn execute(&self, change: &Change, approved: Option<&[String]>) -> Result<Vec<String>> {
        let mut plan = Vec::new();
        let mut snaps = Vec::new();
        let keys = match change {
            Change::Install(key, _) | Change::Classic(key, _) | Change::Remove(key) => {
                std::slice::from_ref(key)
            }
            Change::InstallBundle(keys) => {
                if keys.iter().any(|key| !matches!(key, Package::Snap(_))) {
                    return Err("A game bundle can only contain Snaps".into());
                }
                keys.as_slice()
            }
            Change::Refresh(keys) => keys.as_slice(),
            Change::LocalDeb(_) | Change::Driver(..) => &[],
        };
        for key in keys {
            if let Package::Snap(name) = key {
                if name.is_empty()
                    || !name.bytes().all(|c| {
                        c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_')
                    })
                {
                    return Err("Invalid Snap name".into());
                }
                let channel = match change {
                    Change::Install(_, Some(c)) | Change::Classic(_, Some(c)) => c,
                    _ => "",
                };
                let kind = if matches!(change, Change::Classic(..)) {
                    "Snap (classic)"
                } else {
                    "Snap"
                };
                plan.push(format!("{kind} · {name} {channel}").trim_end().to_owned());
                snaps.push(name);
            }
        }
        let deb = self.deb_request(change).await?;
        if let Some(request) = &deb {
            if let Request::File(path) = request {
                use sha2::{Digest, Sha256};
                let mut digest = Sha256::new();
                use std::io::Read;
                let mut file = std::fs::File::open(path).map_err(err)?;
                let mut buffer = [0; 16384];
                loop {
                    let len = file.read(&mut buffer).map_err(err)?;
                    if len == 0 {
                        break;
                    }
                    digest.update(&buffer[..len]);
                }
                let hash: String = digest
                    .finalize()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                plan.push(path.clone());
                plan.push(format!("SHA256 · {hash}"));
                plan.push(crate::linux::local_deb(path).await?);
            }
            let rows = self.packagekit(request, true).await?;
            if rows.is_empty() {
                return Err("No package changes available".into());
            }
            for (info, id) in rows {
                let action = match info {
                    11 => "Update",
                    12 => "Install",
                    13 => "Remove",
                    15 => "Obsolete",
                    19 => "Reinstall",
                    20 => "Downgrade",
                    _ => "Package",
                };
                plan.push(format!("{action} · {id}"));
            }
        }
        if plan.is_empty() {
            return Err("No packages selected".into());
        }
        self.check()?;
        if let Some(expected) = approved {
            if expected != plan {
                return Err("Packages changed. Review the new plan before continuing.".into());
            }
            if let Some(request) = deb {
                self.packagekit(&request, false).await?;
            }
            for name in snaps {
                self.snap(name, change).await?;
            }
        }
        Ok(plan)
    }
}

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn select_id(rows: &[(u32, String)], name: &str) -> Result<String> {
    let mut ids = rows
        .iter()
        .map(|(_, id)| id)
        .filter(|id| id.split(';').next() == Some(name));
    let first = ids
        .next()
        .ok_or_else(|| format!("Package unavailable · {name}"))?;
    if ids.any(|id| id.split(';').take(3).ne(first.split(';').take(3))) {
        return Err(format!("Multiple versions or architectures · {name}"));
    }
    Ok(first.clone())
}

pub fn run(
    change: &Change,
    approved: Option<&[String]>,
    stop: &AtomicBool,
    progress: &dyn Fn(String),
) -> Result<Vec<String>> {
    let worker = Worker { stop, progress };
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(err)?
        .block_on(worker.execute(change, approved))
}

#[test]
fn exact_package_ids_only() {
    let rows = vec![
        (2, "app;1;amd64;ubuntu".into()),
        (2, "app;1;amd64;mirror".into()),
    ];
    assert!(select_id(&rows, "app").is_ok());
    assert!(select_id(&rows, "ap").is_err());
    let mut ambiguous = rows;
    ambiguous.push((2, "app;1;i386;ubuntu".into()));
    assert!(select_id(&ambiguous, "app").is_err());
}

#[test]
fn snap_plan_rechecks_the_review_and_rejects_mixed_bundles_offline() {
    let stop = AtomicBool::new(false);
    let name = Package::Snap("example".into());
    let install = Change::Install(name.clone(), Some("stable".into()));
    let review = run(&install, None, &stop, &|_| {}).unwrap();
    assert_eq!(review, ["Snap · example stable"]);
    let other = Change::Classic(name.clone(), Some("stable".into()));
    assert!(
        run(&other, Some(&review), &stop, &|_| {})
            .unwrap_err()
            .contains("changed")
    );
    assert!(
        run(
            &Change::InstallBundle(vec![name, Package::Deb("example".into())]),
            None,
            &stop,
            &|_| {}
        )
        .is_err()
    );
    stop.store(true, Ordering::Release);
    assert_eq!(
        run(&install, None, &stop, &|_| {}).unwrap_err(),
        "Cancelled"
    );
}
