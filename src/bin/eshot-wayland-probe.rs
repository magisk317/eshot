fn main() -> anyhow::Result<()> {
    let capabilities = eshot::wayland::probe::probe()?;
    println!(
        "compositor={} layer_shell={} outputs={}",
        capabilities.compositor, capabilities.layer_shell, capabilities.outputs
    );
    if !capabilities.layer_shell {
        anyhow::bail!("wlr-layer-shell is unavailable; eshot requires KDE/KWin Wayland")
    }
    Ok(())
}
