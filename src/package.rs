//! Unpacks a portable ZIP into a folder, and takes it out again.
//!
//! Atoll keeps the list of files it wrote. Updating and removing touch only those, so anything
//! the user or the app added to the folder stays.
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

/// List of the installed files, one relative path per line.
const LIST: &str = ".atoll-files";
const FRESH: &str = ".atoll-new";
const PAST: &str = ".atoll-old";
/// Marker that makes an app keep its settings beside itself: wrong for an installed copy.
const PORTABLE: &str = "portable.txt";
const MAX_UNPACKED: usize = 1024 * 1024 * 1024;

#[derive(Debug)]
pub enum Error {
    /// The archive is damaged or not what the catalogue promised.
    Archive(&'static str),
    /// The folder holds a copy of the app that Atoll did not put there.
    Occupied,
    Io(io::Error),
}
impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
pub struct Entry {
    pub path: String,
    pub data: Vec<u8>,
}

fn number(data: &[u8], at: usize, bytes: usize) -> Result<usize, Error> {
    let part = data
        .get(at..at + bytes)
        .ok_or(Error::Archive("truncated"))?;
    Ok(part.iter().rev().fold(0, |n, b| n << 8 | *b as usize))
}
/// The version written in the resources of a Windows executable, as `1.2.3.0`.
pub fn exe_version(exe: &[u8]) -> Option<String> {
    // VS_FIXEDFILEINFO: signature, structure version, then the file version in two halves.
    let at = exe
        .windows(8)
        .position(|w| w == b"\xBD\x04\xEF\xFE\0\0\x01\0")?
        + 8;
    let part = |n: usize| number(exe, at + n, 2).ok();
    Some(format!(
        "{}.{}.{}.{}",
        part(2)?,
        part(0)?,
        part(6)?,
        part(4)?
    ))
}
/// Relative path with `/`, or nothing if it could leave the folder.
fn safe(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let ok = |part: &str| {
        !part.is_empty()
            && !part.ends_with(['.', ' '])
            && !part
                .chars()
                .any(|c| c.is_control() || ":*?\"<>|".contains(c))
    };
    path.split('/').all(ok).then_some(path)
}
/// Reads every file of a ZIP. The package's hash has already been checked.
pub fn unzip(zip: &[u8]) -> Result<Vec<Entry>, Error> {
    let end = zip
        .windows(4)
        .rposition(|w| w == b"PK\x05\x06")
        .ok_or(Error::Archive("not a ZIP"))?;
    let count = number(zip, end + 10, 2)?;
    let mut at = number(zip, end + 16, 4)?;
    let mut entries = Vec::new();
    let mut total = 0;
    for _ in 0..count {
        if number(zip, at, 4)? != 0x0201_4b50 {
            return Err(Error::Archive("directory"));
        }
        let method = number(zip, at + 10, 2)?;
        let packed = number(zip, at + 20, 4)?;
        let size = number(zip, at + 24, 4)?;
        let name_length = number(zip, at + 28, 2)?;
        let extra = number(zip, at + 30, 2)? + number(zip, at + 32, 2)?;
        let local = number(zip, at + 42, 4)?;
        let name = zip
            .get(at + 46..at + 46 + name_length)
            .and_then(|name| std::str::from_utf8(name).ok())
            .ok_or(Error::Archive("name"))?;
        at += 46 + name_length + extra;
        if name.ends_with(['/', '\\']) {
            continue;
        }
        total += size;
        if total > MAX_UNPACKED {
            return Err(Error::Archive("too large"));
        }
        let start = local + 30 + number(zip, local + 26, 2)? + number(zip, local + 28, 2)?;
        let body = zip
            .get(start..start + packed)
            .ok_or(Error::Archive("truncated"))?;
        let data = match method {
            0 => body.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(body, size)
                .map_err(|_| Error::Archive("compression"))?,
            _ => return Err(Error::Archive("method")),
        };
        if data.len() != size {
            return Err(Error::Archive("size"));
        }
        let path = safe(name).ok_or(Error::Archive("path"))?;
        entries.push(Entry { path, data });
    }
    Ok(entries)
}
/// The files of the app itself: whatever sits beside its executable, without the ZIP's own folder.
fn contents(zip: &[u8], exe: &str) -> Result<Vec<Entry>, Error> {
    let entries = unzip(zip)?;
    let prefix = entries
        .iter()
        .filter_map(|e| {
            let (folder, name) = e.path.rsplit_once('/').unwrap_or(("", &e.path));
            name.eq_ignore_ascii_case(exe).then_some(folder)
        })
        .min_by_key(|folder| folder.len())
        .ok_or(Error::Archive("no executable"))?;
    let prefix = if prefix.is_empty() {
        String::new()
    } else {
        format!("{prefix}/")
    };
    Ok(entries
        .into_iter()
        .filter_map(|e| {
            let path = e.path.strip_prefix(&prefix)?.to_string();
            (!path.eq_ignore_ascii_case(PORTABLE)).then_some(Entry { path, data: e.data })
        })
        .collect())
}
fn listed(folder: &Path) -> Option<BTreeSet<String>> {
    let text = fs::read_to_string(folder.join(LIST)).ok()?;
    Some(text.lines().filter_map(safe).collect())
}
fn clear(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}
fn shift(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(from, to)
}
/// Installs or updates. If any step fails, the folder goes back to what it was.
pub fn install(zip: &[u8], folder: &Path, exe: &str) -> Result<(), Error> {
    let files = contents(zip, exe)?;
    let before = listed(folder);
    // Files left there by the user are fine, as long as none has the name of one of ours.
    if before.is_none() && files.iter().any(|f| folder.join(&f.path).exists()) {
        return Err(Error::Occupied);
    }
    let existed = folder.exists();
    let (fresh, past) = (folder.join(FRESH), folder.join(PAST));
    clear(&fresh)?;
    clear(&past)?;
    let mut moves: Vec<(PathBuf, PathBuf)> = Vec::new();
    let result = replace(&files, before.unwrap_or_default(), folder, &mut moves);
    if result.is_err() {
        for (from, to) in moves.iter().rev() {
            let _ = fs::rename(to, from);
        }
    }
    // A leftover here is harmless and goes away with the next update.
    let _ = clear(&fresh);
    if result.is_ok() || moves.iter().all(|(from, _)| from.exists()) {
        let _ = clear(&past);
    }
    if result.is_err() && !existed {
        let _ = fs::remove_dir(folder);
    }
    result
}
fn replace(
    files: &[Entry],
    before: BTreeSet<String>,
    folder: &Path,
    moves: &mut Vec<(PathBuf, PathBuf)>,
) -> Result<(), Error> {
    let (fresh, past) = (folder.join(FRESH), folder.join(PAST));
    for file in files {
        let path = fresh.join(&file.path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, &file.data)?;
    }
    let list: BTreeSet<String> = files.iter().map(|f| f.path.clone()).collect();
    fs::write(
        fresh.join(LIST),
        list.iter().map(|p| format!("{p}\n")).collect::<String>(),
    )?;
    let mut change = |from: PathBuf, to: PathBuf| -> io::Result<()> {
        shift(&from, &to)?;
        moves.push((from, to));
        Ok(())
    };
    for path in before.iter().chain(&list).map(String::as_str).chain([LIST]) {
        let current = folder.join(path);
        if current.exists() {
            change(current, past.join(path))?;
        }
    }
    for path in list.iter().map(String::as_str).chain([LIST]) {
        change(fresh.join(path), folder.join(path))?;
    }
    prune(folder, &before);
    Ok(())
}
/// Removes folders left empty by files that are gone.
fn prune(folder: &Path, files: &BTreeSet<String>) {
    let mut parents: BTreeSet<&Path> = BTreeSet::new();
    for file in files {
        let ancestors = Path::new(file).ancestors().skip(1);
        parents.extend(ancestors.filter(|p| !p.as_os_str().is_empty()));
    }
    // Deepest first; a folder that still holds something refuses to go.
    for parent in parents.iter().rev() {
        let _ = fs::remove_dir(folder.join(parent));
    }
}
/// Removes the files Atoll installed. Returns whether other files made the folder stay.
pub fn uninstall(folder: &Path) -> Result<bool, Error> {
    let files = listed(folder).ok_or(Error::Occupied)?;
    for file in &files {
        match fs::remove_file(folder.join(file)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
    }
    prune(folder, &files);
    let _ = clear(&folder.join(FRESH));
    let _ = clear(&folder.join(PAST));
    fs::remove_file(folder.join(LIST))?;
    Ok(fs::remove_dir(folder).is_err())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_executable_tells_its_version() {
        let mut exe = b"MZ....\xBD\x04\xEF\xFE\0\0\x01\0".to_vec();
        assert_eq!(exe_version(&exe), None);
        exe.extend([2, 0, 0, 0, 5, 0, 1, 0]);
        assert_eq!(exe_version(&exe).as_deref(), Some("0.2.1.5"));
        assert_eq!(exe_version(b"MZ"), None);
    }
    /// Minimal ZIP writer, with both storage methods.
    fn zip(files: &[(&str, &str)]) -> Vec<u8> {
        let (mut out, mut directory) = (Vec::new(), Vec::new());
        for (i, (name, text)) in files.iter().enumerate() {
            let deflate = i % 2 == 0;
            let data = if deflate {
                miniz_oxide::deflate::compress_to_vec(text.as_bytes(), 6)
            } else {
                text.as_bytes().to_vec()
            };
            let offset = out.len() as u32;
            let mut common = vec![
                20,
                0,
                0,
                0,
                if deflate { 8 } else { 0 },
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ];
            common.extend((data.len() as u32).to_le_bytes());
            common.extend((text.len() as u32).to_le_bytes());
            common.extend((name.len() as u16).to_le_bytes());
            common.extend([0, 0]);
            out.extend(b"PK\x03\x04");
            out.extend(&common);
            out.extend(name.as_bytes());
            out.extend(&data);
            directory.extend(b"PK\x01\x02\x14\x00");
            directory.extend(&common);
            directory.extend([0; 10]);
            directory.extend(offset.to_le_bytes());
            directory.extend(name.as_bytes());
        }
        let start = out.len() as u32;
        let size = directory.len() as u32;
        out.extend(&directory);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend(size.to_le_bytes());
        out.extend(start.to_le_bytes());
        out.extend([0, 0]);
        out
    }
    struct Temp(PathBuf);
    impl Temp {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("atoll-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn tree(folder: &Path) -> Vec<String> {
        fn walk(folder: &Path, root: &Path, out: &mut Vec<String>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, root, out);
                } else {
                    out.push(
                        path.strip_prefix(root)
                            .unwrap()
                            .to_str()
                            .unwrap()
                            .replace('\\', "/"),
                    );
                }
            }
        }
        let mut out = Vec::new();
        walk(folder, folder, &mut out);
        out.sort();
        out
    }
    #[test]
    fn update_and_removal_keep_what_they_did_not_install() {
        let temp = Temp::new("cycle");
        let folder = temp.0.join("App");
        let first = zip(&[
            ("App/", ""),
            ("App/App.exe", "one"),
            ("App/portable.txt", "x"),
            ("App/licenses/a/LICENSE", "a"),
        ]);
        install(&first, &folder, "app.EXE").unwrap();
        assert_eq!(tree(&folder), [LIST, "App.exe", "licenses/a/LICENSE"]);
        fs::write(folder.join("notes.txt"), "mine").unwrap();
        let second = zip(&[("App.exe", "two"), ("licenses/b/LICENSE", "b")]);
        install(&second, &folder, "App.exe").unwrap();
        assert_eq!(
            tree(&folder),
            [LIST, "App.exe", "licenses/b/LICENSE", "notes.txt"]
        );
        assert!(!folder.join("licenses/a").exists());
        assert_eq!(fs::read_to_string(folder.join("App.exe")).unwrap(), "two");
        assert!(uninstall(&folder).unwrap());
        assert_eq!(tree(&folder), ["notes.txt"]);
        // What stayed behind does not prevent a new installation.
        install(&first, &folder, "App.exe").unwrap();
        assert!(folder.join("notes.txt").exists() && folder.join("App.exe").exists());
    }
    #[test]
    fn a_failed_update_puts_everything_back() {
        let temp = Temp::new("rollback");
        let folder = temp.0.join("App");
        install(
            &zip(&[("App.exe", "one"), ("z", "old")]),
            &folder,
            "App.exe",
        )
        .unwrap();
        // The new version needs a folder where the user has a file, so it fails half way.
        fs::write(folder.join("data"), "mine").unwrap();
        let next = zip(&[("App.exe", "two"), ("data/inner", "x")]);
        assert!(matches!(
            install(&next, &folder, "App.exe"),
            Err(Error::Io(_))
        ));
        assert_eq!(tree(&folder), [LIST, "App.exe", "data", "z"]);
        assert_eq!(fs::read_to_string(folder.join("App.exe")).unwrap(), "one");
        assert_eq!(fs::read_to_string(folder.join("data")).unwrap(), "mine");
        assert!(!uninstall(&folder).unwrap() || folder.join("data").exists());
    }
    #[test]
    fn foreign_folders_and_bad_archives_are_left_alone() {
        let temp = Temp::new("foreign");
        let folder = temp.0.join("App");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("App.exe"), "portable copy").unwrap();
        let good = zip(&[("App.exe", "one")]);
        assert!(matches!(
            install(&good, &folder, "App.exe"),
            Err(Error::Occupied)
        ));
        assert!(matches!(uninstall(&folder), Err(Error::Occupied)));
        assert_eq!(tree(&folder), ["App.exe"]);
        for path in [
            "../App.exe",
            "/App.exe",
            "C:/App.exe",
            "a/../../App.exe",
            "..\\App.exe",
        ] {
            let bad = zip(&[(path, "x"), ("App.exe", "x")]);
            assert!(
                matches!(
                    install(&bad, &temp.0.join("Other"), "App.exe"),
                    Err(Error::Archive(_))
                ),
                "{path}"
            );
        }
        assert!(matches!(
            install(&good[..20], &temp.0.join("Other"), "App.exe"),
            Err(Error::Archive(_))
        ));
        assert!(matches!(
            install(&good, &temp.0.join("Other"), "Else.exe"),
            Err(Error::Archive(_))
        ));
        assert!(!temp.0.join("Other").exists());
    }
}
