"""Puts a new version of an app, or of Atoll itself, in the catalogue.

    python scripts/publish.py winreef 0.3.0 path/to/release-files

The folder holds the app's `*-portable.zip` and its `*Setup*.exe` if it has one, or `Atoll.exe`.
The app's files are copied to `packages/<id>`, where every Atoll downloads them from. Commit and
push them with catalog.json: that is the moment every installed Atoll offers the new version.
The version it replaces stays in the app's list; delete it from "older" to stop offering it.
"""
import argparse
import hashlib
import json
import pathlib
import shutil

REPOSITORY = "L0ol02/atoll"
ROOT = pathlib.Path(__file__).resolve().parent.parent
CATALOG = ROOT / "catalog.json"


def find(folder, pattern):
    found = list(folder.glob(pattern))
    if len(found) != 1:
        raise SystemExit(f"Expected one {pattern} in {folder}, found {len(found)}")
    return found[0]


def package(file, url):
    data = file.read_bytes()
    return {"url": url, "size": len(data), "sha256": hashlib.sha256(data).hexdigest()}


def keep(file, id):
    """Copies a package in the repository. Its address is relative to the catalogue's."""
    path = f"packages/{id}/{file.name}"
    (ROOT / path).parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(file, ROOT / path)
    return package(file, path)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("id")
    parser.add_argument("version")
    parser.add_argument("folder", type=pathlib.Path)
    options = parser.parse_args()
    catalog = json.loads(CATALOG.read_text(encoding="utf-8"))
    if options.id == "atoll":
        name, file = "Atoll", find(options.folder, "Atoll.exe")
        url = f"https://github.com/{REPOSITORY}/releases/download/atoll-{options.version}/Atoll.exe"
        catalog["atoll"] = {"version": options.version, "package": package(file, url)}
    else:
        app = next((a for a in catalog["apps"] if a["id"] == options.id), None)
        if app is None:
            raise SystemExit(f"{options.id} is not in catalog.json: add its entry first")
        name = app["name"]
        if app["version"] != options.version and "portable" in app:
            # The version offered until now stays available in the list on its card.
            before = {"version": app["version"], "portable": app["portable"]}
            if "setup" in app:
                before["setup"] = {k: v for k, v in app["setup"].items() if k != "key"}
            app["older"] = [before] + app.get("older", [])
        older = [o for o in app.pop("older", []) if o["version"] != options.version]
        if older:
            app["older"] = older
        app["version"] = options.version
        app["portable"] = keep(find(options.folder, "*-portable.zip"), app["id"])
        if "setup" in app:
            setup = keep(find(options.folder, "*Setup*.exe"), app["id"])
            app["setup"] = {**setup, "key": app["setup"]["key"]}
    CATALOG.write_text(json.dumps(catalog, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print("catalog.json:", name, options.version)


if __name__ == "__main__":
    main()
