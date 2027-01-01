<img src="assets/icon.png" width="96" alt="Atoll logo">

# Atoll

One window to install, update and remove the apps of the suite on Windows 10 and 11.

- **Choose** which apps to install, or save any of them as a portable ZIP.
- **Pick a version** from the list on an app's card. The latest is already selected. If you install an older one on purpose, Atoll stops offering its update until you pick the latest again.
- **Update** one app or everything at once. An open app is closed first and opened again after.
- **Remove** an app from Atoll or from Windows' own list of installed apps. Its settings stay.
- **Know** when something new is out, with an optional check when Windows starts.

Everything is installed for your user only, without administrator rights. The interface is in Italian and English, and follows the colour chosen in WinIsland.

A small mascot beside the headline shows what Atoll is doing. It can be turned off in the settings, and it stands still when animations are off.

## Start

Download **[Atoll.exe](https://github.com/L0ol02/atoll/releases/latest/download/Atoll.exe)** and open it. It is the only download you need: Atoll gets the apps by itself. The file is not signed, so SmartScreen may ask for confirmation the first time.

Atoll copies itself to `%LOCALAPPDATA%\Programs\Atoll` when it installs its first app, because it is what updates and removes that app later. Saving a portable ZIP leaves nothing else behind.

## How it stays safe

- The catalogue and the packages are read over HTTPS from this repository. Nothing is sent.
- Each file must have the size and the SHA-256 written in the catalogue. Otherwise it is not used.
- An update that fails half way puts the previous files back.
- Atoll removes only files it installed. Yours stay, even in the app's folder.
- An app that does not close when asked is never forced: Atoll stops and says so.

## Add or update an app

[`catalog.json`](catalog.json) lists the apps. Atoll reads it at every start, so **a new app appears without a new Atoll**.

```
python scripts/publish.py winreef 0.3.0 path/to/release-files
```

This copies the files to [`packages`](packages) and updates the catalogue. Commit and push both: from then on every Atoll offers the new version. For a new app, first add its entry:

| Field | Meaning |
|---|---|
| `id` | Short permanent name, lowercase letters and digits |
| `name`, `version`, `about`, `icon` | What the card shows. `icon` is a PNG in [`icons`](icons) |
| `exe` | Name of the executable inside the ZIP |
| `portable` | The ZIP: address, size and SHA-256. Atoll installs from it, leaving out `portable.txt` |
| `setup` | Only for an app with its own Inno Setup installer, with its key in Windows' list |
| `close` | How to ask the app to quit: `{"argument": "--exit"}` or `{"window": "Class.Name"}` |
| `older` | Versions that can still be chosen, newest first, each with its own `version`, `portable` and `setup`. The script keeps this list |
| `run` | Name of its value under the user's `Run` key, removed with the app |

## Tell what is new

`news` in the catalogue fills the banner under the headline: slides about the suite or one app, which move on every six seconds. It needs no new Atoll. Give it a new `id` each time, because who closes the banner sees it again only when the `id` changes. Then run `python scripts/news.py`, which checks it and writes the size and SHA-256 of the pictures. Without `news` there is no banner.

The banner is always part of Atoll. With every update of the suite, take an old slide out and put the latest news first.

| Field | Meaning |
|---|---|
| `slides` | `about`, the line above the title, `title`, `text` and `color`, the light behind the picture. `app` adds the button of that app, and its icon if there is no picture |
| `picture` | Optional PNG in [`news`](news), up to 1 MB, with square frames in rows: `columns`, `frames`, `fps`. After the last frame it swings between that and `back_to`. One frame is a still picture |

## Publish a new Atoll

Raise the version in `Cargo.toml`, `app.rc` and `app.manifest`, and push to a branch `feature/…`: GitHub builds and tests `Atoll.exe`. Run `python scripts/publish.py atoll <version> path/to/folder` on that file and put `packages` and `catalog.json` on `main`: from then on every installed Atoll offers it.

For new downloads, publish a GitHub release with the tag `atoll-<version>`. GitHub builds and tests the file again, then attaches it.

## Command line

| Command | Effect |
|---|---|
| `--install <id>`, `--remove <id>`, `--zip <id> <folder>` | One step without a window. The exit code is 0 if it worked. Add `--version <version>` for an older one |
| `--uninstall <id>` | Opens Atoll and asks before removing the app |
| `--check` | Shows a notification if there are updates |
| `--exit` | Closes the open window |
| `--catalog <address or path>` | Uses another catalogue, for tests |

## Limits

- The interface is drawn by hand, so screen readers cannot read it yet. Every control can be reached with the keyboard.
- Portable copies are not updated: Atoll does not know where you put them.

## Build

Stable Rust and the Visual Studio Build Tools with **Desktop development with C++**:

```
cargo test --locked
cargo build --release --locked
```

| Path | Content |
|---|---|
| `src/catalog.rs`, `src/package.rs` | The catalogue, versions, and unpacking with rollback. No Windows code, tested everywhere |
| `src/news.rs` | The news and the banner that slides, tested everywhere |
| `src/win/` | Downloads, registry, installation steps and the worker thread |
| `src/ui/` | The window. `scene.rs` holds the opening animation and the moving sea |
| `src/mascot.rs`, `src/ui/mascot.rs` | The mascot: its movement, tested everywhere, and its drawing |
| `scripts/live-test.ps1` | A whole install, update and removal of a sample app, run on GitHub's Windows machines |

`atoll.exe --qa-render <folder>` draws every page with sample data.

MIT License
