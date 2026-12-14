use anyhow::{Context, Result};
use futures_util::StreamExt;
use tokio::sync::mpsc;
use zbus::zvariant::OwnedObjectPath;

const SERVICE: &str = "org.kde.kglobalaccel";
const PATH: &str = "/kglobalaccel";
const INTERFACE: &str = "org.kde.KGlobalAccel";
const COMPONENT: &str = "eshot";
const ACTION: &str = "capture";

pub struct KdeHotkey {
    tx: mpsc::UnboundedSender<String>,
}

impl KdeHotkey {
    pub fn spawn<F>(trigger: String, callback: F) -> Self
    where
        F: Fn() + Send + Sync + 'static,
    {
        let (tx, mut rx) = mpsc::unbounded_channel();
        std::thread::Builder::new()
            .name("eshot-hotkey".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Runtime::new() {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        tracing::warn!(%error, "cannot start hotkey runtime");
                        return;
                    }
                };
                runtime.block_on(async move {
                    if let Err(error) = run(trigger, callback, &mut rx).await {
                        tracing::warn!(%error, "KDE global shortcut unavailable");
                    }
                });
            })
            .ok();
        Self { tx }
    }

    pub fn set(&self, trigger: String) -> Result<()> {
        self.tx.send(trigger).context("KDE hotkey task stopped")?;
        Ok(())
    }
}

async fn run<F>(
    trigger: String,
    callback: F,
    rx: &mut mpsc::UnboundedReceiver<String>,
) -> Result<()>
where
    F: Fn() + Send + Sync + 'static,
{
    let connection = zbus::Connection::session().await?;
    let proxy = zbus::Proxy::new(&connection, SERVICE, PATH, INTERFACE).await?;
    let id = vec![COMPONENT, ACTION, "eshot", "Capture screenshot"];
    proxy.call_method("doRegister", &(id.clone(),)).await?;
    apply(&proxy, &trigger).await?;
    let object: OwnedObjectPath = proxy.call("getComponent", &(COMPONENT,)).await?;
    let component = zbus::Proxy::new(
        &connection,
        SERVICE,
        object,
        "org.kde.kglobalaccel.Component",
    )
    .await?;
    let mut pressed = component.receive_signal("globalShortcutPressed").await?;
    loop {
        tokio::select! {
            signal = pressed.next() => {
                let Some(signal) = signal else { break };
                if let Ok((_, action, _)) = signal.body().deserialize::<(String, String, i64)>() && action == ACTION { callback(); }
            }
            update = rx.recv() => {
                let Some(update) = update else { break };
                apply(&proxy, &update).await?;
            }
        }
    }
    Ok(())
}

async fn apply(proxy: &zbus::Proxy<'_>, trigger: &str) -> Result<()> {
    let code = trigger_to_qt(trigger).context("unsupported KDE shortcut")?;
    let _: Vec<i32> = proxy
        .call(
            "setShortcut",
            &(
                vec![COMPONENT, ACTION, "eshot", "Capture screenshot"],
                vec![code],
                2u32,
            ),
        )
        .await?;
    Ok(())
}

pub fn trigger_to_qt(trigger: &str) -> Option<i32> {
    let mut code = 0;
    let mut key = None;
    for part in trigger.split('+') {
        match part.to_ascii_uppercase().as_str() {
            "CTRL" | "CONTROL" => code |= 0x0400_0000,
            "ALT" => code |= 0x0800_0000,
            "SHIFT" => code |= 0x0200_0000,
            "META" | "LOGO" | "SUPER" => code |= 0x1000_0000,
            "SPACE" => key = Some(0x20),
            value if value.len() == 1 => {
                key = value.chars().next().map(|c| c.to_ascii_uppercase() as i32)
            }
            value if value.starts_with('F') => {
                key = value[1..].parse::<i32>().ok().map(|n| 0x0100_0030 + n - 1)
            }
            _ => return None,
        }
    }
    key.map(|value| code | value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn qt_keycodes_are_stable() {
        assert_eq!(trigger_to_qt("ALT+C"), Some(0x0800_0043));
        assert_eq!(trigger_to_qt("META+SPACE"), Some(0x1000_0020));
        assert_eq!(trigger_to_qt("CTRL+ALT+F12"), Some(0x0d00_003b));
    }
}
