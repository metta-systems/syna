//! Experimental development support for trusted local Rust modules.
mod compiler;
mod contract;
pub mod launch;
mod session;

use {
    core::{cell::RefCell, marker::PhantomData},
    std::{rc::Rc, sync::Arc},
};
pub use {
    session::{Session, Update},
    syna_patch_macros::patchable,
};

#[derive(Clone, Copy)]
pub struct Module {
    pub signature: &'static str,
}

#[repr(C)]
struct Reply {
    value: u64,
    ok: u32,
}

type Entry = unsafe extern "C" fn(u32, u64, u64) -> Reply;

struct Generation {
    module: Module,
    entry: Entry,
    // Drop the library before deleting its unique directory (notably on Windows).
    _library: libloading::Library,
    _directory: tempfile::TempDir,
}

thread_local! {static ACTIVE:RefCell<Option<Arc<Generation>>>=const{RefCell::new(None)};}

/// Restores the previous window even during unwinding. Cannot migrate between threads.
pub struct Scope(Option<Arc<Generation>>, PhantomData<Rc<()>>);

impl Scope {
    fn enter(generation: Option<Arc<Generation>>) -> Self {
        Self(ACTIVE.replace(generation), PhantomData)
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        ACTIVE.set(self.0.take());
    }
}

#[doc(hidden)]
pub fn invoke(module: Module, index: u32, words: [u64; 2]) -> Option<u64> {
    let generation = ACTIVE.with_borrow(Clone::clone)?;
    if generation.module.signature != module.signature {
        return None;
    }
    // The compiler emits the fixed bridge. No symbol escapes its owning generation.
    let result = unsafe { (generation.entry)(index, words[0], words[1]) };
    (result.ok == 1).then_some(result.value)
}

#[cfg(test)]
extern crate self as syna;

#[cfg(test)]
pub use crate as patch;

#[cfg(test)]
mod tests {
    use super::*;

    #[patchable]
    pub mod behavior {
        pub fn next(current: usize, total: usize) -> usize {
            (current + 1) % total
        }

        pub fn panel(color: u32) -> u32 {
            color
        }
    }

    const SOURCE: &str = r#"#[cfg_attr(feature="dev", syna::patchable)]
    pub mod behavior{
        pub fn next(current:usize,total:usize)->usize{(current+2)%total}
        pub fn panel(color:u32)->u32{color ^ 255}
    }"#;

    #[test]
    fn old_callbacks_follow_the_window_and_retire_with_the_last_lease() {
        let cache = tempfile::tempdir().unwrap();
        let compile = |source: &str| compiler::compile(behavior::PATCH, source, cache.path());
        let callback = behavior::next;
        let first = compile(SOURCE).unwrap().unwrap();
        let lease = Arc::downgrade(&first);
        let scope = Scope::enter(Some(first));
        assert_eq!(callback(0, 5), 2);
        assert_eq!(behavior::panel(255), 0);
        assert!(compile(&SOURCE.replace("+2", "+missing")).is_err());
        assert_eq!(callback(0, 5), 2);
        for change in [
            SOURCE.replace("current:usize", "current:u32"),
            SOURCE.replace("color ^ 255", "std::process::id()"),
            SOURCE.replace("color ^ 255", "todo!()"),
        ] {
            assert!(compile(&change).unwrap().is_none());
        }
        let next = compile(&SOURCE.replace("+2", "+3")).unwrap().unwrap();
        {
            let _other = Scope::enter(Some(next));
            assert_eq!(callback(0, 5), 3);
            assert!(lease.upgrade().is_some());
        }
        assert_eq!(callback(0, 5), 2);
        drop(scope);
        assert!(lease.upgrade().is_none());
        assert_eq!(callback(0, 5), 1);
    }

    #[test]
    #[ignore = "local compiler latency and process RSS probe"]
    fn repeated_swaps() {
        let cache = tempfile::tempdir().unwrap();
        let rss = || {
            let result = std::process::Command::new("ps")
                .args(["-o", "rss=", "-p", &std::process::id().to_string()])
                .output()
                .unwrap();
            String::from_utf8(result.stdout)
                .unwrap()
                .trim()
                .parse::<i64>()
                .unwrap()
        };
        let initial = rss();
        let mut times = Vec::new();
        for step in 1..=20 {
            let start = std::time::Instant::now();
            let generation = compiler::compile(
                behavior::PATCH,
                &SOURCE.replace("+2", &format!("+{step}")),
                cache.path(),
            )
            .unwrap()
            .unwrap();
            let scope = Scope::enter(Some(generation));
            assert_eq!(behavior::next(0, 100), step);
            times.push(start.elapsed());
            drop(scope);
        }
        times.sort();
        eprintln!(
            "20 swaps median {:?}, p95 {:?}, RSS delta {} KiB",
            times[9],
            times[18],
            rss() - initial
        );
    }
}
