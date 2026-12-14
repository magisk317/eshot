use std::sync::mpsc::Sender;

use ksni::{MenuItem, Tray, TrayMethods, menu::StandardItem};

use crate::app::AppCommand;

struct EshotTray {
    tx: Sender<AppCommand>,
}

impl Tray for EshotTray {
    const MENU_ON_ACTIVATE: bool = true;

    fn id(&self) -> String {
        "eshot".into()
    }
    fn title(&self) -> String {
        "eshot".into()
    }
    fn icon_name(&self) -> String {
        "camera-photo".into()
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let capture = self.tx.clone();
        let ocr = self.tx.clone();
        let pin = self.tx.clone();
        let quit = self.tx.clone();
        vec![
            StandardItem {
                label: "Capture screen".into(),
                activate: Box::new(move |_| {
                    let _ = capture.send(AppCommand::Capture);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "OCR latest".into(),
                activate: Box::new(move |_| {
                    let _ = ocr.send(AppCommand::Ocr);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Pin latest".into(),
                activate: Box::new(move |_| {
                    let _ = pin.send(AppCommand::Pin);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit".into(),
                activate: Box::new(move |_| {
                    let _ = quit.send(AppCommand::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

pub fn spawn(tx: Sender<AppCommand>) {
    std::thread::Builder::new()
        .name("eshot-tray".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Runtime::new() {
                Ok(runtime) => runtime,
                Err(error) => {
                    tracing::warn!(%error, "cannot start tray runtime");
                    return;
                }
            };
            runtime.block_on(async move {
                if let Err(error) = (EshotTray { tx }).spawn().await {
                    tracing::warn!(%error, "KDE tray unavailable");
                }
            });
        })
        .ok();
}
