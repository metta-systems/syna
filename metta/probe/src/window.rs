//! Single-window Vesper adapter. The surface mapping lives for the guest lifetime.
use {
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
        let mut table = KeyTableKey::from_key(
            UntypedKey::from_key(RawKey::from_wire(init.memory))
                .retype(
                    ObjectType::KEY_TABLE,
                    TABLE_BITS,
                    TABLE_GUARD,
                    1,
                    &own,
                    table_slot,
                    Rights::all(),
                )
                .unwrap_or_else(|error| panic!("surface table: {:?}", error.code())),
        );
        let events = crate::input::Events::open(&compositor);
        let id = compositor
            .create_window(&table, width, height, 0)
            .unwrap_or_else(|error| {
                if let Error::Exception(Exception::InstallFailed { installed }) = error {
                    for index in 0..installed.min(count) {
                        let _ = table.delete(frame_key(index));
                    }
                }
                panic!("create_window: {error:?}");
            });
        if let Err(error) = map_surface(init, &table, &own, table_slot + 1, count) {
            let _ = compositor.destroy(id);
            panic!("surface mapping: {:?}", error.code());
        }
        let area = compositor.data_area().expect("compositor title area");
        assert!(area.write_bytes(0, title.as_bytes()));
        compositor
            .set_title(id, area.reference(0, title.len() as u64).unwrap())
            .unwrap();
        Self {
            compositor,
            events,
            id,
            order,
            width: width as usize,
            height: height as usize,
            pitch: (pitch_bytes(width) / 4) as usize,
            surface: core::ptr::with_exposed_provenance_mut(SURFACE_WINDOW_VA as usize),
        }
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
        // SAFETY: all Frames covering pitch * height are mapped before open
        // returns. This single guest thread is the only writer.
        let surface =
            unsafe { core::slice::from_raw_parts_mut(self.surface, self.pitch * self.height) };
        for row in top..top + height {
            let source = row * self.width + left;
            let target = row * self.pitch + left;
            for (output, &[red, green, blue, alpha]) in surface[target..target + width]
                .iter_mut()
                .zip(&pixels[source..source + width])
            {
                // Source-over white for the counter's transparent canvas.
                // Vello has already multiplied the color channels by alpha.
                let paper = 255 - alpha;
                let (low, high) = if self.order == PixelOrder::Rgb {
                    (red, blue)
                } else {
                    (blue, red)
                };
                *output = u32::from_le_bytes([
                    low.saturating_add(paper),
                    green.saturating_add(paper),
                    high.saturating_add(paper),
                    255,
                ]);
            }
        }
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

fn map_surface(
    init: &DriverInit,
    table: &KeyTableKey,
    own: &KeyTableKey,
    scratch: u32,
    count: u32,
) -> Result<(), CapError> {
    let mut local = KeyTableKey::from_key(local_key(init.table, KeySlot::SELF_KEYTABLE.0));
    for index in 0..count {
        let copy = table.copy_derive(
            frame_key(index),
            own,
            scratch,
            Rights(Rights::READ | Rights::WRITE | Rights::GRANT),
        )?;
        let mapping = FrameKey::from_key(copy).map(
            RawKey::from_wire(init.address_space),
            SURFACE_WINDOW_VA + u64::from(index) * FRAME_BYTES,
            Rights(Rights::READ | Rights::WRITE),
            FrameAttribute::Default,
        );
        local.delete(copy)?;
        mapping?;
    }
    Ok(())
}
