"""Puts a new version of an app, or of Atoll itself, in the catalogue.

    python scripts/publish.py winreef 0.3.0 path/to/release-files
    python scripts/publish.py winreef 0.3.0 path/to/release-files --upload

The folder holds the app's `*-portable.zip`, its `*Setup*.exe` if it has one, or `Atoll.exe`.
Without --upload only catalog.json changes. With it, the files also go to a public release of
this repository (needs the `gh` command, signed in). Commit catalog.json after the upload:
that is the moment every installed Atoll offers the new version.
"""
import argparse
import hashlib
import json
import pathlib
import subprocess
import urllib.parse

REPOSITORY = "L0ol02/atoll"
CATALOG = pathlib.Path(__file__).resolve().parent.parent / "catalog.json"


def find(folder, pattern):
    found = list(folder.glob(pattern))
    if len(found) != 1:
        raise SystemExit(f"Expected one {pattern} in {folder}, found {len(found)}")
    return found[0]


def package(file, tag):
    data = file.read_bytes()
    return {
        "url": f"https://github.com/{REPOSITORY}/releases/download/{tag}/{file.name}",
        "size": len(data),
        "sha256": hashlib.sha256(data).hexdigest(),
    }


def upload(tag, title, files):
    def api(*arguments):
        result = subprocess.run(["gh", "api", *arguments], check=True, capture_output=True)
        return json.loads(result.stdout)

    # A draft until every file is there, so nobody sees half a release.
    notes = ("Files that Atoll downloads by itself. **To install the app, get "
             f"[Atoll.exe](https://github.com/{REPOSITORY}/releases/latest/download/Atoll.exe).**")
    release = api(f"repos/{REPOSITORY}/releases", "-f", f"tag_name={tag}", "-f", f"name={title}",
                  "-f", f"body={notes}", "-F", "draft=true")
    for file in files:
        address = release["upload_url"].split("{")[0] + "?name=" + urllib.parse.quote(file.name)
        api("-X", "POST", address, "-H", "Content-Type: application/octet-stream", "--input", str(file))
        print("uploaded", file.name)
    api("-X", "PATCH", f"repos/{REPOSITORY}/releases/{release['id']}", "-F", "draft=false",
        # "Latest" is what people see first on the repository's page: always Atoll.
        "-f", "make_latest=false")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("id")
    parser.add_argument("version")
    parser.add_argument("folder", type=pathlib.Path)
    parser.add_argument("--upload", action="store_true")
    options = parser.parse_args()
    if options.id == "atoll" and options.upload:
        raise SystemExit("Atoll is published by GitHub when its tag is pushed: see README.md")
    catalog = json.loads(CATALOG.read_text(encoding="utf-8"))
    tag = f"{options.id}-{options.version}"
    if options.id == "atoll":
        name, files = "Atoll", [find(options.folder, "Atoll.exe")]
        catalog["atoll"] = {"version": options.version, "package": package(files[0], tag)}
    else:
        app = next((a for a in catalog["apps"] if a["id"] == options.id), None)
        if app is None:
            raise SystemExit(f"{options.id} is not in catalog.json: add its entry first")
        name, files = app["name"], [find(options.folder, "*-portable.zip")]
        app["version"], app["portable"] = options.version, package(files[0], tag)
        if "setup" in app:
            files.append(find(options.folder, "*Setup*.exe"))
            app["setup"] = {**package(files[1], tag), "key": app["setup"]["key"]}
    if options.upload:
        upload(tag, f"{name} {options.version}", files)
    CATALOG.write_text(json.dumps(catalog, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print("catalog.json:", name, options.version)


if __name__ == "__main__":
    main()
