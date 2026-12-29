//! What is installed, and the steps that change it.
use super::{folder, registry, settings, shortcut, target_of, text, wide, Handle};
use crate::{
    brand,
    catalog::{newer, App, Close},
    i18n::t,
    package,
};
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use windows::{
    core::{w, PCWSTR, PWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::{
            Diagnostics::ToolHelp::*,
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::{
            Shell::{
                FOLDERID_Desktop, FOLDERID_Downloads, FOLDERID_LocalAppData, FOLDERID_Programs,
                FOLDERID_RoamingAppData, ShellExecuteW,
            },
            WindowsAndMessaging::{FindWindowExW, PostMessageW, SW_SHOWNORMAL, WM_CLOSE},
        },
    },
};

pub const SELF_ID: &str = "atoll";
const SELF_EXE: &str = "Atoll.exe";

#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub version: String,
    pub folder: PathBuf,
}
/// `%LOCALAPPDATA%\Programs`, where apps for one user belong.
fn programs() -> Result<PathBuf, String> {
    let home = match settings::sandbox() {
        Some(folder) => folder,
        None => folder(&FOLDERID_LocalAppData)?,
    };
    Ok(home.join("Programs"))
}
fn key(app: &App) -> String {
    match &app.setup {
        Some(setup) => format!("{}\\{}", registry::UNINSTALL, setup.key),
        None => format!("{}\\Atoll.{}", registry::UNINSTALL, app.id),
    }
}
pub fn installed(app: &App) -> Option<Installed> {
    if brand::PREVIEW {
        return trial::installed(app);
    }
    let key = key(app);
    let folder = PathBuf::from(registry::read(&key, "InstallLocation")?);
    folder.join(&app.exe).is_file().then(|| Installed {
        version: registry::read(&key, "DisplayVersion").unwrap_or_default(),
        folder,
    })
}
/// Running copies of an executable: process and full path.
fn running(exe: &str) -> Vec<(u32, PathBuf)> {
    let mut found = Vec::new();
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return found;
        };
        let list = Handle(list);
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(list.0, &mut entry).is_ok();
        while more {
            if text(&entry.szExeFile).eq_ignore_ascii_case(exe) {
                let id = entry.th32ProcessID;
                found.push((id, path_of(id).unwrap_or_default()));
            }
            more = Process32NextW(list.0, &mut entry).is_ok();
        }
    }
    found
}
unsafe fn path_of(id: u32) -> Option<PathBuf> {
    let process = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?);
    let mut buffer = [0u16; 1024];
    let mut size = buffer.len() as u32;
    let name = PWSTR(buffer.as_mut_ptr());
    QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, name, &mut size).ok()?;
    Some(PathBuf::from(text(&buffer)))
}
/// Asks every running copy to quit and waits. Never ends a program by force.
/// Returns whether one was running.
fn close(app: &App) -> Result<bool, String> {
    let copies = running(&app.exe);
    if copies.is_empty() {
        return Ok(false);
    }
    match &app.close {
        Close::Window(class) => unsafe {
            let class = wide(class);
            let mut window = HWND::default();
            while let Ok(next) = FindWindowExW(
                HWND::default(),
                window,
                PCWSTR(class.as_ptr()),
                PCWSTR::null(),
            ) {
                let _ = PostMessageW(next, WM_CLOSE, WPARAM(0), LPARAM(0));
                window = next;
            }
        },
        Close::Argument(argument) => {
            if let Some((_, exe)) = copies.iter().find(|(_, path)| path.is_file()) {
                let _ = Command::new(exe).arg(argument).spawn();
            }
        }
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        if running(&app.exe).is_empty() {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!(
        "{} {}",
        app.name,
        t(
            "è ancora aperto. Chiudilo e riprova.",
            "is still open. Close it and try again."
        )
    ))
}
fn explain(error: package::Error) -> String {
    match error {
        package::Error::Archive(what) => format!(
            "{} ({what})",
            t("Il pacchetto non è valido.", "The package is not valid.")
        ),
        package::Error::Occupied => t(
            "Nella cartella dell'app c'è già una copia che Atoll non ha installato. Spostala e riprova.",
            "The app's folder already holds a copy that Atoll did not install. Move it and try again.",
        )
        .into(),
        package::Error::Io(error) => format!(
            "{} ({error})",
            t(
                "Non riesco a scrivere i file.",
                "The files could not be written."
            )
        ),
    }
}
/// Entry in Windows' list of installed apps.
fn register(
    key: &str,
    name: &str,
    version: &str,
    exe: &Path,
    id: &str,
    bytes: u64,
) -> Result<(), String> {
    let folder = exe.parent().unwrap_or(exe).display().to_string();
    let atoll = own_path()?;
    registry::write(key, "DisplayName", name)?;
    registry::write(key, "DisplayVersion", version)?;
    registry::write(key, "DisplayIcon", &exe.display().to_string())?;
    registry::write(key, "Publisher", brand::NAME)?;
    registry::write(key, "InstallLocation", &folder)?;
    registry::write(
        key,
        "UninstallString",
        &format!("\"{}\" --uninstall {id}", atoll.display()),
    )?;
    registry::write_number(key, "EstimatedSize", (bytes / 1024) as u32)?;
    registry::write_number(key, "NoModify", 1)?;
    registry::write_number(key, "NoRepair", 1)
}
fn link(name: &str) -> Result<PathBuf, String> {
    Ok(folder(&FOLDERID_Programs)?.join(format!("{name}.lnk")))
}
/// Installs or updates from a package that has already been verified.
pub fn install(app: &App, data: &[u8]) -> Result<(), String> {
    if brand::PREVIEW {
        return trial::install(app, data);
    }
    keep_self()?;
    let was_open = close(app)?;
    if app.setup.is_some() {
        run_setup(app, data)?;
    } else {
        // An update stays where the app already is.
        let folder = match installed(app) {
            Some(current) => current.folder,
            None => programs()?.join(&app.name),
        };
        package::install(data, &folder, &app.exe).map_err(explain)?;
        let exe = folder.join(&app.exe);
        let size = package::unzip(data).map_or(0, |f| f.iter().map(|f| f.data.len() as u64).sum());
        register(&key(app), &app.name, &app.version, &exe, &app.id, size)?;
        shortcut(&link(&app.name)?, &exe)?;
    }
    let now = installed(app).ok_or_else(|| {
        t(
            "L'installazione è finita, ma l'app non risulta installata.",
            "Setup finished, but the app does not appear to be installed.",
        )
        .to_string()
    })?;
    if was_open {
        launch(&now.folder.join(&app.exe));
    }
    Ok(())
}
fn run_setup(app: &App, data: &[u8]) -> Result<(), String> {
    let folder = settings::cache().ok_or("LOCALAPPDATA")?;
    let file = folder.join(format!("{}-setup.exe", app.id));
    settings::write(&file, data).map_err(|e| e.to_string())?;
    let status = Command::new(&file)
        .args([
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/CURRENTUSER",
        ])
        .status();
    let _ = std::fs::remove_file(&file);
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!(
            "{} ({})",
            t(
                "Il programma di installazione si è fermato.",
                "Setup stopped."
            ),
            status.code().unwrap_or(-1)
        )),
        Err(error) => Err(error.to_string()),
    }
}
/// Removes the app and its start-up entry. Its preferences stay, as with its own uninstaller.
pub fn uninstall(app: &App) -> Result<(), String> {
    if brand::PREVIEW {
        return trial::uninstall(app);
    }
    let Some(current) = installed(app) else {
        return Ok(());
    };
    close(app)?;
    if app.setup.is_some() {
        let command = registry::read(&key(app), "UninstallString").unwrap_or_default();
        let exe = PathBuf::from(command.trim_matches('"'));
        let status = Command::new(&exe)
            .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
            .status()
            .map_err(|e| e.to_string())?;
        // Inno Setup finishes in a copy of itself, a moment after this returns.
        let start = Instant::now();
        while installed(app).is_some() {
            if start.elapsed() > Duration::from_secs(20) {
                return Err(format!(
                    "{} ({})",
                    t("La disinstallazione si è fermata.", "Removal stopped."),
                    status.code().unwrap_or(-1)
                ));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    } else {
        package::uninstall(&current.folder).map_err(explain)?;
        registry::remove_key(&key(app))?;
        let _ = std::fs::remove_file(link(&app.name)?);
    }
    if let Some(run) = &app.run {
        let starts = registry::read(registry::RUN, run)
            .unwrap_or_default()
            .to_lowercase();
        let exe = current
            .folder
            .join(&app.exe)
            .display()
            .to_string()
            .to_lowercase();
        if starts.contains(&exe) {
            registry::remove_value(registry::RUN, run)?;
        }
    }
    Ok(())
}
pub fn launch(path: &Path) -> bool {
    let (file, folder) = (wide(path), wide(path.parent().unwrap_or(path)));
    let (file, folder) = (PCWSTR(file.as_ptr()), PCWSTR(folder.as_ptr()));
    let result = unsafe {
        ShellExecuteW(
            HWND::default(),
            w!("open"),
            file,
            PCWSTR::null(),
            folder,
            SW_SHOWNORMAL,
        )
    };
    result.0 as isize > 32
}
/// Opens the folder with the file selected.
pub fn reveal(path: &Path) {
    use std::os::windows::process::CommandExt;
    // Explorer reads its command line in its own way: the quotes go around the path only.
    let _ = Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn();
}

/// What a preview does instead: real downloads and real files, all inside its own folder.
mod trial {
    use super::*;
    const VERSION: &str = ".atoll-version";
    const PORTABLE: &str = "portable.txt";

    pub fn refusal() -> String {
        t(
            "Non disponibile in questa prova.",
            "Not available in this preview.",
        )
        .into()
    }
    fn home(app: &App) -> Result<PathBuf, String> {
        Ok(programs()?.join(&app.name))
    }
    /// The real copy of the app may be open: only the one in the preview's folder matters.
    fn free(app: &App, folder: &Path) -> Result<(), String> {
        if !running(&app.exe).iter().any(|(_, p)| p.starts_with(folder)) {
            return Ok(());
        }
        let text = t(
            "è ancora aperto. Chiudilo e riprova.",
            "is still open. Close it and try again.",
        );
        Err(format!("{} {text}", app.name))
    }
    pub fn installed(app: &App) -> Option<Installed> {
        let folder = home(app).ok()?;
        let version = std::fs::read_to_string(folder.join(VERSION)).ok()?;
        folder
            .join(&app.exe)
            .is_file()
            .then_some(Installed { version, folder })
    }
    pub fn install(app: &App, data: &[u8]) -> Result<(), String> {
        let folder = home(app)?;
        free(app, &folder)?;
        package::install(data, &folder, &app.exe).map_err(explain)?;
        let own = |file: &package::Entry| file.path.ends_with(PORTABLE);
        let mut files = vec![(VERSION, app.version.as_str())];
        if package::unzip(data).is_ok_and(|files| files.iter().any(own)) {
            files.push((PORTABLE, ""));
        }
        let mut write = files
            .into_iter()
            .map(|(name, text)| std::fs::write(folder.join(name), text));
        write
            .try_for_each(|r| r)
            .map_err(|e| explain(package::Error::Io(e)))
    }
    pub fn uninstall(app: &App) -> Result<(), String> {
        let folder = home(app)?;
        free(app, &folder)?;
        std::fs::remove_dir_all(folder).map_err(|e| e.to_string())
    }
    /// An app without a portable mode would open on the user's real settings.
    pub fn opens(folder: &Path) -> bool {
        folder.join(PORTABLE).is_file()
    }
}
/// Whether an app can be opened without consequences outside a preview.
pub fn may_open(folder: &Path) -> bool {
    !brand::PREVIEW || trial::opens(folder)
}

// --- Atoll itself ---

fn own_key() -> String {
    format!("{}\\Atoll", registry::UNINSTALL)
}
/// Where Atoll lives once installed.
pub fn own_path() -> Result<PathBuf, String> {
    Ok(programs()?.join(brand::NAME).join(SELF_EXE))
}
pub fn own_version() -> Option<String> {
    if brand::PREVIEW {
        return None;
    }
    own_path()
        .ok()?
        .is_file()
        .then(|| registry::read(&own_key(), "DisplayVersion"))?
}
fn is_own(path: &Path, own: &Path) -> bool {
    let full = |p: &Path| p.canonicalize().ok();
    full(path).is_some() && full(path) == full(own)
}
/// Atoll stays on the PC once it installs something: it is what updates and removes it later.
pub fn keep_self() -> Result<(), String> {
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let own = own_path()?;
    if is_own(&current, &own) || own_version().is_some_and(|v| !newer(brand::VERSION, &v)) {
        return Ok(());
    }
    let data = std::fs::read(current).map_err(|e| e.to_string())?;
    place_self(&data, brand::VERSION).map(|_| ())
}
/// Puts an `Atoll.exe` in its folder. A copy in use is moved aside: Windows allows that.
pub fn place_self(data: &[u8], version: &str) -> Result<PathBuf, String> {
    let own = own_path()?;
    let put = || -> std::io::Result<()> {
        std::fs::create_dir_all(own.parent().unwrap_or(&own))?;
        let (fresh, past) = (own.with_extension("new"), own.with_extension("old"));
        std::fs::write(&fresh, data)?;
        let _ = std::fs::remove_file(&past);
        if own.exists() {
            std::fs::rename(&own, &past)?;
        }
        std::fs::rename(&fresh, &own).inspect_err(|_| {
            let _ = std::fs::rename(&past, &own);
        })
    };
    put().map_err(|e| explain(package::Error::Io(e)))?;
    register(
        &own_key(),
        brand::NAME,
        version,
        &own,
        SELF_ID,
        data.len() as u64,
    )?;
    shortcut(&link(brand::NAME)?, &own)?;
    Ok(own)
}
/// A downloaded `Atoll.exe` opens the installed copy, bringing it up to date first if needed.
/// Otherwise the old download would go on asking for an update that has already been made.
pub fn hand_over(arguments: &[String]) -> bool {
    if brand::PREVIEW {
        return false;
    }
    let (Ok(current), Ok(own), Some(version)) =
        (std::env::current_exe(), own_path(), own_version())
    else {
        return false;
    };
    if is_own(&current, &own) {
        return false;
    }
    let mut command = Command::new(own);
    command.args(arguments);
    if newer(brand::VERSION, &version) {
        crate::ui::exit();
        if keep_self().is_err() {
            return false;
        }
        command.arg("--updated");
    }
    command.spawn().is_ok()
}
/// After an update, replaces the older `Atoll.exe` it was asked from: versions before 0.2.1 do not
/// hand over by themselves. That copy has already closed and left no trace of its place, so this
/// looks where Atoll was started, in Downloads, on the desktop, and behind Atoll's own shortcuts.
pub fn renew_downloads() {
    if brand::PREVIEW {
        return;
    }
    let Some(data) = std::env::current_exe()
        .ok()
        .and_then(|p| std::fs::read(p).ok())
    else {
        return;
    };
    let known = |id| folder(id).ok();
    let desktop = known(&FOLDERID_Desktop);
    let folders = [
        std::env::current_dir().ok(),
        known(&FOLDERID_Downloads),
        desktop.clone(),
    ];
    let pinned = known(&FOLDERID_RoamingAppData)
        .map(|roaming| roaming.join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned"));
    let links = [
        desktop,
        known(&FOLDERID_Programs),
        pinned.as_ref().map(|p| p.join("StartMenu")),
        pinned.map(|p| p.join("TaskBar")),
    ];
    let mut files = named(&folders, ".exe");
    files.extend(named(&links, ".lnk").iter().filter_map(|l| target_of(l)));
    for path in files {
        let small = path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() < 16 << 20);
        if small && std::fs::read(&path).is_ok_and(|old| older_atoll(&old)) {
            // The copy that asked may still be closing.
            for _ in 0..40 {
                if settings::write(&path, &data).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            let _ = std::fs::remove_file(path.with_extension("tmp"));
        }
    }
}
/// Files called `Atoll…` with this ending, directly in these folders.
fn named(folders: &[Option<PathBuf>], ending: &str) -> Vec<PathBuf> {
    folders
        .iter()
        .flatten()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flatten()
        .flatten()
        .filter(|file| {
            let name = file.file_name().to_string_lossy().to_lowercase();
            name.starts_with("atoll") && name.ends_with(ending)
        })
        .map(|file| file.path())
        .collect()
}
fn older_atoll(exe: &[u8]) -> bool {
    let address = brand::CATALOG_URL.as_bytes();
    exe.windows(address.len()).any(|w| w == address)
        && package::exe_version(exe).is_some_and(|v| newer(brand::VERSION, &v))
}
/// After an update the previous copy is still there, because it was running.
pub fn sweep() {
    if let Ok(own) = own_path() {
        let _ = std::fs::remove_file(own.with_extension("old"));
    }
}
pub fn starts_with_windows() -> bool {
    !brand::PREVIEW && registry::read(registry::RUN, brand::NAME).is_some()
}
pub fn start_with_windows(on: bool) -> Result<(), String> {
    if brand::PREVIEW {
        return Err(trial::refusal());
    }
    if !on {
        return registry::remove_value(registry::RUN, brand::NAME);
    }
    keep_self()?;
    let command = format!("\"{}\" --check", own_path()?.display());
    registry::write(registry::RUN, brand::NAME, &command)
}
/// Removes Atoll. A copy in the temporary folder deletes the executable once this process ends.
pub fn remove_self() -> Result<(), String> {
    if brand::PREVIEW {
        return Err(trial::refusal());
    }
    let copy = std::env::temp_dir().join("Atoll-remove.exe");
    std::fs::copy(std::env::current_exe().map_err(|e| e.to_string())?, &copy)
        .map_err(|e| e.to_string())?;
    registry::remove_value(registry::RUN, brand::NAME)?;
    registry::remove_key(&own_key())?;
    let _ = std::fs::remove_file(link(brand::NAME)?);
    if let Some(cache) = settings::cache() {
        let _ = std::fs::remove_dir_all(cache);
    }
    Command::new(copy)
        .args(["--finish-removal", &std::process::id().to_string()])
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
/// Runs in the temporary copy. Deletes only Atoll's own files, from Atoll's own folder.
pub fn finish_removal(process: u32) {
    let Ok(own) = own_path() else { return };
    let files = [own.with_extension("old"), own.clone()];
    let start = Instant::now();
    // Windows lets go of an executable a moment after its process ends.
    while start.elapsed() < Duration::from_secs(15) {
        if !running(SELF_EXE).iter().any(|(id, _)| *id == process) {
            for file in &files {
                let _ = std::fs::remove_file(file);
            }
            if !files.iter().any(|file| file.exists()) {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    if let Some(folder) = own.parent() {
        let _ = std::fs::remove_dir(folder);
    }
}
