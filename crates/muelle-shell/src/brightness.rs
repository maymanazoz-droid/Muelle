//! The built-in display's brightness, through WMI (`root\WMI`), as the
//! Windows quick settings slider does. External monitors are not covered.
//! Used only while Control Center shows.

use windows::{
    Win32::System::{
        Com::{
            CLSCTX_INPROC_SERVER, CoCreateInstance, CoSetProxyBlanket, EOAC_NONE,
            RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
        },
        Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE},
        Variant::VARIANT,
        Wmi::{
            IEnumWbemClassObject, IWbemClassObject, IWbemLocator, IWbemServices,
            WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE,
            WBEM_INFINITE, WbemLocator,
        },
    },
    core::{BSTR, w},
};

/// A connection to the display's brightness, made when Control Center opens.
pub struct Brightness {
    services: IWbemServices,
}

impl Brightness {
    /// `None` on a computer whose display Windows cannot dim (most desktops).
    ///
    /// Requires COM to be initialized on the calling thread.
    #[must_use]
    pub fn connect() -> Option<Self> {
        // SAFETY: COM calls with owned arguments on this thread's apartment.
        unsafe {
            let locator: IWbemLocator =
                CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
            let services = locator
                .ConnectServer(
                    &BSTR::from(r"ROOT\WMI"),
                    &BSTR::new(),
                    &BSTR::new(),
                    &BSTR::new(),
                    0,
                    &BSTR::new(),
                    None,
                )
                .ok()?;
            CoSetProxyBlanket(
                &services,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                None,
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )
            .ok()?;
            let brightness = Self { services };
            brightness.get().map(|_| brightness)
        }
    }

    fn first(&self, query: &str) -> Option<IWbemClassObject> {
        // SAFETY: As in `connect`; the enumerator yields at most one object.
        unsafe {
            let items: IEnumWbemClassObject = self
                .services
                .ExecQuery(
                    &BSTR::from("WQL"),
                    &BSTR::from(query),
                    WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                    None,
                )
                .ok()?;
            let mut objects = [None];
            let mut returned = 0;
            items
                .Next(WBEM_INFINITE, &mut objects, &mut returned)
                .ok()
                .ok()?;
            objects[0].take()
        }
    }

    /// The brightness, 0-100.
    #[must_use]
    pub fn get(&self) -> Option<u8> {
        let object =
            self.first("SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE")?;
        let mut value = VARIANT::default();
        // SAFETY: Reads a property into a local VARIANT.
        unsafe {
            object
                .Get(w!("CurrentBrightness"), 0, &mut value, None, None)
                .ok()?;
        }
        i32::try_from(&value)
            .ok()
            .map(|value| value.clamp(0, 100) as u8)
    }

    /// Sets the brightness, 0-100.
    pub fn set(&self, percent: u8) -> Option<()> {
        let object = self.first("SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE")?;
        // SAFETY: As in `connect`; every object comes from WMI itself.
        unsafe {
            let mut path = VARIANT::default();
            object.Get(w!("__PATH"), 0, &mut path, None, None).ok()?;
            let path = BSTR::try_from(&path).ok()?;
            let mut class = None;
            self.services
                .GetObject(
                    &BSTR::from("WmiMonitorBrightnessMethods"),
                    WBEM_GENERIC_FLAG_TYPE(0),
                    None,
                    Some(&mut class),
                    None,
                )
                .ok()?;
            let class = class?;
            let mut signature = None;
            class
                .GetMethod(
                    w!("WmiSetBrightness"),
                    0,
                    &mut signature,
                    std::ptr::null_mut(),
                )
                .ok()?;
            let parameters = signature?.SpawnInstance(0).ok()?;
            parameters
                .Put(w!("Timeout"), 0, &VARIANT::from(0_i32), 0)
                .ok()?;
            parameters
                .Put(w!("Brightness"), 0, &VARIANT::from(percent.min(100)), 0)
                .ok()?;
            self.services
                .ExecMethod(
                    &path,
                    &BSTR::from("WmiSetBrightness"),
                    WBEM_GENERIC_FLAG_TYPE(0),
                    None,
                    &parameters,
                    None,
                    None,
                )
                .ok()?;
        }
        Some(())
    }
}
