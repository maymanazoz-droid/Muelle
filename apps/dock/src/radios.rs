//! Turning the Wi-Fi and Bluetooth radios on and off from Control Center,
//! as the Windows quick settings do. Asked only when a tile is clicked.

use windows::Devices::Radios::{Radio, RadioKind, RadioState};

fn find(kind: RadioKind) -> Option<Radio> {
    let radios = Radio::GetRadiosAsync().ok()?.join().ok()?;
    radios
        .into_iter()
        .find(|radio| radio.Kind().is_ok_and(|found| found == kind))
}

/// Whether the radio is on; `None` without one.
#[must_use]
pub fn is_on(kind: RadioKind) -> Option<bool> {
    find(kind).and_then(|radio| radio.State().ok().map(|state| state == RadioState::On))
}

/// Turns the radio on or off; returns whether Windows allowed it.
pub fn set(kind: RadioKind, on: bool) -> bool {
    let Some(radio) = find(kind) else {
        return false;
    };
    let state = if on { RadioState::On } else { RadioState::Off };
    radio
        .SetStateAsync(state)
        .ok()
        .and_then(|operation| operation.join().ok())
        .is_some_and(|access| access == windows::Devices::Radios::RadioAccessStatus::Allowed)
}
