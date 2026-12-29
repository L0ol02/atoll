//! One worker thread does the slow work, one job at a time, and reports back.
use super::{apps, net, settings};
use crate::{
    brand,
    catalog::{resolve, App, Catalog, Release},
    i18n::t,
    news::News,
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver, Sender},
        Arc, Mutex,
    },
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

const MAX_CATALOG: u64 = 1024 * 1024;
const MAX_ICON: u64 = 512 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    /// Read the catalogue again.
    Refresh,
    /// Fetch the pictures of the news.
    News(News),
    Install(App),
    /// Save the portable ZIP in a folder.
    Zip(App, PathBuf),
    Remove(App),
    UpdateSelf(Release),
}
impl Job {
    /// The app the job is about; `atoll` for Atoll itself, nothing for the catalogue.
    pub fn id(&self) -> Option<&str> {
        match self {
            Job::Refresh | Job::News(_) => None,
            Job::Install(app) | Job::Zip(app, _) | Job::Remove(app) => Some(&app.id),
            Job::UpdateSelf(_) => Some(apps::SELF_ID),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    Queued,
    Downloading(f32),
    Installing,
    Removing,
}
#[derive(Debug)]
pub enum Event {
    Catalog(Result<Catalog, String>),
    Icon(String, Vec<u8>),
    /// Ready to be shown, with the pictures that could be read, by app.
    News(News, Vec<(String, Vec<u8>)>),
    Stage(String, Stage),
    /// The job, and the file it produced if any.
    Done(Job, Option<PathBuf>),
    Failed(Job, String),
    Cancelled(Job),
}
#[derive(Clone)]
struct Shared {
    /// Address or path of the catalogue; packages may be relative to it.
    base: String,
    cancelled: Arc<Mutex<HashSet<String>>>,
    cancel: Arc<AtomicBool>,
    current: Arc<Mutex<Option<String>>>,
}
pub struct Worker {
    jobs: Sender<Job>,
    pub events: Receiver<Event>,
    shared: Shared,
}
impl Worker {
    /// `wake` runs on the worker thread after each event.
    pub fn start(base: String, wake: impl Fn() + Send + 'static) -> Self {
        let (jobs, queue) = channel::<Job>();
        let (report, events) = channel();
        let shared = Shared {
            base,
            cancelled: Arc::default(),
            cancel: Arc::default(),
            current: Arc::default(),
        };
        let mine = shared.clone();
        std::thread::spawn(move || {
            let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
            for job in queue {
                mine.perform(job, &|event| {
                    let _ = report.send(event);
                    wake();
                });
            }
            if com {
                unsafe { CoUninitialize() };
            }
        });
        Self {
            jobs,
            events,
            shared,
        }
    }
    pub fn add(&self, job: Job) {
        if let Some(id) = job.id() {
            lock(&self.shared.cancelled).remove(id);
        }
        let _ = self.jobs.send(job);
    }
    /// Stops a queued job or a download. Files are never left half changed.
    pub fn cancel(&self, id: &str) {
        lock(&self.shared.cancelled).insert(id.into());
        if lock(&self.shared.current).as_deref() == Some(id) {
            self.shared.cancel.store(true, Ordering::Relaxed);
        }
    }
}
fn lock<T>(value: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    value.lock().unwrap_or_else(|e| e.into_inner())
}
impl Shared {
    fn perform(&self, job: Job, report: &dyn Fn(Event)) {
        let Some(id) = job.id().map(str::to_string) else {
            return match job {
                Job::News(news) => self.news(news, report),
                _ => self.refresh(report),
            };
        };
        self.cancel.store(false, Ordering::Relaxed);
        *lock(&self.current) = Some(id.clone());
        let stage = |stage| report(Event::Stage(id.clone(), stage));
        let result = if lock(&self.cancelled).remove(&id) {
            Err(net::Failure::Cancelled)
        } else {
            self.work(&job, &stage)
        };
        *lock(&self.current) = None;
        report(match result {
            Ok(file) => Event::Done(job, file),
            Err(net::Failure::Cancelled) => Event::Cancelled(job),
            Err(net::Failure::Message(text)) => Event::Failed(job, text),
        });
    }
    fn work(&self, job: &Job, stage: &dyn Fn(Stage)) -> Result<Option<PathBuf>, net::Failure> {
        let fetch = |package| {
            stage(Stage::Downloading(0.0));
            let progress = &mut |share| stage(Stage::Downloading(share));
            net::package(&self.base, package, &self.cancel, progress)
        };
        let plain = net::Failure::Message;
        match job {
            Job::Refresh | Job::News(_) => Ok(None),
            Job::Install(app) => {
                let data = fetch(app.installer())?;
                stage(Stage::Installing);
                apps::install(app, &data).map_err(plain)?;
                Ok(None)
            }
            Job::Zip(app, folder) => {
                let data = fetch(&app.portable)?;
                let name = app.portable.file_name().unwrap_or("portable.zip");
                save_new(folder, name, &data).map(Some).map_err(|error| {
                    let text = t(
                        "Non riesco a salvare lo ZIP.",
                        "The ZIP could not be saved.",
                    );
                    plain(format!("{text} ({error})"))
                })
            }
            Job::Remove(app) => {
                stage(Stage::Removing);
                apps::uninstall(app).map_err(plain)?;
                Ok(None)
            }
            Job::UpdateSelf(release) => {
                let data = fetch(&release.package)?;
                stage(Stage::Installing);
                apps::place_self(&data, &release.version)
                    .map(Some)
                    .map_err(plain)
            }
        }
    }
    fn refresh(&self, report: &dyn Fn(Event)) {
        let result = fetch_catalog(&self.base);
        let icons = result.as_ref().map_or(Vec::new(), |c| c.apps.clone());
        report(Event::Catalog(result));
        for app in icons {
            if brand::BUILT_IN_ICONS.iter().any(|(id, _)| *id == app.id) {
                continue;
            }
            if let Some(png) = self.icon(&app) {
                report(Event::Icon(app.id, png));
            }
        }
    }
    /// Pictures are kept until the news change. A slide can do without its own.
    fn news(&self, news: News, report: &dyn Fn(Event)) {
        let folder = settings::cache().map(|c| c.join("news"));
        let mut pictures = Vec::new();
        let mut names = Vec::new();
        for slide in &news.slides {
            let Some(package) = slide.picture.as_ref().map(|p| &p.package) else {
                continue;
            };
            let name = format!("{}.png", package.sha256.to_lowercase());
            let file = folder.as_ref().map(|f| f.join(&name));
            let kept = file.as_ref().and_then(|f| std::fs::read(f).ok());
            let data = match kept.filter(|data| net::matches(data, package)) {
                Some(data) => Some(data),
                None => {
                    let never = AtomicBool::new(false);
                    let data = net::package(&self.base, package, &never, &mut |_| {}).ok();
                    if let (Some(file), Some(data)) = (&file, &data) {
                        let _ = settings::write(file, data);
                    }
                    data
                }
            };
            pictures.extend(data.map(|data| (slide.app.clone(), data)));
            names.push(name);
        }
        for old in folder
            .iter()
            .filter_map(|f| f.read_dir().ok())
            .flatten()
            .flatten()
        {
            if !names.iter().any(|name| old.file_name() == name.as_str()) {
                let _ = std::fs::remove_file(old.path());
            }
        }
        report(Event::News(news, pictures));
    }
    fn icon(&self, app: &App) -> Option<Vec<u8>> {
        let address = resolve(&self.base, app.icon.as_ref()?);
        let file = settings::cache()?
            .join("icons")
            .join(format!("{}.png", app.id));
        match net::get(&address, MAX_ICON, &AtomicBool::new(false), &mut |_| {}) {
            Ok(png) => {
                let _ = settings::write(&file, &png);
                Some(png)
            }
            Err(_) => std::fs::read(file).ok(),
        }
    }
}
/// Reads the catalogue and remembers it for the next start without a connection.
pub fn fetch_catalog(base: &str) -> Result<Catalog, String> {
    let data = match net::get(base, MAX_CATALOG, &AtomicBool::new(false), &mut |_| {}) {
        Ok(data) => data,
        Err(net::Failure::Message(text)) => return Err(text),
        Err(net::Failure::Cancelled) => return Err(String::new()),
    };
    let catalog = Catalog::parse(&data).map_err(|what| {
        let text = t(
            "Il catalogo richiede una versione più recente di Atoll, oppure è danneggiato.",
            "The catalogue needs a newer Atoll, or it is damaged.",
        );
        format!("{text} ({what})")
    })?;
    if base == brand::CATALOG_URL {
        if let Some(folder) = settings::cache() {
            let _ = settings::write(&folder.join("catalog.json"), &data);
        }
    }
    Ok(catalog)
}
/// The last catalogue read, or the one built into Atoll.
pub fn known_catalog(base: &str) -> Catalog {
    (base == brand::CATALOG_URL)
        .then(settings::cache)
        .flatten()
        .and_then(|folder| std::fs::read(folder.join("catalog.json")).ok())
        .and_then(|data| Catalog::parse(&data).ok())
        .unwrap_or_else(|| Catalog::parse(brand::BUILT_IN_CATALOG).expect("checked by a test"))
}
/// Never replaces a file that is already there: `App (2).zip`.
fn save_new(folder: &Path, name: &str, data: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::Write;
    let (stem, end) = name.rsplit_once('.').unwrap_or((name, "zip"));
    for n in 1..100 {
        let path = folder.join(if n == 1 {
            name.into()
        } else {
            format!("{stem} ({n}).{end}")
        });
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                file.write_all(data)?;
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                // The same package saved before is as good as a new copy.
                if std::fs::read(&path).is_ok_and(|old| old == data) {
                    return Ok(path);
                }
            }
            Err(error) => return Err(error),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}
