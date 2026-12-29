//! `--qa-render <folder>` draws every page with sample data, without touching the PC.
use super::*;
use std::path::Path;

fn sample(app: &mut App, versions: [Option<&str>; 2]) {
    app.cards.clear();
    for (entry, version) in app.catalog.apps.iter().zip(versions) {
        let installed = version.map(|v| Installed {
            version: v.into(),
            folder: PathBuf::new(),
        });
        app.cards.insert(
            entry.id.clone(),
            Card {
                installed,
                ..Default::default()
            },
        );
    }
    app.online = Some(Ok(()));
}
fn shot(
    app: &mut App,
    folder: &Path,
    name: &str,
    size: (f32, f32),
    scale: f32,
) -> Result<(), String> {
    (app.width, app.height) = size;
    app.painter.scale = scale;
    let (w, h) = ((size.0 * scale) as u32, (size.1 * scale) as u32);
    let picture = app.painter.attach_picture(w, h).map_err(|e| e.message())?;
    // Twice, because the light needs the areas recorded by the first pass.
    view::draw(app);
    app.painter.end();
    app.aim();
    app.advance(1.0);
    app.painter
        .attach_picture(w, h)
        .map_err(|e| e.message())
        .and_then(|picture| {
            view::draw(app);
            app.painter.end();
            Painter::save(&picture, &folder.join(format!("{name}.bmp")))
        })?;
    drop(picture);
    Ok(())
}
/// The mascot at chosen instants: a row for its start and one for each state.
fn sheet(app: &mut App, folder: &Path) -> Result<(), String> {
    const SIDE: f32 = 256.0;
    const TIMES: [f32; 5] = [0.1, 0.25, 0.42, 0.65, 0.85];
    let rows = Mood::ALL.len() as f32 + 1.0;
    let (w, h) = (SIDE * TIMES.len() as f32, SIDE * rows);
    let p = &mut app.painter;
    let picture = p
        .attach_picture(w as u32, h as u32)
        .map_err(|e| e.message())?;
    p.scale = 1.0;
    p.begin();
    for (row, state) in [None].into_iter().chain(Mood::ALL.map(Some)).enumerate() {
        for (column, share) in TIMES.into_iter().enumerate() {
            let mut m = Mascot::default();
            let run = |m: &mut Mascot, seconds: f32| {
                (0..(seconds * 100.0).round() as usize).for_each(|_| m.advance(0.01));
            };
            match state {
                None => run(&mut m, share * crate::mascot::START),
                Some(state) => {
                    run(&mut m, crate::mascot::START);
                    if state.once() {
                        m.react(state);
                    } else {
                        m.set(state);
                    }
                    run(&mut m, share * state.length());
                }
            }
            let center = ((column as f32 + 0.5) * SIDE, (row as f32 + 0.5) * SIDE);
            mascot::draw(p, &m.look(), center, SIDE);
        }
    }
    p.end();
    Painter::save(&picture, &folder.join("mascot.bmp"))
}
pub fn render(folder: &Path) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let cell = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        create(Settings::default(), "").map_err(|e| e.message())?
    };
    let app = &mut *cell.borrow_mut();
    let size = (980.0, 660.0);
    // Frames of the opening, at exact instants.
    app.time = 0.0;
    sample(app, [None, None]);
    for ms in [120u32, 220, 290, 400, 520, 700, 850, 1000] {
        (app.opening, app.time) = (ms as f32 / 1000.0, ms as f32 / 1000.0);
        app.mascot = Mascot::default();
        app.mascot.advance(app.opening);
        let picture = app
            .painter
            .attach_picture(980, 660)
            .map_err(|e| e.message())?;
        (app.width, app.height, app.painter.scale) = (size.0, size.1, 1.0);
        view::draw(app);
        app.painter.end();
        Painter::save(&picture, &folder.join(format!("opening-{ms:04}.bmp")))?;
    }
    sheet(app, folder)?;
    app.opening = scene::OPENING;
    app.time = 40.0;
    app.mascot.skip();
    let latest: Vec<String> = app.catalog.apps.iter().map(|a| a.version.clone()).collect();
    let latest = [Some(latest[0].as_str()), Some(latest[1].as_str())];
    for english in [false, true] {
        i18n::set_english(english);
        let tag = if english { "en" } else { "it" };
        let name = |page: &str| format!("{page}-{tag}");
        sample(app, [None, None]);
        shot(app, folder, &name("choose"), size, 1.5)?;
        app.hover = Some(Hit::Card(0, Do::Install));
        shot(app, folder, &name("hover"), size, 1.0)?;
        app.hover = None;
        sample(app, [Some("0.8.1"), latest[1]]);
        shot(app, folder, &name("update"), size, 1.5)?;
        shot(app, folder, &name("small"), (MIN_WIDTH, MIN_HEIGHT), 1.0)?;
        sample(app, latest);
        shot(app, folder, &name("current"), size, 1.0)?;
        app.keys = true;
        app.focus = Some(Hit::Card(1, Do::Zip));
        shot(app, folder, &name("wide"), (1600.0, 900.0), 1.0)?;
        (app.keys, app.focus) = (false, None);
        for (id, stage) in [
            ("winisland", Stage::Downloading(0.62)),
            ("winreef", Stage::Queued),
        ] {
            let card = app.cards.entry(id.into()).or_default();
            card.stage = Some(stage);
            card.progress.jump(0.62);
        }
        shot(app, folder, &name("working"), size, 1.0)?;
        sample(app, [None, Some("0.1.0")]);
        app.online = Some(Err(t(
            "Non riesco a scaricare. Controlla la connessione e riprova.",
            "The download failed. Check the connection and try again.",
        )
        .into()));
        let text = t(
            "Nella cartella dell'app c'è già una copia che Atoll non ha installato. Spostala e riprova.",
            "The app's folder already holds a copy that Atoll did not install. Move it and try again.",
        );
        app.cards.entry("winisland".into()).or_default().error = Some(text.into());
        shot(app, folder, &name("offline"), size, 1.0)?;
        sample(app, latest);
        app.fade.jump(1.0);
        app.panel = true;
        shot(app, folder, &name("settings"), size, 1.0)?;
        app.panel = false;
        app.ask = Some(Ask::Remove(app.catalog.apps[1].clone().into()));
        shot(app, folder, &name("remove"), size, 1.0)?;
        app.ask = None;
    }
    // Without animations each state is a still pose; without the mascot the plain reef is back.
    app.system_motion = false;
    for state in Mood::ALL {
        app.demo = Some(state);
        shot(
            app,
            folder,
            &format!("still-{state:?}").to_lowercase(),
            size,
            1.0,
        )?;
    }
    (app.system_motion, app.demo) = (true, None);
    app.settings.mascot = false;
    shot(app, folder, "no-mascot", size, 1.0)?;
    app.settings.mascot = true;
    // The versions of an app, and one picked that is older than the one installed.
    for english in [false, true] {
        i18n::set_english(english);
        let tag = if english { "en" } else { "it" };
        sample(app, latest);
        app.hover = Some(Hit::Version(1));
        app.menu = Some(0);
        shot(app, folder, &format!("versions-{tag}"), size, 1.5)?;
        app.pick(1);
        (app.hover, app.focus) = (None, None);
        shot(app, folder, &format!("older-{tag}"), size, 1.0)?;
    }
    // The news, still and while a slide gives way to the next.
    let news = app.catalog.news().ok_or("no news")?;
    for slide in &news.slides {
        let file = slide.picture.as_ref().map(|p| &p.package.url);
        if let Some(Ok(png)) = file.map(std::fs::read) {
            app.painter.picture(&view::news_key(&slide.app), &png);
        }
    }
    for english in [false, true] {
        i18n::set_english(english);
        let tag = if english { "en" } else { "it" };
        sample(app, latest);
        for index in 0..news.slides.len() {
            app.news = None;
            app.show_news(news.clone());
            app.carousel.open.jump(1.0);
            (app.carousel.index, app.carousel.time) = (index, 1.0);
            let small = (MIN_WIDTH, MIN_HEIGHT);
            let (page, scale) = if index == 1 {
                (small, 1.0)
            } else {
                (size, 1.5)
            };
            shot(app, folder, &format!("news-{index}-{tag}"), page, scale)?;
        }
    }
    app.carousel.go(0, true);
    app.carousel.shift.jump(-0.4);
    shot(app, folder, "news-moving", size, 1.0)?;
    app.news = None;
    // A longer catalogue, to see the list scroll.
    let entry = app.catalog.apps[1].clone();
    for n in 0..5 {
        let mut more = entry.clone();
        (more.id, more.name) = (format!("sample{n}"), format!("Sample {n}"));
        app.catalog.apps.push(more);
    }
    app.scroll.jump(90.0);
    shot(app, folder, "many", size, 1.0)
}
