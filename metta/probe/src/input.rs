//! Translate compositor frames into synchronized Syna input batches.
use {
    alloc::vec::Vec,
    compositor_client::compositor_v1::Client,
    core::time::Duration,
    libcompositor_core::{
        events::{EventChannel, Receiver, data_area},
        router::MAX_ROUTED,
    },
    libobject::{CapError, EventCountKey, RawKey},
    syna_input::{Button, Event, Input, Key, Modifiers, PointerChange},
    vesper_input_event::{
        record::{EVENT_SIZE, Event as Record, KEY_REPEAT, KEY_UP, Kind},
        usage::{generic_desktop, is_modifier, keyboard, page, page_of, usage_of},
    },
};

/// The board may have only a USB mouse. Run diagnostics on release so
/// the pressed control is no longer held during the test.
pub fn diagnostic(input: &Input) -> bool {
    matches!(
        input,
        Input::Key {
            key: Key::Escape,
            pressed: false,
            ..
        } | Input::Pointer {
            change: PointerChange::Up(Button::Secondary),
            ..
        }
    )
}

pub struct Events {
    signal: EventCountKey,
    receiver: Receiver<'static, EventCountKey>,
    position: [f32; 2],
    modifiers: u8,
}

impl Events {
    pub fn open(client: &Client) -> Self {
        let area = client
            .channel()
            .filter(|area| area.event != 0)
            .expect("compositor input channel");
        let completed = EventCountKey::from_key(RawKey::from_wire(area.event));
        // SAFETY: Kickstart maps these pages for the program lifetime. This
        // is the only receiver and posts its buffers before create_window.
        let receiver = unsafe {
            Receiver::new(
                EventChannel::at(area.control),
                data_area(area.control),
                completed,
            )
        };
        Self {
            receiver,
            signal: EventCountKey::from_key(RawKey::from_wire(area.event)),
            position: [-1.; 2],
            modifiers: 0,
        }
    }

    fn first_record(&mut self, deadline: Option<Duration>) -> Option<Record> {
        let Some(deadline) = deadline else {
            return Some(
                self.receiver
                    .wait_event()
                    .unwrap_or_else(|_| panic!("compositor channel failed")),
            );
        };
        loop {
            // Read before draining. An arrival between the drain and await
            // has already advanced the count, so the await returns at once.
            let observed = self.signal.read().unwrap_or_else(|_| panic!("input count"));
            if let Some(record) = self.receiver.next_event() {
                return Some(record);
            }
            let now = Duration::from_nanos(libuser::clock::now_ns());
            let remaining = deadline.checked_sub(now)?;
            if remaining.is_zero() {
                return None;
            }
            let timeout = remaining.as_nanos().min(u128::from(u64::MAX - 1)) as u64;
            match self.signal.await_ge(observed + 1, timeout) {
                Ok(_) => {}
                Err(CapError::TimedOut { .. }) => return None,
                Err(error) => panic!("input wait: {:?}", error.code()),
            }
        }
    }

    pub fn wait(
        &mut self,
        client: &Client,
        window: u32,
        deadline: Option<Duration>,
        batch: &mut Vec<Event>,
    ) {
        batch.clear();
        let Some(mut record) = self.first_record(deadline) else {
            return;
        };
        let mut dropped = false;
        // A delivery contains the complete group. Never sample halfway
        // through a pointer coordinate pair or a dropped-input recovery.
        loop {
            if record.kind == Kind::Dropped {
                dropped = true;
            }
            if record.subject == window && record.kind == Kind::Sync {
                if dropped {
                    self.recover(client, window, record.timestamp, batch);
                }
                return;
            }
            if record.subject == window && !dropped {
                self.translate(record, false, batch);
            }
            record = self
                .receiver
                .wait_event()
                .unwrap_or_else(|_| panic!("incomplete compositor frame"));
        }
    }

    fn recover(&mut self, client: &Client, window: u32, timestamp: u64, batch: &mut Vec<Event>) {
        batch.clear();
        self.translate(
            Record::new(timestamp, window, Kind::Focus, 0, 0),
            true,
            batch,
        );
        let area = client.data_area().unwrap();
        let stage = area.reference(0, (MAX_ROUTED * EVENT_SIZE) as u64).unwrap();
        let length = client.snapshot(stage).unwrap() as usize;
        assert!(length <= MAX_ROUTED * EVENT_SIZE && length.is_multiple_of(EVENT_SIZE));
        for offset in (0..length).step_by(EVENT_SIZE) {
            let mut bytes = [0; EVENT_SIZE];
            assert!(area.read_bytes(offset as u64, &mut bytes));
            let record = Record::from_bytes(&bytes).unwrap();
            if record.subject == window {
                self.translate(record, true, batch);
            }
        }
        log::info!("snapshot recovered window={window} events={}", batch.len());
    }

    fn translate(&mut self, record: Record, snapshot: bool, batch: &mut Vec<Event>) {
        let usage = usage_of(record.code);
        let pressed = record.value != KEY_UP;
        let input = match record.kind {
            Kind::Focus => {
                if !pressed {
                    self.modifiers = 0;
                    self.position = [-1.; 2];
                }
                Input::Focus(pressed)
            }
            Kind::Leave => {
                self.position = [-1.; 2];
                Input::Pointer {
                    kind: Default::default(),
                    id: 0,
                    position: self.position,
                    change: PointerChange::Move,
                }
            }
            Kind::Abs if page_of(record.code) == page::GENERIC_DESKTOP => {
                // Vesper sends the pair in X, Y order.
                match usage {
                    generic_desktop::X => {
                        self.position[0] = record.value as f32;
                        return;
                    }
                    generic_desktop::Y => self.position[1] = record.value as f32,
                    _ => return,
                }
                Input::Pointer {
                    kind: Default::default(),
                    id: 0,
                    position: self.position,
                    change: PointerChange::Move,
                }
            }
            Kind::Key if is_modifier(record.code) => {
                let bit = 1 << (usage - keyboard::FIRST_MODIFIER);
                if pressed {
                    self.modifiers |= bit;
                } else {
                    self.modifiers &= !bit;
                }
                Input::Modifiers
            }
            // A snapshot describes held controls, not new activation edges.
            Kind::Key if snapshot => return,
            Kind::Key if page_of(record.code) == page::BUTTON => {
                let button = match usage {
                    1 => Button::Primary,
                    2 => Button::Secondary,
                    3 => Button::Middle,
                    other => Button::Other(other),
                };
                Input::Pointer {
                    kind: Default::default(),
                    id: 0,
                    position: self.position,
                    change: if pressed {
                        PointerChange::Down(button)
                    } else {
                        PointerChange::Up(button)
                    },
                }
            }
            Kind::Key if page_of(record.code) == page::KEYBOARD => {
                let key = match usage {
                    keyboard::TAB => Key::Tab,
                    keyboard::ENTER => Key::Enter,
                    keyboard::SPACE => Key::Space,
                    keyboard::ESCAPE => Key::Escape,
                    _ => return,
                };
                Input::Key {
                    key,
                    pressed,
                    repeat: record.value == KEY_REPEAT,
                }
            }
            _ => return,
        };
        let held = self.modifiers | (self.modifiers >> 4);
        batch.push(Event {
            at: Duration::from_nanos(record.timestamp),
            input,
            modifiers: Modifiers {
                control: held & 1 != 0,
                shift: held & 2 != 0,
                alt: held & 4 != 0,
                meta: held & 8 != 0,
            },
        });
    }
}
