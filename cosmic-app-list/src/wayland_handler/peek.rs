// SPDX-License-Identifier: GPL-3.0-only
//! A non-interactive snapshot. Never activate, move or unminimize a client.
use super::*;
use sctk::{
    compositor::{CompositorHandler, Region},
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
    },
    shm::slot::{Buffer, SlotPool},
};

pub(super) struct Snapshot {
    layer: LayerSurface,
    buffer: Buffer,
    output: wl_output::WlOutput,
}

pub(super) struct Target {
    pub handle: ExtForeignToplevelHandleV1,
    pub output: wl_output::WlOutput,
    pub bounds: (u32, u32),
    pub ticket: Arc<()>,
}

pub(super) type ResultImage = (Arc<()>, image::RgbaImage);

impl AppData {
    pub(super) fn select_peek(&mut self, request: Option<(ExtForeignToplevelHandleV1, String)>) {
        self.snapshot = None;
        self.target = None;
        let Some((handle, name)) = request else {
            return;
        };
        if self.layer_shell.is_none() || self.compositor.is_none() {
            return;
        }
        let Some((output, (w, h))) = self.output_state.outputs().find_map(|o| {
            let info = self.output_state.info(&o)?;
            if info.name.as_deref() != Some(name.as_str()) {
                return None;
            }
            Some((o, info.logical_size?))
        }) else {
            return;
        };
        if w < 400 || h < 480 {
            return;
        }
        self.target = Some(Target {
            handle,
            output,
            bounds: ((w - 80).min(1600) as u32, (h - 320).min(1100) as u32),
            ticket: Arc::new(()),
        });
    }

    pub(super) fn dismiss_output(&mut self, output: &wl_output::WlOutput) {
        if self.target.as_ref().is_some_and(|t| t.output == *output)
            || self.snapshot.as_ref().is_some_and(|s| s.output == *output)
        {
            self.select_peek(None);
        }
    }

    pub(super) fn display_peek(&mut self, (ticket, image): ResultImage) {
        let Some(t) = self
            .target
            .as_ref()
            .filter(|t| Arc::ptr_eq(&ticket, &t.ticket))
        else {
            return;
        };
        let (Some(compositor), Some(shell)) = (&self.compositor, &self.layer_shell) else {
            return;
        };
        let (w, h) = image.dimensions();
        let Ok(mut pool) = SlotPool::new((w * h * 4) as usize, &self.shm_state) else {
            return;
        };
        let Ok((buffer, bytes)) =
            pool.create_buffer(w as i32, h as i32, (w * 4) as i32, wl_shm::Format::Argb8888)
        else {
            return;
        };
        for (src, dst) in image.pixels().zip(bytes.chunks_exact_mut(4)) {
            let [r, g, b, a] = src.0;
            dst.copy_from_slice(&[b, g, r, a]);
        }
        let Ok(empty) = Region::new(compositor) else {
            return;
        };
        let surface = compositor.create_surface(&self.queue_handle);
        surface.set_input_region(Some(empty.wl_region()));
        let layer = shell.create_layer_surface(
            &self.queue_handle,
            surface,
            Layer::Overlay,
            Some("cosmic-slop-peek"),
            Some(&t.output),
        );
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_exclusive_zone(-1);
        layer.set_anchor(Anchor::TOP);
        layer.set_margin(48, 0, 0, 0);
        layer.set_size(w, h);
        layer.commit();
        self.snapshot = Some(Snapshot {
            layer,
            buffer,
            output: t.output.clone(),
        });
        self.target = None;
    }
}

impl LayerShellHandler for AppData {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if self.snapshot.as_ref().is_some_and(|s| s.layer == *layer) {
            self.snapshot = None;
        }
    }
    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        _: LayerSurfaceConfigure,
        _: u32,
    ) {
        if let Some(s) = self.snapshot.as_ref().filter(|s| s.layer == *layer)
            && s.buffer.attach_to(layer.wl_surface()).is_ok()
        {
            layer.wl_surface().damage(0, 0, i32::MAX, i32::MAX);
            layer.commit();
        }
    }
}

impl CompositorHandler for AppData {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: i32,
    ) {
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: wl_output::Transform,
    ) {
    }
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: u32) {}
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}
sctk::delegate_compositor!(AppData);
sctk::delegate_layer!(AppData);
