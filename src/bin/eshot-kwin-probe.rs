fn main() -> anyhow::Result<()> {
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        let capture = eshot::capture::KwinCapture::connect().await?;
        println!("ScreenShot2 version={}", capture.version().await?);
        let frame = capture.capture_active_screen().await?;
        println!(
            "frame={}x{} stride={} scale={} bytes={}",
            frame.width,
            frame.height,
            frame.stride,
            frame.scale,
            frame.pixels.len()
        );
        Ok::<_, anyhow::Error>(())
    })
}
