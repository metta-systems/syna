use {
    serde_json::Value,
    std::{
        collections::BTreeMap,
        fs,
        path::{Path, PathBuf},
    },
    syna_host_headless::Step,
};

/// Compare Markdown replay captures and command traces.
#[derive(argh::FromArgs)]
struct Options {
    /// also compare the keyboard replay captures in each keyboard subdirectory
    #[argh(switch)]
    keyboard: bool,
    /// reference capture directory
    #[argh(positional)]
    reference: PathBuf,
    /// candidate capture directories
    #[argh(positional)]
    candidates: Vec<PathBuf>,
}

// Provider-local IDs can differ after editing. Preserve traversal order,
// selection offsets and all other semantic properties.
fn normalize(tree: &mut Value) -> Result<(), String> {
    let mut positions = BTreeMap::new();
    for (index, node) in tree["nodes"]
        .as_array()
        .ok_or("missing nodes")?
        .iter()
        .enumerate()
    {
        let id = node["id"].as_u64().ok_or("invalid node ID")?;
        if positions.insert(id, index).is_some() {
            return Err(format!("duplicate node ID {id}"));
        }
    }
    let remap = |value: &mut Value| -> Result<(), String> {
        let id = value.as_u64().ok_or("invalid node reference")?;
        *value = (*positions
            .get(&id)
            .ok_or_else(|| format!("unknown node {id}"))?)
        .into();
        Ok(())
    };
    remap(&mut tree["root"])?;
    remap(&mut tree["focus"])?;
    for node in tree["nodes"].as_array_mut().unwrap() {
        remap(&mut node["id"])?;
        for child in node["children"].as_array_mut().ok_or("missing children")? {
            remap(child)?;
        }
        if let Some(selection) = node["selection"].as_array_mut() {
            for point in selection {
                remap(&mut point["node"])?;
            }
        }
    }
    Ok(())
}

fn read(path: &Path) -> Result<Vec<u8>, Box<dyn core::error::Error>> {
    let bytes = fs::read(path)?;
    if path.extension().is_some_and(|ext| ext == "json") {
        let mut tree = serde_json::from_slice(&bytes)?;
        normalize(&mut tree)?;
        return Ok(serde_json::to_vec(&tree)?);
    }
    Ok(bytes)
}

fn main() -> Result<(), String> {
    let Options {
        keyboard,
        reference,
        candidates,
    } = argh::from_env();
    if candidates.is_empty() {
        return Err("expected at least one candidate".into());
    }
    let mut files: Vec<_> = syna_host_headless::parse(markdown_common::COMPARISON)?
        .into_iter()
        .filter_map(|step| match step {
            Step::Screenshot(file) | Step::DumpAccessibility(file) => Some(file),
            _ => None,
        })
        .collect();
    if files.is_empty() {
        return Err("empty comparison trace".into());
    }
    if keyboard {
        for step in syna_host_headless::parse(markdown_common::KEYBOARD)? {
            if let Step::Screenshot(file) | Step::DumpAccessibility(file) = step {
                files.push(format!("keyboard/{file}"));
            }
        }
    }
    for candidate in candidates {
        for name in files.iter().map(String::as_str).chain(["commands.txt"]) {
            let capture = |directory: &Path| {
                let path = directory.join(name);
                read(&path).map_err(|error| format!("{}: {error}", path.display()))
            };
            if capture(&reference)? != capture(&candidate)? {
                return Err(format!(
                    "{} differs from {}",
                    candidate.join(name).display(),
                    reference.join(name).display()
                ));
            }
        }
        println!(
            "{} matches {} at all {} captures and command trace",
            candidate.display(),
            reference.display(),
            files.len()
        );
    }
    Ok(())
}

#[test]
fn remaps_selection_and_rejects_stale_references() {
    let mut tree = serde_json::json!({
        "root": 9,
        "focus": 9,
        "nodes": [{
            "id": 9,
            "children": [],
            "selection": [{"node": 9, "character": 4}]
        }]
    });
    normalize(&mut tree).unwrap();
    assert_eq!(
        tree["nodes"][0]["selection"][0],
        serde_json::json!({"node": 0, "character": 4})
    );
    tree["focus"] = 9.into();
    assert!(normalize(&mut tree).is_err());
}
