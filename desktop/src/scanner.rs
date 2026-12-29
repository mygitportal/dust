use crate::model::Node;
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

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
    let mut child = command.spawn().map_err(|e| format!("Starting Dust: {e}"))?;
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
