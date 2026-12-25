//! Ubuntu Drivers provides the package set for each branch. PackageKit
//! determines which members are already installed or have an update.
use {
    super::*,
    std::collections::{HashMap, HashSet},
    zbus::zvariant::OwnedValue,
};

type Fields = HashMap<String, OwnedValue>;

#[derive(Debug)]
struct Candidate {
    name: String,
    support: String,
    recommended: bool,
    packages: Vec<String>,
}

struct Device {
    label: String,
    choices: Vec<Candidate>,
}

fn string(fields: &Fields, key: &str) -> String {
    fields
        .get(key)
        .and_then(|v| <&str>::try_from(v).ok())
        .unwrap_or_default()
        .into()
}

fn decode(mut fields: Fields) -> Result<Option<Device>> {
    if string(&fields, "sys_path").is_empty() {
        return Ok(None);
    }
    let label = format!("{} {}", string(&fields, "vendor"), string(&fields, "model"));
    let Some(values) = fields.remove("drivers") else {
        return Ok(None);
    };
    let mut choices = Vec::new();
    for mut driver in Vec::<Fields>::try_from(values).map_err(|e| e.to_string())? {
        if driver.get("builtin").and_then(|v| bool::try_from(v).ok()) != Some(false) {
            continue;
        }
        let name = string(&driver, "name");
        let Some(packages) = driver.remove("packages") else {
            continue;
        };
        let packages = Vec::<String>::try_from(packages).map_err(|e| e.to_string())?;
        if !name.is_empty() && !packages.is_empty() {
            choices.push(Candidate {
                name,
                support: string(&driver, "support"),
                recommended: driver
                    .get("recommended")
                    .and_then(|v| bool::try_from(v).ok())
                    .unwrap_or_default(),
                packages,
            });
        }
    }
    Ok((!choices.is_empty()).then_some(Device { label, choices }))
}

fn devices() -> Result<Vec<Device>> {
    let bus = zbus::blocking::Connection::system().map_err(|e| e.to_string())?;
    const SERVICE: &str = "com.ubuntu.Drivers";
    match bus.call_method(
        Some(SERVICE),
        "/com/ubuntu/Drivers",
        Some(SERVICE),
        "drivers",
        &(),
    ) {
        Ok(reply) => {
            let rows: Vec<Fields> = reply.body().deserialize().map_err(|e| e.to_string())?;
            rows.into_iter()
                .filter_map(|row| decode(row).transpose())
                .collect()
        }
        Err(zbus::Error::MethodError(name, _, _))
            if name.as_str() == "org.freedesktop.DBus.Error.ServiceUnknown" =>
        {
            // Older Ubuntu releases expose only the metapackage on the CLI.
            Ok(legacy(&output("ubuntu-drivers", &["devices"])?))
        }
        Err(e) => Err(e.to_string()),
    }
}

fn legacy(text: &str) -> Vec<Device> {
    text.split("==\n")
        .filter_map(|block| {
            let mut device = Device {
                label: String::new(),
                choices: vec![],
            };
            for line in block.lines() {
                let Some((key, value)) = line.split_once(':') else {
                    continue;
                };
                let value = value.trim();
                match key.trim() {
                    "model" | "vendor" => {
                        device.label.push_str(value);
                        device.label.push(' ');
                    }
                    "driver" if !value.contains("builtin") => {
                        if let Some(name) = value.split_whitespace().next() {
                            device.choices.push(Candidate {
                                name: name.into(),
                                support: String::new(),
                                recommended: value.contains("recommended"),
                                packages: vec![name.into()],
                            });
                        }
                    }
                    _ => {}
                }
            }
            (!device.choices.is_empty()).then_some(device)
        })
        .collect()
}

fn describe(
    devices: Vec<Device>,
    installed: &HashSet<String>,
    updates: &HashSet<String>,
) -> Inspection {
    use std::fmt::Write;
    let mut result = Inspection::default();
    for device in devices {
        let _ = writeln!(result.text, "{}", device.label.trim());
        let present = |choice: &Candidate| choice.packages.iter().all(|n| installed.contains(n));
        let switching = device.choices.iter().any(present);
        for choice in device.choices {
            let mut add = |action, packages: Vec<String>| {
                let change = Change::Driver(action, choice.name.clone(), packages);
                if !result.changes.contains(&change) {
                    result.changes.push(change);
                }
            };
            let active = present(&choice);
            let _ = writeln!(
                result.text,
                "{} {}{}{}",
                choice.name,
                choice.support,
                if choice.recommended {
                    " · recommended"
                } else {
                    ""
                },
                if active { " · installed" } else { "" }
            );
            if active {
                let newer: Vec<_> = choice
                    .packages
                    .iter()
                    .filter(|n| updates.contains(*n))
                    .cloned()
                    .collect();
                if !newer.is_empty() {
                    add(DriverAction::Update, newer);
                }
                add(DriverAction::Remove, choice.packages);
            } else if !switching || matches!(choice.support.as_str(), "PB" | "LTSB" | "NFB") {
                let missing = choice
                    .packages
                    .into_iter()
                    .filter(|n| !installed.contains(n))
                    .collect();
                add(
                    if switching {
                        DriverAction::Switch
                    } else {
                        DriverAction::Install
                    },
                    missing,
                );
            }
        }
    }
    result
}

fn retain_resolved(devices: &mut Vec<Device>, packages: &[(String, String, bool)]) {
    // A branch can disappear from the archive after switching away from
    // it. Never offer an operation for a partially resolvable package set.
    let known: HashSet<_> = packages.iter().map(|(name, _, _)| name).collect();
    for device in devices.iter_mut() {
        device
            .choices
            .retain(|candidate| candidate.packages.iter().all(|name| known.contains(name)));
    }
    devices.retain(|device| !device.choices.is_empty());
}

pub(super) fn inspect() -> Result<Inspection> {
    let mut devices = devices()?;
    let names: Vec<_> = devices
        .iter()
        .flat_map(|d| d.choices.iter())
        .flat_map(|c| c.packages.iter().cloned())
        .collect();
    if names.is_empty() {
        return Ok(Inspection::default());
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let (packages, updates) = runtime
        .block_on(async {
            tokio::time::timeout(
                Duration::from_secs(30),
                futures_util::future::try_join(
                    resolve(&names, Query::Packages),
                    resolve(&[], Query::Updates),
                ),
            )
            .await
        })
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    retain_resolved(&mut devices, &packages);
    let installed = packages
        .into_iter()
        .filter(|row| row.2)
        .map(|row| row.0)
        .collect();
    let updates = updates.into_iter().map(|row| row.0).collect();
    Ok(describe(devices, &installed, &updates))
}

#[test]
fn branches_keep_shared_packages_and_update_only_offered_members() {
    let choice = |name: &str, support: &str| Candidate {
        name: name.into(),
        support: support.into(),
        recommended: false,
        packages: vec!["common".into(), name.into()],
    };
    let devices = vec![Device {
        label: "Graphics".into(),
        choices: vec![
            choice("active", "PB"),
            choice("old", "Legacy"),
            choice("new", "NFB"),
        ],
    }];
    let report = describe(
        devices,
        &["active".into(), "common".into()].into(),
        &["common".into()].into(),
    );
    assert_eq!(
        report.changes,
        [
            Change::Driver(DriverAction::Update, "active".into(), vec!["common".into()]),
            Change::Driver(
                DriverAction::Remove,
                "active".into(),
                vec!["common".into(), "active".into()]
            ),
            Change::Driver(DriverAction::Switch, "new".into(), vec!["new".into()]),
        ]
    );
    assert!(legacy("driver : nouveau - distro free builtin").is_empty());
}

#[test]
fn ubuntu_driver_variants_preserve_the_full_branch() {
    use zbus::zvariant::{Str, Value};
    let text = |s: &'static str| OwnedValue::from(Str::from(s));
    let branch = Fields::from([
        ("name".into(), text("graphics")),
        ("builtin".into(), false.into()),
        ("recommended".into(), true.into()),
        ("support".into(), text("PB")),
        (
            "packages".into(),
            OwnedValue::try_from(Value::from(vec!["kernel", "graphics"])).unwrap(),
        ),
    ]);
    let branches = Value::from(vec![Value::from(branch)]);
    let device = Fields::from([
        ("sys_path".into(), text("/sys/devices/example")),
        ("drivers".into(), OwnedValue::try_from(branches).unwrap()),
    ]);
    let mut devices = vec![decode(device).unwrap().unwrap()];
    let packages = [
        ("graphics".into(), "1".into(), false),
        ("kernel".into(), "1".into(), false),
    ];
    retain_resolved(&mut devices, &packages);
    let result = describe(devices, &HashSet::new(), &HashSet::new());
    assert_eq!(
        result.changes,
        [Change::Driver(
            DriverAction::Install,
            "graphics".into(),
            vec!["kernel".into(), "graphics".into()]
        )]
    );
}

#[test]
fn unavailable_branch_disappears_after_a_switch() {
    let mut devices =
        legacy("model : test\ndriver : old - distro\ndriver : new - distro recommended");
    retain_resolved(&mut devices, &[("new".into(), "1".into(), true)]);
    assert_eq!(devices[0].choices.len(), 1);
    assert_eq!(devices[0].choices[0].name, "new");
    devices[0].choices[0].packages.push("missing".into());
    retain_resolved(&mut devices, &[("new".into(), "1".into(), true)]);
    assert!(devices.is_empty());
}
