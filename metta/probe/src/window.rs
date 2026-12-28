//! One active surface per Vesper address space.
use {
    alloc::vec::Vec,
    compositor_client::compositor_v1::{Bindings, Client, Error, Exception, PixelOrder},
    core::sync::atomic::{Ordering, fence},
    libcompositor_core::surface::{FRAME_BYTES, frames, pitch_bytes},
    libdevice_driver::{DriverInit, SURFACE_WINDOW_VA, local_key},
    libobject::{
        CapError, EventCountKey, FrameAttribute, FrameKey, KeySlot, KeyTableKey, ObjectType,
        RawKey, Rights, UntypedKey,
    },
};

const TABLE_BITS: u8 = 4;
const TABLE_GUARD: u32 = 0x535;

fn frame_key(index: u32) -> RawKey {
    RawKey::new(KeySlot((TABLE_GUARD << TABLE_BITS) | index), 1)
}

pub struct Window {
    events: crate::input::Events,
    mapping: Mapping,
    compositor: Client,
    id: u32,
    order: PixelOrder,
    width: usize,
    height: usize,
    pitch: usize,
    surface: *mut u32,
}

impl Window {
    pub fn open(
        init: &DriverInit,
        table_slot: u32,
        timer: &EventCountKey,
        size: [u16; 2],
        title: &str,
        receiver: Option<crate::input::Events>,
    ) -> Self {
        let [width, height] = size.map(u32::from);
        let count = frames(width, height).expect("invalid window size");
        assert!(count <= 1 << TABLE_BITS);
        let compositor = Client::new(Bindings::from_imports(init.imports()));
        // The application and compositor start independently.
        let mut attempts = 0;
        let order = loop {
            match compositor.pixel_order() {
                Ok(order) => break order,
                Err(Error::Call { .. }) if attempts < 500 => {
                    attempts += 1;
                    let _ = timer.sleep(10_000_000);
                }
                Err(error) => panic!("pixel_order: {error:?}"),
            }
        };
        let own = KeyTableKey::from_key(RawKey::from_wire(init.table));
        let table_key = UntypedKey::from_key(RawKey::from_wire(init.memory))
            .retype(
                ObjectType::KEY_TABLE,
                TABLE_BITS,
                TABLE_GUARD,
                1,
                &own,
                table_slot,
                Rights::all(),
            )
            .unwrap_or_else(|error| panic!("surface table: {:?}", error.code()));
        let events = receiver.unwrap_or_else(|| crate::input::Events::open(&compositor));
        let mut mapping = Mapping {
            local: KeyTableKey::from_key(local_key(init.table, KeySlot::SELF_KEYTABLE.0)),
            table: KeyTableKey::from_key(table_key),
            table_key,
            count,
            mapped: Vec::new(),
        };
        let id = match compositor.create_window(&mapping.table, width, height, 0) {
            Ok(id) => id,
            Err(error) => {
                mapping.count = match error {
                    Error::Exception(Exception::InstallFailed { installed }) => {
                        installed.min(count)
                    }
                    _ => 0,
                };
                // The guest aborts on panic, so release installed keys explicitly.
                drop(mapping);
                panic!("create_window: {error:?}");
            }
        };
        if let Err(error) = mapping.map(init, &own, table_slot + 1) {
            let _ = compositor.destroy(id);
            drop(mapping);
            panic!("surface mapping: {:?}", error.code());
        }
        let area = compositor.data_area().expect("compositor title area");
        assert!(area.write_bytes(0, title.as_bytes()));
        if let Err(error) = compositor.set_title(id, area.reference(0, title.len() as u64).unwrap())
        {
            let _ = compositor.destroy(id);
            drop(mapping);
            panic!("set_title: {error:?}");
        }
        Self {
            compositor,
            events,
            mapping,
            id,
            order,
            width: width as usize,
            height: height as usize,
            pitch: (pitch_bytes(width) / 4) as usize,
            surface: core::ptr::with_exposed_provenance_mut(SURFACE_WINDOW_VA as usize),
        }
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn check_foreign(&self, foreign: u32) {
        assert_ne!(self.id, foreign);
        let denied = Err(Error::Exception(Exception::NoWindow));
        assert_eq!(self.compositor.commit(foreign, 0, 0, 1, 1), denied);
        assert_eq!(self.compositor.destroy(foreign), denied);
    }

    /// The receive ring belongs to this client and already has posted buffers.
    pub fn close(self) -> crate::input::Events {
        self.compositor.destroy(self.id).unwrap();
        drop(self.mapping);
        assert_eq!(
            self.compositor.commit(self.id, 0, 0, 1, 1),
            Err(Error::Exception(Exception::NoWindow))
        );
        assert_eq!(
            self.compositor.destroy(self.id),
            Err(Error::Exception(Exception::NoWindow))
        );
        self.events
    }

    pub fn wait_input(
        &mut self,
        deadline: Option<core::time::Duration>,
        batch: &mut alloc::vec::Vec<syna_input::Event>,
    ) {
        self.events.wait(&self.compositor, self.id, deadline, batch);
    }

    pub fn present(&mut self, pixels: &[[u8; 4]], [left, top, width, height]: [usize; 4]) {
        assert_eq!(pixels.len(), self.width * self.height);
        assert!(width > 0 && width <= self.width && left <= self.width - width);
        assert!(height > 0 && height <= self.height && top <= self.height - height);
        let order = self.order;
        let stride = self.width;
        self.draw([left, top, width, height], |surface, pitch| {
            for row in top..top + height {
                let source = row * stride + left;
                let target = row * pitch + left;
                for (output, &[red, green, blue, alpha]) in surface[target..target + width]
                    .iter_mut()
                    .zip(&pixels[source..source + width])
                {
                    let paper = 255 - alpha;
                    *output = pixel(
                        order,
                        [
                            red.saturating_add(paper),
                            green.saturating_add(paper),
                            blue.saturating_add(paper),
                        ],
                    );
                }
            }
        });
    }

    pub fn paint(&mut self, mut color: impl FnMut(usize, usize) -> [u8; 3]) {
        let (width, height, order) = (self.width, self.height, self.order);
        self.draw([0, 0, width, height], |surface, pitch| {
            for y in 0..height {
                for x in 0..width {
                    surface[y * pitch + x] = pixel(order, color(x, y));
                }
            }
        });
    }

    fn draw(
        &mut self,
        [left, top, width, height]: [usize; 4],
        draw: impl FnOnce(&mut [u32], usize),
    ) {
        // SAFETY: all Frames covering pitch * height are mapped before open
        // returns. This single guest thread is the only writer.
        let surface =
            unsafe { core::slice::from_raw_parts_mut(self.surface, self.pitch * self.height) };
        draw(surface, self.pitch);
        fence(Ordering::Release);
        self.compositor
            .commit(
                self.id,
                left as i32,
                top as i32,
                width as u32,
                height as u32,
            )
            .unwrap();
    }
}

fn pixel(order: PixelOrder, [red, green, blue]: [u8; 3]) -> u32 {
    let (low, high) = if order == PixelOrder::Rgb {
        (red, blue)
    } else {
        (blue, red)
    };
    u32::from_le_bytes([low, green, high, 255])
}

// Vesper records mapping identity on the exact key used for Map. Keep
// those copies until Unmap, including when a later Frame fails to map.
struct Mapping {
    local: KeyTableKey,
    table: KeyTableKey,
    table_key: RawKey,
    count: u32,
    mapped: Vec<RawKey>,
}

impl Mapping {
    fn map(&mut self, init: &DriverInit, own: &KeyTableKey, first: u32) -> Result<(), CapError> {
        for index in 0..self.count {
            let copy = self.table.copy_derive(
                frame_key(index),
                own,
                first + index,
                Rights(Rights::READ | Rights::WRITE | Rights::GRANT),
            )?;
            if let Err(error) = FrameKey::from_key(copy).map(
                RawKey::from_wire(init.address_space),
                SURFACE_WINDOW_VA + u64::from(index) * FRAME_BYTES,
                Rights(Rights::READ | Rights::WRITE),
                FrameAttribute::Default,
            ) {
                self.local.delete(copy)?;
                return Err(error);
            }
            self.mapped.push(copy);
        }
        Ok(())
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        for copy in self.mapped.drain(..) {
            FrameKey::from_key(copy)
                .unmap()
                .unwrap_or_else(|error| panic!("unmap: {:?}", error.code()));
            self.local
                .delete(copy)
                .unwrap_or_else(|error| panic!("mapped key: {:?}", error.code()));
        }
        for index in 0..self.count {
            self.table
                .delete(frame_key(index))
                .unwrap_or_else(|error| panic!("lent key: {:?}", error.code()));
        }
        self.local
            .delete(self.table_key)
            .unwrap_or_else(|error| panic!("table key: {:?}", error.code()));
    }
}
