//! Which of Start's entries Launchpad shows, and where: apps only, as
//! macOS Launchpad shows them. Uninstallers, help, web links and "About …"
//! entries are left out, and Windows' administrative tools go into one
//! "Other" folder, as macOS keeps its utilities in a folder.

/// Words in a name that mark an entry that is not an app.
const NOISE: [&str; 14] = [
    "uninstall",
    "desinstalar",
    "readme",
    "read me",
    "release notes",
    "license",
    "documentation",
    "user guide",
    "user manual",
    "help and support",
    "check for updates",
    "online help",
    "website",
    "web site",
];

/// Names that start like these are about an app, not the app.
const NOISE_PREFIXES: [&str; 6] = ["about ", "configure ", "help ", "manual", "faq", "support "];

/// Windows' own tools that macOS would keep out of sight in a folder.
const OTHER: [&str; 40] = [
    "administrative tools",
    "application verifier",
    "character map",
    "component services",
    "computer management",
    "control panel",
    "defragment and optimize drives",
    "disk cleanup",
    "dfrgui",
    "event viewer",
    "hyper-v manager",
    "iscsi initiator",
    "local security policy",
    "magnifier",
    "math input panel",
    "memory diagnostic",
    "narrator",
    "odbc data sources",
    "on-screen keyboard",
    "performance monitor",
    "print management",
    "quick assist",
    "recovery drive",
    "registry editor",
    "remote desktop connection",
    "resource monitor",
    "services",
    "steps recorder",
    "system configuration",
    "system information",
    "task scheduler",
    "windows defender firewall",
    "windows fax and scan",
    "windows media player legacy",
    "windows memory diagnostic",
    "windows powershell ise",
    "windows speech recognition",
    "windows tools",
    "wordpad",
    "xps viewer",
];

/// Whether Start's entry `name` (opening `id`) is something other than an
/// app: a web link, a document, an uninstaller, help, "About …".
#[must_use]
pub fn is_noise(name: &str, id: &str) -> bool {
    let name = name.trim().to_lowercase();
    let id = id.to_lowercase();
    if name.is_empty()
        || ["http:", "https:", "mailto:", "ftp:"]
            .iter()
            .any(|scheme| id.starts_with(scheme))
    {
        return true;
    }
    const DOCUMENTS: [&str; 9] = [
        ".url", ".txt", ".pdf", ".htm", ".html", ".chm", ".rtf", ".md", ".hlp",
    ];
    DOCUMENTS.iter().any(|extension| id.ends_with(extension))
        || NOISE.iter().any(|word| name.contains(word))
        || NOISE_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

/// Whether the entry belongs in the "Other" folder: one of Windows' own
/// administrative tools, or a management console.
#[must_use]
pub fn is_other(name: &str, id: &str) -> bool {
    let name = name.trim().to_lowercase();
    let id = id.to_lowercase();
    id.ends_with(".msc")
        || OTHER
            .iter()
            .any(|tool| name == *tool || name.starts_with(&format!("{tool} (")))
        || name.starts_with("windows defender firewall")
        || name.starts_with("odbc data sources")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_stay() {
        for (name, id) in [
            ("Visual Studio Code", "Microsoft.VisualStudioCode"),
            ("Arc", "TheBrowserCompany.Arc"),
            ("Supportive App", "x.exe"),
            ("Helpdesk", "y.exe"),
        ] {
            assert!(!is_noise(name, id), "{name}");
            assert!(!is_other(name, id), "{name}");
        }
    }

    #[test]
    fn noise_goes() {
        for (name, id) in [
            ("Uninstall Foo", r"C:\Foo\unins000.exe"),
            ("Foo Website", "https://foo.example"),
            ("Foo Readme", r"C:\Foo\README.txt"),
            ("About Java", r"C:\Java\about.exe"),
            ("Check For Updates", r"C:\Java\jucheck.exe"),
            ("Configure Java", r"C:\Java\javacpl.exe"),
            ("Foo Help", r"C:\Foo\foo.chm"),
            ("  ", "x"),
        ] {
            assert!(is_noise(name, id), "{name}");
        }
    }

    #[test]
    fn windows_tools_go_into_other() {
        for (name, id) in [
            ("Component Services", "comexp.msc"),
            ("Computer Management", r"{guid}\compmgmt.msc"),
            ("Character Map", "charmap.exe"),
            ("Application Verifier (x64)", "appverif.exe"),
            ("Windows Defender Firewall with Advanced Security", "wf.msc"),
            ("ODBC Data Sources (64-bit)", "odbcad32.exe"),
        ] {
            assert!(is_other(name, id), "{name}");
        }
    }
}
