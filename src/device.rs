//! Source device capture and virtual device creation.

use std::io;
use std::path::{Path, PathBuf};

use evdev::uinput::VirtualDevice;
use evdev::raw_stream::RawDevice;

/// True if the last component of `path` contains a glob wildcard.
pub fn is_pattern(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.to_string_lossy().contains(['*', '?']))
}

/// Match `name` against a glob made of literal chars, `*` and `?`.
fn glob_match(pat: &[char], name: &[char]) -> bool {
    match pat.split_first() {
        None => name.is_empty(),
        Some((&'*', rest)) => (0..=name.len()).any(|i| glob_match(rest, &name[i..])),
        Some((&'?', rest)) => !name.is_empty() && glob_match(rest, &name[1..]),
        Some((&c, rest)) => name.first() == Some(&c) && glob_match(rest, &name[1..]),
    }
}

/// Resolve the configured device path. A wildcard (`*`, `?`) is allowed in
/// the file name only; with several matches the first (sorted) one is used.
/// Without wildcards the path is returned unchanged.
pub fn resolve(path: &Path) -> io::Result<PathBuf> {
    if !is_pattern(path) {
        return Ok(path.to_path_buf());
    }
    let pat: Vec<char> = path.file_name().unwrap().to_string_lossy().chars().collect();
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .filter(|e| {
            let n: Vec<char> = e.file_name().to_string_lossy().chars().collect();
            glob_match(&pat, &n)
        })
        .map(|e| e.path())
        .collect();
    found.sort();
    match found.len() {
        0 => Err(io::Error::new(io::ErrorKind::NotFound, "no device matches the pattern")),
        1 => Ok(found.remove(0)),
        n => {
            log::warn!("{n} devices match {}; using {}", path.display(), found[0].display());
            Ok(found.remove(0))
        }
    }
}

/// Open the physical device and grab it exclusively.
pub fn open_source(path: &Path) -> io::Result<RawDevice> {
    let mut dev = RawDevice::open(path)?;
    dev.grab()?;
    Ok(dev)
}

/// Create a virtual mouse that mirrors the buttons and relative axes of `src`.
pub fn build_virtual(src: &RawDevice, name: &str) -> io::Result<VirtualDevice> {
    let mut b = VirtualDevice::builder()?.name(name).input_id(src.input_id());
    if let Some(keys) = src.supported_keys() {
        b = b.with_keys(keys)?;
    }
    if let Some(rel) = src.supported_relative_axes() {
        b = b.with_relative_axes(rel)?;
    }
    b.build()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(p: &str, n: &str) -> bool {
        glob_match(&p.chars().collect::<Vec<_>>(), &n.chars().collect::<Vec<_>>())
    }

    #[test]
    fn glob() {
        let p = "usb-ROG_E0B1*-if01-event-mouse";
        assert!(m(p, "usb-ROG_E0B1-if01-event-mouse"));
        assert!(m(p, "usb-ROG_E0B1_5-if01-event-mouse"));
        assert!(!m(p, "usb-ROG_E0B1_5-if02-event-kbd"));
        assert!(!m(p, "usb-ROG_E0B1_5-if01-event-mouse-extra"));
        assert!(m("a?c", "abc") && !m("a?c", "ac"));
        assert!(m("*", "") && m("**x", "x"));
    }

    #[test]
    fn plain_path_untouched() {
        let p = Path::new("/dev/input/by-id/foo-event-mouse");
        assert!(!is_pattern(p));
        assert_eq!(resolve(p).unwrap(), p);
    }

    #[test]
    fn resolves_in_directory() {
        let d = std::env::temp_dir().join(format!("ljm-glob-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("dev_5-event-mouse"), "").unwrap();
        std::fs::write(d.join("dev_5-event-kbd"), "").unwrap();
        let got = resolve(&d.join("dev*-event-mouse")).unwrap();
        assert_eq!(got, d.join("dev_5-event-mouse"));
        assert!(resolve(&d.join("nope*")).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
