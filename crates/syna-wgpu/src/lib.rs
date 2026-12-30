//! Vello rendering into a persistent RGBA8 image with optional window output.
mod allocation;

pub use allocation::WindowAllocation;
use {
    std::{collections::BTreeMap, sync::Arc},
    syna_render::{Retirement, color},
    syna_scene::{Layer, Paint, Rect, Scene},
    vello::{
        AaConfig, RenderParams, Renderer,
        kurbo::{Affine, Rect as PixelRect},
        peniko::{Blob, Fill, FontData},
        util::{RenderContext, RenderSurface},
        wgpu::*,
    },
};

// Include every pixel copied from scratch, even at fractional scale. A
// single enclosing rectangle keeps culling linear for many damage regions.
// Vello can retain RGB in zero-alpha edge pixels. Include that fringe both
// when clearing the old footprint and selecting nearby visuals to replay.
fn copy_bounds(rect: Rect, scale: f32) -> PixelRect {
    PixelRect::new(
        (rect.x * scale).floor() as f64,
        (rect.y * scale).floor() as f64,
        ((rect.x + rect.size.width) * scale).ceil() as f64,
        ((rect.y + rect.size.height) * scale).ceil() as f64,
    )
    .inflate(1., 1.)
}

// Vello keys atlas uploads by blob ID. The blob holds the allocation alive,
// so its address cannot be recycled while the key is still in this map.
#[derive(Default)]
struct Resources {
    blobs: BTreeMap<(usize, u16, u16), (Blob<u8>, bool)>,
    #[cfg(test)]
    uploads: usize,
}

impl Resources {
    fn blob(&mut self, bytes: &Arc<[u8]>, width: u16, height: u16) -> Blob<u8> {
        let key = (bytes.as_ptr() as usize, width, height);
        let (blob, used) = self.blobs.entry(key).or_insert_with(|| {
            #[cfg(test)]
            {
                self.uploads += 1;
            }
            (Blob::new(Arc::new(bytes.clone())), true)
        });
        *used = true;
        blob.clone()
    }

    fn finish(&mut self) {
        self.blobs.retain(|_, (_, used)| core::mem::take(used));
    }
}

fn encode(
    resources: &mut Resources,
    scene: &Scene,
    scale: f32,
    damage: Option<PixelRect>,
    target: PixelRect,
) -> vello::Scene {
    let mut output = vello::Scene::new();
    let mut groups = syna_render::GroupStack::default();
    for item in scene.items() {
        // Keep the ID of an undamaged resource while its visual remains mounted.
        let resource = match &item.visual.paint {
            Paint::Image {
                pixels,
                width,
                height,
            } => Some((pixels.as_ptr() as usize, *width, *height)),
            Paint::Glyphs { font, .. } => Some((scene.font(*font).as_ptr() as usize, 0, 0)),
            _ => None,
        };
        if let Some(key) = resource
            && let Some((_, used)) = resources.blobs.get_mut(&key)
        {
            *used = true;
        }
        let Some(clip) = syna_render::raster_clip(&item, scale) else {
            continue;
        };
        if damage.is_some_and(|region| region.intersect(clip).is_zero_area()) {
            continue;
        }
        let (close, open) = groups.transition(&item.groups);
        for _ in 0..close {
            output.pop_layer();
        }
        for &(_, opacity) in open {
            output.push_layer(
                Fill::NonZero,
                vello::peniko::Mix::Normal,
                opacity,
                Affine::IDENTITY,
                &target,
            );
        }
        for region in &item.clips {
            output.push_clip_layer(
                Fill::NonZero,
                Affine::IDENTITY,
                &syna_render::clip_path(region, scale),
            );
        }
        let brush = color(item.visual.color);
        match &item.visual.paint {
            Paint::Group(_) | Paint::Clip(_) => unreachable!(),
            Paint::Vector(image) => {
                use syna_render::VectorDraw;
                output.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &clip);
                syna_render::replay_vector(&item, image, scale, |operation| match operation {
                    VectorDraw::Push {
                        path,
                        transform,
                        fill,
                        opacity,
                    } => output.push_layer(
                        fill,
                        vello::peniko::Mix::Normal,
                        opacity,
                        transform,
                        path,
                    ),
                    VectorDraw::Pop => output.pop_layer(),
                    VectorDraw::Paint {
                        path,
                        transform,
                        brush,
                        space,
                        fill,
                        stroke,
                    } => {
                        if let Some(stroke) = stroke {
                            output.stroke(&stroke, transform, brush, Some(space), path);
                        } else {
                            output.fill(fill, transform, brush, Some(space), path);
                        }
                    }
                });
                output.pop_layer();
            }
            Paint::Layer(layer) => {
                output.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &clip);
                let transform = syna_render::layer_transform(&item, scale);
                match layer.as_ref() {
                    Layer::Shadow {
                        rect,
                        radius,
                        sigma,
                        color,
                    } => output.draw_blurred_rounded_rect(
                        transform,
                        *rect,
                        syna_render::tinted(*color, item.visual.color),
                        *radius,
                        *sigma,
                    ),
                    Layer::Fill { shape, brush } => output.fill(
                        Fill::NonZero,
                        transform,
                        &syna_render::layer_brush(*brush, item.visual.color),
                        None,
                        &shape.path(),
                    ),
                    Layer::Stroke {
                        shape,
                        brush,
                        width,
                    } => output.stroke(
                        &syna_render::stroke(*width),
                        transform,
                        &syna_render::layer_brush(*brush, item.visual.color),
                        None,
                        &shape.path(),
                    ),
                }
                output.pop_layer();
            }
            Paint::Solid if syna_render::transformed(&item) => {
                output.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &clip);
                output.fill(
                    Fill::NonZero,
                    syna_render::pixel_mapping(&item, scale),
                    brush,
                    None,
                    &item.visual.bounds.outline(),
                );
                output.pop_layer();
            }
            Paint::Solid => output.fill(Fill::NonZero, Affine::IDENTITY, brush, None, &clip),
            Paint::Image {
                width,
                height,
                pixels,
            } => {
                let (image, transform) = syna_render::image_brush_from_blob(
                    *width,
                    *height,
                    resources.blob(pixels, *width, *height),
                    item.visual.color,
                    syna_render::image_bounds(&item, scale),
                );
                output.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &clip);
                let transform = if syna_render::transformed(&item) {
                    syna_render::pixel_mapping(&item, scale) * transform
                } else {
                    transform
                };
                output.draw_image(&image, transform);
                output.pop_layer();
            }
            Paint::Glyphs { font, size, glyphs } => {
                // Match CPU compositing for runs containing intrinsic color glyphs.
                let alpha = item.visual.color & 255;
                if alpha == 255 {
                    output.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &clip);
                } else {
                    output.push_layer(
                        Fill::NonZero,
                        vello::peniko::Mix::Normal,
                        alpha as f32 / 255.,
                        Affine::IDENTITY,
                        &clip,
                    );
                }
                let font = FontData::new(resources.blob(scene.font(*font), 0, 0), 0);
                output
                    .draw_glyphs(&font)
                    .transform(syna_render::layer_transform(&item, scale))
                    .font_size(*size)
                    .brush(color(item.visual.color | 255))
                    .draw(
                        Fill::NonZero,
                        glyphs.iter().map(|glyph| vello::Glyph {
                            id: glyph.id,
                            x: glyph.x,
                            y: glyph.y,
                        }),
                    );
                output.pop_layer();
            }
        }
        for _ in &item.clips {
            output.pop_layer();
        }
    }
    for _ in 0..groups.depth() {
        output.pop_layer();
    }
    resources.finish();
    output
}

pub struct Gpu {
    resources: Resources,
    context: RenderContext,
    surface: Option<RenderSurface<'static>>,
    renderer: Renderer,
    image: Texture,
    scratch: Texture,
    frames: Retirement<Scene>,
    trace_present: bool,
    trace_render: bool,
    first: bool,
    scale: f32,
}

fn texture(device: &Device, width: u32, height: u32) -> Texture {
    device.create_texture(&TextureDescriptor {
        label: Some("syna retained target"),
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::STORAGE_BINDING
            | TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_SRC
            | TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn message(error: impl core::fmt::Display) -> String {
    error.to_string()
}

#[cfg(any(target_os = "ios", test))]
fn check_vello_support(limits: &Limits, flags: DownlevelFlags) -> Result<(), String> {
    if !flags.contains(DownlevelFlags::INDIRECT_EXECUTION) {
        return Err("Vello requires indirect execution".into());
    }
    let mut result = Ok(());
    Limits::default().check_limits_with_fail_fn(limits, true, |name, required, available| {
        result = Err(format!(
            "{name} requires {required}, adapter allows {available}"
        ));
    });
    result
}

impl Gpu {
    /// Attach to a UIKit-owned Metal layer on the main thread.
    ///
    /// # Safety
    /// The caller must keep the CAMetalLayer alive until this renderer is dropped.
    #[cfg(target_os = "ios")]
    pub unsafe fn metal_layer(
        layer: *mut core::ffi::c_void,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let mut context = RenderContext::new();
        // SAFETY: the native view owns the layer for the renderer's lifetime.
        let surface = unsafe {
            context
                .instance
                .create_surface_unsafe(SurfaceTargetUnsafe::CoreAnimationLayer(layer))
        }
        .map_err(message)?;
        // Match Vello's adapter choice. Renderer::new alone succeeds on some
        // simulators that reject the first indirect buffer at draw time.
        let adapter = pollster::block_on(util::initialize_adapter_from_env_or_default(
            &context.instance,
            Some(&surface),
        ))
        .map_err(message)?;
        check_vello_support(
            &adapter.limits(),
            adapter.get_downlevel_capabilities().flags,
        )?;
        let surface = pollster::block_on(context.create_render_surface(
            surface,
            width,
            height,
            PresentMode::AutoVsync,
        ))
        .map_err(message)?;
        Self::new(context, Some(surface), width, height)
    }

    pub fn offscreen(width: u32, height: u32) -> Result<Self, String> {
        let mut context = RenderContext::new();
        pollster::block_on(context.device(None)).ok_or("no compatible wgpu adapter")?;
        Self::new(context, None, width, height)
    }

    pub fn window(
        window: impl Into<SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let mut context = RenderContext::new();
        let surface = pollster::block_on(context.create_surface(
            window,
            width,
            height,
            PresentMode::AutoVsync,
        ))
        .map_err(message)?;
        // Metal uses one more drawable than the requested frame latency.
        // Two drawables save a queued refresh in the 120 Hz scroll replay.
        #[cfg(target_os = "macos")]
        let surface = {
            let mut surface = surface;
            surface.config.desired_maximum_frame_latency = 1;
            context.configure_surface(&surface);
            surface
        };
        Self::new(context, Some(surface), width, height)
    }

    fn new(
        context: RenderContext,
        surface: Option<RenderSurface<'static>>,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let device = &context.devices[0].device;
        let trace_present = std::env::var_os("SYNA_TRACE_PRESENT").is_some();
        if trace_present {
            let info = device.adapter_info();
            eprintln!(
                "Adapter: {} ({:?}, {:?}), {} {}",
                info.name, info.device_type, info.backend, info.driver, info.driver_info
            );
        }
        let renderer = Renderer::new(device, Default::default()).map_err(message)?;
        Ok(Self {
            image: texture(device, width, height),
            scratch: texture(device, width, height),
            renderer,
            context,
            surface,
            frames: Retirement::default(),
            resources: Resources::default(),
            trace_render: std::env::var_os("SYNA_TRACE_RENDER").is_some(),
            trace_present,
            first: true,
            scale: 1.,
        })
    }

    /// Resize the retained image in physical pixels. The drawable stays at its physical size.
    pub fn resize(&mut self, width: u32, height: u32) {
        let device = &self.context.devices[0].device;
        self.image = texture(device, width, height);
        self.scratch = texture(device, width, height);
        self.first = true;
    }

    /// Configure the physical drawable independently of logical layout.
    pub fn size_surface(&mut self, width: u32, height: u32) {
        if let Some(surface) = &mut self.surface
            && (surface.config.width, surface.config.height) != (width, height)
        {
            self.context.resize_surface(surface, width, height);
        }
    }

    /// Encode overlapping visuals in painter order. Only damaged pixels replace
    /// the retained image. None forces an independent full redraw.
    pub fn draw(&mut self, scene: &Scene, damage: Option<&[Rect]>) -> Result<Option<u64>, String> {
        self.draw_scaled(scene, damage, 1.)
    }

    pub fn draw_scaled(
        &mut self,
        scene: &Scene,
        damage: Option<&[Rect]>,
        scale: f32,
    ) -> Result<Option<u64>, String> {
        assert!(scale.is_finite() && scale > 0.);
        if self.scale != scale {
            self.first = true;
            self.scale = scale;
        }
        let handle = &self.context.devices[0];
        let (device, queue) = (&handle.device, &handle.queue);
        let (width, height) = (self.image.width(), self.image.height());
        let mut encoder = device.create_command_encoder(&Default::default());
        let damage = damage.filter(|_| !self.first);
        if damage.is_none_or(|areas| !areas.is_empty()) {
            let target = if damage.is_some() {
                &self.scratch
            } else {
                &self.image
            };
            let start = self.trace_render.then(std::time::Instant::now);
            let copies = damage
                .unwrap_or_default()
                .iter()
                .map(|&area| copy_bounds(area, scale));
            let region = copies.clone().reduce(|bounds, next| bounds.union(next));
            let commands = encode(
                &mut self.resources,
                scene,
                scale,
                region.map(|area| area.inflate(1., 1.)),
                PixelRect::new(0., 0., width.into(), height.into()),
            );
            let encoded = start.map(|_| std::time::Instant::now());
            self.renderer
                .render_to_texture(
                    device,
                    queue,
                    &commands,
                    &target.create_view(&Default::default()),
                    &RenderParams {
                        base_color: color(0),
                        width,
                        height,
                        antialiasing_method: AaConfig::Area,
                    },
                )
                .map_err(message)?;
            // Only the diagnostic run serializes scratch and copy work.
            let rasterized = if self.trace_render {
                device
                    .poll(PollType::wait_indefinitely())
                    .map_err(message)?;
                Some(std::time::Instant::now())
            } else {
                None
            };
            // Color changes commonly report identical old and new coverage.
            let mut previous = None;
            let mut copy_count = 0;
            for rect in copies {
                if previous.replace(rect) == Some(rect) {
                    continue;
                }
                let x = rect.x0 as u32;
                let y = rect.y0 as u32;
                let right = (rect.x1 as u32).min(width);
                let bottom = (rect.y1 as u32).min(height);
                if right <= x || bottom <= y {
                    continue;
                }
                copy_count += 1;
                let origin = Origin3d { x, y, z: 0 };
                encoder.copy_texture_to_texture(
                    TexelCopyTextureInfo {
                        origin,
                        ..self.scratch.as_image_copy()
                    },
                    TexelCopyTextureInfo {
                        origin,
                        ..self.image.as_image_copy()
                    },
                    Extent3d {
                        width: right - x,
                        height: bottom - y,
                        depth_or_array_layers: 1,
                    },
                );
            }
            if let (Some(start), Some(encoded), Some(rasterized), Some(_)) =
                (start, encoded, rasterized, damage)
            {
                queue.submit([encoder.finish()]);
                device
                    .poll(PollType::wait_indefinitely())
                    .map_err(message)?;
                eprintln!(
                    "render,{},{},{},{},{}",
                    scene.epoch,
                    copy_count,
                    (encoded - start).as_nanos(),
                    (rasterized - encoded).as_nanos(),
                    rasterized.elapsed().as_nanos()
                );
                encoder = device.create_command_encoder(&Default::default());
            }
            self.first = false;
        }
        let mut frame = None;
        let acquire = self.trace_present.then(std::time::Instant::now);
        if let Some(surface) = &self.surface {
            let mut acquired = surface.surface.get_current_texture();
            if matches!(acquired, CurrentSurfaceTexture::Outdated) {
                self.context.configure_surface(surface);
                acquired = surface.surface.get_current_texture();
            }
            match acquired {
                CurrentSurfaceTexture::Success(output)
                | CurrentSurfaceTexture::Suboptimal(output) => {
                    surface.blitter.copy(
                        device,
                        &mut encoder,
                        &self.image.create_view(&Default::default()),
                        &output.texture.create_view(&Default::default()),
                    );
                    frame = Some(output);
                }
                reason @ (CurrentSurfaceTexture::Occluded | CurrentSurfaceTexture::Timeout) => {
                    if self.trace_present {
                        eprintln!("skipped,{},{reason:?}", scene.epoch);
                    }
                }
                _ => return Err("surface acquisition failed".into()),
            }
        }
        let acquired = acquire.map(|start| start.elapsed());
        let epoch = self.frames.submitted + 1;
        self.frames.submit(epoch, scene.clone());
        queue.submit([encoder.finish()]);
        if let Some(frame) = frame {
            let request = self.trace_present.then(std::time::Instant::now);
            queue.present(frame);
            if let (Some(acquired), Some(request)) = (acquired, request) {
                let elapsed = request.elapsed();
                eprintln!(
                    "present,{},{width},{height},{},{}",
                    scene.epoch,
                    acquired.as_nanos(),
                    elapsed.as_nanos()
                );
            }
            self.frames.present(epoch);
        }
        let waiting = self.trace_present.then(std::time::Instant::now);
        device
            .poll(PollType::wait_indefinitely())
            .map_err(message)?;
        if let Some(waiting) = waiting {
            eprintln!("wait,{},{}", scene.epoch, waiting.elapsed().as_nanos());
        }
        self.frames.gpu_done(epoch);
        // wgpu owns swapchain lifetimes. Simulate a separate release one frame late.
        self.frames.release(epoch - 1);
        // The current scene remains in use. All earlier submissions have
        // now completed, including those preceding a recovery snapshot.
        self.frames.retired().for_each(drop);
        Ok(scene.epoch.checked_sub(1))
    }

    /// A successful draw can still skip presentation on timeout or occlusion.
    pub fn last_draw_presented(&self) -> bool {
        self.frames.submitted != 0 && self.frames.presented == self.frames.submitted
    }

    pub fn readback(&self) -> Result<Vec<u8>, String> {
        let handle = &self.context.devices[0];
        let device = &handle.device;
        let row = self.image.width() * 4;
        let stride = row.next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&BufferDescriptor {
            label: None,
            size: u64::from(stride) * u64::from(self.image.height()),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.image.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            self.image.size(),
        );
        handle.queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        device
            .poll(PollType::wait_indefinitely())
            .map_err(message)?;
        receiver.recv().map_err(message)?.map_err(message)?;
        let mapped = buffer.slice(..).get_mapped_range().map_err(message)?;
        Ok(mapped
            .chunks_exact(stride as usize)
            .flat_map(|line| line[..row as usize].iter().copied())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        syna_scene::{Ids, Op, Size, Transaction, Visual},
    };

    #[test]
    #[cfg(any(target_os = "windows", target_os = "linux", target_vendor = "apple"))]
    fn desktop_build_enables_only_the_native_backend() {
        #[cfg(target_os = "windows")]
        let expected = Backends::DX12;
        #[cfg(target_os = "linux")]
        let expected = Backends::VULKAN;
        #[cfg(target_vendor = "apple")]
        let expected = Backends::METAL;

        assert_eq!(Instance::enabled_backend_features(), expected);
    }

    #[test]
    fn vello_requires_both_device_limits_and_indirect_execution() {
        let mut limits = Limits::default();
        let indirect = DownlevelFlags::INDIRECT_EXECUTION;
        assert!(check_vello_support(&limits, indirect).is_ok());
        assert!(check_vello_support(&limits, DownlevelFlags::empty()).is_err());
        limits.max_inter_stage_shader_variables = 15;
        assert!(
            check_vello_support(&limits, indirect)
                .unwrap_err()
                .contains("max_inter_stage_shader_variables")
        );
    }

    fn pair(scene: &mut Scene, step: u64, side: u16) -> (Vec<Rect>, std::sync::Weak<[u8]>) {
        let mut ids = Ids::default();
        let pixels: Arc<[u8]> = [step as u8, 30, 50, 255]
            .repeat(usize::from(side).pow(2))
            .into();
        let ops = (0..2)
            .map(|index| {
                let bounds = Rect {
                    x: index as f32 * 8.,
                    y: 0.,
                    size: Size {
                        width: 8.,
                        height: 8.,
                    },
                };
                let visual = Visual {
                    parent: None,
                    order: index,
                    bounds,
                    clip: bounds,
                    translation: [0.; 2],
                    color: 0xffffffff,
                    paint: Paint::Image {
                        width: side,
                        height: side,
                        pixels: pixels.clone(),
                    },
                };
                let id = ids.allocate();
                if step == 1 {
                    Op::Create(id, visual)
                } else {
                    Op::Set(id, visual)
                }
            })
            .collect();
        let damage = scene
            .apply(&Transaction {
                base: Some(step - 1),
                epoch: step,
                ops,
            })
            .unwrap();
        (damage, Arc::downgrade(&pixels))
    }

    #[test]
    fn cpu_frame_releases_replaced_image_data() {
        let mut scene = Scene::default();
        let (_, previous) = pair(&mut scene, 1, 1);
        let frame = syna_render::cpu_frame(&scene, 16, 8);
        let (_, current) = pair(&mut scene, 2, 1);
        assert!(previous.upgrade().is_none());
        assert_eq!(frame.data_as_u8_slice()[0], 1);
        drop(scene);
        assert!(current.upgrade().is_none());
    }

    #[test]
    fn one_upload_identity_per_shared_revision() {
        let mut resources = Resources::default();
        let mut scene = Scene::default();
        let target = PixelRect::new(0., 0., 16., 8.);
        for step in 1..=64 {
            let _ = pair(&mut scene, step, 1);
            encode(&mut resources, &scene, 1., None, target);
            encode(
                &mut resources,
                &scene,
                1.,
                Some(PixelRect::new(0., 0., 2., 2.)),
                target,
            );
            assert_eq!(resources.uploads, step as usize);
            assert_eq!(resources.blobs.len(), 1);
        }
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn padded_damage_matches_exact_draw_after_shrink_and_expansion() {
        let mut gpu = Gpu::offscreen(64, 32).unwrap();
        let mut scene = Scene::default();
        for (index, scale) in [1., 1.5, 2.].into_iter().enumerate() {
            gpu.resize(64, 32);
            let mut captures = Vec::new();
            for (step, width) in [16, 7, 15].into_iter().enumerate() {
                let (damage, _) = pair(&mut scene, (index * 3 + step + 1) as u64, 1);
                gpu.draw_scaled(&scene, Some(&damage), scale).unwrap();
                let width = (width as f32 * scale) as u32;
                let height = (8. * scale) as u32;
                let visible: Vec<_> = gpu
                    .readback()
                    .unwrap()
                    .as_chunks::<{ 64 * 4 }>()
                    .0
                    .iter()
                    .take(height as usize)
                    .flat_map(|row| row[..width as usize * 4].iter().copied())
                    .collect();
                captures.push((scene.clone(), width, height, visible));
            }
            for (snapshot, width, height, visible) in captures {
                gpu.resize(width, height);
                gpu.draw_scaled(&snapshot, None, scale).unwrap();
                assert_eq!(visible, gpu.readback().unwrap());
            }
        }
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn repeated_image_replacement_matches_full_gpu_draws() {
        let mut gpu = Gpu::offscreen(16, 8).unwrap();
        let mut scene = Scene::default();
        let mut revisions = Vec::new();
        let mut peak = 0;
        for step in 1..=32 {
            // Exceed the initial Vello atlas so stale revisions face eviction.
            let (damage, current) = pair(&mut scene, step, 256);
            revisions.push(current);
            let retired = gpu.draw(&scene, Some(&damage)).unwrap();
            assert_eq!(retired, Some(step - 1));
            let pixels = gpu.readback().unwrap();
            assert_eq!(pixels[0], step as u8);
            assert_eq!(pixels[4 * 12], step as u8);
            gpu.draw(&scene, None).unwrap();
            assert_eq!(pixels, gpu.readback().unwrap());
            assert_eq!(gpu.resources.uploads, step as usize);
            assert_eq!(gpu.resources.blobs.len(), 1);
            peak = peak.max(
                revisions
                    .iter()
                    .filter(|image| image.strong_count() > 0)
                    .count(),
            );
        }
        // Retirement releases scene references. The renderer can retain atlas entries.
        drop(scene);
        let retained = revisions
            .iter()
            .filter(|image| image.strong_count() > 0)
            .count();
        println!("image revisions peak={peak} retained={retained}");
        assert!(retained < revisions.len());
        drop(gpu);
        assert!(revisions.iter().all(|image| image.strong_count() == 0));
    }
}
