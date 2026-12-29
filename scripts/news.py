"""Checks the news in catalog.json and writes the size and SHA-256 of their pictures.

    python scripts/news.py

Edit "news" in catalog.json first. Its "id" must change with the content: who closed the
banner sees it again only with a new one.
"""
import hashlib
import json
import pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
CATALOG = ROOT / "catalog.json"


def main():
    catalog = json.loads(CATALOG.read_text(encoding="utf-8"))
    news = catalog["news"]
    known = {app["id"] for app in catalog["apps"]}
    for slide in news["slides"]:
        if slide.get("app", "") not in known | {""}:
            raise SystemExit(f"{slide['app']} is not in the catalogue")
        if picture := slide.get("picture"):
            data = (ROOT / picture["url"]).read_bytes()
            if len(data) > 1024 * 1024:
                raise SystemExit(f"{picture['url']} is larger than 1 MB")
            picture.update(size=len(data), sha256=hashlib.sha256(data).hexdigest())
    CATALOG.write_text(json.dumps(catalog, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print("news:", news["id"], len(news["slides"]), "slides")


if __name__ == "__main__":
    main()
