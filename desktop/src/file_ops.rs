// File-manager operations are separate from the read-only Dust engine.
// Windows delegates transfers and recycling to the native shell; no command interpreter.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub fn linked(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.file_type().is_symlink()
    }
}

pub fn entry(path: &Path) -> Result<fs::Metadata, String> {
    let m = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if linked(&m) || !(m.is_dir() || m.is_file()) {
        return Err(format!(
            "Links and special files are not operated on: {}",
            path.display()
        ));
    }
    Ok(m)
}

pub fn directory(path: &Path) -> Result<(), String> {
    if !path.is_absolute() || !entry(path)?.is_dir() {
        return Err("Choose an absolute directory path.".into());
    }
    Ok(())
}

pub fn child(parent: &Path, name: &str) -> Result<PathBuf, String> {
    // Strict single component and Windows reserved names, trailing periods/spaces,
    // ADS separators, wildcard/device names. Do not trim or silently rewrite names.
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.ends_with([' ', '.'])
        || name
            .chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
    {
        return Err("Enter a valid single file or folder name.".into());
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    }) {
        return Err("Windows reserves that device name.".into());
    }
    directory(parent)?;
    Ok(parent.join(name))
}

fn missing(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Ok(_) => Err(format!(
            "Already exists: {}. Nothing will be overwritten.",
            path.display()
        )),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

pub fn new_folder(parent: &Path, name: &str) -> Result<(), String> {
    fs::create_dir(child(parent, name)?).map_err(|e| e.to_string())
}

pub fn rename(path: &Path, name: &str) -> Result<(), String> {
    entry(path)?;
    let parent = path.parent().ok_or("Cannot rename a drive root")?;
    let dest = child(parent, name)?;
    if dest == path {
        return Ok(());
    }
    missing(&dest)?;
    #[cfg(windows)]
    {
        native::rename(path, &dest)
    }
    #[cfg(not(windows))]
    {
        Err("Rename is available in the Windows build.".into())
    }
}

pub fn validate_transfer(paths: &[PathBuf], dest: &Path) -> Result<(), String> {
    directory(dest)?;
    let actual_dest = fs::canonicalize(dest).map_err(|e| e.to_string())?;
    if paths.is_empty() {
        return Err("Select at least one item.".into());
    }
    for source in paths {
        if !source.is_absolute() {
            return Err("Source is not an absolute path.".into());
        }
        let m = entry(source)?;
        let parent = source
            .parent()
            .ok_or("A drive root cannot be transferred.")?;
        let source_actual = fs::canonicalize(source).map_err(|e| e.to_string())?;
        if actual_dest == fs::canonicalize(parent).map_err(|e| e.to_string())? {
            return Err("Choose another folder before pasting.".into());
        }
        if m.is_dir() && actual_dest.starts_with(&source_actual) {
            return Err("A folder cannot be placed inside itself.".into());
        }
        missing(&dest.join(source.file_name().ok_or("Missing file name")?))?;
    }
    Ok(())
}

pub fn transfer(paths: &[PathBuf], dest: &Path, cut: bool) -> Result<(), String> {
    validate_transfer(paths, dest)?;
    #[cfg(windows)]
    {
        native::operation(paths, Some(dest), cut)
    }
    #[cfg(not(windows))]
    {
        let _ = cut;
        Err("Native copy and move are available in the Windows build.".into())
    }
}

pub fn recycle(paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return Err("Select at least one item.".into());
    }
    for path in paths {
        entry(path)?;
        if path.parent().is_none() || !path.is_absolute() {
            return Err("Cannot recycle a drive root.".into());
        }
    }
    #[cfg(windows)]
    {
        for path in paths {
            native::recycle_supported(path)?;
        }
        native::operation(paths, None, false)
    }
    #[cfg(not(windows))]
    {
        Err("Recycle Bin is available in the Windows build.".into())
    }
}

pub fn open(path: &Path) -> Result<(), String> {
    entry(path)?;
    #[cfg(windows)]
    {
        native::open(path)
    }
    #[cfg(not(windows))]
    {
        Err("Open with default application is available in the Windows build.".into())
    }
}

pub fn drives() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        native::drives()
    }
    #[cfg(not(windows))]
    {
        vec![PathBuf::from("/")]
    }
}
pub fn hidden(path: &Path, m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let _ = path;
        m.file_attributes() & (0x2 | 0x4) != 0
    }
    #[cfg(not(windows))]
    {
        let _ = m;
        path.file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.starts_with('.'))
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        Win32::{
            Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumePathNameW, MoveFileW},
            System::Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize,
            },
            UI::{
                Shell::{
                    FOF_ALLOWUNDO, FOF_NO_CONNECTED_ELEMENTS, FOF_NORECURSEREPARSE,
                    FOF_RENAMEONCOLLISION, FOF_WANTNUKEWARNING, FOFX_PRESERVEFILEEXTENSIONS,
                    FOFX_RECYCLEONDELETE, FileOperation, IFileOperation, IShellItem,
                    SHCreateItemFromParsingName, ShellExecuteW,
                },
                WindowsAndMessaging::SW_SHOWNORMAL,
            },
        },
        core::PCWSTR,
    };
    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain([0]).collect()
    }
    struct Apartment;
    impl Apartment {
        fn new() -> Result<Self, String> {
            unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                    .ok()
                    .map_err(|e| e.to_string())?;
            }
            Ok(Self)
        }
    }
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe {
                CoUninitialize();
            }
        }
    }
    fn item(p: &Path) -> windows::core::Result<IShellItem> {
        let s = wide(p);
        unsafe { SHCreateItemFromParsingName(PCWSTR(s.as_ptr()), None) }
    }
    pub fn rename(source: &Path, dest: &Path) -> Result<(), String> {
        let a = wide(source);
        let b = wide(dest);
        unsafe { MoveFileW(PCWSTR(a.as_ptr()), PCWSTR(b.as_ptr())) }.map_err(|e| e.to_string())
    }
    pub fn recycle_supported(path: &Path) -> Result<(), String> {
        // Recycle only fixed local volumes. Mapped network and removable drives
        // often bypass the Recycle Bin; never offer permanent deletion as fallback.
        let source = wide(path);
        let mut volume = vec![0_u16; 32768];
        unsafe { GetVolumePathNameW(PCWSTR(source.as_ptr()), &mut volume) }
            .map_err(|e| e.to_string())?;
        const DRIVE_FIXED: u32 = 3;
        if unsafe { GetDriveTypeW(PCWSTR(volume.as_ptr())) } != DRIVE_FIXED {
            return Err("Recycle is restricted to fixed local Windows volumes. No permanent-delete fallback.".into());
        }
        Ok(())
    }
    pub fn operation(paths: &[PathBuf], dest: Option<&Path>, cut: bool) -> Result<(), String> {
        let _com = Apartment::new()?;
        let run = || -> windows::core::Result<bool> {
            unsafe {
                let op: IFileOperation =
                    CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
                let mut flags = FOF_ALLOWUNDO | FOF_NORECURSEREPARSE | FOF_NO_CONNECTED_ELEMENTS;
                if dest.is_some() {
                    flags |= FOF_RENAMEONCOLLISION | FOFX_PRESERVEFILEEXTENSIONS;
                } else {
                    flags |= FOFX_RECYCLEONDELETE | FOF_WANTNUKEWARNING;
                }
                // Keep Windows' native progress, errors, and confirmation dialogs.
                op.SetOperationFlags(flags)?;
                let destination = dest.map(item).transpose()?;
                for p in paths {
                    let src = item(p)?;
                    match &destination {
                        Some(d) if cut => op.MoveItem(&src, d, PCWSTR::null(), None)?,
                        Some(d) => op.CopyItem(&src, d, PCWSTR::null(), None)?,
                        None => op.DeleteItem(&src, None)?,
                    }
                }
                op.PerformOperations()?;
                Ok(op.GetAnyOperationsAborted()?.as_bool())
            }
        };
        match run(){
            Ok(false)=>Ok(()),
            Ok(true)=>Err("Windows cancelled or skipped an operation. Some items may have completed; review both folders.".into()),
            Err(e)=>Err(format!("Windows file operation failed: {e}. Refresh and check whether any items completed."))
        }
    }
    pub fn open(path: &Path) -> Result<(), String> {
        let _com = Apartment::new()?;
        let p = wide(path);
        let verb: Vec<u16> = "open".encode_utf16().chain([0]).collect();
        let r = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(verb.as_ptr()),
                PCWSTR(p.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if r.0 as isize <= 32 {
            Err(format!(
                "Windows could not open this item (code {}).",
                r.0 as isize
            ))
        } else {
            Ok(())
        }
    }
    pub fn drives() -> Vec<PathBuf> {
        let bits = unsafe { GetLogicalDrives() };
        (0..26)
            .filter(|i| bits & (1 << i) != 0)
            .map(|i| PathBuf::from(format!("{}:\\", (b'A' + i) as char)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_no_overwrite() {
        let d = tempfile::tempdir().unwrap();
        for s in [
            "..",
            "a/b",
            "a\\b",
            "x:y",
            "NUL.txt",
            "COM¹.log",
            "hello.",
            "hello ",
            "",
        ] {
            assert!(child(d.path(), s).is_err(), "{s}");
        }
        new_folder(d.path(), "Data & SQL").unwrap();
        assert!(new_folder(d.path(), "Data & SQL").is_err());
        let x = d.path().join("old");
        fs::write(&x, b"safe").unwrap();
        assert!(rename(&x, "Data & SQL").is_err());
        assert_eq!(fs::read(x).unwrap(), b"safe");
    }
    #[test]
    fn transfer_guards() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a");
        let b = d.path().join("b");
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        let inside = a.join("inside");
        fs::create_dir(&inside).unwrap();
        assert!(validate_transfer(&[a.clone()], &inside).is_err());
        assert!(validate_transfer(&[a.clone()], d.path()).is_err());
        assert!(validate_transfer(&[a.clone()], &b).is_ok());
        fs::create_dir(b.join("a")).unwrap();
        assert!(validate_transfer(&[a], &b).is_err());
    }
    #[cfg(windows)]
    #[test]
    fn native_windows_transfers_opt_in() {
        if std::env::var_os("DUST_NATIVE_SMOKE").is_none() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("source");
        let b = d.path().join("dest");
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        let file = a.join("A & B.txt");
        fs::write(&file, b"fixture data").unwrap();
        transfer(&[file.clone()], &b, false).unwrap();
        assert_eq!(fs::read(b.join("A & B.txt")).unwrap(), b"fixture data");
        assert!(transfer(&[file.clone()], &b, false).is_err());
        rename(&file, "moved.txt").unwrap();
        let renamed = a.join("moved.txt");
        transfer(&[renamed.clone()], &b, true).unwrap();
        assert!(!renamed.exists());
        assert_eq!(fs::read(b.join("moved.txt")).unwrap(), b"fixture data");
    }
    #[cfg(unix)]
    #[test]
    fn symlink_rejected() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a");
        std::os::unix::fs::symlink(d.path(), &a).unwrap();
        assert!(entry(&a).is_err());
        assert!(directory(&a).is_err());
    }
}
