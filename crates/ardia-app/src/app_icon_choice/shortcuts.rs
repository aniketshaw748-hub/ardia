//! A pinned taskbar button shows its shortcut's icon, whatever icon the window asks for. So a picked icon goes
//! into the shortcuts that open this app: the pinned one and the one in the Start menu.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::MAX_PATH;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile, STGM_READWRITE,
};
use windows::Win32::UI::Shell::{
    IShellLinkW, SHCNE_UPDATEITEM, SHCNF_PATHW, SHChangeNotify, ShellLink,
};
use windows::core::{HSTRING, Interface as _};

const FOLDERS: [&str; 2] = [
    r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar",
    r"Microsoft\Windows\Start Menu\Programs",
];
/// The icon the installer puts beside the app.
const OWN_ICON: &str = "Ardia.ico";

/// Gives this app's shortcuts the picked icon, or its own icon back. Quick, but it waits for the disk.
pub(super) fn show(icon: Option<PathBuf>) {
    let Some((executable, roaming)) = std::env::current_exe()
        .ok()
        .zip(std::env::var_os("APPDATA").map(PathBuf::from))
    else {
        return;
    };
    let icon = icon.unwrap_or_else(|| executable.with_file_name(OWN_ICON));
    if !icon.exists() {
        return;
    }
    let started = std::thread::Builder::new()
        .name("ardia-app-icon-shortcuts".into())
        .spawn(move || {
            let entered = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
            for folder in FOLDERS {
                show_in(&roaming.join(folder), &executable, &icon);
            }
            if entered {
                unsafe { CoUninitialize() };
            }
        });
    if let Err(problem) = started {
        log::warn!("[app-icon] couldn't update the shortcuts: {problem}");
    }
}

fn show_in(folder: &Path, executable: &Path, icon: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    let shortcuts = entries.flatten().map(|entry| entry.path()).filter(|path| {
        path.extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("lnk"))
    });
    let mut changed = 0;
    for shortcut in shortcuts {
        match change(&shortcut, executable, icon) {
            Ok(true) => changed += 1,
            Ok(false) => {}
            Err(problem) => log::warn!(
                "[app-icon] couldn't update {}: {problem}",
                shortcut.display()
            ),
        }
    }
    changed
}

fn change(shortcut: &Path, executable: &Path, icon: &Path) -> windows::core::Result<bool> {
    let file = HSTRING::from(shortcut.as_os_str());
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let on_disk = link.cast::<IPersistFile>()?;
        on_disk.Load(&file, STGM_READWRITE)?;
        let mut target = [0u16; MAX_PATH as usize];
        link.GetPath(&mut target, std::ptr::null_mut(), 0)?;
        if !same_file(&text(&target), executable) {
            return Ok(false);
        }
        let mut shown = [0u16; MAX_PATH as usize];
        let mut index = 0;
        link.GetIconLocation(&mut shown, &mut index)?;
        if index == 0 && same_file(&text(&shown), icon) {
            return Ok(false);
        }
        link.SetIconLocation(&HSTRING::from(icon.as_os_str()), 0)?;
        on_disk.Save(&file, true)?;
        SHChangeNotify(
            SHCNE_UPDATEITEM,
            SHCNF_PATHW,
            Some(file.as_ptr().cast()),
            None,
        );
    }
    Ok(true)
}

fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|unit| *unit == 0);
    String::from_utf16_lossy(&buffer[..end.unwrap_or(buffer.len())])
}

fn same_file(named: &str, file: &Path) -> bool {
    named.eq_ignore_ascii_case(&file.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(shortcut: &Path, target: &Path) {
        unsafe {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).expect("a link");
            link.SetPath(&HSTRING::from(target.as_os_str()))
                .expect("a target");
            link.cast::<IPersistFile>()
                .expect("a file")
                .Save(&HSTRING::from(shortcut.as_os_str()), true)
                .expect("saved");
        }
    }

    #[test]
    fn only_shortcuts_to_this_app_get_the_picked_icon_and_only_once() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let dir = tempfile::tempdir().expect("a folder");
        let executable = std::env::current_exe().expect("this program");
        let icon = dir.path().join("app-icon-arch.ico");
        make(&dir.path().join("Ardia.lnk"), &executable);
        make(
            &dir.path().join("Other.lnk"),
            Path::new(r"C:\Windows\notepad.exe"),
        );
        assert_eq!(show_in(dir.path(), &executable, &icon), 1);
        assert_eq!(show_in(dir.path(), &executable, &icon), 0);
        let own = dir.path().join(OWN_ICON);
        assert_eq!(show_in(dir.path(), &executable, &own), 1);
    }
}
