//! The menu bar's notification icons, for Settings' list: every app whose
//! icon is there now, and whether it shows in the menu bar. The switch is
//! Windows' own (`IsPromoted`), so the taskbar's choice and Muelle's agree,
//! and the dock follows the change at once.

use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayIcon {
    /// Windows' id for the icon, as text: JavaScript numbers cannot hold it.
    id: String,
    name: String,
    shown: bool,
    /// The icon as Windows last saw it, a PNG data URI.
    icon: Option<String>,
}

#[tauri::command]
pub async fn tray_icons() -> Vec<TrayIcon> {
    tauri::async_runtime::spawn_blocking(|| {
        use base64::Engine;
        use muelle_shell::notify_icons;
        notify_icons::listed()
            .into_iter()
            .map(|(record, name)| TrayIcon {
                id: record.id.to_string(),
                name,
                shown: record.promoted && !record.temporary,
                icon: notify_icons::snapshot(record.id).map(|png| {
                    format!(
                        "data:image/png;base64,{}",
                        base64::engine::general_purpose::STANDARD.encode(png)
                    )
                }),
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
pub async fn set_tray_shown(id: String, shown: bool) -> Result<(), String> {
    let id: u64 = id.parse().map_err(|_| "unknown icon".to_owned())?;
    tauri::async_runtime::spawn_blocking(move || {
        if muelle_shell::notify_icons::set_promoted(id, shown, false) {
            Ok(())
        } else {
            Err("Windows did not accept the change".to_owned())
        }
    })
    .await
    .map_err(|error| error.to_string())?
}
