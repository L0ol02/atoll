//! Drawing of every page. Each control records the area that answers the pointer.
use super::{
    glyph::{glyph, mark, Glyph},
    paint::Align,
    scene::{entrance, Scene},
    theme::*,
    *,
};
use crate::i18n::size;

const MARGIN: f32 = 16.0;
pub const TITLE: f32 = 52.0;
/// Bottom of the headline area.
const HERO: f32 = 206.0;
const CARD: f32 = 186.0;
const GAP: f32 = 10.0;
const FOOTER: f32 = 34.0;
/// Height of the news.
const BANNER: f32 = 104.0;

pub fn list_area(app: &App) -> Rect {
    let top = HERO + (BANNER + GAP) * open(app);
    rect(
        MARGIN,
        top,
        app.width - 2.0 * MARGIN,
        app.height - top - FOOTER,
    )
}
/// How far the banner of the news is open.
fn open(app: &App) -> f32 {
    match app.news {
        Some(_) => app.carousel.open.at.clamp(0.0, 1.0),
        None => 0.0,
    }
}
pub fn banner(app: &App) -> Rect {
    let width = app.width - 2.0 * MARGIN;
    rect(MARGIN, HERO, width, BANNER * open(app))
}
/// Name of the picture of a slide, apart from the icon of the same app.
pub fn news_key(app: &str) -> String {
    format!("news:{app}")
}
/// Place in the catalogue of the app a slide is about.
pub fn slide_app(app: &App, slide: usize) -> Option<usize> {
    let id = &app.news.as_ref()?.slides.get(slide)?.app;
    app.catalog.apps.iter().position(|a| a.id == *id)
}
/// Top and bottom of a card inside the list.
pub fn card_span(_: &App, index: usize) -> (f32, f32) {
    let top = (index / 2) as f32 * (CARD + GAP);
    (top, top + CARD)
}
fn push(app: &mut App, r: Rect, radius: f32, hit: Hit) {
    app.hits.push((r, radius, hit));
}
fn hovered(app: &App, hit: Hit) -> bool {
    app.hover == Some(hit)
}
/// How much a control shrinks while it is held down.
fn squeeze(app: &App, hit: Hit) -> f32 {
    if app.pressed == Some(hit) && hovered(app, hit) {
        1.5
    } else {
        0.0
    }
}
pub fn draw(app: &mut App) {
    app.hits.clear();
    app.painter.begin();
    Scene {
        width: app.width,
        height: app.height,
        time: app.time,
        opening: app.opening,
        pulse: app.pulse,
        accent: app.accent(),
        mascot: app.settings.mascot.then(|| app.figure()),
    }
    .draw(&mut app.painter);
    let modal = app.modal();
    title(app);
    hero(app);
    news(app, !modal);
    cards(app, !modal);
    footer(app);
    if !modal {
        focus_ring(app);
    }
    if app.panel {
        settings(app);
    }
    if let Some(index) = app.menu {
        versions(app, index);
    }
    if app.ask.is_some() {
        question(app);
    }
    if modal {
        focus_ring(app);
    }
    app.painter.opacity = 1.0;
    if app.square && !app.maximized {
        let pixel = 1.0 / app.painter.scale;
        app.painter
            .outline(rect(0.0, 0.0, app.width, app.height), 0.0, RIM, pixel);
    }
}
/// The light lies above the background of a surface and below its controls.
fn light(app: &App) {
    let alpha = app.light.alpha.at.clamp(0.0, 1.0);
    if alpha > 0.01 {
        let [l, t, r, b] = app.light.sides.map(|s| s.at);
        let color = wash(app.look.tint, app.look.strength * alpha);
        app.painter
            .fill(rect(l, t, r - l, b - t), app.light.radius, color);
    }
}
fn focus_ring(app: &App) {
    let Some(focus) = app.focus.filter(|_| app.keys) else {
        return;
    };
    if let Some((r, radius, _)) = app.hits.iter().rev().find(|h| h.2 == focus) {
        if r.w > 0.0 {
            app.painter
                .outline(r.inset(-3.5), radius + 3.5, app.accent(), 1.5);
        }
    }
}
/// Round button with an icon only.
fn icon_button(app: &mut App, r: Rect, kind: Glyph, hit: Hit, color: u32) {
    let press = squeeze(app, hit);
    let lit = hovered(app, hit);
    if lit && hit == Hit::Close {
        app.painter.fill(r.inset(press), r.h / 2.0, CLOSE);
    }
    let side = 20.0 - press * 4.0 / 3.0 + if lit { 1.0 } else { 0.0 };
    glyph(
        &app.painter,
        kind,
        r.center(),
        side,
        if lit { WHITE } else { color },
    );
    push(app, r, r.h / 2.0, hit);
}
#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Plain,
    /// The likely choice of a card.
    Accent,
    /// Filled: one for each page.
    Primary,
    Danger,
}
fn button_width(app: &App, label: &str, padding: f32) -> f32 {
    app.painter.width(label, 11, true) + 2.0 * padding
}
fn button(app: &mut App, r: Rect, label: &str, hit: Hit, tone: Tone) {
    let shape = r.inset(squeeze(app, hit));
    let accent = app.accent();
    let filled = match tone {
        Tone::Primary => Some(accent),
        Tone::Danger => Some(RED),
        _ => None,
    };
    let (fill, ink) = match filled {
        Some(color) => {
            let lit = if hovered(app, hit) {
                mix(color, WHITE, 0.22)
            } else {
                color
            };
            (lit, ink_on(color))
        }
        None if tone == Tone::Accent => (wash(accent, 0.24), WHITE),
        None => (veil(0.075), WHITE),
    };
    app.painter.fill(shape, 14.0, fill);
    app.painter.text(label, r, 11, true, ink, Align::Center);
    push(app, r, 14.0, hit);
}
fn title(app: &mut App) {
    let shown = entrance(app.opening, 0);
    app.painter.opacity = shown;
    if !app.modal() {
        let list = app.light.target.is_some_and(|r| r.y >= HERO);
        if !list {
            light(app);
        }
    }
    mark(&app.painter, MARGIN, 14.0, 24.0);
    app.painter.text(
        brand::NAME,
        rect(MARGIN + 32.0, 10.0, 90.0, 32.0),
        15,
        true,
        WHITE,
        Align::Left,
    );
    if brand::PREVIEW && app.settings.mascot {
        reactions(app);
    }
    let frame = if app.maximized {
        Glyph::Restore
    } else {
        Glyph::Maximize
    };
    let mut x = app.width - MARGIN + 4.0;
    for (kind, hit, gap) in [
        (Glyph::Close, Hit::Close, 0.0),
        (frame, Hit::Maximize, 0.0),
        (Glyph::Minimize, Hit::Minimize, 14.0),
        (Glyph::Settings, Hit::Settings, 0.0),
        (Glyph::Refresh, Hit::Refresh, 0.0),
    ] {
        x -= 32.0;
        let color = if hit == Hit::Close { CLOSE } else { MUTED };
        icon_button(app, rect(x, 11.0, 30.0, 30.0), kind, hit, color);
        x -= gap;
    }
    // They were placed from the right; the keyboard moves from the left.
    app.hits.reverse();
    app.painter.opacity = 1.0;
}
/// In a preview, the reactions that would need a real download or a real fault.
fn reactions(app: &mut App) {
    let names = [
        (Mood::Hover, t("Puntatore", "Pointer")),
        (Mood::Thinking, t("Pensa", "Thinks")),
        (Mood::Working, t("Lavora", "Works")),
        (Mood::Success, t("Riuscito", "Success")),
        (Mood::Error, t("Errore", "Error")),
        (Mood::Sleeping, t("Dorme", "Sleeps")),
        (Mood::Idle, t("Riposo", "Rests")),
    ];
    let mut x = MARGIN + 92.0;
    for (mood, name) in names {
        let width = button_width(app, name, 9.0);
        let r = rect(x, 14.0, width, 24.0);
        let on = app.demo == Some(mood);
        app.painter.fill(
            r.inset(squeeze(app, Hit::Try(mood))),
            12.0,
            if on {
                wash(app.accent(), 0.24)
            } else {
                veil(0.075)
            },
        );
        app.painter.text(name, r, 11, true, WHITE, Align::Center);
        push(app, r, 12.0, Hit::Try(mood));
        x += width + 4.0;
    }
}
fn hero_words(app: &App) -> (String, String) {
    let own = app.own_update();
    let count = app.updates() + usize::from(own.is_some());
    if app.busy() {
        let name = app
            .catalog
            .apps
            .iter()
            .find(|a| matches!(app.stage(&a.id), Some(s) if s != Stage::Queued));
        let note = match (name, app.stage(apps::SELF_ID)) {
            (Some(entry), _) => entry.name.clone(),
            (None, Some(Stage::Downloading(share))) => format!("Atoll · {:.0}%", share * 100.0),
            (None, Some(_)) => t(
                "Atoll si aggiorna e si riapre da solo.",
                "Atoll updates itself and opens again.",
            )
            .into(),
            _ => String::new(),
        };
        return (t("Un momento…", "One moment…").into(), note);
    }
    if let Some(Err(error)) = &app.online {
        let head = t(
            "Catalogo non raggiungibile",
            "The catalogue is out of reach",
        );
        return (head.into(), error.clone());
    }
    if count > 0 {
        let head = match count {
            1 => t("1 aggiornamento pronto", "1 update ready").to_string(),
            n => format!("{n} {}", t("aggiornamenti pronti", "updates ready")),
        };
        let mut names: Vec<String> = app
            .catalog
            .apps
            .iter()
            .filter(|a| app.has_update(a))
            .map(|a| format!("{} {}", a.name, app.offered(a).version))
            .collect();
        names.extend(own.map(|o| format!("Atoll {}", o.version)));
        return (head, names.join(" · "));
    }
    if app.installed_count() == 0 {
        return (
            t("Scegli le tue app", "Choose your apps").into(),
            t(
                "Installale, e Atoll le terrà aggiornate. Oppure scarica lo ZIP portatile, da usare senza installare nulla.",
                "Install them and Atoll keeps them up to date. Or download the portable ZIP, to use without installing anything.",
            )
            .into(),
        );
    }
    if app.online.is_none() {
        return (
            t("Bentornato", "Welcome back").into(),
            t("Cerco gli aggiornamenti…", "Looking for updates…").into(),
        );
    }
    let total = app.catalog.apps.len();
    (
        t("Tutto aggiornato", "Everything is up to date").into(),
        if i18n::english() {
            format!("{} of {total} apps installed", app.installed_count())
        } else {
            format!("{} app su {total} installate", app.installed_count())
        },
    )
}
fn hero(app: &mut App) {
    let shown = entrance(app.opening, 1);
    let (head, note) = hero_words(app);
    let left = MARGIN + 8.0;
    let room = app.width - left - 300.0;
    let down = 10.0 * (1.0 - shown);
    app.painter.opacity = shown;
    app.painter.text(
        &head,
        rect(left, 60.0 + down, room, 48.0),
        34,
        false,
        WHITE,
        Align::Left,
    );
    let place = rect(left, 112.0 + down, room.min(440.0), 36.0);
    app.painter.paragraph(&note, place, 12, false, MUTED);
    let label = match app.main() {
        Main::Nothing => "",
        Main::Retry => t("Riprova", "Try again"),
        Main::InstallAll => t("Installa tutto", "Install everything"),
        Main::UpdateAll if app.updates() == 0 => t("Aggiorna Atoll", "Update Atoll"),
        Main::UpdateAll => t("Aggiorna tutto", "Update everything"),
    };
    if !label.is_empty() {
        let width = button_width(app, label, 20.0);
        button(
            app,
            rect(left, 158.0 + down, width, 34.0),
            label,
            Hit::Main,
            Tone::Primary,
        );
    }
    app.painter.opacity = 1.0;
}
/// One slide for each app: its picture in motion, what is new, and what can be done now.
fn news(app: &mut App, lit: bool) {
    let r = banner(app);
    let Some(news) = app.news.clone().filter(|_| r.h > 1.0) else {
        app.painter.rest(&[]);
        return;
    };
    let shown = r.h / BANNER;
    app.painter.opacity = shown;
    let radius = 18.0f32.min(r.h / 2.0);
    app.painter.fill(r, radius, wash(FLOAT, 0.84));
    app.painter.clip(r);
    let (index, past) = (app.carousel.index, app.carousel.past);
    let shift = app.carousel.shift.at;
    let keys = [index, past.0].map(|i| news.slides.get(i).map(|s| news_key(&s.app)));
    let keep: Vec<&str> = keys.iter().flatten().map(String::as_str).collect();
    app.painter
        .rest(&keep[..if shift == 0.0 { 1 } else { keep.len() }]);
    let place = |x: f32| rect(r.x + x * r.w, r.y, r.w, BANNER);
    if shift != 0.0 {
        slide(app, &news, past.0, past.1, place(shift - shift.signum()));
    }
    slide(app, &news, index, app.carousel.time, place(shift));
    app.painter.opacity = shown;
    // The controls stay in place while the slides pass.
    let what = slide_app(app, index).and_then(|i| {
        let entry = &app.catalog.apps[i];
        let installed = app.card(&entry.id).is_some_and(|c| c.installed.is_some());
        match (app.stage(&entry.id), installed, app.has_update(entry)) {
            (Some(_), ..) => None,
            (_, false, _) => Some((t("Installa", "Install"), Do::Install)),
            (_, _, true) => Some((t("Aggiorna", "Update"), Do::Install)),
            _ => Some((t("Apri", "Open"), Do::Open)),
        }
    });
    if lit
        && app
            .light
            .target
            .is_some_and(|l| l.y >= r.y && l.y < r.bottom())
    {
        light(app);
    }
    if let Some((label, what)) = what {
        // Out of the way while a text passes under it.
        app.painter.opacity = shown * (1.0 - shift.abs()).max(0.0);
        let width = button_width(app, label, 16.0);
        let place = rect(r.right() - 16.0 - width, r.y + 38.0, width, 32.0);
        button(app, place, label, Hit::SlideButton(what), Tone::Accent);
        app.painter.opacity = shown;
    }
    let count = news.slides.len();
    if count > 1 {
        for i in 0..count {
            let x = r.right() - 24.0 - (count - 1 - i) as f32 * 16.0;
            let hit = Hit::Slide(i);
            let (size, color) = match (i == index, hovered(app, hit)) {
                (true, _) => (3.6, WHITE),
                (_, true) => (3.2, MUTED),
                _ => (2.8, FAINT),
            };
            app.painter.dot(x, r.y + 88.0, size, color);
            push(app, rect(x - 8.0, r.y + 78.0, 16.0, 20.0), 8.0, hit);
        }
    }
    let place = rect(r.right() - 36.0, r.y + 7.0, 26.0, 26.0);
    icon_button(app, place, Glyph::Close, Hit::CloseNews, MUTED);
    app.painter.unclip();
    app.painter.opacity = 1.0;
}
fn slide(app: &App, news: &News, index: usize, time: f32, r: Rect) {
    let Some(slide) = news.slides.get(index) else {
        return;
    };
    let p = &app.painter;
    let picture = rect(r.x + 20.0, r.y + 6.0, 92.0, 92.0);
    if let Some(tint) = slide.tint() {
        p.glow(picture.center(), 130.0, 68.0, wash(tint, 0.34));
    }
    let drawn = slide.picture.as_ref().is_some_and(|sheet| {
        let frame = if app.motion() {
            sheet.frame(time)
        } else {
            sheet.still()
        };
        p.frame(&news_key(&slide.app), sheet.columns, frame, picture)
    });
    if !drawn {
        p.image(&slide.app, picture.inset(16.0));
    }
    let x = picture.right() + 18.0;
    let width = r.right() - x - 150.0;
    let line = |y: f32, h: f32| rect(x, r.y + y, width, h);
    let accent = app.accent();
    let about = t(&slide.about.it, &slide.about.en);
    p.text(about, line(13.0, 16.0), 10, true, accent, Align::Left);
    let title = t(&slide.title.it, &slide.title.en);
    p.text(title, line(29.0, 24.0), 15, true, WHITE, Align::Left);
    let text = t(&slide.text.it, &slide.text.en);
    p.paragraph(text, line(55.0, 38.0), 12, false, MUTED);
}
fn cards(app: &mut App, lit: bool) {
    let area = list_area(app);
    let count = app.catalog.apps.len();
    app.content = card_span(app, count.max(1) - 1).1;
    app.clamp_scroll();
    if count == 0 {
        let text = t("Le app compariranno qui.", "Apps will appear here.");
        app.painter
            .text(text, area, 12, false, MUTED, Align::Center);
        return;
    }
    let width = (area.w - GAP) / 2.0;
    let scrolls = app.content > area.h;
    if scrolls {
        app.painter.clip(rect(0.0, area.y, app.width, area.h));
    }
    let places: Vec<Rect> = (0..count)
        .map(|i| {
            let top = area.y + card_span(app, i).0 - app.scroll.at;
            rect(area.x + (i % 2) as f32 * (width + GAP), top, width, CARD)
        })
        .collect();
    for (i, r) in places.iter().enumerate() {
        app.painter.opacity = entrance(app.opening, 2 + i.min(4));
        let r = rect(r.x, r.y + 14.0 * (1.0 - app.painter.opacity), r.w, r.h);
        app.painter.fill(r, 18.0, wash(FLOAT, 0.84));
        app.painter.fill(r, 18.0, veil(0.018));
    }
    app.painter.opacity = 1.0;
    if lit && app.light.target.is_some_and(|r| r.y >= area.y) {
        light(app);
    }
    let first = app.hits.len();
    for (i, r) in places.into_iter().enumerate() {
        let shown = entrance(app.opening, 2 + i.min(4));
        app.painter.opacity = shown;
        let drawn = rect(r.x, r.y + 14.0 * (1.0 - shown), r.w, r.h);
        if drawn.bottom() > area.y - 40.0 && drawn.y < area.bottom() + 40.0 {
            card(app, i, drawn);
        } else {
            // Out of view, but the keyboard can still move to it.
            push(app, rect(0.0, 0.0, 0.0, 0.0), 0.0, Hit::Card(i, Do::Zip));
        }
    }
    app.painter.opacity = 1.0;
    if scrolls {
        app.painter.unclip();
        for (r, _, _) in &mut app.hits[first..] {
            let bottom = r.bottom().min(area.bottom());
            r.y = r.y.max(area.y);
            r.h = (bottom - r.y).max(0.0);
        }
        let length = (area.h * area.h / app.content).max(28.0);
        let travel = app.scroll.at / (app.content - area.h) * (area.h - length);
        let bar = rect(area.right() + 6.0, area.y + travel, 4.0, length);
        app.painter.fill(bar, 2.0, veil(0.25));
    }
}
fn pill(app: &App, right: f32, y: f32, label: &str, color: u32) {
    let width = app.painter.width(label, 11, true) + 30.0;
    let r = rect(right - width, y, width, 22.0);
    app.painter.fill(r, 11.0, wash(color, 0.17));
    app.painter.dot(r.x + 12.0, r.y + 11.0, 3.0, color);
    app.painter.text(
        label,
        rect(r.x + 20.0, r.y, width - 26.0, 22.0),
        11,
        true,
        color,
        Align::Left,
    );
}
fn card(app: &mut App, index: usize, r: Rect) {
    let several = !app.catalog.apps[index].older.is_empty();
    let entry = app.offered(&app.catalog.apps[index]);
    let empty = Card::default();
    let (installed, stage, error, zip, progress) = {
        let card = app.card(&entry.id).unwrap_or(&empty);
        (
            card.installed.clone(),
            card.stage,
            card.error.clone(),
            card.zip.clone(),
            card.progress.at,
        )
    };
    let update = app.has_update(&app.catalog.apps[index]);
    // Another version was picked, and it is not an update.
    let other = !update
        && installed
            .as_ref()
            .is_some_and(|i| i.version != entry.version && several);
    let icon = rect(r.x + 16.0, r.y + 16.0, 52.0, 52.0);
    if !app.painter.image(&entry.id, icon) {
        app.painter.fill(icon, 14.0, veil(0.075));
        glyph(&app.painter, Glyph::App, icon.center(), 26.0, FAINT);
    }
    let x = icon.right() + 14.0;
    let accent = app.accent();
    let state = match (&installed, update) {
        (Some(_), true) => Some((t("Da aggiornare", "Update ready"), accent)),
        (Some(_), false) => Some((t("Installata", "Installed"), GREEN)),
        _ => None,
    };
    if let Some((label, color)) = state {
        pill(app, r.right() - 14.0, r.y + 18.0, label, color);
    }
    let name = rect(x, r.y + 18.0, r.right() - x - 140.0, 24.0);
    app.painter
        .text(&entry.name, name, 15, true, WHITE, Align::Left);
    let version = match &installed {
        Some(i) if update || other => format!("{}  →  {}", i.version, entry.version),
        Some(i) => i.version.clone(),
        None => format!("{} · {}", entry.version, size(entry.installer().size)),
    };
    let line = rect(
        x,
        r.y + if several { 44.0 } else { 42.0 },
        r.w - 100.0,
        18.0,
    );
    if several && stage.is_none() {
        let hit = Hit::Versions(index);
        let width = app.painter.width(&version, 11, false) + 38.0;
        let place = rect(x - 9.0, line.y - 2.0, width, 23.0);
        app.painter
            .fill(place.inset(squeeze(app, hit)), 11.5, veil(0.075));
        app.painter
            .text(&version, line, 11, false, WHITE, Align::Left);
        let middle = (place.right() - 14.0, place.center().1);
        glyph(&app.painter, Glyph::Down, middle, 13.0, MUTED);
        push(app, place, 11.5, hit);
    } else {
        app.painter
            .text(&version, line, 11, false, MUTED, Align::Left);
    }
    let body = rect(r.x + 16.0, r.y + 80.0, r.w - 32.0, 51.0);
    match (&error, stage) {
        (Some(text), None) => {
            glyph(
                &app.painter,
                Glyph::Warning,
                (body.x + 8.0, body.y + 8.5),
                16.0,
                RED,
            );
            let place = rect(body.x + 24.0, body.y, body.w - 24.0, body.h);
            app.painter.paragraph(text, place, 12, false, RED);
        }
        _ => app
            .painter
            .paragraph(t(&entry.about.it, &entry.about.en), body, 12, false, MUTED),
    }
    let foot = r.bottom() - 46.0;
    if let Some(stage) = stage {
        working(
            app,
            index,
            stage,
            progress,
            rect(r.x + 16.0, foot, r.w - 32.0, 32.0),
        );
        return;
    }
    let mut x = r.x + 14.0;
    let mut place = |app: &mut App, label: &str, what: Do, tone: Tone| {
        let width = button_width(app, label, 14.0);
        button(
            app,
            rect(x, foot, width, 32.0),
            label,
            Hit::Card(index, what),
            tone,
        );
        x += width + 6.0;
    };
    match (&installed, update) {
        (None, _) => place(app, t("Installa", "Install"), Do::Install, Tone::Accent),
        (Some(_), true) => {
            place(app, t("Aggiorna", "Update"), Do::Install, Tone::Accent);
            place(app, t("Apri", "Open"), Do::Open, Tone::Plain);
        }
        (Some(_), false) if other => {
            let label = format!("{} {}", t("Installa", "Install"), entry.version);
            place(app, &label, Do::Install, Tone::Accent);
            place(app, t("Apri", "Open"), Do::Open, Tone::Plain);
        }
        (Some(_), false) => place(app, t("Apri", "Open"), Do::Open, Tone::Accent),
    }
    if zip.is_some() {
        place(
            app,
            t("Mostra lo ZIP", "Show the ZIP"),
            Do::ShowZip,
            Tone::Plain,
        );
    } else {
        place(
            app,
            t("ZIP portatile", "Portable ZIP"),
            Do::Zip,
            Tone::Plain,
        );
    }
    if installed.is_some() {
        place(app, t("Disinstalla", "Uninstall"), Do::Remove, Tone::Plain);
    }
}
fn working(app: &mut App, index: usize, stage: Stage, progress: f32, r: Rect) {
    let (label, share) = match stage {
        Stage::Queued => (t("In coda", "Waiting").to_string(), 0.0),
        Stage::Downloading(_) => {
            let label = t("Scarico", "Downloading");
            (format!("{label} · {:.0}%", progress * 100.0), progress)
        }
        Stage::Installing => (t("Installo…", "Installing…").into(), 1.0),
        Stage::Removing => (t("Disinstallo…", "Uninstalling…").into(), 1.0),
    };
    let stoppable = matches!(stage, Stage::Queued | Stage::Downloading(_));
    let mut width = r.w;
    if stoppable {
        let cancel = t("Annulla", "Cancel");
        let w = button_width(app, cancel, 14.0);
        let place = rect(r.right() - w, r.y, w, r.h);
        button(
            app,
            place,
            cancel,
            Hit::Card(index, Do::Cancel),
            Tone::Plain,
        );
        width -= w + 14.0;
    }
    app.painter.text(
        &label,
        rect(r.x, r.y, width, 16.0),
        11,
        true,
        WHITE,
        Align::Left,
    );
    let track = rect(r.x, r.y + 22.0, width, 5.0);
    app.painter.fill(track, 2.5, veil(0.10));
    if share > 0.0 {
        let done = rect(track.x, track.y, (track.w * share.min(1.0)).max(5.0), 5.0);
        app.painter.fill(done, 2.5, app.accent());
    }
}
fn hint(app: &App) -> String {
    let words = |it, en| t(it, en).to_string();
    match app.hover.or(app.focus.filter(|_| app.keys)) {
        Some(Hit::Refresh) => words("Controlla gli aggiornamenti · F5", "Check for updates · F5"),
        Some(Hit::Settings) => words("Impostazioni", "Settings"),
        Some(Hit::Try(_)) => words(
            "Solo in questa prova: mostra la reazione senza fare nulla",
            "Only in this preview: plays the reaction and does nothing else",
        ),
        Some(Hit::Slide(_)) => words("Mostra questa novità", "Show this one"),
        Some(Hit::CloseNews) => words(
            "Chiudi: ricompare solo quando ci sarà qualcosa di nuovo",
            "Close: it comes back only when there is something new",
        ),
        Some(Hit::Versions(_)) => words("Scegli la versione", "Choose the version"),
        Some(Hit::Card(i, what)) => {
            let entry = app.offered(&app.catalog.apps[i.min(app.catalog.apps.len() - 1)]);
            match what {
                Do::Install => words(
                    "Installa per il tuo utente, senza permessi di amministratore",
                    "Installs for your user, with no administrator rights",
                ),
                Do::Zip => format!(
                    "{} · {}",
                    t(
                        "Salva lo ZIP da estrarre dove vuoi",
                        "Saves a ZIP to extract anywhere"
                    ),
                    size(entry.portable.size)
                ),
                Do::ShowZip => words("Apri la cartella dello ZIP", "Open the ZIP's folder"),
                Do::Remove => words(
                    "Le preferenze dell'app restano",
                    "The app's settings are kept",
                ),
                Do::Open => format!("{} {}", t("Apri", "Open"), entry.name),
                Do::Cancel => words("Interrompi il download", "Stop the download"),
            }
        }
        _ => words(
            "Ogni download è confrontato con l'impronta pubblicata prima di essere usato",
            "Every download is checked against its published fingerprint before use",
        ),
    }
}
fn footer(app: &mut App) {
    let r = rect(MARGIN, app.height - 28.0, app.width - 2.0 * MARGIN, 24.0);
    app.painter.opacity = entrance(app.opening, 4);
    match &app.message {
        Some(text) => app
            .painter
            .text(text, r, 10, true, app.accent(), Align::Center),
        None => app
            .painter
            .text(&hint(app), r, 10, false, MUTED, Align::Center),
    }
    app.painter.opacity = 1.0;
}
/// Darkens the page and leaves only the panel to answer.
fn panel(app: &mut App, width: f32, height: f32) -> Rect {
    let shown = app.fade.at.clamp(0.0, 1.0);
    app.hits.clear();
    let page = rect(0.0, 0.0, app.width, app.height);
    app.painter
        .fill(page, 0.0, wash(BLACK, 165.0 / 255.0 * shown));
    push(app, page, 0.0, Hit::Shade);
    let r = rect(
        (app.width - width) / 2.0,
        (app.height - height) / 2.0 + 10.0 * (1.0 - shown),
        width,
        height,
    );
    app.painter.opacity = shown;
    app.painter.fill(r, 26.0, FLOAT);
    app.painter.outline(r, 26.0, RIM, 1.0);
    push(app, r, 26.0, Hit::Panel);
    light(app);
    r
}
/// The versions of an app, in a list that opens under the one on its card.
fn versions(app: &mut App, index: usize) {
    const LINE: f32 = 34.0;
    let from = app.hits.iter().find(|h| h.2 == Hit::Versions(index));
    let (Some((from, ..)), Some(entry)) = (from.copied(), app.catalog.apps.get(index).cloned())
    else {
        app.menu = None;
        return;
    };
    let now = app.card(&entry.id).and_then(|c| c.installed.clone());
    let chosen = app.offered(&entry).version;
    let mut list = entry.versions();
    // As many as fit in the smallest window.
    list.truncate(10);
    let shown = app.fade.at.clamp(0.0, 1.0);
    let height = list.len() as f32 * LINE + 12.0;
    let below = from.bottom() + 6.0;
    let y = below.min(app.height - height - 12.0) - 6.0 * (1.0 - shown);
    let r = rect(from.x, y, 236.0, height);
    app.hits.clear();
    push(app, rect(0.0, 0.0, app.width, app.height), 0.0, Hit::Shade);
    app.painter.opacity = shown;
    app.painter.fill(r, 18.0, FLOAT);
    app.painter.outline(r, 18.0, RIM, 1.0);
    push(app, r, 18.0, Hit::Panel);
    light(app);
    for (i, version) in list.into_iter().enumerate() {
        let line = rect(r.x + 6.0, r.y + 6.0 + i as f32 * LINE, r.w - 12.0, LINE);
        if version == chosen {
            app.painter.fill(line, 12.0, wash(app.accent(), 0.24));
        }
        let text = line.inset(1.0);
        let left = rect(text.x + 11.0, text.y, text.w - 22.0, text.h);
        app.painter
            .text(version, left, 12, true, WHITE, Align::Left);
        let installed = now.as_ref().is_some_and(|n| n.version == version);
        let (note, color) = match (installed, i) {
            (true, _) => (t("installata", "installed"), GREEN),
            (_, 0) => (t("la più recente", "latest"), MUTED),
            _ => ("", MUTED),
        };
        let width = app.painter.width(note, 11, false);
        let right = rect(left.right() - width, left.y, width + 2.0, left.h);
        app.painter.text(note, right, 11, false, color, Align::Left);
        push(app, line, 12.0, Hit::Version(i));
    }
    app.painter.opacity = 1.0;
}
fn question(app: &mut App) {
    let (head, note) = match &app.ask {
        Some(Ask::Remove(entry)) => (
            if i18n::english() {
                format!("Uninstall {}?", entry.name)
            } else {
                format!("Disinstallare {}?", entry.name)
            },
            t(
                "Se l'app è aperta viene chiusa. Le sue preferenze restano, così le ritrovi se la reinstalli.",
                "If the app is open it is closed. Its settings are kept, in case you install it again.",
            ),
        ),
        _ => (
            t("Disinstallare Atoll?", "Uninstall Atoll?").to_string(),
            t(
                "Le app installate restano, ma non verranno più aggiornate da qui.",
                "Installed apps stay, but they are no longer updated from here.",
            ),
        ),
    };
    let width = 400.0;
    let text = app.painter.height(note, 12, false, width - 48.0);
    let r = panel(app, width, 122.0 + text);
    app.painter.paragraph(
        &head,
        rect(r.x + 24.0, r.y + 22.0, r.w - 48.0, 23.0),
        16,
        true,
        WHITE,
    );
    app.painter.paragraph(
        note,
        rect(r.x + 24.0, r.y + 50.0, r.w - 48.0, text + 4.0),
        12,
        false,
        MUTED,
    );
    let (yes, no) = (t("Disinstalla", "Uninstall"), t("Annulla", "Cancel"));
    let (a, b) = (button_width(app, yes, 20.0), button_width(app, no, 18.0));
    let y = r.bottom() - 54.0;
    let place = rect(r.right() - 20.0 - a - 8.0 - b, y, b, 34.0);
    button(app, place, no, Hit::Dismiss, Tone::Plain);
    button(
        app,
        rect(r.right() - 20.0 - a, y, a, 34.0),
        yes,
        Hit::Confirm,
        Tone::Danger,
    );
    app.painter.opacity = 1.0;
}
fn segments(app: &mut App, right: f32, y: f32, options: &[(&str, Choice)], current: usize) {
    let widths: Vec<f32> = options
        .iter()
        .map(|o| button_width(app, o.0, 11.0))
        .collect();
    let total = widths.iter().sum::<f32>() + 6.0;
    let mut x = right - total;
    app.painter.fill(rect(x, y, total, 32.0), 16.0, veil(0.065));
    x += 3.0;
    for (i, ((label, choice), width)) in options.iter().zip(widths).enumerate() {
        let r = rect(x, y + 3.0, width, 26.0);
        if i == current {
            app.painter.fill(r, 13.0, wash(app.accent(), 0.24));
        }
        let hit = Hit::Choice(*choice);
        let color = if i == current || hovered(app, hit) {
            WHITE
        } else {
            MUTED
        };
        app.painter.text(label, r, 11, true, color, Align::Center);
        push(app, r, 13.0, hit);
        x += width;
    }
}
fn switch(app: &mut App, right: f32, y: f32, on: bool, choice: Choice) {
    let r = rect(right - 44.0, y + 4.0, 44.0, 26.0);
    let accent = app.accent();
    app.painter
        .fill(r, 13.0, if on { accent } else { veil(0.14) });
    let x = if on { r.right() - 13.0 } else { r.x + 13.0 };
    app.painter
        .dot(x, r.y + 13.0, 9.0, if on { INK } else { WHITE });
    push(app, r, 13.0, Hit::Choice(choice));
}
fn settings(app: &mut App) {
    let here = apps::own_version().is_some();
    let r = panel(app, 480.0, 433.0);
    let head = rect(r.x + 24.0, r.y + 18.0, 300.0, 26.0);
    app.painter.text(
        t("Impostazioni", "Settings"),
        head,
        18,
        true,
        WHITE,
        Align::Left,
    );
    icon_button(
        app,
        rect(r.right() - 48.0, r.y + 16.0, 30.0, 30.0),
        Glyph::Close,
        Hit::Dismiss,
        MUTED,
    );
    let row = |i: usize| r.y + 62.0 + i as f32 * 43.0;
    let right = r.right() - 24.0;
    let folder = app
        .settings
        .downloads()
        .map_or(String::new(), |f| f.display().to_string());
    for (i, (label, note)) in [
        (t("Lingua", "Language"), ""),
        (t("Colore", "Colour"), ""),
        (
            t("Ingrandimento", "Zoom"),
            t("Anche con Ctrl + rotellina", "Also with Ctrl + wheel"),
        ),
        (t("Cartella degli ZIP", "ZIP folder"), folder.as_str()),
        (
            t("Animazioni", "Animations"),
            t("Mare, molle e apertura", "Sea, springs and opening"),
        ),
        (
            t("Mascotte", "Mascot"),
            t(
                "Accanto al titolo, reagisce a quello che fa Atoll",
                "Beside the headline, it reacts to what Atoll does",
            ),
        ),
        (
            t("Avvisami degli aggiornamenti", "Tell me about updates"),
            t(
                "Un controllo all'avvio di Windows",
                "One check when Windows starts",
            ),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let y = row(i);
        let (top, height) = if note.is_empty() {
            (y, 34.0)
        } else {
            (y + 1.0, 18.0)
        };
        app.painter.text(
            label,
            rect(r.x + 24.0, top, 220.0, height),
            12,
            false,
            WHITE,
            Align::Left,
        );
        app.painter.text(
            note,
            rect(r.x + 24.0, y + 18.0, 300.0, 14.0),
            10,
            false,
            MUTED,
            Align::Left,
        );
    }
    let language = ["auto", "it", "en"]
        .iter()
        .position(|l| *l == app.settings.language);
    let names = [
        ("Auto", Choice::Language(0)),
        ("Italiano", Choice::Language(1)),
        ("English", Choice::Language(2)),
    ];
    segments(app, right, row(0) + 1.0, &names, language.unwrap_or(0));
    // Following WinIsland is a choice only if there is something to follow.
    let follows = app.settings.follow_island && app.look.accent.is_some();
    if app.look.accent.is_some() {
        let label = t("Come WinIsland", "Like WinIsland");
        let place = rect(right - 262.0, row(1) + 2.0, 126.0, 30.0);
        let tone = if follows { Tone::Accent } else { Tone::Plain };
        button(app, place, label, Hit::Choice(Choice::Follow), tone);
    }
    for (i, color) in ACCENTS.into_iter().enumerate() {
        let (x, y) = (right - 13.0 - (3 - i) as f32 * 32.0, row(1) + 17.0);
        if !follows && app.settings.accent == i {
            app.painter.ring(x, y, 12.0, color, 1.8);
        }
        app.painter.dot(x, y, 8.0, color);
        push(
            app,
            rect(x - 16.0, y - 16.0, 32.0, 32.0),
            16.0,
            Hit::Choice(Choice::Accent(i)),
        );
    }
    let y = row(2) + 1.0;
    let zoom = format!("{:.0}%", app.painter.scale / app.dpi * 100.0);
    for (x, sign, step) in [(right - 132.0, "–", -1), (right - 32.0, "+", 1)] {
        let place = rect(x, y, 32.0, 32.0);
        app.painter.fill(place, 16.0, veil(0.12));
        app.painter
            .text(sign, place, 16, false, WHITE, Align::Center);
        push(app, place, 16.0, Hit::Choice(Choice::Zoom(step)));
    }
    let place = rect(right - 98.0, y, 64.0, 32.0);
    app.painter
        .text(&zoom, place, 13, true, WHITE, Align::Center);
    push(app, place, 14.0, Hit::Choice(Choice::Zoom(0)));
    let label = t("Cambia…", "Change…");
    let width = button_width(app, label, 14.0);
    let place = rect(right - width, row(3) + 1.0, width, 32.0);
    button(app, place, label, Hit::Choice(Choice::Folder), Tone::Plain);
    switch(
        app,
        right,
        row(4),
        app.settings.animations,
        Choice::Animations,
    );
    switch(app, right, row(5), app.settings.mascot, Choice::Mascot);
    switch(app, right, row(6), app.starts, Choice::Startup);
    let y = r.bottom() - 54.0;
    let version = format!("Atoll {}", brand::VERSION);
    app.painter.text(
        &version,
        rect(r.x + 24.0, y, 200.0, 34.0),
        11,
        false,
        MUTED,
        Align::Left,
    );
    if here {
        let label = t("Disinstalla Atoll…", "Uninstall Atoll…");
        let width = button_width(app, label, 14.0);
        let place = rect(right - width, y, width, 32.0);
        button(
            app,
            place,
            label,
            Hit::Choice(Choice::RemoveAtoll),
            Tone::Plain,
        );
    }
    app.painter.opacity = 1.0;
}
