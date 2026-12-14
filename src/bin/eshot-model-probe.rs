use std::path::Path;

fn main() -> anyhow::Result<()> {
    let env = ort::init()
        .with_name("eshot-model-probe")
        .with_telemetry(false)
        .build()?;
    for path in std::env::args().skip(1) {
        let session = ort::session::Session::builder(&env)?.commit_from_file(Path::new(&path))?;
        println!("{}", path);
        for input in session.inputs() {
            println!("  input {}: {}", input.name(), input.dtype());
        }
        for output in session.outputs() {
            println!("  output {}: {}", output.name(), output.dtype());
        }
    }
    Ok(())
}
