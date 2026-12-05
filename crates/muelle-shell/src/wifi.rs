//! Wi-Fi networks for Muelle's network panel, through the Native Wifi API
//! (WlanAPI). Read only while the panel shows.

use windows::{
    Win32::{
        Foundation::{ERROR_SUCCESS, HANDLE},
        NetworkManagement::WiFi::{
            WLAN_AVAILABLE_NETWORK, WLAN_AVAILABLE_NETWORK_CONNECTED,
            WLAN_AVAILABLE_NETWORK_HAS_PROFILE, WLAN_AVAILABLE_NETWORK_LIST,
            WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO_LIST, WlanCloseHandle, WlanConnect,
            WlanEnumInterfaces, WlanFreeMemory, WlanGetAvailableNetworkList, WlanOpenHandle,
            WlanScan, dot11_BSS_type_any, wlan_connection_mode_profile,
        },
    },
    core::{GUID, PCWSTR},
};

/// A network in range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    pub ssid: String,
    /// 0-100.
    pub signal: u8,
    pub secured: bool,
    pub connected: bool,
    /// The saved profile, which can be connected to without a password.
    pub profile: Option<String>,
}

struct Client(HANDLE);

impl Drop for Client {
    fn drop(&mut self) {
        // SAFETY: A handle opened by `open` and closed once.
        unsafe {
            WlanCloseHandle(self.0, None);
        }
    }
}

fn open() -> Option<Client> {
    let mut version = 0;
    let mut handle = HANDLE::default();
    // SAFETY: Out parameters are valid locals.
    let status = unsafe { WlanOpenHandle(2, None, &mut version, &mut handle) };
    (status == ERROR_SUCCESS.0).then_some(Client(handle))
}

fn interfaces(client: &Client) -> Vec<GUID> {
    let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
    // SAFETY: The list is read within the count Windows gives and freed once.
    unsafe {
        if WlanEnumInterfaces(client.0, None, &mut list) != ERROR_SUCCESS.0 || list.is_null() {
            return Vec::new();
        }
        let count = (*list).dwNumberOfItems as usize;
        let first = (*list).InterfaceInfo.as_ptr();
        let guids = (0..count)
            .map(|index| (*first.add(index)).InterfaceGuid)
            .collect();
        WlanFreeMemory(list.cast());
        guids
    }
}

fn utf16(text: &[u16]) -> String {
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

/// The networks in range on every Wi-Fi adapter, strongest first, one entry
/// per name. Empty without Wi-Fi.
#[must_use]
pub fn networks() -> Vec<Network> {
    let Some(client) = open() else {
        return Vec::new();
    };
    let mut found: Vec<Network> = Vec::new();
    for interface in interfaces(&client) {
        let mut list: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
        // SAFETY: As in `interfaces`.
        unsafe {
            if WlanGetAvailableNetworkList(client.0, &interface, 0, None, &mut list)
                != ERROR_SUCCESS.0
                || list.is_null()
            {
                continue;
            }
            let count = (*list).dwNumberOfItems as usize;
            let first: *const WLAN_AVAILABLE_NETWORK = (*list).Network.as_ptr();
            for index in 0..count {
                let network = &*first.add(index);
                let length = (network.dot11Ssid.uSSIDLength as usize).min(32);
                let ssid =
                    String::from_utf8_lossy(&network.dot11Ssid.ucSSID[..length]).into_owned();
                if ssid.is_empty() {
                    continue;
                }
                let profile = utf16(&network.strProfileName);
                found.push(Network {
                    ssid,
                    signal: network.wlanSignalQuality.min(100) as u8,
                    secured: network.bSecurityEnabled.as_bool(),
                    connected: network.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                    profile: (network.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0
                        && !profile.is_empty())
                    .then_some(profile),
                });
            }
            WlanFreeMemory(list.cast());
        }
    }
    tidy(found)
}

/// Connected first, then by signal; one entry per name, keeping the best.
#[must_use]
pub fn tidy(mut found: Vec<Network>) -> Vec<Network> {
    found.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then(b.profile.is_some().cmp(&a.profile.is_some()))
            .then(b.signal.cmp(&a.signal))
    });
    let mut seen = std::collections::HashSet::new();
    found.retain(|network| seen.insert(network.ssid.clone()));
    found
}

/// Asks every adapter to look for networks again; results arrive within a
/// few seconds.
pub fn scan() {
    if let Some(client) = open() {
        for interface in interfaces(&client) {
            // SAFETY: A valid client handle and interface id.
            unsafe {
                WlanScan(client.0, &interface, None, None, None);
            }
        }
    }
}

/// Connects to a saved network by its profile name. Returns whether
/// Windows accepted the request.
pub fn connect(profile: &str) -> bool {
    let Some(client) = open() else {
        return false;
    };
    let name: Vec<u16> = profile.encode_utf16().chain(Some(0)).collect();
    let parameters = WLAN_CONNECTION_PARAMETERS {
        wlanConnectionMode: wlan_connection_mode_profile,
        strProfile: PCWSTR(name.as_ptr()),
        pDot11Ssid: std::ptr::null_mut(),
        pDesiredBssidList: std::ptr::null_mut(),
        dot11BssType: dot11_BSS_type_any,
        dwFlags: 0,
    };
    interfaces(&client).iter().any(|interface| {
        // SAFETY: Parameters and the name they point to outlive the call.
        unsafe { WlanConnect(client.0, interface, &parameters, None) == ERROR_SUCCESS.0 }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn network(ssid: &str, signal: u8, connected: bool) -> Network {
        Network {
            ssid: ssid.into(),
            signal,
            secured: true,
            connected,
            profile: None,
        }
    }

    #[test]
    fn connected_first_then_signal_without_duplicates() {
        let tidy = tidy(vec![
            network("Cafe", 90, false),
            network("Home", 40, true),
            network("Cafe", 30, false),
        ]);
        let names: Vec<_> = tidy.iter().map(|n| n.ssid.as_str()).collect();
        assert_eq!(names, ["Home", "Cafe"]);
        assert_eq!(tidy[1].signal, 90);
    }
}
