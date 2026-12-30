use crate::model::Node;
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// The Dust engine compiled into a single-file build, and the tag that names its extracted copy.
#[cfg(feature = "bundled-engine")]
const BUNDLED: Option<(&[u8], &str)> = Some((
    include_bytes!(concat!(env!("OUT_DIR"), "/dust-engine.bin")),
    env!("DUST_ENGINE_TAG"),
));
#[cfg(not(feature = "bundled-engine"))]
const BUNDLED: Option<(&[u8], &str)> = None;

#[derive(Clone, Debug)]
pub struct Options {
    pub apparent: bool,
    pub same_filesystem: bool,
    pub depth: usize,
    pub limit: usize,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            apparent: false,
            same_filesystem: true,
            depth: 10,
            limit: 5_000,
        }
    }
}
#[derive(Debug)]
pub struct ResultData {
    pub root: Node,
    pub path: PathBuf,
    pub warning: String,
    pub elapsed: Duration,
    pub options: Options,
}

pub fn engine_path() -> Result<PathBuf, String> {
    if let Some((bytes, tag)) = BUNDLED {
        return install(&engine_dir(), bytes, tag)
            .map_err(|e| format!("Cannot prepare the bundled Dust engine: {e}"));
    }
    let binary = std::env::current_exe().map_err(|e| e.to_string())?;
    let p = binary
        .parent()
        .ok_or("Missing app directory")?
        .join(if cfg!(windows) { "dust.exe" } else { "dust" });
    if p.is_file() {
        Ok(p)
    } else {
        Err(format!(
            "Dust engine not found next to the desktop app: {}. Keep both bundled binaries together.",
            p.display()
        ))
    }
}

/// Per-user folder for the extracted engine: %LOCALAPPDATA%\DustDesktop\engine on Windows.
fn engine_dir() -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|h| h.join(".cache")))
    };
    base.unwrap_or_else(std::env::temp_dir)
        .join(if cfg!(windows) {
            "DustDesktop"
        } else {
            "dust-desktop"
        })
        .join("engine")
}

/// Write `bytes` as `dust-<tag>` in `dir` unless an identical copy is already there.
/// The write goes to a temporary file first, so a half-written engine is never run.
fn install(dir: &Path, bytes: &[u8], tag: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("dust-{tag}{}", std::env::consts::EXE_SUFFIX));
    if same(&path, bytes) {
        return Ok(path);
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tmp.as_file()
            .set_permissions(fs::Permissions::from_mode(0o700))?;
    }
    tmp.persist(&path).map_err(|e| e.error)?;
    if !same(&path, bytes) {
        return Err(io::Error::other(
            "the extracted engine does not match this app",
        ));
    }
    // Copies from older builds are never used again; one still running stays until it exits.
    for entry in fs::read_dir(dir)?.flatten() {
        let old = entry.path();
        let named = old
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("dust-"));
        if named && old != path {
            let _ = fs::remove_file(old);
        }
    }
    Ok(path)
}

fn same(path: &Path, bytes: &[u8]) -> bool {
    fs::read(path).is_ok_and(|b| b == bytes)
}

/// Open the engine so no other process can change or delete it while this handle lives.
fn open_locked(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        options.share_mode(FILE_SHARE_READ);
    }
    options.open(path)
}

/// For the bundled engine: check every byte and keep it locked until Dust has started.
fn hold(engine: &Path) -> Result<Option<fs::File>, String> {
    let Some((bytes, _)) = BUNDLED else {
        return Ok(None);
    };
    if !engine.starts_with(engine_dir()) {
        return Ok(None);
    }
    let mut file = open_locked(engine).map_err(|e| format!("Opening the Dust engine: {e}"))?;
    let mut data = Vec::with_capacity(bytes.len());
    file.read_to_end(&mut data)
        .map_err(|e| format!("Reading the Dust engine: {e}"))?;
    if data != bytes {
        return Err(
            "The extracted Dust engine changed on disk. Scan again to extract a fresh copy.".into(),
        );
    }
    Ok(Some(file))
}

fn read_limited(mut reader: impl Read, max: usize) -> io::Result<(Vec<u8>, bool)> {
    let mut result = Vec::new();
    let mut overflow = false;
    let mut buffer = [0; 16_384];
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        let available = max.saturating_sub(result.len());
        result.extend_from_slice(&buffer[..count.min(available)]);
        overflow |= count > available;
    }
    Ok((result, overflow))
}

/// Opening a leaf from a cached tree is an explicit user action. Do not
/// follow unverified symlinks or treat a file as a directory.
pub fn scan_entry(
    engine: &Path,
    path: &Path,
    options: Options,
    cancel: Arc<AtomicBool>,
) -> Result<ResultData, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Scan cancelled".into());
    }
    let metadata = std::fs::symlink_metadata(path)
        .map_err(|e| format!("Cannot access {}: {e}", path.display()))?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err("This is a reparse point. Browse to its intended folder or scan the path explicitly.".into());
        }
    }
    if metadata.file_type().is_symlink() {
        return Err(
            "This is a symbolic link. Browse to its target or scan the path explicitly.".into(),
        );
    }
    if !metadata.is_dir() {
        return Err(format!(
            "Not a folder: {}. Dust opens folders only; files are never launched.",
            path.display()
        ));
    }
    scan(engine, path, options, cancel)
}

pub fn scan(
    engine: &Path,
    path: &Path,
    options: Options,
    cancel: Arc<AtomicBool>,
) -> Result<ResultData, String> {
    let start = Instant::now();
    if cancel.load(Ordering::Relaxed) {
        return Err("Scan cancelled".into());
    }
    // Never search PATH or use a shell. The user-selected directory is one positional arg.
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    if !path.is_dir() {
        return Err(format!("Not an accessible directory: {}", path.display()));
    }
    if path.to_str().is_none() {
        return Err("Dust requires a Unicode input path.".into());
    }
    if !(1..=20).contains(&options.depth) || !(1..=25_000).contains(&options.limit) {
        return Err("Scan settings outside supported range".into());
    }
    // Isolate user Dust configs (which could change byte units, follow links or scan extra paths).
    let config = tempfile::Builder::new()
        .suffix(".toml")
        .tempfile()
        .map_err(|e| e.to_string())?;
    let mut command = Command::new(engine);
    command
        .args(["--config"])
        .arg(config.path())
        .args(["-j", "-o", "b", "-p", "-P", "-c", "--depth"])
        .arg(options.depth.to_string())
        .arg("--number-of-lines")
        .arg(options.limit.to_string());
    if options.apparent {
        command.arg("-s");
    }
    if options.same_filesystem {
        command.arg("-x");
    }
    command
        .arg("--")
        .arg(&path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let held = hold(engine)?;
    let mut child = command.spawn().map_err(|e| format!("Starting Dust: {e}"))?;
    drop(held);
    let stdout = child.stdout.take().expect("stdout piped");
    let stderr = child.stderr.take().expect("stderr piped");
    let out = thread::spawn(move || read_limited(stdout, 32 * 1024 * 1024));
    let err = thread::spawn(move || read_limited(stderr, 64 * 1024));
    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            break Err("Scan cancelled".to_owned());
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(e.to_string());
            }
        }
    };
    let (output, overflow) = out
        .join()
        .map_err(|_| "Dust output reader failed".to_string())?
        .map_err(|e| e.to_string())?;
    let (errors, error_overflow) = err
        .join()
        .map_err(|_| "Dust error reader failed".to_string())?
        .map_err(|e| e.to_string())?;
    let status = status?;
    let mut warning = String::from_utf8_lossy(&errors).trim().to_string();
    if error_overflow {
        warning.push_str("\nAdditional diagnostics omitted.");
    }
    if !status.success() {
        return Err(format!("Dust exited with {status}. {warning}"));
    }
    if overflow {
        return Err("Scan result exceeded 32 MiB. Reduce depth or result limit and retry.".into());
    }
    let root: Node = serde_json::from_slice(&output)
        .map_err(|e| format!("Invalid Dust JSON: {e}. {warning}"))?;
    Ok(ResultData {
        root,
        path,
        warning,
        elapsed: start.elapsed(),
        options,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn install_extracts_once_and_repairs_a_changed_copy() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = b"engine bytes".to_vec();
        let path = install(dir.path(), &bytes, "a1").unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(install(dir.path(), &bytes, "a1").unwrap(), path);
        fs::write(&path, b"changed").unwrap();
        install(dir.path(), &bytes, "a1").unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
        let newer = install(dir.path(), b"newer engine", "b2").unwrap();
        assert!(!path.exists(), "the copy from an older build is removed");
        assert_eq!(fs::read(newer).unwrap(), b"newer engine");
        assert!(fs::read_dir(dir.path()).unwrap().count() == 1);
    }
    #[cfg(windows)]
    #[test]
    fn locked_engine_cannot_be_replaced_but_still_starts() {
        let dir = tempfile::tempdir().unwrap();
        let real = std::env::var_os("DUST_TEST_ENGINE").map(|p| fs::read(p).unwrap());
        let path = install(dir.path(), real.as_deref().unwrap_or(b"engine"), "c3").unwrap();
        let held = open_locked(&path).unwrap();
        assert!(fs::OpenOptions::new().write(true).open(&path).is_err());
        assert!(fs::remove_file(&path).is_err());
        if real.is_some() {
            let run = Command::new(&path).arg("--version").output().unwrap();
            assert!(
                run.status.success(),
                "the lock must not block starting Dust"
            );
        }
        drop(held);
        assert!(fs::OpenOptions::new().write(true).open(&path).is_ok());
    }
    #[test]
    fn bounded_stream() {
        let (data, more) = read_limited(&b"abcde"[..], 3).unwrap();
        assert_eq!(&data, b"abc");
        assert!(more);
    }
    #[test]
    fn real_engine_fixture() {
        let Some(engine) = std::env::var_os("DUST_TEST_ENGINE") else {
            eprintln!("DUST_TEST_ENGINE missing; skipping real engine fixture");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("space & data");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("file.txt"), vec![1; 1234]).unwrap();
        let result = scan(
            Path::new(&engine),
            dir.path(),
            Options {
                apparent: true,
                ..Default::default()
            },
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        assert!(result.root.size >= 1234);
        let child = result
            .root
            .children
            .iter()
            .find(|n| n.name.contains("space & data"))
            .unwrap();
        assert_eq!(
            child
                .children
                .iter()
                .find(|n| n.name.ends_with("file.txt"))
                .unwrap()
                .size,
            1234
        );
        let config = tempfile::Builder::new().suffix(".toml").tempfile().unwrap();
        let direct = Command::new(&engine)
            .arg("--config")
            .arg(config.path())
            .args([
                "-j",
                "-o",
                "b",
                "-p",
                "-P",
                "-c",
                "-s",
                "-x",
                "--depth",
                "10",
                "--number-of-lines",
                "5000",
                "--",
            ])
            .arg(dir.path())
            .output()
            .unwrap();
        assert!(direct.status.success());
        let expected: Node = serde_json::from_slice(&direct.stdout).unwrap();
        assert_eq!(result.root.size, expected.size);
        assert!(
            result
                .root
                .children
                .iter()
                .any(|n| n.name.contains("space & data"))
        );
        assert!(result.warning.is_empty(), "{}", result.warning);
        assert!(
            scan(
                Path::new(&engine),
                dir.path(),
                Options::default(),
                Arc::new(AtomicBool::new(true))
            )
            .is_err()
        );
    }
}
