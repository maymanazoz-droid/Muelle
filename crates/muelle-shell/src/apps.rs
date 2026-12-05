//! Every installed app, as Start's "All apps" lists them: the Apps folder
//! holds the Start menu shortcuts of all users and of this user (ProgramData
//! and AppData) and the packaged (Store) apps, each with the name and id
//! Windows uses to launch it.
//!
//! Read only when Launchpad or Spotlight opens; nothing watches it.

use windows::{
    Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{
            BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT,
            SHGetKnownFolderItem, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
        },
    },
    core::PWSTR,
};

/// The program a Launchpad entry runs, when it is a program on disk: what
/// the dock pins, "Open file location" shows and "Run as administrator"
/// starts. Store apps have none.
///
/// Asks the shell about one item; requires COM on the calling thread.
#[must_use]
pub fn program_of(id: &str) -> Option<String> {
    use windows::{
        Win32::{
            Storage::EnhancedStorage::PKEY_Link_TargetParsingPath,
            UI::Shell::{IShellItem2, SHCreateItemFromParsingName, SHGetKnownFolderPath},
        },
        core::{GUID, HSTRING},
    };
    let target = if let Some(parsing) = id.strip_prefix(crate::tracker::APPS_FOLDER) {
        // SAFETY: Reads one property of an existing shell item.
        let linked = unsafe {
            SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(id), None)
                .ok()
                .and_then(|item| item.GetString(&PKEY_Link_TargetParsingPath).ok())
                .map(|text| take(text))
                .filter(|text| !text.is_empty())
        };
        linked.or_else(|| {
            // `{known folder}\rest`, as for programs registered without a
            // shortcut.
            let (folder, rest) = parsing.strip_prefix('{')?.split_once("}\\")?;
            let folder = GUID::try_from(folder).ok()?;
            // SAFETY: Resolves a known folder's path, freed by `take`.
            let root = unsafe { SHGetKnownFolderPath(&folder, KF_FLAG_DEFAULT, None).ok()? };
            // SAFETY: Allocated by the shell above.
            Some(format!("{}\\{rest}", unsafe { take(root) }))
        })
    } else if crate::tracker::is_shortcut(id) {
        crate::pins::link_target(std::path::Path::new(id))
    } else {
        Some(id.to_owned())
    };
    target.filter(|path| crate::tracker::is_program(path) && std::path::Path::new(path).exists())
}

/// An app Launchpad shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub name: String,
    /// `shell:AppsFolder\…`: opens with `launcher::open` and gives its icon
    /// to `icons::load_icon`.
    pub id: String,
}

/// The installed apps, sorted by name, without uninstallers, help files and
/// web links, which Start lists beside them.
///
/// Requires COM to be initialized on the calling thread.
#[must_use]
pub fn installed() -> Vec<App> {
    let mut apps = Vec::with_capacity(256);
    // SAFETY: Shell enumeration on this thread's COM apartment; every
    // returned string is copied and freed.
    unsafe {
        let Ok(folder) =
            SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)
        else {
            return apps;
        };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else {
            return apps;
        };
        loop {
            let mut item = [None];
            let mut fetched = 0;
            if items.Next(&mut item, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(item) = item[0].take() else { break };
            let name = item
                .GetDisplayName(SIGDN_NORMALDISPLAY)
                .ok()
                .map(|text| take(text));
            let id = item
                .GetDisplayName(SIGDN_PARENTRELATIVEPARSING)
                .ok()
                .map(|text| take(text));
            if let (Some(name), Some(id)) = (name, id)
                && keep(&name, &id)
            {
                apps.push(App {
                    name,
                    id: format!("{}{id}", crate::tracker::APPS_FOLDER),
                });
            }
        }
    }
    sort_and_dedupe(&mut apps);
    apps
}

/// # Safety
/// `text` came from the shell and is freed here.
unsafe fn take(text: PWSTR) -> String {
    // SAFETY: A valid shell-allocated string, freed once after copying.
    unsafe {
        let value = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0.cast()));
        value
    }
}

/// Whether Launchpad shows an entry: an app, not a link to a web page or
/// a document, an uninstaller, help or "About …" (see
/// `muelle_core::catalog`).
#[must_use]
pub fn keep(name: &str, id: &str) -> bool {
    !muelle_core::catalog::is_noise(name, id)
}

/// Sorted by name, case-insensitively; the first of entries with the same
/// name and id is kept.
pub fn sort_and_dedupe(apps: &mut Vec<App>) {
    apps.sort_by_cached_key(|app| (app.name.to_lowercase(), app.id.clone()));
    // Start lists some apps twice (a shortcut for each user and for all
    // users, or a desktop app beside its Store entry): one of a name shows.
    apps.dedup_by(|a, b| a.name.trim().eq_ignore_ascii_case(b.name.trim()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_left_out() {
        assert!(keep("Visual Studio Code", "Microsoft.VisualStudioCode"));
        assert!(!keep("Uninstall Foo", r"C:\Foo\unins000.exe"));
        assert!(!keep("Foo Website", "https://foo.example"));
        assert!(!keep("Foo Readme", r"C:\Foo\README.txt"));
        assert!(!keep("  ", "x"));
    }

    #[test]
    fn sorted_without_duplicates() {
        let app = |name: &str, id: &str| App {
            name: name.into(),
            id: id.into(),
        };
        let mut apps = vec![
            app("notepad", "b"),
            app("Calculator", "a"),
            app("Notepad", "b"),
        ];
        sort_and_dedupe(&mut apps);
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].name, "Calculator");
    }
}
