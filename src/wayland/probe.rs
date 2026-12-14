use anyhow::{Context, Result};
use wayland_client::protocol::wl_registry;
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
};

#[derive(Debug, Clone)]
pub struct WaylandCapabilities {
    pub compositor: bool,
    pub layer_shell: bool,
    pub outputs: usize,
}

pub fn probe() -> Result<WaylandCapabilities> {
    let connection = Connection::connect_to_env().context("connect to Wayland compositor")?;
    let (globals, _queue) = registry_queue_init::<ProbeState>(&connection)?;
    let (compositor, layer_shell, outputs) = globals.contents().with_list(|list| {
        (
            list.iter()
                .any(|global| global.interface == "wl_compositor"),
            list.iter()
                .any(|global| global.interface == "zwlr_layer_shell_v1"),
            list.iter()
                .filter(|global| global.interface == "wl_output")
                .count(),
        )
    });
    Ok(WaylandCapabilities {
        compositor,
        layer_shell,
        outputs,
    })
}

struct ProbeState;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for ProbeState {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
