//! Windows' power mode (Settings > System > Power: best power efficiency,
//! balanced, best performance), which the battery panel switches. The
//! overlay scheme functions are exported by powrprof.dll but not declared in
//! the SDK, so they are looked up when the panel opens.

use windows::{
    Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW},
    core::{GUID, s, w},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerMode {
    Efficiency,
    Balanced,
    Performance,
}

impl PowerMode {
    pub const ALL: [Self; 3] = [Self::Efficiency, Self::Balanced, Self::Performance];

    #[must_use]
    pub const fn guid(self) -> GUID {
        match self {
            Self::Efficiency => GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a),
            Self::Balanced => GUID::zeroed(),
            Self::Performance => GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238),
        }
    }

    #[must_use]
    pub fn from_guid(guid: GUID) -> Self {
        Self::ALL
            .into_iter()
            .find(|mode| mode.guid() == guid)
            // "Better performance" sits between balanced and best.
            .unwrap_or(Self::Balanced)
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Efficiency => "Low Power",
            Self::Balanced => "Automatic",
            Self::Performance => "High Power",
        }
    }
}

type GetOverlay = unsafe extern "system" fn(*mut GUID) -> u32;
type SetOverlay = unsafe extern "system" fn(GUID) -> u32;

/// The power mode in effect, when Windows offers them.
#[must_use]
pub fn get() -> Option<PowerMode> {
    // SAFETY: powrprof.dll stays loaded for the process; the function has
    // the signature Windows has shipped since Windows 10 1709.
    unsafe {
        let library = LoadLibraryW(w!("powrprof.dll")).ok()?;
        let get: GetOverlay = std::mem::transmute(GetProcAddress(
            library,
            s!("PowerGetEffectiveOverlayScheme"),
        )?);
        let mut guid = GUID::zeroed();
        (get(&mut guid) == 0).then(|| PowerMode::from_guid(guid))
    }
}

/// Switches the power mode; returns whether Windows accepted it.
pub fn set(mode: PowerMode) -> bool {
    // SAFETY: As in `get`.
    unsafe {
        let Ok(library) = LoadLibraryW(w!("powrprof.dll")) else {
            return false;
        };
        let Some(set) = GetProcAddress(library, s!("PowerSetActiveOverlayScheme")) else {
            return false;
        };
        let set: SetOverlay = std::mem::transmute(set);
        set(mode.guid()) == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_round_trip_through_their_guids() {
        for mode in PowerMode::ALL {
            assert_eq!(PowerMode::from_guid(mode.guid()), mode);
        }
    }
}
