//! File handling with the sibling repos' hardening: every read goes
//! through a regular-file guard (no FIFOs, no devices; a symlink to a
//! regular file is followed for READS only, since reading through it
//! cannot modify anything), every write refuses to overwrite its own
//! input and refuses to follow symlinks, and reads are size-capped
//! before the bytes are pulled into memory.
//!
//! On Unix the opens use `O_NONBLOCK` so even the open itself cannot hang
//! on a FIFO, then `fstat` the fd and require a regular file. On other
//! platforms the metadata check is the fallback (same as the siblings).

use std::io::Read;
use std::path::Path;

/// Open `path` for reading only if it is a regular file.
pub fn open_regular_file(path: &Path) -> Result<std::fs::File, String> {
    open_regular_file_inner(path)
}

#[cfg(unix)]
fn open_regular_file_inner(path: &Path) -> Result<std::fs::File, String> {
    use std::os::unix::io::FromRawFd;
    let cstr = std::ffi::CString::new(path.as_os_str().as_encoded_bytes())
        .map_err(|_| format!("path contains NUL: {}", path.display()))?;
    let fd = unsafe {
        libc::open(
            cstr.as_ptr(),
            libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(format!(
            "cannot open {}: {}",
            path.display(),
            std::io::Error::last_os_error()
        ));
    }
    // SAFETY: fd is a valid, freshly opened file descriptor we own.
    let file = unsafe { std::fs::File::from_raw_fd(fd) };
    let md = file
        .metadata()
        .map_err(|e| format!("cannot stat {}: {e}", path.display()))?;
    if !md.is_file() {
        return Err(format!("not a regular file: {}", path.display()));
    }
    // A regular file never blocks on read; clear O_NONBLOCK for normal use.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags >= 0 {
        unsafe {
            libc::fcntl(fd, libc::F_SETFL, flags & !libc::O_NONBLOCK);
        }
    }
    Ok(file)
}

#[cfg(not(unix))]
fn open_regular_file_inner(path: &Path) -> Result<std::fs::File, String> {
    let md = std::fs::metadata(path).map_err(|e| format!("cannot stat {}: {e}", path.display()))?;
    if !md.is_file() {
        return Err(format!("not a regular file: {}", path.display()));
    }
    std::fs::File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))
}

/// Open `path` for writing only if it is (or would be) a regular file.
/// Refuses FIFOs/devices; creates the file with `create` semantics.
pub fn open_output_file(path: &Path) -> Result<std::fs::File, String> {
    open_output_file_inner(path)
}

#[cfg(unix)]
fn open_output_file_inner(path: &Path) -> Result<std::fs::File, String> {
    use std::os::unix::io::FromRawFd;
    let cstr = std::ffi::CString::new(path.as_os_str().as_encoded_bytes())
        .map_err(|_| format!("path contains NUL: {}", path.display()))?;
    // O_NOFOLLOW: a symlinked output path is refused (ELOOP) instead of
    // silently truncating the symlink's target. Without it, an attacker
    // who plants a symlink at a predictable output path (shared /tmp,
    // scripted pipelines) gets an arbitrary regular-file truncation as
    // the invoking user — confirmed by the audit hunter, fixed here.
    let fd = unsafe {
        libc::open(
            cstr.as_ptr(),
            libc::O_WRONLY
                | libc::O_CREAT
                | libc::O_TRUNC
                | libc::O_NONBLOCK
                | libc::O_CLOEXEC
                | libc::O_NOFOLLOW,
            0o666,
        )
    };
    if fd < 0 {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::ELOOP) {
            return Err(format!(
                "output path is a symlink — refusing to follow it: {}",
                path.display()
            ));
        }
        return Err(format!("cannot open {}: {err}", path.display()));
    }
    // SAFETY: fd is a valid, freshly opened file descriptor we own.
    let file = unsafe { std::fs::File::from_raw_fd(fd) };
    let md = file
        .metadata()
        .map_err(|e| format!("cannot stat {}: {e}", path.display()))?;
    if !md.is_file() {
        return Err(format!("not a regular file: {}", path.display()));
    }
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags >= 0 {
        unsafe {
            libc::fcntl(fd, libc::F_SETFL, flags & !libc::O_NONBLOCK);
        }
    }
    Ok(file)
}

#[cfg(not(unix))]
fn open_output_file_inner(path: &Path) -> Result<std::fs::File, String> {
    // Refuse symlinks (same rule as the Unix O_NOFOLLOW branch).
    if let Ok(md) = std::fs::symlink_metadata(path) {
        if md.file_type().is_symlink() {
            return Err(format!(
                "output path is a symlink — refusing to follow it: {}",
                path.display()
            ));
        }
        if !md.is_file() {
            return Err(format!("not a regular file: {}", path.display()));
        }
    }
    std::fs::File::create(path).map_err(|e| format!("cannot open {}: {e}", path.display()))
}

/// True when both paths name the same file (same device+inode on Unix;
/// canonical-parent + file name elsewhere). Used to refuse writing an
/// output over its own input.
pub fn same_file(a: &Path, b: &Path) -> bool {
    same_file_inner(a, b)
}

#[cfg(unix)]
fn same_file_inner(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(ma), Ok(mb)) => ma.dev() == mb.dev() && ma.ino() == mb.ino(),
        _ => {
            // One of them does not exist yet: compare canonical parents.
            let (pa, pb) = (a.parent(), b.parent());
            match (pa, pb) {
                (Some(pa), Some(pb)) => {
                    let (ca, cb) = (std::fs::canonicalize(pa), std::fs::canonicalize(pb));
                    match (ca, cb) {
                        (Ok(ca), Ok(cb)) => {
                            ca == cb && a.file_name() == b.file_name() && a.file_name().is_some()
                        }
                        _ => false,
                    }
                }
                _ => false,
            }
        }
    }
}

#[cfg(not(unix))]
fn same_file_inner(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => {
            let (pa, pb) = (a.parent(), b.parent());
            match (pa, pb) {
                (Some(pa), Some(pb)) => {
                    let (ca, cb) = (std::fs::canonicalize(pa), std::fs::canonicalize(pb));
                    match (ca, cb) {
                        (Ok(ca), Ok(cb)) => {
                            ca == cb && a.file_name() == b.file_name() && a.file_name().is_some()
                        }
                        _ => false,
                    }
                }
                _ => false,
            }
        }
    }
}

/// Read a whole file as UTF-8 text, refusing files larger than `max_bytes`.
/// The size is checked from metadata first, then the read itself is
/// bounded with `Take` so a file that grows between the two checks still
/// cannot OOM the process.
pub fn read_file_capped(path: &Path, max_bytes: u64) -> Result<String, String> {
    let file = open_regular_file(path)?;
    let len = file
        .metadata()
        .map(|m| m.len())
        .map_err(|e| format!("cannot stat {}: {e}", path.display()))?;
    if len > max_bytes {
        return Err(format!(
            "file too large: {} ({} bytes, max {} bytes)",
            path.display(),
            len,
            max_bytes
        ));
    }
    let mut buf = Vec::with_capacity(len.min(max_bytes) as usize);
    let n = file
        .take(max_bytes + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if n as u64 > max_bytes {
        return Err(format!(
            "file too large: {} (over {} bytes)",
            path.display(),
            max_bytes
        ));
    }
    String::from_utf8(buf).map_err(|_| format!("file is not valid UTF-8: {}", path.display()))
}

/// Write bytes to `path` through the regular-file guard, refusing to
/// overwrite `input` when it names the same file.
pub fn write_output_file(path: &Path, input: Option<&Path>, bytes: &[u8]) -> Result<usize, String> {
    if let Some(inp) = input {
        if same_file(path, inp) {
            return Err(format!(
                "output path is the same file as the input — refusing to overwrite the input: {}",
                path.display()
            ));
        }
    }
    use std::io::Write;
    let mut f = open_output_file(path)?;
    f.write_all(bytes)
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(bytes.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn same_file_spots_aliases() {
        let dir = std::env::temp_dir().join("dxfplan-util-test");
        let _ = std::fs::create_dir_all(&dir);
        let a = dir.join("a.txt");
        let b = dir.join("b.txt");
        std::fs::write(&a, b"x").unwrap();
        std::fs::write(&b, b"x").unwrap();
        assert!(same_file(&a, &a));
        assert!(!same_file(&a, &b));
        assert!(same_file(&a, &dir.join("a.txt")));
        // Missing file in the same directory with the same name counts.
        assert!(same_file(
            &dir.join("missing.txt"),
            &dir.join("missing.txt")
        ));
        assert!(!same_file(&dir.join("missing.txt"), &dir.join("other.txt")));
    }

    #[test]
    fn capped_read_refuses_oversize() {
        let dir = std::env::temp_dir().join("dxfplan-util-test");
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("big.txt");
        let mut f = std::fs::File::create(&p).unwrap();
        f.write_all(&vec![b'x'; 100]).unwrap();
        drop(f);
        assert!(read_file_capped(&p, 99).is_err());
        assert_eq!(read_file_capped(&p, 100).unwrap().len(), 100);
    }

    #[test]
    fn write_refuses_input_alias() {
        let dir = std::env::temp_dir().join("dxfplan-util-test");
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("in.json");
        std::fs::write(&p, b"{}").unwrap();
        let err = write_output_file(&p, Some(&p), b"xx").expect_err("must refuse");
        assert!(err.contains("refusing to overwrite"), "{err}");
    }

    #[test]
    #[cfg(unix)]
    fn write_refuses_symlinked_output() {
        // Regression test (audit F-high): without O_NOFOLLOW the open
        // truncated the symlink's target before the fstat check ran.
        let dir = std::env::temp_dir().join("dxfplan-util-test");
        let _ = std::fs::create_dir_all(&dir);
        let victim = dir.join("victim.txt");
        std::fs::write(&victim, b"VICTIM-CONTENT-DO-NOT-DELETE").unwrap();
        let link = dir.join("outlink.dxf");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&victim, &link).unwrap();
        let err = write_output_file(&link, None, b"dxf").expect_err("must refuse symlink");
        assert!(err.contains("symlink"), "{err}");
        assert_eq!(
            std::fs::read(&victim).unwrap(),
            b"VICTIM-CONTENT-DO-NOT-DELETE",
            "victim must be untouched"
        );
    }
}
