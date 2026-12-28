//! An independent program drawing directly into a compositor surface.
use {
    crate::window::Window,
    alloc::vec::Vec,
    compositor_client::{window_activation_v1 as activation, window_placement_v1 as placement},
    libdevice_driver::DriverInit,
    libobject::EventCountKey,
    syna_input::{Input, Key},
};

pub const TITLE: &str = "Syna palette";
pub const COUNTER: &str = "Syna counter";
const SIZE: [u16; 2] = [224, 128];

pub fn find(init: &DriverInit, timer: &EventCountKey, title: &str) -> u32 {
    let client = activation::Client::new(activation::Bindings::from_imports(init.imports()));
    let area = client.data_area().unwrap();
    assert!(area.write_bytes(0, title.as_bytes()));
    for _ in 0..500 {
        let stage = area.reference(0, title.len() as u64).unwrap();
        match client.window_by_title(stage) {
            Ok(id) => return id,
            Err(
                activation::Error::Exception(activation::Exception::NoWindow)
                | activation::Error::Call { .. },
            ) => {
                let _ = timer.sleep(10_000_000);
            }
            Err(error) => panic!("window lookup: {error:?}"),
        }
    }
    panic!("missing window {title}")
}

pub fn reject_resize(init: &DriverInit, id: u32) {
    let placement = placement::Client::new(placement::Bindings::from_imports(init.imports()));
    let origin = placement.position(id).unwrap();
    assert_eq!(
        placement.set_size(id, 640, 256),
        Err(placement::Error::Exception(
            placement::Exception::NotImplemented
        ))
    );
    assert_eq!(placement.position(id).unwrap(), origin);
}

fn draw(window: &mut Window, focused: bool, selected: usize) {
    let colors = [
        [248, 121, 93],
        [255, 193, 91],
        [59, 201, 168],
        [93, 154, 244],
    ];
    window.paint(|x, y| {
        if !(3..221).contains(&x) || !(3..125).contains(&y) {
            return if focused {
                [112, 238, 224]
            } else {
                [104, 120, 144]
            };
        }
        let column = x.saturating_sub(12) / 50;
        if (12..212).contains(&x) && (x - 12) % 50 < 46 && (16..112).contains(&y) {
            if column == selected && y >= 106 {
                return [255; 3];
            }
            if y < 100 {
                return colors[column];
            }
        }
        [34, 48, 69]
    });
}

pub fn run(init: &DriverInit, slot: u32, timer: &EventCountKey) -> ! {
    let placement = placement::Client::new(placement::Bindings::from_imports(init.imports()));
    let mut window = Window::open(init, slot, timer, SIZE, TITLE, None);
    placement.move_window(window.id(), 440, 60).unwrap();
    let mut selected = 0;
    let mut focused = false;
    let mut reopened = false;
    draw(&mut window, focused, selected);
    let counter = find(init, timer, COUNTER);
    window.check_foreign(counter);
    log::info!("peer isolation PASS");
    let mut batch = Vec::new();
    loop {
        window.wait_input(None, &mut batch);
        let mut dirty = false;
        for event in &batch {
            match event.input {
                Input::Focus(value) => {
                    focused = value;
                    log::info!("peer focus={value}");
                }
                Input::Key {
                    key: Key::Space | Key::Enter,
                    pressed: true,
                    repeat: false,
                } if focused => {
                    selected = (selected + 1) % 4;
                    log::info!("peer selected={selected}");
                }
                ref input if focused && !reopened && crate::input::diagnostic(input) => {
                    let old = window.id();
                    let events = window.close();
                    assert_eq!(
                        placement.set_size(old, 640, 256),
                        Err(placement::Error::Exception(placement::Exception::NoWindow))
                    );
                    window = Window::open(init, slot, timer, SIZE, TITLE, Some(events));
                    assert_ne!(window.id(), old);
                    placement.move_window(window.id(), 704, 60).unwrap();
                    window.check_foreign(counter);
                    selected = 0;
                    focused = false;
                    reopened = true;
                    log::info!("peer reopened old={old} new={}", window.id());
                }
                _ => continue,
            }
            dirty = true;
        }
        if dirty {
            draw(&mut window, focused, selected);
            if reopened && !focused {
                crate::metrics::memory("peer");
            }
        }
    }
}
