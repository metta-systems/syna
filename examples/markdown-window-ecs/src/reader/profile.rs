//! Run each case in a fresh test process. Instrumentation is opt-in because it
//! counts every Rust heap request in the process, including the test runner.
use {
    super::*,
    std::{hint::black_box, time::Instant},
};

#[path = "../../../common/heap.rs"]
mod heap;

// Sample outside timed sections. The Rust allocator cannot see resident
// pages kept by the system allocator or allocations in native libraries.
fn resident(_stage: &str) {
    #[cfg(target_os = "macos")]
    {
        let mut info = core::mem::MaybeUninit::<libc::mach_task_basic_info>::uninit();
        let mut count = libc::MACH_TASK_BASIC_INFO_COUNT;
        // SAFETY: query our own task with the matching flavor, buffer and word count.
        #[allow(deprecated)]
        let result = unsafe {
            libc::task_info(
                libc::mach_task_self(),
                libc::MACH_TASK_BASIC_INFO,
                info.as_mut_ptr().cast(),
                &mut count,
            )
        };
        assert_eq!(result, libc::KERN_SUCCESS);
        assert_eq!(count, libc::MACH_TASK_BASIC_INFO_COUNT);
        // SAFETY: task_info successfully wrote the full structure.
        let info = unsafe { info.assume_init() };
        let (current, peak) = (info.resident_size, info.resident_size_max);
        println!("{_stage} rss={current} peak_rss={peak}");
    }
}

fn measure<T>(name: &str, run: impl FnOnce() -> T) -> T {
    let before = heap::live();
    heap::reset();
    let start = Instant::now();
    let result = run();
    let elapsed = start.elapsed();
    let (allocations, peak) = heap::counters();
    let delta = heap::live() as i64 - before as i64;
    println!(
        "{name} elapsed={elapsed:?} allocations={allocations} peak_extra={} live_delta={delta}",
        peak.saturating_sub(before)
    );
    resident(name);
    result
}

fn replay(name: &str, mut run: impl FnMut(usize)) {
    let mut samples = [Duration::ZERO; 100];
    let mut allocations = [0; 100];
    let mut peak_extra = 0;
    let initial = heap::live();
    for step in 0..100 {
        let before = heap::live();
        heap::reset();
        let start = Instant::now();
        run(step);
        samples[step] = start.elapsed();
        let (count, peak) = heap::counters();
        allocations[step] = count;
        peak_extra = peak_extra.max(peak.saturating_sub(before));
    }
    let retained = heap::live() as i64 - initial as i64;
    samples.sort_unstable();
    allocations.sort_unstable();
    println!(
        "{name} p50={:?} p95={:?} p99={:?} max={:?} over={} allocations_p50={} peak_extra={peak_extra} live_delta={retained}",
        samples[49],
        samples[94],
        samples[98],
        samples[99],
        samples
            .iter()
            .filter(|sample| sample.as_nanos() * 120 > 1_000_000_000)
            .count(),
        allocations[49]
    );
}

fn frame(reader: &mut Reader, active: bool) {
    black_box(reader.frame());
    if active {
        black_box(reader.accessibility(1.));
    }
    reader
        .extractor
        .retire_through(reader.extractor.scene().epoch);
}

#[test]
#[ignore = "release-only process-wide allocation and latency trace"]
fn phase35_profile() {
    let blocks = std::env::var("SYNA_PROFILE_BLOCKS")
        .unwrap_or_else(|_| "10000".into())
        .parse()
        .unwrap();
    let case = std::env::var("SYNA_PROFILE_CASE").unwrap_or_else(|_| "storage".into());
    let source = "A paragraph with **formatting**.\n\n".repeat(blocks);
    println!("case={case} blocks={blocks} bytes={}", source.len());
    resident("baseline");
    let baseline = heap::live();
    match case.as_str() {
        "editing" | "editing-on" => {
            let active = case == "editing-on";
            let mut reader = Reader::new(source.clone());
            reader.resize(Size {
                width: 860.,
                height: 600.,
            });
            frame(&mut reader, active);
            replay("toggle", |_| {
                reader.toggle();
                frame(&mut reader, active);
            });
            assert!(!reader.view.editing());
            reader.toggle();
            let focus = Caret::at(5);
            reader.edit(Command::Custom(Edit::Select {
                anchor: focus,
                focus,
            }));
            frame(&mut reader, active);
            for (name, insert) in [
                ("delimiter", "*"),
                ("split", "\n"),
                ("paragraph-break-undo", "\n\n"),
            ] {
                replay(name, |step| {
                    let command = if step % 2 == 0 {
                        Command::Custom(Edit::Insert(insert.into()))
                    } else if insert == "\n\n" {
                        Command::Undo
                    } else {
                        Command::Custom(Edit::Backspace)
                    };
                    assert!(reader.edit(command));
                    frame(&mut reader, active);
                });
                assert_eq!(reader.view.source(), source.as_str());
                assert_eq!(
                    *reader.view.document(),
                    syna_markdown::Document::parse(source.clone())
                );
                assert_eq!(reader.view.selection().1.byte, 5);
            }
        }
        "storage" => {
            let reader = Reader::new(source.clone());
            let mut rope = reader.view.source().clone();
            drop(reader);
            let mut history = syna::edit::History::default();
            for record in [false, true] {
                replay(if record { "rope+history" } else { "rope" }, |step| {
                    if record {
                        history.record(rope.clone());
                    }
                    if step % 2 == 0 {
                        rope.insert(2, "x")
                    } else {
                        rope.remove(2..3)
                    }
                });
                assert_eq!(rope, source.as_str());
            }
            measure("drop-history", || drop(history));
            replay("flatten", |_| {
                black_box(rope.to_string());
            });
            let flat = rope.to_string();
            let document = measure("parse", || syna_markdown::Document::parse(flat));
            assert_eq!(document.blocks.len(), blocks);
            measure("drop-parse", || drop(document));
        }
        "entities" => {
            let mut world = syna::world::World::new();
            measure("spawn", || {
                for _ in 0..blocks {
                    black_box(world.spawn());
                }
            });
            measure("traversal", || {
                assert_eq!(world.traversal().preorder().len(), blocks)
            });
            measure("drop-world", || drop(world));
        }
        "off" | "on" | "cycles" | "cycles-on" => {
            let active = matches!(case.as_str(), "on" | "cycles-on");
            let repeat = case.starts_with("cycles");
            for cycle in 0..if repeat { 5 } else { 1 } {
                let mut reader = measure("open", || Reader::new(source.clone()));
                measure("first-frame", || {
                    reader.resize(Size {
                        width: 860.,
                        height: 600.,
                    });
                    frame(&mut reader, false);
                });
                if active {
                    let (title, providers) =
                        measure("providers", || reader.providers(&reader.bridge.window));
                    measure("compose", || {
                        reader
                            .ui
                            .accessibility(&mut reader.bridge.window, &title, providers)
                    });
                    let update = measure("project", || reader.bridge.update(1.));
                    println!("nodes={}", update.nodes.len());
                    measure("release-update", || drop(update));
                    drop(title);
                }
                measure("edit-mode", || {
                    reader.toggle();
                    frame(&mut reader, active);
                });
                if !repeat {
                    for (name, byte) in [("interior", 2), ("boundary", 0)] {
                        let caret = Caret::at(byte);
                        reader.edit(Command::Custom(Edit::Select {
                            anchor: caret,
                            focus: caret,
                        }));
                        frame(&mut reader, active);
                        assert_eq!(reader.view.selection().1.byte, byte);
                        replay(name, |step| {
                            let edit = if step % 2 == 0 {
                                Edit::Insert("x".into())
                            } else {
                                Edit::Backspace
                            };
                            assert!(reader.edit(Command::Custom(edit)));
                            frame(&mut reader, active);
                        });
                        assert_eq!(reader.view.source(), source.as_str());
                        assert_eq!(reader.view.document().source(), source);
                    }
                }
                measure("view-mode", || {
                    reader.toggle();
                    frame(&mut reader, active);
                });
                println!(
                    "cycle={cycle} entities={} text_cache={} live={}",
                    reader.ui.world.traversal().preorder().len(),
                    reader.ui.layout.text_stats().unwrap().bytes,
                    heap::live()
                );
                measure("close", || drop(reader));
                println!(
                    "after_close_delta={}",
                    heap::live() as i64 - baseline as i64
                );
            }
        }
        _ => {
            panic!("expected storage, entities, off, on, cycles, cycles-on, editing or editing-on")
        }
    }
}

#[test]
#[ignore = "release catalog and localized status trace"]
fn phase35_localization() {
    let mut packaged = 0;
    for (locale, resource) in LANGUAGES {
        packaged += resource.len();
        let catalog = measure(locale, || {
            syna::l10n::Catalog::new(locale, resource, markdown_common::KEYS).unwrap()
        });
        drop(black_box(catalog));
    }
    println!("ftl_bytes={packaged}");
    for status in [true, false] {
        let mut reader = Reader::with_gender(
            markdown_common::SAMPLE.into(),
            markdown_common::EDITOR_GENDER,
        );
        reader.resize(Size {
            width: 960.,
            height: 420.,
        });
        if !status {
            let (words, credit) = reader.status_labels.take().unwrap();
            reader.ui.world.despawn(words.0);
            reader.ui.world.despawn(credit.0);
        }
        frame(&mut reader, true);
        println!("sample with accessibility, status labels={status}");
        for _ in LANGUAGES {
            let locale = measure("first-switch", || {
                let locale = reader.switch_language();
                frame(&mut reader, true);
                locale
            });
            println!("switched to {locale}");
        }
        replay("cached-switch", |_| {
            reader.switch_language();
            frame(&mut reader, true);
        });
    }
    let mut reader = Reader::with_gender("One  word".into(), markdown_common::EDITOR_GENDER);
    reader.resize(Size {
        width: 960.,
        height: 600.,
    });
    frame(&mut reader, false);
    reader.toggle();
    let focus = Caret::at(4);
    assert!(reader.edit(Command::Custom(Edit::Select {
        anchor: focus,
        focus
    })));
    frame(&mut reader, false);
    assert!(reader.status_labels.is_some());
    for _ in LANGUAGES {
        reader.switch_language();
        frame(&mut reader, false);
    }
    assert!(reader.catalogs.iter().all(Option::is_some));
    replay("switch", |_| {
        reader.switch_language();
        frame(&mut reader, false);
    });
    for (language, (locale, _)) in LANGUAGES.into_iter().enumerate() {
        reader.set_language(language);
        frame(&mut reader, false);
        println!("status locale={locale}");
        replay("typing", |step| {
            let edit = if step % 2 == 0 {
                Edit::Insert("x".into())
            } else {
                Edit::Backspace
            };
            assert!(reader.edit(Command::Custom(edit)));
            frame(&mut reader, false);
            assert_eq!(reader.last_count, 3 - step % 2);
        });
        assert_eq!(reader.view.source(), "One  word");
        let epoch = reader.extractor.scene().epoch;
        replay("idle", |_| frame(&mut reader, false));
        assert_eq!(reader.extractor.scene().epoch, epoch);
    }
}
