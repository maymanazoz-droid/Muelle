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

/// An entry of Windows' list of installed programs (the registry's
/// Uninstall keys), as far as finding an app's uninstaller needs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Installed {
    pub display_name: String,
    pub install_location: String,
    pub display_icon: String,
    pub uninstall: String,
}

/// How surely `entry` is the program of the app named `name` whose
/// executable is `program`: 3 its icon is that executable, 2 the executable
/// is inside its install folder, 1 the names agree; 0 not it.
#[must_use]
pub fn uninstall_match(entry: &Installed, name: &str, program: Option<&str>) -> u8 {
    if entry.uninstall.trim().is_empty() {
        return 0;
    }
    let path = |text: &str| {
        let text = text.trim();
        let text = text.rsplit_once(',').map_or(text, |(path, index)| {
            if index.trim().parse::<i32>().is_ok() {
                path
            } else {
                text
            }
        });
        text.trim()
            .trim_matches('"')
            .replace('/', "\\")
            .to_lowercase()
    };
    if let Some(program) = program.map(path).filter(|program| !program.is_empty()) {
        if path(&entry.display_icon) == program {
            return 3;
        }
        let folder = path(&entry.install_location);
        let folder = folder.trim_end_matches('\\');
        // Not a drive or Program Files itself: every program is in there.
        let specific = folder.len() > 3
            && !folder.ends_with("\\program files")
            && !folder.ends_with("\\program files (x86)");
        if specific && program.starts_with(&format!("{folder}\\")) {
            return 2;
        }
    }
    let fold = |text: &str| {
        text.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    let (entry_name, name) = (fold(&entry.display_name), fold(name));
    if name.is_empty() || entry_name.is_empty() {
        return 0;
    }
    // "Docker Desktop" for "Docker Desktop", "Mozilla Firefox (x64 en-US)"
    // for "Firefox"; not "Microsoft Edge WebView2" for "Microsoft Edge".
    let same = entry_name == name
        || entry_name
            .strip_prefix(&name)
            .is_some_and(|rest| rest.starts_with(" ("))
        || entry_name
            .strip_suffix(&name)
            .is_some_and(|rest| rest.ends_with(' ') && rest.split(' ').count() <= 2);
    u8::from(same)
}

/// The uninstaller's program and its arguments, from an Uninstall key's
/// command line (`"C:\x\uninst.exe" /S`, `MsiExec.exe /X{…}`, or an
/// unquoted path with spaces that ends in `.exe`).
#[must_use]
pub fn split_command(command: &str) -> (String, String) {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"')
        && let Some((program, args)) = rest.split_once('"')
    {
        return (program.to_owned(), args.trim().to_owned());
    }
    let lower = command.to_lowercase();
    if let Some(end) = lower.find(".exe") {
        let end = end + 4;
        return (command[..end].to_owned(), command[end..].trim().to_owned());
    }
    match command.split_once(' ') {
        Some((program, args)) => (program.to_owned(), args.trim().to_owned()),
        None => (command.to_owned(), String::new()),
    }
}

#[cfg(test)]
mod uninstall_tests {
    use super::*;

    fn entry(name: &str, location: &str, icon: &str) -> Installed {
        Installed {
            display_name: name.into(),
            install_location: location.into(),
            display_icon: icon.into(),
            uninstall: r#""C:\x\uninstall.exe""#.into(),
        }
    }

    #[test]
    fn the_icon_beats_the_folder_beats_the_name() {
        let chrome = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        let by_icon = entry("Google Chrome", "", &format!("\"{chrome}\",0"));
        let by_folder = entry("Chrome", r"C:\Program Files\Google\Chrome\Application", "");
        let by_name = entry("Google Chrome", "", "");
        assert_eq!(uninstall_match(&by_icon, "Google Chrome", Some(chrome)), 3);
        assert_eq!(
            uninstall_match(&by_folder, "Google Chrome", Some(chrome)),
            2
        );
        assert_eq!(uninstall_match(&by_name, "Google Chrome", Some(chrome)), 1);
    }

    #[test]
    fn program_files_itself_and_lookalike_names_do_not_match() {
        let edge = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
        let root = entry("Something", r"C:\Program Files (x86)", "");
        assert_eq!(uninstall_match(&root, "Microsoft Edge", Some(edge)), 0);
        let webview = entry("Microsoft Edge WebView2 Runtime", "", "");
        assert_eq!(uninstall_match(&webview, "Microsoft Edge", None), 0);
        let firefox = entry("Mozilla Firefox (x64 en-US)", "", "");
        assert_eq!(uninstall_match(&firefox, "Mozilla Firefox", None), 1);
        let no_command = Installed {
            uninstall: String::new(),
            ..entry("Firefox", "", "")
        };
        assert_eq!(uninstall_match(&no_command, "Firefox", None), 0);
    }

    #[test]
    fn commands_split_into_program_and_arguments() {
        assert_eq!(
            split_command(r#""C:\Program Files\App\uninst.exe" /S"#),
            (r"C:\Program Files\App\uninst.exe".into(), "/S".into())
        );
        assert_eq!(
            split_command("MsiExec.exe /X{1234}"),
            ("MsiExec.exe".into(), "/X{1234}".into())
        );
        assert_eq!(
            split_command(r"C:\Program Files\App\unins000.exe /SILENT"),
            (
                r"C:\Program Files\App\unins000.exe".into(),
                "/SILENT".into()
            )
        );
    }
}
