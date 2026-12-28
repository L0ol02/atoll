//! What Atoll does when it is started with arguments.
use crate::{
    brand,
    catalog::{newer, App},
    i18n::t,
    ui,
    win::{
        apps,
        jobs::{fetch_catalog, Event, Job, Worker},
        notice,
        settings::Settings,
    },
};
use std::path::PathBuf;

/// Returns the exit code.
pub fn run(arguments: &[String]) -> i32 {
    let has = |name: &str| arguments.iter().any(|a| a == name);
    // The values that follow an option.
    let after = |name: &str, n: usize| {
        let at = arguments.iter().position(|a| a == name)?;
        arguments
            .get(at + n)
            .filter(|a| !a.starts_with("--"))
            .cloned()
    };
    let version = after("--version", 1);
    let version = version.as_deref();
    let base = after("--catalog", 1).unwrap_or_else(|| brand::CATALOG_URL.into());
    let result = if let Some(folder) = after("--qa-render", 1) {
        ui::qa::render(&PathBuf::from(folder))
    } else if let Some(process) = after("--finish-removal", 1) {
        apps::finish_removal(process.parse().unwrap_or(0));
        Ok(())
    } else if has("--exit") {
        ui::exit();
        Ok(())
    } else if has("--check") {
        check(&base);
        Ok(())
    } else if let Some(id) = after("--install", 1) {
        quietly(base, Job::Install, &id, version)
    } else if let Some(id) = after("--remove", 1) {
        quietly(base, Job::Remove, &id, None)
    } else if let (Some(id), Some(folder)) = (after("--zip", 1), after("--zip", 2)) {
        let job = |app| Job::Zip(app, PathBuf::from(&folder));
        quietly(base, job, &id, version)
    } else if apps::hand_over(arguments) {
        Ok(())
    } else {
        ui::run(base, after("--uninstall", 1).as_deref(), has("--updated")).map_err(|e| e.message())
    };
    match result {
        Ok(()) => 0,
        Err(error) => {
            // Visible when the output is redirected, as in the tests.
            eprintln!("{error}");
            1
        }
    }
}
/// One job without a window, for scripts and tests.
fn quietly(
    base: String,
    job: impl Fn(App) -> Job,
    id: &str,
    version: Option<&str>,
) -> Result<(), String> {
    let catalog = fetch_catalog(&base)?;
    let latest = catalog.app(id).ok_or("unknown app")?;
    let app = match version {
        Some(version) if latest.versions().contains(&version) => latest.at(version),
        Some(_) => return Err("unknown version".into()),
        None => latest.clone(),
    };
    let worker = Worker::start(base, || {});
    worker.add(job(app));
    for event in &worker.events {
        match event {
            Event::Done(job, _) => {
                if let Job::Install(app) = job {
                    let mut settings = Settings::load();
                    settings.keep(latest, &app.version);
                    settings.save();
                }
                return Ok(());
            }
            Event::Failed(_, error) => return Err(error),
            Event::Cancelled(_) => return Err("cancelled".into()),
            _ => {}
        }
    }
    Err("the worker stopped".into())
}
/// The check when Windows starts: a notification if there is something new, otherwise nothing.
fn check(base: &str) {
    let settings = Settings::load();
    ui::apply_language(&settings);
    // The network may come up after the desktop.
    let catalog = [0, 20, 60, 180].into_iter().find_map(|wait| {
        std::thread::sleep(std::time::Duration::from_secs(wait));
        fetch_catalog(base).ok()
    });
    let Some(catalog) = catalog else { return };
    let mut names: Vec<String> = catalog
        .apps
        .iter()
        .filter_map(|app| {
            let now = apps::installed(app)?.version;
            let app = settings.offer(app, Some(&now));
            newer(&app.version, &now).then(|| format!("{} {}", app.name, app.version))
        })
        .collect();
    if let Some(own) = catalog
        .atoll
        .filter(|own| newer(&own.version, brand::VERSION))
    {
        names.push(format!("{} {}", brand::NAME, own.version));
    }
    if !names.is_empty() {
        let title = t("Aggiornamenti pronti", "Updates ready");
        if notice::show(title, &names.join(", ")) {
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe).spawn();
            }
        }
    }
}
