//! The window: state, input and messages. Drawing is in `view.rs`.
mod glyph;
mod mascot;
mod paint;
pub mod qa;
mod scene;
mod theme;
mod view;
use crate::{
    brand,
    catalog::{newer, App as Entry, Catalog, Release},
    i18n::{self, t},
    mascot::{Look as Figure, Mascot, State as Mood},
    motion::Spring,
    news::{Carousel, News},
    win::{
        apps::{self, Installed},
        jobs::{known_catalog, Event, Job, Stage, Worker},
        settings::{Hover, Look, Settings},
        wide,
    },
};
use paint::{rect, Painter, Rect};
use std::{cell::RefCell, collections::HashMap, path::PathBuf, time::Instant};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        Globalization::GetUserDefaultUILanguage,
        Graphics::{Dwm::*, Gdi::*},
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER,
                COINIT_APARTMENTTHREADED,
            },
            DataExchange::COPYDATASTRUCT,
            LibraryLoader::GetModuleHandleW,
            Threading::{CreateMutexW, WaitForSingleObject},
        },
        UI::{
            Controls::{MARGINS, WM_MOUSELEAVE},
            HiDpi::*,
            Input::KeyboardAndMouse::*,
            Shell::{
                FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS,
                SIGDN_FILESYSPATH,
            },
            WindowsAndMessaging::*,
        },
    },
};

/// A preview has names of its own, so it runs beside the real Atoll.
const CLASS: PCWSTR = if brand::PREVIEW {
    w!("Atoll.Preview")
} else {
    w!("Atoll.Main")
};
const SINGLETON: PCWSTR = if brand::PREVIEW {
    w!("Local\\Atoll.Preview.Singleton")
} else {
    w!("Local\\Atoll.Singleton")
};
/// Seconds without a movement of the pointer or a key before the mascot falls asleep.
const DROWSY: f32 = 60.0;
/// From the worker: events are waiting.
const NEWS: u32 = WM_APP + 1;
/// From a second launch: 0 shows the window, 1 closes it.
const CALL: u32 = WM_APP + 2;
const FRAME: usize = 1;
const SAY: usize = 2;
const MIN_WIDTH: f32 = 860.0;
const MIN_HEIGHT: f32 = 560.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Install,
    Open,
    Zip,
    ShowZip,
    Remove,
    Cancel,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    Language(usize),
    Follow,
    Accent(usize),
    /// Step of 10%; zero goes back to 100%.
    Zoom(i32),
    Folder,
    Animations,
    Mascot,
    Startup,
    RemoveAtoll,
}
/// Everything that answers a click. Areas are recorded while drawing, so they always match.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Refresh,
    Settings,
    Minimize,
    Maximize,
    Close,
    /// The main button of the page.
    Main,
    Card(usize, Do),
    /// Opens the versions of an app.
    Versions(usize),
    /// One line of that list.
    Version(usize),
    Shade,
    Panel,
    Confirm,
    Dismiss,
    /// A dot of the banner, its button, its cross.
    Slide(usize),
    SlideButton(Do),
    CloseNews,
    Choice(Choice),
    /// Only in a preview: plays a reaction without its cause.
    Try(Mood),
}
/// A question in front of the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Remove(Box<Entry>),
    RemoveAtoll,
}
/// Steps that open other windows, done once the state is free again.
enum Later {
    Minimize,
    Maximize,
    Quit,
    Open(PathBuf),
    Reveal(PathBuf),
    PickFolder,
    Restart(PathBuf),
}
/// What the main button does now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Main {
    Nothing,
    InstallAll,
    UpdateAll,
    Retry,
}
#[derive(Default)]
pub struct Card {
    installed: Option<Installed>,
    stage: Option<Stage>,
    progress: Spring,
    error: Option<String>,
    zip: Option<PathBuf>,
    /// Version picked on the card and not installed yet.
    pick: Option<String>,
}
/// The light under the control being pointed at.
#[derive(Default)]
pub struct Light {
    /// Left, top, right, bottom.
    sides: [Spring; 4],
    alpha: Spring,
    radius: f32,
    target: Option<Rect>,
}
pub struct App {
    hwnd: HWND,
    painter: Painter,
    settings: Settings,
    look: Look,
    worker: Option<Worker>,
    catalog: Catalog,
    /// Whether the online catalogue has been read, and what went wrong if not.
    online: Option<Result<(), String>>,
    checking: bool,
    cards: HashMap<String, Card>,
    dpi: f32,
    width: f32,
    height: f32,
    maximized: bool,
    /// Windows 10: square corners, and the outline is ours to draw.
    square: bool,
    active: bool,
    minimized: bool,
    occluded: bool,
    /// Animation effects in Windows' own settings.
    system_motion: bool,
    time: f32,
    opening: f32,
    pulse: Option<f32>,
    /// What is new, once its pictures are here, and the slide in view.
    news: Option<News>,
    carousel: Carousel,
    mascot: Mascot,
    /// Something in the current run of jobs went wrong.
    failed: bool,
    /// The last job went well, while the footer says so. For the mascot without animations.
    cheer: bool,
    /// A reaction being tried in a preview.
    demo: Option<Mood>,
    /// Seconds since the last movement of the pointer or key.
    quiet: f32,
    pointer: POINT,
    last: Instant,
    light: Light,
    fade: Spring,
    scroll: Spring,
    content: f32,
    hits: Vec<(Rect, f32, Hit)>,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    focus: Option<Hit>,
    /// The focus ring shows only after the keyboard has been used.
    keys: bool,
    tracking: bool,
    ask: Option<Ask>,
    panel: bool,
    /// The app whose versions are shown.
    menu: Option<usize>,
    message: Option<String>,
    starts: bool,
    /// Close as soon as the job under way has finished.
    leaving: bool,
    persist: bool,
    later: Vec<Later>,
}
impl App {
    fn new(hwnd: HWND, settings: Settings, base: &str) -> windows::core::Result<Self> {
        let mut painter = Painter::new()?;
        for (id, png) in brand::BUILT_IN_ICONS {
            painter.picture(id, png);
        }
        let mut app = Self {
            hwnd,
            painter,
            look: Look::default(),
            worker: None,
            catalog: known_catalog(base),
            online: None,
            checking: false,
            cards: HashMap::new(),
            dpi: 1.0,
            width: settings.width as f32,
            height: settings.height as f32,
            maximized: false,
            square: false,
            active: true,
            minimized: false,
            occluded: false,
            system_motion: true,
            time: 0.0,
            opening: 0.0,
            pulse: None,
            news: None,
            carousel: Carousel::default(),
            mascot: Mascot::default(),
            failed: false,
            cheer: false,
            demo: None,
            quiet: 0.0,
            pointer: POINT::default(),
            last: Instant::now(),
            light: Light::default(),
            fade: Spring::default(),
            scroll: Spring::default(),
            content: 0.0,
            hits: Vec::new(),
            hover: None,
            pressed: None,
            focus: None,
            keys: false,
            tracking: false,
            ask: None,
            panel: false,
            menu: None,
            message: None,
            starts: false,
            leaving: false,
            persist: false,
            later: Vec::new(),
            settings,
        };
        if !app.motion() {
            app.opening = scene::OPENING;
        }
        Ok(app)
    }
    fn motion(&self) -> bool {
        self.settings.animations && self.system_motion
    }
    fn accent(&self) -> u32 {
        self.look
            .accent
            .filter(|_| self.settings.follow_island)
            .unwrap_or(theme::ACCENTS[self.settings.accent])
    }
    /// Reads again what is installed.
    fn survey(&mut self) {
        for app in &self.catalog.apps {
            self.cards.entry(app.id.clone()).or_default().installed = apps::installed(app);
        }
        self.starts = apps::starts_with_windows();
    }
    fn card(&self, id: &str) -> Option<&Card> {
        self.cards.get(id)
    }
    fn stage(&self, id: &str) -> Option<Stage> {
        self.card(id).and_then(|c| c.stage)
    }
    fn busy(&self) -> bool {
        self.cards.values().any(|c| c.stage.is_some())
    }
    /// The app in the version its card offers now.
    fn offered(&self, app: &Entry) -> Entry {
        let card = self.card(&app.id);
        match card.and_then(|c| c.pick.as_ref()) {
            Some(pick) => app.at(pick),
            None => {
                let now = card.and_then(|c| c.installed.as_ref());
                self.settings.offer(app, now.map(|i| i.version.as_str()))
            }
        }
    }
    fn has_update(&self, app: &Entry) -> bool {
        self.card(&app.id)
            .and_then(|c| c.installed.as_ref())
            .is_some_and(|i| newer(&self.offered(app).version, &i.version))
    }
    /// Something in front of the page has to be answered or closed first.
    fn modal(&self) -> bool {
        self.ask.is_some() || self.panel || self.menu.is_some()
    }
    fn updates(&self) -> usize {
        self.catalog
            .apps
            .iter()
            .filter(|a| self.has_update(a))
            .count()
    }
    fn installed_count(&self) -> usize {
        self.cards
            .values()
            .filter(|c| c.installed.is_some())
            .count()
    }
    /// A newer Atoll, once the online catalogue says so.
    fn own_update(&self) -> Option<&Release> {
        let online = matches!(self.online, Some(Ok(())));
        self.catalog
            .atoll
            .as_ref()
            .filter(|own| !brand::PREVIEW && online && newer(&own.version, brand::VERSION))
    }
    fn main(&self) -> Main {
        if self.busy() || self.checking && self.online.is_none() {
            Main::Nothing
        } else if matches!(self.online, Some(Err(_))) {
            Main::Retry
        } else if self.updates() > 0 || self.own_update().is_some() {
            Main::UpdateAll
        } else if self.installed_count() == 0 && !self.catalog.apps.is_empty() {
            Main::InstallAll
        } else {
            Main::Nothing
        }
    }
    fn redraw(&self) {
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }
    /// Feedback in the footer, for five seconds.
    fn say(&mut self, text: impl Into<String>) {
        self.message = Some(text.into());
        unsafe { SetTimer(self.hwnd, SAY, 5000, None) };
        self.redraw();
    }
    fn refresh(&mut self) {
        if !self.checking {
            if let Some(worker) = &self.worker {
                self.checking = true;
                worker.add(Job::Refresh);
            }
        }
        self.redraw();
    }
    fn start(&mut self, job: Job) {
        let Some(id) = job.id().map(str::to_string) else {
            return;
        };
        let first = !self.busy();
        let card = self.cards.entry(id).or_default();
        if card.stage.is_some() || self.leaving {
            return;
        }
        if first {
            self.failed = false;
        }
        self.cheer = false;
        card.stage = Some(Stage::Queued);
        card.error = None;
        card.progress.jump(0.0);
        if let Some(worker) = &self.worker {
            worker.add(job);
        }
        self.redraw();
    }
    fn receive(&mut self) {
        let events: Vec<Event> = match &self.worker {
            Some(worker) => worker.events.try_iter().collect(),
            None => return,
        };
        for event in events {
            self.apply(event);
        }
        if self.leaving && !self.busy() {
            self.later.push(Later::Quit);
        }
        self.wake();
    }
    fn apply(&mut self, event: Event) {
        match event {
            Event::Catalog(result) => {
                self.checking = false;
                if result.is_err() {
                    self.react(Mood::Error);
                }
                self.online = Some(result.map(|catalog| self.catalog = catalog));
                self.menu = None;
                self.survey();
                self.look_for_news();
            }
            Event::Icon(id, png) => self.painter.picture(&id, &png),
            Event::News(news, pictures) => {
                for (app, png) in pictures {
                    self.painter.picture(&view::news_key(&app), &png);
                }
                self.show_news(news);
            }
            Event::Stage(id, stage) => {
                let motion = self.motion();
                let card = self.cards.entry(id).or_default();
                if let Stage::Downloading(share) = stage {
                    card.progress.to = share;
                    if !motion {
                        card.progress.jump(share);
                    }
                }
                card.stage = Some(stage);
            }
            Event::Done(job, file) => {
                self.finish(&job);
                self.survey();
                self.done(job, file);
                // One celebration when everything is ready, not one for each app.
                if !self.busy() && !self.failed {
                    self.cheer = true;
                    self.react(Mood::Success);
                }
            }
            Event::Failed(job, text) => {
                self.finish(&job);
                self.failed = true;
                self.react(Mood::Error);
                self.survey();
                if let Some(id) = job.id() {
                    if id == apps::SELF_ID {
                        self.say(text.clone());
                    }
                    self.cards.entry(id.into()).or_default().error = Some(text);
                }
            }
            Event::Cancelled(job) => {
                self.finish(&job);
                self.say(t("Annullato", "Cancelled"));
            }
        }
    }
    /// Asks for the pictures of news not seen yet.
    fn look_for_news(&mut self) {
        let news = self.catalog.news();
        let known = self.news.as_ref().map(|n| &n.id);
        if news.as_ref().map(|n| &n.id) == known {
            return;
        }
        self.news = None;
        self.carousel = Carousel::default();
        let new = news.filter(|n| n.id != self.settings.news_closed);
        if let (Some(news), Some(worker)) = (new, &self.worker) {
            worker.add(Job::News(news));
        }
    }
    fn show_news(&mut self, news: News) {
        if self.news.as_ref().is_some_and(|now| now.id == news.id) {
            return;
        }
        self.news = Some(news);
        self.carousel = Carousel::default();
        self.carousel.open.to = 1.0;
        if !self.motion() {
            self.carousel.open.jump(1.0);
        }
    }
    fn close_news(&mut self) {
        if let Some(news) = &self.news {
            self.settings.news_closed = news.id.clone();
            self.save();
        }
        self.carousel.open.to = 0.0;
        if !self.motion() {
            self.carousel.open.jump(0.0);
        }
        (self.focus, self.light.target) = (None, None);
    }
    /// Someone is reading the banner, or doing something in front of it.
    fn reading(&self) -> bool {
        let (x, y) = (
            self.pointer.x as f32 / self.painter.scale,
            self.pointer.y as f32 / self.painter.scale,
        );
        let on = |hit| matches!(hit, Hit::Slide(_) | Hit::SlideButton(_) | Hit::CloseNews);
        self.modal() || view::banner(self).contains(x, y) || self.keys && self.focus.is_some_and(on)
    }
    fn react(&mut self, mood: Mood) {
        if !self.minimized && self.motion() {
            self.mascot.react(mood);
        }
    }
    /// What the mascot has to show when no gesture is playing.
    fn mood(&self) -> Mood {
        if self.busy() {
            Mood::Working
        } else if self.checking {
            Mood::Thinking
        } else if self.demo.is_some() {
            self.demo.unwrap_or(Mood::Idle)
        } else if self.quiet >= DROWSY {
            Mood::Sleeping
        } else {
            Mood::Idle
        }
    }
    /// The mascot as it is now, or its pose for who prefers no animations.
    fn figure(&self) -> Figure {
        if self.motion() {
            return self.mascot.look();
        }
        let failed =
            matches!(self.online, Some(Err(_))) || self.cards.values().any(|c| c.error.is_some());
        Figure::still(match self.mood() {
            Mood::Idle | Mood::Sleeping if failed => Mood::Error,
            Mood::Idle | Mood::Sleeping if self.cheer => Mood::Success,
            Mood::Sleeping => Mood::Idle,
            mood => mood,
        })
    }
    /// Whether the mascot needs frames. Without the focus it only finishes what it is saying.
    fn animated(&self) -> bool {
        self.settings.mascot
            && self.motion()
            && !self.minimized
            && !self.occluded
            && (self.active || !self.mascot.resting())
    }
    fn try_out(&mut self, mood: Mood) {
        self.demo = None;
        self.quiet = 0.0;
        if mood.once() && self.motion() {
            self.mascot.react(mood);
        } else if mood != Mood::Idle {
            self.demo = Some(mood);
        }
    }
    /// Someone is here.
    fn stir(&mut self) {
        if self.quiet >= DROWSY {
            self.quiet = 0.0;
            self.wake();
        }
        self.quiet = 0.0;
    }
    fn finish(&mut self, job: &Job) {
        if let Some(card) = job.id().and_then(|id| self.cards.get_mut(id)) {
            card.stage = None;
        }
    }
    fn done(&mut self, job: Job, file: Option<PathBuf>) {
        match job {
            Job::Install(app) => {
                if let Some(latest) = self.catalog.app(&app.id) {
                    self.settings.keep(latest, &app.version);
                }
                self.save();
                self.cards.entry(app.id.clone()).or_default().pick = None;
                if self.motion() {
                    self.pulse = Some(0.0);
                }
                self.say(format!(
                    "{} {} {}",
                    app.name,
                    app.version,
                    t("è pronto", "is ready")
                ));
            }
            Job::Remove(app) => {
                self.say(format!(
                    "{} {}",
                    app.name,
                    t("è stato disinstallato", "was uninstalled")
                ));
            }
            Job::Zip(app, _) => {
                if let Some(path) = file {
                    let name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    self.say(format!("{name} · {}", t("salvato", "saved")));
                    self.cards.entry(app.id).or_default().zip = Some(path);
                }
            }
            Job::UpdateSelf(_) => self.later.extend(file.map(Later::Restart)),
            Job::Refresh | Job::News(_) => {}
        }
    }
    fn act(&mut self, hit: Hit) {
        match hit {
            Hit::Refresh => {
                self.look = Look::read();
                self.survey();
                self.refresh();
            }
            Hit::Settings => self.show_panel(true),
            Hit::Minimize => self.later.push(Later::Minimize),
            Hit::Maximize => self.later.push(Later::Maximize),
            Hit::Close => self.leave(),
            Hit::Main => self.act_main(),
            Hit::Card(index, what) => self.act_card(index, what),
            Hit::Versions(index) => {
                self.menu = Some(index);
                self.appear();
            }
            Hit::Version(line) => self.pick(line),
            Hit::Shade | Hit::Dismiss => self.dismiss(),
            Hit::Panel => {}
            Hit::Confirm => self.confirm(),
            Hit::Choice(choice) => self.choose(choice),
            Hit::Slide(index) => self.carousel.go(index, self.motion()),
            Hit::SlideButton(what) => {
                if let Some(index) = view::slide_app(self, self.carousel.index) {
                    self.act_card(index, what);
                }
            }
            Hit::CloseNews => self.close_news(),
            Hit::Try(mood) => self.try_out(mood),
        }
        self.wake();
    }
    fn act_main(&mut self) {
        match self.main() {
            Main::Nothing => {}
            Main::Retry => self.refresh(),
            main => {
                for app in self.catalog.apps.clone() {
                    if main == Main::InstallAll || self.has_update(&app) {
                        self.start(Job::Install(self.offered(&app)));
                    }
                }
                // Last, because Atoll restarts when it is done.
                if let Some(own) = self.own_update().cloned() {
                    self.start(Job::UpdateSelf(own));
                }
            }
        }
    }
    fn act_card(&mut self, index: usize, what: Do) {
        let Some(app) = self.catalog.apps.get(index).map(|a| self.offered(a)) else {
            return;
        };
        match what {
            Do::Install => self.start(Job::Install(app)),
            Do::Zip => match self.settings.downloads() {
                Ok(folder) => self.start(Job::Zip(app, folder)),
                Err(error) => self.say(error),
            },
            Do::Remove => {
                self.ask = Some(Ask::Remove(app.into()));
                self.appear();
            }
            Do::Cancel => {
                if let Some(worker) = &self.worker {
                    worker.cancel(&app.id);
                }
            }
            Do::Open => {
                if let Some(i) = self.card(&app.id).and_then(|c| c.installed.as_ref()) {
                    if apps::may_open(&i.folder) {
                        self.later.push(Later::Open(i.folder.join(&app.exe)));
                    } else {
                        self.say(t(
                            "In questa prova non si apre: userebbe le tue impostazioni vere.",
                            "It does not open in this preview: it would use your real settings.",
                        ));
                    }
                }
            }
            Do::ShowZip => {
                match self
                    .card(&app.id)
                    .and_then(|c| c.zip.clone())
                    .filter(|z| z.is_file())
                {
                    Some(zip) => self.later.push(Later::Reveal(zip)),
                    // Moved or deleted since: offer the download again.
                    None => self.cards.entry(app.id).or_default().zip = None,
                }
            }
        }
    }
    /// Takes a version from the open list, and gives the focus back to the card.
    fn pick(&mut self, line: usize) {
        let Some(index) = self.menu else { return };
        if let Some(app) = self.catalog.apps.get(index) {
            let pick = app.versions().get(line).map(|v| v.to_string());
            let card = self.cards.entry(app.id.clone()).or_default();
            (card.pick, card.zip, card.error) = (pick, None, None);
        }
        self.dismiss();
    }
    fn appear(&mut self) {
        self.fade.jump(if self.motion() { 0.0 } else { 1.0 });
        self.fade.to = 1.0;
        self.focus = None;
        self.hover = None;
        self.light.target = None;
        self.light.alpha.jump(0.0);
    }
    fn show_panel(&mut self, on: bool) {
        self.panel = on;
        self.starts = apps::starts_with_windows();
        self.appear();
    }
    fn dismiss(&mut self) {
        self.focus = self.menu.take().map(Hit::Versions);
        if self.ask.take().is_none() {
            self.panel = false;
        }
        self.light.target = None;
    }
    fn confirm(&mut self) {
        match self.ask.take() {
            Some(Ask::Remove(app)) => self.start(Job::Remove(*app)),
            Some(Ask::RemoveAtoll) => {
                self.panel = false;
                match apps::remove_self() {
                    Ok(()) => self.later.push(Later::Quit),
                    Err(error) => self.say(error),
                }
            }
            None => {}
        }
        self.focus = None;
        self.light.target = None;
    }
    /// Apps that only Atoll can remove, because it installed them itself.
    fn depends_on_atoll(&self) -> Vec<&str> {
        let own = |app: &&Entry| {
            app.setup.is_none() && self.card(&app.id).is_some_and(|c| c.installed.is_some())
        };
        self.catalog
            .apps
            .iter()
            .filter(own)
            .map(|a| a.name.as_str())
            .collect()
    }
    fn ask_to_remove_atoll(&mut self) {
        let names = self.depends_on_atoll().join(", ");
        if self.busy() {
            self.say(t(
                "Aspetta la fine del lavoro in corso.",
                "Wait for the current work to finish.",
            ));
        } else if names.is_empty() {
            self.ask = Some(Ask::RemoveAtoll);
            self.appear();
        } else {
            self.panel = false;
            self.say(format!(
                "{} {names}",
                t("Prima disinstalla:", "Uninstall these first:")
            ));
        }
    }
    fn leave(&mut self) {
        if !self.busy() {
            self.later.push(Later::Quit);
            return;
        }
        self.leaving = true;
        if let Some(worker) = &self.worker {
            for id in self.cards.keys() {
                worker.cancel(id);
            }
        }
        self.say(t(
            "Finisco l'operazione in corso e chiudo.",
            "Finishing the current step, then closing.",
        ));
    }
    fn choose(&mut self, choice: Choice) {
        match choice {
            Choice::Language(i) => {
                self.settings.language = ["auto", "it", "en"][i].into();
                apply_language(&self.settings);
            }
            Choice::Follow => self.settings.follow_island = true,
            Choice::Accent(i) => {
                self.settings.follow_island = false;
                self.settings.accent = i;
            }
            Choice::Zoom(step) => self.zoom(step),
            Choice::Folder => self.later.push(Later::PickFolder),
            Choice::Animations => {
                self.settings.animations = !self.settings.animations;
                self.opening = scene::OPENING;
                self.mascot.skip();
            }
            Choice::Mascot => {
                self.settings.mascot = !self.settings.mascot;
                self.mascot = Mascot::default();
                self.demo = None;
            }
            Choice::Startup => match apps::start_with_windows(!self.starts) {
                Ok(()) => self.starts = !self.starts,
                Err(error) => self.say(error),
            },
            Choice::RemoveAtoll => self.ask_to_remove_atoll(),
        }
        self.save();
    }
    fn zoom(&mut self, step: i32) {
        let shown = (self.painter.scale / self.dpi * 10.0).round() as i32;
        self.settings.zoom = if step == 0 {
            100
        } else {
            (shown + step).clamp(7, 20) as u32 * 10
        };
        self.fit();
        self.settings.zoom = (self.painter.scale / self.dpi * 100.0).round() as u32;
        self.say(format!(
            "{} {}%",
            t("Ingrandimento", "Zoom"),
            self.settings.zoom
        ));
    }
    fn save(&self) {
        if self.persist {
            self.settings.save();
        }
    }
    /// Recomputes the logical size from the window, its monitor and the zoom.
    fn fit(&mut self) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        let (w, h) = (r.right as f32 / self.dpi, r.bottom as f32 / self.dpi);
        // Zoom stops before the page would no longer fit.
        let zoom = (self.settings.zoom as f32 / 100.0)
            .min(w / MIN_WIDTH)
            .min(h / MIN_HEIGHT)
            .max(0.5);
        self.painter.scale = self.dpi * zoom;
        (self.width, self.height) = (w / zoom, h / zoom);
        self.clamp_scroll();
        self.redraw();
    }
    fn clamp_scroll(&mut self) {
        let limit = (self.content - view::list_area(self).h).max(0.0);
        if self.scroll.to > limit {
            self.scroll.jump(limit);
        }
    }
    fn scroll_by(&mut self, delta: f32) {
        if self.modal() {
            return;
        }
        let limit = (self.content - view::list_area(self).h).max(0.0);
        self.scroll.to = (self.scroll.to + delta).clamp(0.0, limit);
        if !self.motion() {
            self.scroll.jump(self.scroll.to);
        }
        self.wake();
    }
    /// Something other than the sea is moving.
    fn lively(&self) -> bool {
        self.animated() && self.mascot.lively()
            || self.opening < scene::OPENING
            || self.pulse.is_some()
            || self.fade.moving()
            || self.carousel.moving()
            || self.scroll.moving()
            || self.light.alpha.moving()
            || self.light.sides.iter().any(Spring::moving)
            || self.cards.values().any(|c| c.progress.moving())
    }
    fn sea(&self) -> bool {
        self.motion() && self.active && !self.occluded
    }
    fn moving(&self) -> bool {
        !self.minimized && (self.lively() || self.sea() || self.animated())
    }
    /// Draws once, and starts the frame timer if anything moves.
    fn wake(&mut self) {
        self.mascot.set(self.mood());
        if self.moving() {
            // Windows rounds to its own clock of 15.6 ms: 64, 32 or 21 frames a second. The last
            // is enough for the slow sea, not for the mascot.
            let pace = match (self.lively(), self.animated()) {
                (true, _) => 10,
                (_, true) => 31,
                _ => 33,
            };
            unsafe { SetTimer(self.hwnd, FRAME, pace, None) };
        }
        self.redraw();
    }
    fn frame(&mut self) {
        let dt = self.last.elapsed().as_secs_f32();
        self.last = Instant::now();
        // After a pause the movement resumes from where it was.
        self.advance(dt.min(0.05));
        self.wake();
        if !self.moving() {
            let _ = unsafe { KillTimer(self.hwnd, FRAME) };
        }
    }
    fn advance(&mut self, dt: f32) {
        self.opening = (self.opening + dt).min(scene::OPENING);
        if self.sea() || self.opening < scene::OPENING {
            self.time += dt;
        }
        if self.active {
            self.quiet += dt;
        }
        // The banner waits for the opening to finish.
        if self.opening >= scene::OPENING {
            self.carousel.step(dt);
            if let Some(news) = self.news.as_ref().filter(|_| self.sea()) {
                let slides = news.slides.len();
                self.carousel.advance(dt, slides, self.reading());
            }
            if self.carousel.open.to == 0.0 && !self.carousel.open.moving() {
                self.news = None;
            }
        }
        if self.animated() {
            self.mascot.advance(dt);
        }
        self.pulse = self.pulse.map(|age| age + dt).filter(|age| *age < 1.6);
        self.fade.step(dt, 280.0, 1.0);
        self.scroll.step(dt, 140.0, 1.0);
        let on = self.light.alpha.to > 0.0;
        self.light
            .alpha
            .step(dt, if on { 160.0 } else { 260.0 } * self.look.pace, 1.0);
        for side in &mut self.light.sides {
            side.step(dt, 300.0 * self.look.pace, 0.8);
        }
        for card in self.cards.values_mut() {
            card.progress.step(dt, 280.0, 1.0);
        }
    }
    /// Moves the light under the control being pointed at.
    fn aim(&mut self) {
        let lit = self.hover.and_then(|hit| {
            let (r, radius, _) = *self.hits.iter().rev().find(|(_, _, h)| *h == hit)?;
            let dark = matches!(
                hit,
                Hit::Close
                    | Hit::Main
                    | Hit::Confirm
                    | Hit::Shade
                    | Hit::Panel
                    | Hit::Choice(Choice::Accent(_))
            );
            (!dark && self.look.hover != Hover::Off).then_some((r, radius))
        });
        let target = lit.map(|l| l.0);
        if target == self.light.target {
            return;
        }
        self.light.target = target;
        let Some((r, radius)) = lit else {
            self.light.alpha.to = 0.0;
            if !self.motion() {
                self.light.alpha.jump(0.0);
            }
            return;
        };
        let flows = self.look.hover == Hover::Drop && self.light.alpha.at > 0.02 && self.motion();
        self.light.radius = radius;
        for (side, to) in self
            .light
            .sides
            .iter_mut()
            .zip([r.x, r.y, r.right(), r.bottom()])
        {
            if flows {
                side.to = to;
            } else {
                side.jump(to);
            }
        }
        if !flows {
            self.light.alpha.jump(if self.motion() { 0.0 } else { 1.0 });
        }
        self.light.alpha.to = 1.0;
    }
    fn hit_at(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _, _)| r.contains(x, y))
            .map(|h| h.2)
    }
    fn point_at(&mut self, hover: Option<Hit>) {
        if hover != self.hover {
            self.hover = hover;
            self.aim();
            self.wake();
        }
    }
    /// Controls the keyboard can reach, in reading order.
    fn stops(&self) -> Vec<Hit> {
        let list = self.hits.iter().map(|h| h.2);
        list.filter(|h| !matches!(h, Hit::Shade | Hit::Panel))
            .collect()
    }
    fn step_focus(&mut self, back: bool) {
        let stops = self.stops();
        if stops.is_empty() {
            return;
        }
        let now = self.focus.and_then(|f| stops.iter().position(|s| *s == f));
        let next = match (now, back) {
            (None, false) => 0,
            (None, true) => stops.len() - 1,
            (Some(i), false) => (i + 1) % stops.len(),
            (Some(i), true) => (i + stops.len() - 1) % stops.len(),
        };
        self.focus = Some(stops[next]);
        self.keys = true;
        // Bring a card hidden by the scroll into view.
        if let Hit::Card(index, _) | Hit::Versions(index) = stops[next] {
            let (top, bottom) = view::card_span(self, index);
            let height = view::list_area(self).h;
            let to = self.scroll.to.min(top).max(bottom - height);
            self.scroll_by(to - self.scroll.to);
        }
        self.redraw();
    }
    fn key(&mut self, key: VIRTUAL_KEY) {
        let held = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0 as i32) } < 0;
        let modal = self.modal();
        match key {
            VK_TAB => self.step_focus(held(VK_SHIFT)),
            VK_ESCAPE if modal => self.dismiss(),
            VK_RETURN | VK_SPACE => match self.focus {
                Some(hit) => self.act(hit),
                None if self.ask.is_some() && key == VK_RETURN => self.act(Hit::Confirm),
                None => {}
            },
            VK_F5 => self.act(Hit::Refresh),
            VK_DOWN if self.menu.is_some() => self.step_focus(false),
            VK_UP if self.menu.is_some() => self.step_focus(true),
            VK_DOWN => self.scroll_by(60.0),
            VK_UP => self.scroll_by(-60.0),
            VK_NEXT => self.scroll_by(300.0),
            VK_PRIOR => self.scroll_by(-300.0),
            VK_HOME => self.scroll_by(-1e6),
            VK_END => self.scroll_by(1e6),
            VK_OEM_PLUS | VK_ADD if held(VK_CONTROL) => self.choose(Choice::Zoom(1)),
            VK_OEM_MINUS | VK_SUBTRACT if held(VK_CONTROL) => self.choose(Choice::Zoom(-1)),
            VK_0 | VK_NUMPAD0 if held(VK_CONTROL) => self.choose(Choice::Zoom(0)),
            _ => {}
        }
        self.wake();
    }
    /// Another launch, or Windows' list of apps, asks to remove something.
    fn request(&mut self, id: &str) {
        self.opening = scene::OPENING;
        if id == apps::SELF_ID {
            self.ask_to_remove_atoll();
        } else if let Some(app) = self.catalog.app(id).cloned() {
            if self
                .card(id)
                .is_some_and(|c| c.installed.is_some() && c.stage.is_none())
            {
                self.ask = Some(Ask::Remove(app.into()));
                self.appear();
            }
        }
        self.wake();
    }
    fn paint(&mut self) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        if r.right == 0 || r.bottom == 0 {
            return;
        }
        if self
            .painter
            .attach(self.hwnd, r.right as u32, r.bottom as u32)
            .is_ok()
        {
            view::draw(self);
            self.occluded = self.painter.end();
            // The control under a still pointer may have changed place.
            self.aim();
        }
    }
}
pub fn apply_language(settings: &Settings) {
    i18n::set_english(match settings.language.as_str() {
        "it" => false,
        "en" => true,
        // 0x10 is Italian.
        _ => unsafe { GetUserDefaultUILanguage() & 0x3ff != 0x10 },
    });
}
fn system_motion() -> bool {
    let mut on = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut on as *mut BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    on.as_bool()
}
unsafe fn state(hwnd: HWND) -> Option<&'static RefCell<App>> {
    (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<App>).as_ref()
}
fn pick_folder(owner: HWND) -> Option<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog
            .SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .ok()?;
        dialog.Show(owner).ok()?;
        let name = dialog
            .GetResult()
            .ok()?
            .GetDisplayName(SIGDN_FILESYSPATH)
            .ok()?;
        let path = name.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(name.0.cast()));
        path
    }
}
/// Runs what must happen while nothing holds the state.
unsafe fn run_later(cell: &RefCell<App>, hwnd: HWND) {
    loop {
        let next = match cell.try_borrow_mut() {
            Ok(mut app) if !app.later.is_empty() => app.later.remove(0),
            _ => return,
        };
        match next {
            Later::Minimize => {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            }
            Later::Maximize => {
                let restore = IsZoomed(hwnd).as_bool();
                let _ = ShowWindow(hwnd, if restore { SW_RESTORE } else { SW_MAXIMIZE });
            }
            Later::Quit => {
                let _ = DestroyWindow(hwnd);
                return;
            }
            Later::Open(path) => {
                if !apps::launch(&path) {
                    cell.borrow_mut().say(t(
                        "Non riesco ad aprire l'app.",
                        "The app could not be opened.",
                    ));
                }
            }
            Later::Reveal(path) => apps::reveal(&path),
            Later::PickFolder => {
                if let Some(folder) = pick_folder(hwnd) {
                    let mut app = cell.borrow_mut();
                    app.settings.zip_folder = folder.display().to_string();
                    app.save();
                    app.redraw();
                }
            }
            Later::Restart(exe) => {
                let _ = std::process::Command::new(exe).arg("--updated").spawn();
                let _ = DestroyWindow(hwnd);
                return;
            }
        }
    }
}
fn point(lparam: LPARAM) -> POINT {
    POINT {
        x: lparam.0 as i16 as i32,
        y: (lparam.0 >> 16) as i16 as i32,
    }
}
/// Resize borders and drag area. `None` leaves the pointer to the page.
unsafe fn frame_part(hwnd: HWND, app: &App, screen: POINT) -> Option<u32> {
    let mut p = screen;
    let _ = ScreenToClient(hwnd, &mut p);
    let mut r = RECT::default();
    let _ = GetClientRect(hwnd, &mut r);
    if !IsZoomed(hwnd).as_bool() {
        let edge = (6.0 * app.dpi) as i32;
        let across = i32::from(p.x >= r.right - edge) - i32::from(p.x < edge);
        let along = i32::from(p.y >= r.bottom - edge) - i32::from(p.y < edge);
        match (across, along) {
            (-1, -1) => return Some(HTTOPLEFT),
            (1, -1) => return Some(HTTOPRIGHT),
            (-1, 1) => return Some(HTBOTTOMLEFT),
            (1, 1) => return Some(HTBOTTOMRIGHT),
            (-1, _) => return Some(HTLEFT),
            (1, _) => return Some(HTRIGHT),
            (_, -1) => return Some(HTTOP),
            (_, 1) => return Some(HTBOTTOM),
            _ => {}
        }
    }
    let (x, y) = (
        p.x as f32 / app.painter.scale,
        p.y as f32 / app.painter.scale,
    );
    match app.hit_at(x, y) {
        // Windows 11 offers its snap layouts here.
        Some(Hit::Maximize) => Some(HTMAXBUTTON),
        None | Some(Hit::Shade) if y < view::TITLE => Some(HTCAPTION),
        _ => None,
    }
}
unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let default = || DefWindowProcW(hwnd, message, wparam, lparam);
    let Some(cell) = state(hwnd) else {
        return default();
    };
    // Answers that do not need the state.
    match message {
        WM_ERASEBKGND => return LRESULT(1),
        // Windows keeps the shadow and the borders; every pixel is ours.
        WM_NCCALCSIZE if wparam.0 != 0 => {
            if IsZoomed(hwnd).as_bool() {
                let area = &mut (*(lparam.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                let dpi = GetDpiForWindow(hwnd);
                let border = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
                    + GetSystemMetricsForDpi(SM_CXFRAME, dpi);
                area.left += border;
                area.top += border;
                area.right -= border;
                area.bottom -= border;
            }
            return LRESULT(0);
        }
        WM_NCACTIVATE => return LRESULT(1),
        WM_GETMINMAXINFO => {
            let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
            let smallest = &mut (*(lparam.0 as *mut MINMAXINFO)).ptMinTrackSize;
            *smallest = POINT {
                x: (MIN_WIDTH * scale) as i32,
                y: (MIN_HEIGHT * scale) as i32,
            };
            return LRESULT(0);
        }
        _ => {}
    }
    let Ok(mut app) = cell.try_borrow_mut() else {
        return default();
    };
    let result = handle(&mut app, hwnd, message, wparam, lparam);
    drop(app);
    run_later(cell, hwnd);
    result.unwrap_or_else(default)
}
/// `None` leaves the message to Windows.
unsafe fn handle(
    app: &mut App,
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> Option<LRESULT> {
    let logical = |app: &App, p: POINT| {
        (
            p.x as f32 / app.painter.scale,
            p.y as f32 / app.painter.scale,
        )
    };
    match message {
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            BeginPaint(hwnd, &mut paint);
            app.paint();
            let _ = EndPaint(hwnd, &paint);
        }
        WM_TIMER if wparam.0 == FRAME => app.frame(),
        WM_TIMER if wparam.0 == SAY => {
            let _ = KillTimer(hwnd, SAY);
            app.message = None;
            app.cheer = false;
            app.redraw();
        }
        NEWS => app.receive(),
        WM_SIZE => {
            if wparam.0 as u32 == SIZE_MINIMIZED {
                (app.active, app.minimized) = (false, true);
                app.mascot.skip();
                let _ = KillTimer(hwnd, FRAME);
                return Some(LRESULT(0));
            }
            app.minimized = false;
            app.maximized = wparam.0 as u32 == SIZE_MAXIMIZED;
            app.fit();
            app.wake();
            if app.persist {
                app.settings.maximized = app.maximized;
                if !app.maximized {
                    let zoom = app.painter.scale / app.dpi;
                    app.settings.width = (app.width * zoom).round() as i32;
                    app.settings.height = (app.height * zoom).round() as i32;
                }
            }
        }
        WM_ACTIVATE => {
            app.active = wparam.0 & 0xffff != 0;
            app.occluded = false;
            app.quiet = 0.0;
            if app.active && app.persist {
                app.look = Look::read();
                app.system_motion = system_motion();
                if !app.busy() {
                    app.survey();
                }
            }
            app.last = Instant::now();
            app.wake();
        }
        WM_DPICHANGED => {
            app.dpi = (wparam.0 & 0xffff) as f32 / 96.0;
            let r = *(lparam.0 as *const RECT);
            app.fit();
            // Handled again through WM_SIZE, once this borrow is over.
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            let _ = SetWindowPos(
                hwnd,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                flags,
            );
            app.fit();
        }
        WM_NCHITTEST => {
            let part = frame_part(hwnd, app, point(lparam)).unwrap_or(HTCLIENT);
            return Some(LRESULT(part as isize));
        }
        WM_NCMOUSEMOVE => {
            app.point_at((wparam.0 as u32 == HTMAXBUTTON).then_some(Hit::Maximize));
            return None;
        }
        WM_NCMOUSELEAVE => {
            app.point_at(None);
            return None;
        }
        WM_NCLBUTTONDOWN => {
            app.opening = scene::OPENING;
            if wparam.0 as u32 != HTMAXBUTTON {
                return None;
            }
        }
        WM_NCLBUTTONUP if wparam.0 as u32 == HTMAXBUTTON => app.act(Hit::Maximize),
        WM_MOUSEMOVE => {
            if !app.tracking {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                app.tracking = TrackMouseEvent(&mut track).is_ok();
            }
            // Windows also sends this message when something else moved.
            let p = point(lparam);
            if (p.x, p.y) != (app.pointer.x, app.pointer.y) {
                app.stir();
                let on = |app: &App, p| {
                    let (x, y) = logical(app, p);
                    app.settings.mascot
                        && !app.modal()
                        && mascot::covers(scene::home(app.width), x, y)
                };
                if on(app, p) && !on(app, app.pointer) {
                    app.mascot.greet();
                    app.wake();
                }
                app.pointer = p;
            }
            let (x, y) = logical(app, p);
            app.point_at(app.hit_at(x, y));
        }
        WM_MOUSELEAVE => {
            app.tracking = false;
            app.pointer = POINT { x: -1, y: -1 };
            app.point_at(None);
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            app.stir();
            app.opening = scene::OPENING;
            app.keys = false;
            app.focus = None;
            let (x, y) = logical(app, point(lparam));
            app.pressed = app.hit_at(x, y);
            SetCapture(hwnd);
            app.redraw();
        }
        WM_LBUTTONUP => {
            let (x, y) = logical(app, point(lparam));
            let hit = app.hit_at(x, y);
            let pressed = app.pressed.take();
            if hit.is_some() && hit == pressed {
                app.act(hit?);
            }
            app.redraw();
            // Last: it sends a message to this same window.
            let _ = ReleaseCapture();
        }
        WM_CAPTURECHANGED => app.pressed = None,
        WM_MOUSEWHEEL => {
            app.stir();
            let notches = (wparam.0 >> 16) as i16 as f32 / 120.0;
            // MK_CONTROL
            if wparam.0 & 8 != 0 {
                app.choose(Choice::Zoom(if notches > 0.0 { 1 } else { -1 }));
            } else {
                app.scroll_by(-notches * 70.0);
            }
        }
        WM_KEYDOWN => {
            app.stir();
            app.opening = scene::OPENING;
            app.key(VIRTUAL_KEY(wparam.0 as u16));
        }
        WM_SETTINGCHANGE => {
            app.system_motion = system_motion();
            app.wake();
        }
        CALL if wparam.0 == 1 => app.leave(),
        CALL => {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
        }
        WM_COPYDATA => {
            let data = &*(lparam.0 as *const COPYDATASTRUCT);
            if data.dwData == CALL as usize && !data.lpData.is_null() && data.cbData < 64 {
                let id = std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize);
                if let Ok(id) = std::str::from_utf8(id) {
                    app.request(id);
                }
            }
            return Some(LRESULT(1));
        }
        WM_CLOSE => app.leave(),
        WM_DESTROY => {
            app.save();
            PostQuitMessage(0);
        }
        _ => return None,
    }
    Some(LRESULT(0))
}
/// Creates the hidden window and its state.
unsafe fn create(settings: Settings, base: &str) -> windows::core::Result<Box<RefCell<App>>> {
    let instance = GetModuleHandleW(None)?;
    let icon = |size| {
        let id = PCWSTR(std::ptr::without_provenance(1));
        let size = GetSystemMetrics(size);
        LoadImageW(instance, id, IMAGE_ICON, size, size, LR_DEFAULTCOLOR).map(|h| HICON(h.0))
    };
    RegisterClassExW(&WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(procedure),
        hInstance: instance.into(),
        lpszClassName: CLASS,
        hCursor: LoadCursorW(None, IDC_ARROW)?,
        hIcon: icon(SM_CXICON).unwrap_or_default(),
        hIconSm: icon(SM_CXSMICON).unwrap_or_default(),
        ..Default::default()
    });
    let title = wide(if brand::PREVIEW {
        "Atoll (prova)"
    } else {
        brand::NAME
    });
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        CLASS,
        PCWSTR(title.as_ptr()),
        WS_OVERLAPPEDWINDOW,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        settings.width,
        settings.height,
        None,
        None,
        instance,
        None,
    )?;
    for (name, value) in [
        (DWMWA_USE_IMMERSIVE_DARK_MODE, 1u32),
        (DWMWA_BORDER_COLOR, 0x00262626),
    ] {
        let _ = DwmSetWindowAttribute(hwnd, name, (&value as *const u32).cast(), 4);
    }
    // Windows 10 does not know rounded corners and refuses the request.
    let round = DWMWCP_ROUND;
    let round = (&round as *const DWM_WINDOW_CORNER_PREFERENCE).cast();
    let square = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, round, 4).is_err();
    if square {
        // One pixel of frame is enough to keep the shadow.
        let _ = DwmExtendFrameIntoClientArea(
            hwnd,
            &MARGINS {
                cyTopHeight: 1,
                ..Default::default()
            },
        );
    }
    let dpi = GetDpiForWindow(hwnd) as f32 / 96.0;
    let (width, height) = (settings.width as f32 * dpi, settings.height as f32 * dpi);
    let mut app = App::new(hwnd, settings, base)?;
    (app.square, app.dpi) = (square, dpi);
    let app = Box::new(RefCell::new(app));
    // Before the window takes its size, which is also when it loses the standard frame.
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, &*app as *const RefCell<App> as isize);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY), &mut info);
    let area = info.rcWork;
    let (across, along) = (area.right - area.left, area.bottom - area.top);
    let (w, h) = ((width as i32).min(across), (height as i32).min(along));
    let (x, y) = (area.left + (across - w) / 2, area.top + (along - h) / 2);
    let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
    let _ = SetWindowPos(hwnd, None, x, y, w, h, flags);
    app.borrow_mut().fit();
    Ok(app)
}
/// Hands a request to the copy that is already open.
unsafe fn call(other: HWND, remove: Option<&str>) {
    let mut process = 0;
    GetWindowThreadProcessId(other, Some(&mut process));
    let _ = AllowSetForegroundWindow(process);
    let _ = PostMessageW(other, CALL, WPARAM(0), LPARAM(0));
    if let Some(id) = remove {
        let data = COPYDATASTRUCT {
            dwData: CALL as usize,
            cbData: id.len() as u32,
            lpData: id.as_ptr() as *mut _,
        };
        let data = LPARAM(&data as *const COPYDATASTRUCT as isize);
        SendMessageTimeoutW(
            other,
            WM_COPYDATA,
            WPARAM(0),
            data,
            SMTO_ABORTIFHUNG,
            3000,
            None,
        );
    }
}
/// Closes the running copy, as every app of the suite does with `--exit`.
pub fn exit() {
    unsafe {
        if let Ok(other) = FindWindowW(CLASS, None) {
            let _ = PostMessageW(other, CALL, WPARAM(1), LPARAM(0));
        }
    }
}
pub fn run(base: String, remove: Option<&str>, updated: bool) -> windows::core::Result<()> {
    unsafe {
        let mutex = crate::win::Handle(CreateMutexW(None, false, SINGLETON)?);
        // After an update the previous copy is still closing.
        let wait = WaitForSingleObject(mutex.0, if updated { 10_000 } else { 0 });
        if wait != WAIT_OBJECT_0 && wait != WAIT_ABANDONED {
            if let Ok(other) = FindWindowW(CLASS, None) {
                call(other, remove);
            }
            return Ok(());
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        apps::sweep();
        if updated {
            std::thread::spawn(|| {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                apps::renew_downloads();
            });
        }
        let settings = Settings::load();
        apply_language(&settings);
        let maximized = settings.maximized;
        let cell = create(settings, &base)?;
        let hwnd = cell.borrow().hwnd;
        {
            let mut app = cell.borrow_mut();
            app.persist = true;
            app.look = Look::read();
            app.system_motion = system_motion();
            if !app.motion() {
                app.opening = scene::OPENING;
            }
            app.survey();
            let window = hwnd.0 as isize;
            app.worker = Some(Worker::start(base, move || {
                let _ = PostMessageW(HWND(window as *mut _), NEWS, WPARAM(0), LPARAM(0));
            }));
            app.refresh();
            if updated {
                app.say(format!(
                    "{} {} {}",
                    brand::NAME,
                    brand::VERSION,
                    t("è pronto", "is ready")
                ));
            }
            if let Some(id) = remove {
                app.request(id);
            }
        }
        let _ = ShowWindow(hwnd, if maximized { SW_SHOWMAXIMIZED } else { SW_SHOW });
        let _ = SetForegroundWindow(hwnd);
        {
            let mut app = cell.borrow_mut();
            app.last = Instant::now();
            app.wake();
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        Ok(())
    }
}
