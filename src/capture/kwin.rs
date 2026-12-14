use std::collections::HashMap;
use std::io::Read;
use std::os::fd::{FromRawFd, IntoRawFd};

use anyhow::{Context, Result, bail};
use nix::unistd::pipe;
use zbus::zvariant::{OwnedFd as ZbusOwnedFd, OwnedValue, Value};

use super::{CapturedFrame, RawPixelFormat};

const SERVICE: &str = "org.kde.KWin.ScreenShot2";
const PATH: &str = "/org/kde/KWin/ScreenShot2";
const INTERFACE: &str = "org.kde.KWin.ScreenShot2";

pub struct KwinCapture {
    connection: zbus::Connection,
}

impl KwinCapture {
    pub async fn connect() -> Result<Self> {
        let connection = zbus::Connection::session()
            .await
            .context("connect to session D-Bus")?;
        if !connection
            .request_name("io.github.magisk317.eshot")
            .await
            .is_ok()
        {
            tracing::debug!("application bus name is already owned or unavailable");
        }
        let dbus = zbus::fdo::DBusProxy::new(&connection).await?;
        if !dbus.name_has_owner(SERVICE.try_into()?).await? {
            bail!("KWin ScreenShot2 is not registered in this session");
        }
        Ok(Self { connection })
    }

    pub async fn version(&self) -> Result<u32> {
        let proxy = zbus::Proxy::new(&self.connection, SERVICE, PATH, INTERFACE).await?;
        Ok(proxy.get_property("Version").await?)
    }

    pub async fn capture_active_screen(&self) -> Result<CapturedFrame> {
        let (read_end, write_end) = pipe().context("create KWin screenshot pipe")?;
        let read_fd = read_end.into_raw_fd();
        let write_fd = ZbusOwnedFd::from(write_end);
        let options: HashMap<&str, Value<'_>> = HashMap::from([
            ("include-cursor", Value::Bool(false)),
            ("native-resolution", Value::Bool(true)),
            ("hide-caller-windows", Value::Bool(true)),
        ]);
        let proxy = zbus::Proxy::new(&self.connection, SERVICE, PATH, INTERFACE).await?;
        let results: HashMap<String, OwnedValue> = proxy
            .call("CaptureActiveScreen", &(options, write_fd))
            .await
            .context("call KWin ScreenShot2 CaptureActiveScreen")?;
        let width = uint(&results, "width")?;
        let height = uint(&results, "height")?;
        let stride = uint(&results, "stride")?;
        let scale = double(&results, "scale").unwrap_or(1.0);
        let format = match uint(&results, "format")? {
            4 | 5 => RawPixelFormat::Bgrx8888,
            6 | 7 => RawPixelFormat::Rgbx8888,
            value => bail!("unsupported KWin QImage format {value}"),
        };
        let mut file = unsafe { std::fs::File::from_raw_fd(read_fd) };
        let mut pixels = Vec::with_capacity(stride as usize * height as usize);
        file.read_to_end(&mut pixels)
            .context("read KWin screenshot pipe")?;
        Ok(CapturedFrame {
            width,
            height,
            stride,
            scale,
            format,
            pixels,
        })
    }
}

fn uint(values: &HashMap<String, OwnedValue>, key: &str) -> Result<u32> {
    values
        .get(key)
        .and_then(|value| value.downcast_ref::<u32>().ok())
        .with_context(|| format!("KWin result missing {key}"))
}

fn double(values: &HashMap<String, OwnedValue>, key: &str) -> Option<f64> {
    values
        .get(key)
        .and_then(|value| value.downcast_ref::<f64>().ok())
}

pub fn capture_blocking() -> Result<CapturedFrame> {
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        let capture = KwinCapture::connect().await?;
        capture.capture_active_screen().await
    })
}
