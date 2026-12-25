//! Standalone disposable guest probe. Not built or run by Cargo tests.
#![allow(dead_code)]
#[path = "../src/linux.rs"]
mod linux;
#[path = "../src/model.rs"]
mod model;
#[path = "../src/transactions.rs"]
mod transactions;
use model::{Change::*, Package::*};
enum Reply {
    Icon(String, syna::core::Bitmap),
}

fn main() -> Result<(), String> {
    let read = |file| std::fs::read_to_string(file).unwrap_or_default();
    assert_eq!(read("/run/systemd/container").trim(), "lxc");
    assert!(matches!(
        read("/proc/sys/kernel/hostname").trim(),
        "syna-p47-noble" | "syna-p47-test"
    ));
    let args: Vec<_> = std::env::args().skip(1).collect();
    let change = match args.first().map(String::as_str) {
        Some("install") => Install(Deb("hello".into()), None),
        Some("remove") => Remove(Deb("hello".into())),
        Some("local") => LocalDeb("/tmp/hello.deb".into()),
        Some("update") => Refresh(vec![Deb("hello".into())]),
        Some("snap") => Install(Snap("hello-world".into()), None),
        Some("refresh") => Refresh(vec![Snap("hello-world".into())]),
        Some("unsnap") => Remove(Snap("hello-world".into())),
        Some("missing") => Install(Deb("nonexistent-p47".into()), None),
        _ => return Err("Specify a guest scenario".into()),
    };
    let stop = std::sync::atomic::AtomicBool::new(false);
    let cancel = args.get(1).map(String::as_str) == Some("cancel");
    let print = |p| {
        println!("{p}");
        if cancel {
            stop.store(true, std::sync::atomic::Ordering::Release);
        }
    };
    let review = transactions::run(&change, None, &stop, &print)?;
    println!("Review {review:?}");
    if cancel || args.get(1).map(String::as_str) == Some("apply") {
        transactions::run(&change, Some(&review), &stop, &print)?;
    }
    Ok(())
}
