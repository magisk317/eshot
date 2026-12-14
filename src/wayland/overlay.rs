use std::num::NonZeroU32;

use anyhow::{Context, Result};
use image::RgbaImage;
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, FrameCallbackData},
    delegate_registry,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers},
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
    },
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
    },
    shm::{Shm, ShmHandler, slot::SlotPool},
};
use wayland_client::{
    Connection, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
};

use super::Rect;

pub fn run_selection(image: RgbaImage) -> Result<Option<Rect>> {
    let connection =
        Connection::connect_to_env().context("connect to Wayland for selection overlay")?;
    let (globals, mut event_queue) = registry_queue_init(&connection)?;
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).context("wl_compositor unavailable")?;
    let layer_shell = LayerShell::bind(&globals, &qh).context("wlr-layer-shell unavailable")?;
    let shm = Shm::bind(&globals, &qh).context("wl_shm unavailable")?;
    let surface = compositor.create_surface(&qh);
    let layer =
        layer_shell.create_layer_surface(&qh, surface, Layer::Top, Some("eshot-selection"), None);
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    layer.set_size(0, 0);
    layer.commit();

    let mut state = OverlayState {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        pool: SlotPool::new(4 * 1024 * 1024, &Shm::bind(&globals, &qh)?)?,
        layer,
        image,
        width: 1,
        height: 1,
        first_configure: true,
        keyboard: None,
        pointer: None,
        start: None,
        current: None,
        result: None,
        done: false,
        pin: false,
        pin_drag: None,
    };

    while !state.done {
        event_queue.blocking_dispatch(&mut state)?;
    }
    Ok(state.result.map(Rect::normalize))
}

pub fn run_pin(image: RgbaImage) -> Result<()> {
    let connection = Connection::connect_to_env().context("connect to Wayland for pin surface")?;
    let (globals, mut event_queue) = registry_queue_init(&connection)?;
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).context("wl_compositor unavailable")?;
    let layer_shell = LayerShell::bind(&globals, &qh).context("wlr-layer-shell unavailable")?;
    let shm = Shm::bind(&globals, &qh).context("wl_shm unavailable")?;
    let surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(&qh, surface, Layer::Top, Some("eshot-pin"), None);
    layer.set_anchor(Anchor::TOP | Anchor::LEFT);
    layer.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
    layer.set_size(image.width(), image.height());
    layer.commit();
    let pool_size = (image.width().max(1) * image.height().max(1) * 4) as usize;
    let mut state = OverlayState {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        pool: SlotPool::new(pool_size, &Shm::bind(&globals, &qh)?)?,
        layer,
        image,
        width: 1,
        height: 1,
        first_configure: true,
        keyboard: None,
        pointer: None,
        start: None,
        current: None,
        result: None,
        done: false,
        pin: true,
        pin_drag: None,
    };
    while !state.done {
        event_queue.blocking_dispatch(&mut state)?;
    }
    Ok(())
}

struct OverlayState {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    pool: SlotPool,
    layer: LayerSurface,
    image: RgbaImage,
    width: u32,
    height: u32,
    first_configure: bool,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    start: Option<(f32, f32)>,
    current: Option<(f32, f32)>,
    result: Option<Rect>,
    done: bool,
    pin: bool,
    pin_drag: Option<((f32, f32), (i32, i32))>,
}

impl CompositorHandler for OverlayState {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: i32,
    ) {
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }
    fn frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {
        self.draw(qh);
    }
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for OverlayState {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for OverlayState {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.done = true;
    }
    fn configure(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        _: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        self.width = NonZeroU32::new(configure.new_size.0).map_or(self.width, NonZeroU32::get);
        self.height = NonZeroU32::new(configure.new_size.1).map_or(self.height, NonZeroU32::get);
        if self.first_configure {
            self.first_configure = false;
            self.draw(qh);
        }
    }
}

impl SeatHandler for OverlayState {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = self.seat_state.get_keyboard(qh, &seat, None).ok();
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
        }
    }
    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard {
            self.keyboard.take();
        }
        if capability == Capability::Pointer {
            self.pointer.take();
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for OverlayState {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
    }
    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
    ) {
    }
    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        if event.keysym == Keysym::Escape {
            self.done = true;
            self.result = None;
        }
        if event.keysym == Keysym::Return || event.keysym == Keysym::KP_Enter {
            self.finish();
        }
    }
    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }
    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }
    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        _: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
    }
}

impl PointerHandler for OverlayState {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            if &event.surface != self.layer.wl_surface() {
                continue;
            }
            match event.kind {
                PointerEventKind::Press { button: 0x110, .. } if self.pin => {
                    self.pin_drag =
                        Some(((event.position.0 as f32, event.position.1 as f32), (0, 0)));
                }
                PointerEventKind::Motion { .. } if self.pin && self.pin_drag.is_some() => {
                    if let Some((origin, offset)) = self.pin_drag {
                        let dx = event.position.0 as i32 - origin.0 as i32;
                        let dy = event.position.1 as i32 - origin.1 as i32;
                        self.layer
                            .set_margin((offset.1 + dy).max(0), 0, 0, (offset.0 + dx).max(0));
                        self.layer.commit();
                    }
                }
                PointerEventKind::Release { button: 0x110, .. } if self.pin => {
                    self.pin_drag = None;
                }
                PointerEventKind::Press { button: 0x110, .. } => {
                    self.start = Some((event.position.0 as f32, event.position.1 as f32));
                    self.current = self.start;
                    self.draw(qh);
                }
                PointerEventKind::Motion { .. } if self.start.is_some() => {
                    self.current = Some((event.position.0 as f32, event.position.1 as f32));
                    self.draw(qh);
                }
                PointerEventKind::Release { button: 0x110, .. } => self.finish(),
                _ => {}
            }
        }
    }
}

impl ShmHandler for OverlayState {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl OverlayState {
    fn finish(&mut self) {
        if let (Some(start), Some(end)) = (self.start, self.current) {
            let rect = Rect {
                x: start.0,
                y: start.1,
                width: end.0 - start.0,
                height: end.1 - start.1,
            };
            if rect.width.abs() >= 2.0 && rect.height.abs() >= 2.0 {
                self.result = Some(rect);
            }
        }
        self.done = true;
    }

    fn draw(&mut self, qh: &QueueHandle<Self>) {
        let width = self.width.max(1);
        let height = self.height.max(1);
        let stride = width as i32 * 4;
        let Ok((buffer, canvas)) = self.pool.create_buffer(
            width as i32,
            height as i32,
            stride,
            wl_shm::Format::Argb8888,
        ) else {
            self.done = true;
            return;
        };
        let selection = self.start.zip(self.current).map(|(start, end)| {
            Rect {
                x: start.0,
                y: start.1,
                width: end.0 - start.0,
                height: end.1 - start.1,
            }
            .normalize()
        });
        let image_width = self.image.width().max(1);
        let image_height = self.image.height().max(1);
        for (index, chunk) in canvas.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = (index as u32) % width;
            let y = (index as u32) / width;
            let sx = x.saturating_mul(image_width) / width;
            let sy = y.saturating_mul(image_height) / height;
            let pixel = self
                .image
                .get_pixel(sx.min(image_width - 1), sy.min(image_height - 1))
                .0;
            let inside = selection.is_some_and(|rect| {
                x as f32 >= rect.x
                    && x as f32 <= rect.x + rect.width
                    && y as f32 >= rect.y
                    && y as f32 <= rect.y + rect.height
            });
            let border = selection.is_some_and(|rect| {
                inside
                    && ((x as f32 - rect.x).abs() < 2.0
                        || (y as f32 - rect.y).abs() < 2.0
                        || (x as f32 - (rect.x + rect.width)).abs() < 2.0
                        || (y as f32 - (rect.y + rect.height)).abs() < 2.0)
            });
            let rgba = if self.pin {
                pixel
            } else if border {
                [40, 160, 255, 255]
            } else if selection.is_some() && !inside {
                [pixel[0] / 3, pixel[1] / 3, pixel[2] / 3, 255]
            } else {
                pixel
            };
            chunk.copy_from_slice(&[rgba[2], rgba[1], rgba[0], 255]);
        }
        self.layer
            .wl_surface()
            .damage_buffer(0, 0, width as i32, height as i32);
        self.layer
            .wl_surface()
            .frame(qh, FrameCallbackData(self.layer.wl_surface().clone()));
        let _ = buffer.attach_to(self.layer.wl_surface());
        self.layer.commit();
    }
}

delegate_registry!(OverlayState);
impl ProvidesRegistryState for OverlayState {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}
smithay_client_toolkit::delegate_dispatch2!(OverlayState);
