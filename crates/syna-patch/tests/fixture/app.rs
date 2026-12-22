extern crate self as syna;

pub use syna_patch::{self as patch, patchable};

mod policy;
mod version;

use {
    core::time::Duration,
    policy::behavior,
    std::{fs, sync::Arc, time::Instant},
};

#[derive(Debug)]
struct Draft(&'static str);

impl syna_world::Component for Draft {}

fn main() {
    assert_eq!(std::env::args().nth(1).unwrap(), "--inspect");
    let mut session =
        patch::Session::start(behavior::PATCH, "src/policy.rs".as_ref(), Arc::new(|| {})).unwrap();
    if version::VERSION == 2 {
        assert!(session.restore(|_| Err("wrong version".into())).is_err());
        session.presented();
        assert!(
            session
                .restore(|bytes| {
                    fs::write("restored", bytes).unwrap();
                    Ok(())
                })
                .unwrap()
        );
        session.presented();
        return;
    }
    let mut world = syna_world::World::new();
    let entity = world.spawn();
    world.insert(entity, Draft("draft")).unwrap();
    let callback = behavior::next_language;
    let original = fs::read_to_string("src/policy.rs").unwrap();
    let start = Instant::now();
    let mut stage = 0;
    fs::write("src/policy.rs", original.replace("+ 1", "+ 2")).unwrap();
    loop {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "timeout at {stage}"
        );
        std::thread::sleep(Duration::from_millis(20));
        let Some(update) = session.dispatch(|| {
            assert_eq!(stage, 2);
            Ok(world.get::<Draft>(entity).unwrap().0.as_bytes().to_vec())
        }) else {
            continue;
        };
        eprintln!("{}", update.event.details);
        let _scope = session.enter();
        assert_eq!(callback(0, 5), 2);
        assert!(world.contains(entity));
        match stage {
            0 => fs::write("src/version.rs", "pub const VERSION:u32=missing;").unwrap(),
            1 => {
                assert!(!update.restart);
                assert_eq!(world.get::<Draft>(entity).unwrap().0, "draft");
                world.insert(entity, Draft("latest draft")).unwrap();
                assert!(update.event.details.contains("missing"));
                fs::write("src/version.rs", "pub const VERSION:u32=2;").unwrap();
            }
            _ => {
                assert!(update.restart);
                break;
            }
        }
        stage += 1;
    }
}
