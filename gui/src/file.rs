//! Loading, atomic saving and crash recovery.
use crate::text::Syntax;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Enough to notice that someone else changed the file.
pub type Stamp = Option<(SystemTime, u64)>;

pub struct Loaded {
    pub text: String,
    pub crlf: bool,
    pub stamp: Stamp,
}

const LIMIT: u64 = 32 << 20;

fn err(m: &str) -> io::Error {
    io::Error::other(m)
}

pub fn stamp(path: &Path) -> Stamp {
    let m = fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Markdown by its suffix, a script otherwise.
pub fn syntax(path: &Path) -> Syntax {
    let md = |e: &std::ffi::OsStr| ["md", "markdown", "mdown"].iter().any(|m| e.eq_ignore_ascii_case(m));
    if path.extension().is_some_and(md) { Syntax::Markdown } else { Syntax::Fountain }
}

/// A missing file loads as empty, with no stamp.
pub fn load(path: &Path) -> io::Result<Loaded> {
    let meta = match fs::metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Loaded { text: String::new(), crlf: false, stamp: None })
        }
        m => m?,
    };
    if !meta.is_file() {
        return Err(err("not a regular file"));
    }
    if meta.len() > LIMIT {
        return Err(err("file is too large"));
    }
    let stamp = stamp(path);
    let mut bytes = vec![];
    fs::File::open(path)?.take(LIMIT).read_to_end(&mut bytes)?;
    let text = String::from_utf8(bytes).map_err(|_| err("not a UTF-8 text file"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let crlf = text.contains("\r\n");
    Ok(Loaded { text: text.replace("\r\n", "\n"), crlf, stamp })
}

/// Save a script or note.
pub fn save(path: &Path, text: &str, crlf: bool) -> io::Result<Stamp> {
    let mut text = text.to_string();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    if crlf {
        text = text.replace('\n', "\r\n");
    }
    put(path, text.as_bytes(), Some(&text))
}

/// Write to a new file beside the target, then rename over it.
pub fn replace(path: &Path, bytes: &[u8]) -> io::Result<Stamp> {
    put(path, bytes, None)
}

fn put(path: &Path, bytes: &[u8], text: Option<&str>) -> io::Result<Stamp> {
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()); // keep symlinks
    let old = fs::metadata(&path).ok();
    if old.as_ref().is_some_and(|m| m.permissions().readonly()) {
        return Err(err("file is read-only"));
    }
    let name = path.file_name().ok_or_else(|| err("no file name"))?.to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    // create_new never follows or overwrites something already there
    match OpenOptions::new().write(true).create_new(true).open(&tmp) {
        Ok(mut f) => {
            let done = (|| {
                if let Some(m) = old {
                    f.set_permissions(m.permissions())?;
                }
                f.write_all(bytes)?;
                f.sync_all()?;
                fs::rename(&tmp, &path)
            })();
            if done.is_err() {
                let _ = fs::remove_file(&tmp);
            }
            done?;
        }
        // May write the file but not beside it, as in the Mac's sandbox. If
        // this is cut short, the next start finds the text in the backup.
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            let backup = recovery(Some(&path)).zip(text).filter(|(r, t)| write_recovery(r, t).is_ok());
            write_over(&path, bytes)?;
            if let Some((r, _)) = backup {
                let _ = fs::remove_file(r);
            }
        }
        Err(e) => return Err(e),
    }
    Ok(stamp(&path))
}

fn write_over(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut f = fs::File::create(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// Where unsaved work for `path` is kept.
pub fn recovery(path: Option<&Path>) -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let dir = if cfg!(target_os = "macos") {
        home.join("Library/Application Support/guion")
    } else {
        std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".local/state"))
            .join("guion")
    };
    let id = path.map_or(0, |p| {
        let p = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        // FNV-1a: stable between versions, unlike the standard hasher
        p.as_os_str().as_encoded_bytes().iter().fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ b as u64).wrapping_mul(0x100000001b3)
        })
    });
    Some(dir.join(format!("{id:016x}.fountain")))
}

/// Private to the user: scripts are nobody else's business.
pub fn write_recovery(to: &Path, text: &str) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let dir = to.parent().ok_or_else(|| err("no folder"))?;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let tmp = to.with_extension(format!("{}.tmp", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let mut f = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    f.write_all(text.as_bytes())?;
    fs::rename(&tmp, to)
}

/// Turn what the user typed into a path: ~, relative to `base`, default suffix.
pub fn resolve(typed: &str, base: &Path) -> PathBuf {
    let typed = typed.trim();
    let mut p = match (typed.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => base.join(typed),
    };
    if p.extension().is_none() && p.file_name().is_some() && !p.exists() {
        p.as_mut_os_string().push(".fountain");
    }
    p
}

/// Complete the last part of a typed path as far as it is unambiguous.
pub fn complete(typed: &str, base: &Path) -> Option<String> {
    let cut = typed.rfind('/').map_or(0, |i| i + 1);
    let (dir, part) = typed.split_at(cut);
    let from = match (dir.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => base.join(dir),
    };
    let mut names: Vec<String> = fs::read_dir(from)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let mut n = e.file_name().into_string().ok()?;
            if e.path().is_dir() {
                n.push('/');
            }
            // exports sit next to their scripts, and cannot be opened
            (!n.ends_with(".pdf") && n.starts_with(part) && (part.starts_with('.') || !n.starts_with('.'))).then_some(n)
        })
        .collect();
    names.sort();
    let first = names.first()?;
    let last = names.last()?;
    let common: String =
        first.chars().zip(last.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a).collect();
    (common.len() > part.len()).then(|| format!("{dir}{common}"))
}
