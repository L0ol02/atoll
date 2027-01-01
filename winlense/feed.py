#!/usr/bin/env python3
"""Builds the list of known vulnerabilities that WinLense downloads.

    python winlense/feed.py <folder>

Sources, all public: the NVD, the CVE List, CISA's list of vulnerabilities used in attacks,
OSV for NuGet, and endoflife.date. Only the standard library is needed.

The result is one gzip text file, plus `winlense.json` with its size and SHA-256:

    winlense 1 <time>
    app <JSON>                      an entry of apps.json
    end <product> <cycle> <date>    last day with security updates
    = <vendor>:<product>            the vulnerabilities that follow belong to this product
    <id>|<score × 10>|<vector>|<day published>|<k if used in attacks>|<rules>

A rule is `<edition>~<versions>`, and rules are joined by ";". Versions are `=1.2`, `*`, or a
range: `[` includes the first, `(` leaves it out, and the same for the last: `[1.0,2.0)`.
The vector holds six letters: where from, rights, interaction, and the three impacts.
"""
import collections
import datetime
import gzip
import hashlib
import io
import json
import os
import pathlib
import re
import sys
import time
import urllib.error
import urllib.request
import zipfile

HERE = pathlib.Path(__file__).parent
NVD = "https://nvd.nist.gov/feeds/json/cve/2.0/nvdcve-2.0-{}.json.gz"
KEV = "https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json"
KEV_COPY = "https://raw.githubusercontent.com/cisagov/kev-data/develop/known_exploited_vulnerabilities.json"
CVE_LIST = "https://api.github.com/repos/CVEProject/cvelistV5/releases/latest"
OSV = "https://osv-vulnerabilities.storage.googleapis.com/NuGet/all.zip"
END = "https://endoflife.date/api/{}.json"
# Software made for something else than Windows.
OTHER_TARGETS = re.compile(
    r"mac|ios|iphone|ipad|android|linux|wordpress|drupal|joomla|node\.?js|jenkins|typo3|unix|solaris"
    r"|chrome|firefox|blackberry|magento|shopify|jira|confluence|aix|bsd|ubuntu|debian|red_?hat"
)
WINDOWS = re.compile(r"^windows_1[01]_\w+$")
TODAY = datetime.date.today()


def fetch(url, tries=4):
    headers = {"User-Agent": "winlense-feed"}
    token = os.environ.get("GH_TOKEN")
    if token and url.startswith("https://api.github.com/"):
        headers["Authorization"] = "Bearer " + token
    for turn in range(tries):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=180) as r:
                return r.read()
        except Exception as error:
            print(f"  {url}: {error}", flush=True)
            if turn == tries - 1:
                raise
            time.sleep(10 * 2**turn)


def cpe_parts(cpe):
    """part, vendor, product, version, update, edition, sw_edition, target_sw"""
    f = [re.sub(r"\\(.)", r"\1", p) for p in re.split(r"(?<!\\):", cpe)]
    f += ["*"] * (13 - len(f))
    return f[2], f[3], f[4], f[5], f[6], f[7], f[9], f[10]


def clean(text):
    return re.sub(r"[|;~,\s\[\]()]", "", text)


def key_of(vendor, product):
    return re.sub(r"\s", "_", f"{vendor}:{product}".lower())


def severity(metrics):
    """Score × 10 and the six letters, from a list of (version, cvss data)."""
    best = None
    for version, data in metrics:
        score, vector = data.get("baseScore"), data.get("vectorString") or ""
        if score is None:
            continue
        rank = {"3.1": 4, "3.0": 3, "4.0": 2}.get(version, 1)
        if best and best[0] >= rank:
            continue
        v = dict(p.split(":", 1) for p in vector.split("/") if ":" in p)
        if version == "4.0":
            letters = [v.get(k, "") for k in ("AV", "PR", "UI", "VC", "VI", "VA")]
        elif version[0] == "3":
            letters = [v.get(k, "") for k in ("AV", "PR", "UI", "C", "I", "A")]
        else:
            impact = {"C": "H", "P": "L", "N": "N"}
            rights = {"N": "N", "S": "L", "M": "H"}
            letters = [v.get("AV", ""), rights.get(v.get("Au", ""), ""), "X"]
            letters += [impact.get(v.get(k, ""), "") for k in "CIA"]
        letters = "".join(letters)
        best = rank, round(float(score) * 10), letters if len(letters) == 6 else ""
    return (best[1], best[2]) if best else (0, "")


def nvd_metrics(cve):
    found = []
    for name, version in (("cvssMetricV31", "3.1"), ("cvssMetricV30", "3.0"), ("cvssMetricV40", "4.0"), ("cvssMetricV2", "2")):
        entries = sorted(cve.get("metrics", {}).get(name, []), key=lambda m: m.get("type") != "Primary")
        found += [(version, m["cvssData"]) for m in entries[:1]]
    return found


def nvd_rules(cve):
    rules = collections.defaultdict(set)
    for config in cve.get("configurations", []):
        matches = [m for node in config.get("nodes", []) if not node.get("negate") for m in node.get("cpeMatch", [])]
        systems = [cpe_parts(m["criteria"]) for m in matches if not m.get("vulnerable")]
        systems = [s for s in systems if s[0] == "o"]
        if systems and not any(s[1] == "microsoft" for s in systems):
            continue
        for m in matches:
            if not m.get("vulnerable"):
                continue
            part, vendor, product, version, update, _, edition, target = cpe_parts(m["criteria"])
            if part == "o" and not (vendor == "microsoft" and WINDOWS.match(product)):
                continue
            if part == "h" or OTHER_TARGETS.search(target):
                continue
            edition = "" if edition == "*" else clean(edition)
            low = m.get("versionStartIncluding"), m.get("versionStartExcluding")
            high = m.get("versionEndIncluding"), m.get("versionEndExcluding")
            if any(low + high):
                text = ("(" if low[1] else "[") + clean(low[0] or low[1] or "") + ","
                text += clean(high[0] or high[1] or "") + ("]" if high[0] else ")")
            elif version == "*":
                text = "*"
            elif version == "-":
                continue
            else:
                text = "=" + clean(version)
                if update not in ("*", "-"):
                    text += ":" + clean(update)
            # Windows without a build number says nothing about the updates installed.
            if part == "o" and text[0] not in "[(":
                continue
            rules[key_of(vendor, product)].add(f"{edition}~{text}")
    return rules


NOTHING = {"", "0", "*", "-", "n/a", "unspecified", "all", "none", "0.0", "0.0.0", "unknown"}


def order(version):
    return [int(n) for n in re.findall(r"\d+", version)] or [0]


def list_rules(entry):
    """The versions of one `affected` entry of the CVE List, as rules valid for every edition."""
    listed = entry.get("versions") or []
    number = re.compile(r"^v?\d[\w.+-]*$")
    if entry.get("defaultStatus") == "affected":
        # Everything is affected except what is listed: keep the gaps.
        safe = []
        for v in listed:
            if v.get("status") != "unaffected" or not number.match(str(v.get("version", ""))):
                continue
            start, end = v["version"], v.get("lessThanOrEqual") or v.get("lessThan")
            safe.append((order(start), start, end))
        if not safe:
            return set()
        safe.sort()
        rules, start = set(), ""
        for _, first, end in safe:
            if start is None:
                break
            if order(first) > order(start or "0"):
                rules.add(f"+~[{clean(start)},{clean(first)})")
            if end is None:
                # A single version: a fix, and what follows it on the same branch.
                branch = order(first)
                start = str(branch[0] + 1) if first is not safe[-1][1] else None
            elif end == "*":
                start = None
            else:
                branch = re.match(r"(\d+)\.\*$", end)
                start = str(int(branch[1]) + 1) if branch else end
        return rules
    rules, upto = set(), []
    for v in listed:
        if v.get("status") != "affected":
            continue
        start = str(v.get("version", "")).strip()
        below, until = v.get("lessThan"), v.get("lessThanOrEqual")
        # Some write everything in one field: "< 1.2.3", ">= 1.0, < 1.2.3", "1.0 to 1.2".
        inline = re.match(r"^(?:(?:>=|from)?\s*(v?\d[\w.-]*)\s*(?:,|to|-|through)?\s+)?(<=?|to|through|before|prior to)\s*(v?\d[\w.-]*)$", start)
        if inline and not below and not until:
            start = inline[1] or ""
            if inline[2] in ("<", "before", "prior to"):
                below = inline[3]
            else:
                until = inline[3]
        end = below or until
        if end and start == end and number.match(end):
            # The last bad version, or the first good one, written twice.
            upto.append((order(end), end, bool(below), v.get("versionType") == "semver"))
            continue
        if start.lower() in NOTHING:
            start = ""
        if start and not number.match(start) or end and not number.match(end):
            continue
        if end:
            rules.add(f"+~[{clean(start)},{clean(end)}{')' if below else ']'}")
        elif start:
            rules.add(f"+~={clean(start)}")
    # With several of them each one speaks for its own branch: 22.23.3, 24.22.0 and 26.12.0.
    before = None
    for parts, end, below, semver in sorted(upto):
        if before:
            same = next((i for i, (a, b) in enumerate(zip(before, parts)) if a != b), 0)
            start = ".".join(map(str, parts[: same + 1]))
        else:
            start = str(parts[0]) if semver and not below else ""
        rules.add(f"+~[{clean(start)},{clean(end)}{')' if below else ']'}")
        before = parts
    return rules


def windows_key(product):
    m = re.match(r"^windows (1[01]) version (\w+)$", product.lower())
    return f"microsoft:windows_{m[1]}_{m[2]}" if m else None


COMPANY = re.compile(r"[,.]?\s+(inc|llc|ltd|corp|corporation|gmbh|foundation|project|software|systems|technologies|the)\b\.?|\.(com|org)$", re.I)


def list_key(vendor, product, known, aliases):
    vendor, product = vendor.strip().lower(), product.strip().lower()
    if (vendor, product) in aliases:
        return aliases[vendor, product]
    if vendor == "microsoft" and windows_key(product):
        return windows_key(product)
    short = COMPANY.sub("", vendor).strip()
    for v in (vendor, short):
        for p in (product, product.removeprefix(v + " ")):
            for join in ("_", "-", ""):
                key = f"{v.replace(' ', join)}:{p.replace(' ', join)}"
                if key in known:
                    return key
    return None


def list_metrics(record):
    found = []
    for box in [record["containers"]["cna"], *record["containers"].get("adp", [])]:
        for m in box.get("metrics", []):
            for name, version in (("cvssV3_1", "3.1"), ("cvssV3_0", "3.0"), ("cvssV4_0", "4.0"), ("cvssV2_0", "2")):
                if name in m:
                    found.append((version, m[name]))
    return found


class Feed:
    def __init__(self):
        self.products = collections.defaultdict(dict)
        self.kev = set()

    def add(self, key, cve, score, letters, day, rules):
        unbounded = {r for r in rules if r.endswith("~*")}
        if unbounded and (len(rules) > len(unbounded) or day < str(TODAY.year - 2)):
            # "Every version" beside a range, or never revised since: not a fact about today's version.
            rules = set(rules) - unbounded
        if rules:
            self.products[key][cve] = (score, letters, day, "k" if cve in self.kev else "", ";".join(sorted(rules)))


def main(out):
    out = pathlib.Path(out)
    out.mkdir(parents=True, exist_ok=True)
    apps = json.loads((HERE / "apps.json").read_text("utf-8"))
    feed = Feed()
    try:
        kev = json.loads(fetch(KEV, 2))
    except Exception:
        kev = json.loads(fetch(KEV_COPY))
    feed.kev = {v["cveID"] for v in kev["vulnerabilities"]}
    print(f"CISA: {len(feed.kev)} used in attacks", flush=True)

    # The yearly files, then the changes of the last days, which replace them.
    records, waiting, ids = {}, {}, set()
    for part in [*range(2002, TODAY.year + 1), "modified"]:
        try:
            data = json.loads(gzip.decompress(fetch(NVD.format(part))))
        except urllib.error.HTTPError as error:
            # The file of a new year can come after it has begun. The changes hold the last eight days,
            # so nothing is missing until then; after that it is a fault worth stopping for.
            if error.code == 404 and part == TODAY.year and TODAY.timetuple().tm_yday <= 8:
                print(f"NVD {part}: not there yet", flush=True)
                continue
            raise
        for item in data["vulnerabilities"]:
            cve = item["cve"]
            ids.add(cve["id"])
            records.pop(cve["id"], None)
            waiting.pop(cve["id"], None)
            if cve.get("vulnStatus") == "Rejected":
                continue
            day = cve["published"][:10].replace("-", "")
            rules = nvd_rules(cve)
            score, letters = severity(nvd_metrics(cve))
            if cve.get("configurations"):
                if rules:
                    records[cve["id"]] = score, letters, day, dict(rules)
            else:
                waiting[cve["id"]] = score, letters, day
        print(f"NVD {part}: {len(records)} with products, {len(waiting)} without", flush=True)
    if len(ids) < 250_000:
        raise SystemExit("the NVD answered with too little")
    for cve, (score, letters, day, rules) in records.items():
        for key, found in rules.items():
            feed.add(key, cve, score, letters, day, found)

    # Since April 2026 the NVD describes only the most serious ones: the rest comes from the CVE List.
    known = set(feed.products)
    aliases = {}
    for app in apps:
        for name in app.get("cna", []):
            vendor, product = name.lower().split("/", 1)
            aliases[vendor, product] = app["cpe"][0]
    release = json.loads(fetch(CVE_LIST))
    assets = {a["name"]: a["browser_download_url"] for a in release["assets"]}
    whole = next(url for name, url in assets.items() if "all_CVEs" in name)
    changes = [url for name, url in assets.items() if "delta" in name]
    added = collections.Counter()

    def read(archive, depth=0):
        for name in archive.namelist():
            if name.endswith(".zip"):
                read(zipfile.ZipFile(io.BytesIO(archive.read(name))), depth + 1)
                continue
            m = re.search(r"(CVE-\d+-\d+)\.json$", name)
            if not m or m[1] in ids and m[1] not in waiting:
                continue
            record = json.loads(archive.read(name))
            if record["cveMetadata"].get("state") != "PUBLISHED":
                continue
            score, letters, day = waiting.get(m[1], (0, "", ""))
            day = day or record["cveMetadata"].get("datePublished", "")[:10].replace("-", "")
            if not letters:
                score, letters = severity(list_metrics(record)) if list_metrics(record) else (score, letters)
            rules = collections.defaultdict(set)
            boxes = [record["containers"]["cna"], *record["containers"].get("adp", [])]
            for entry in (e for box in boxes for e in box.get("affected", [])):
                platforms = [p.lower() for p in entry.get("platforms", [])]
                if platforms and all(OTHER_TARGETS.search(p) for p in platforms):
                    continue
                key = list_key(entry.get("vendor") or "", entry.get("product") or "", known, aliases)
                if key:
                    rules[key] |= list_rules(entry)
            for key, found in rules.items():
                if found:
                    feed.products[key].pop(m[1], None)
                    feed.add(key, m[1], score, letters, day, found)
                    added[key] += 1

    for url in [whole, *changes]:
        read(zipfile.ZipFile(io.BytesIO(fetch(url))))
    print(f"CVE List: {sum(added.values())} added. Most: {added.most_common(25)}", flush=True)

    count = 0
    archive = zipfile.ZipFile(io.BytesIO(fetch(OSV)))
    for name in archive.namelist():
        entry = json.loads(archive.read(name))
        if entry.get("withdrawn") or entry["id"].startswith("MAL-"):
            continue
        cve = next((a for a in entry.get("aliases", []) if a.startswith("CVE-")), entry["id"])
        scores = [(s["score"].split("/")[0].removeprefix("CVSS:"), s["score"]) for s in entry.get("severity", [])]
        word = (entry.get("database_specific") or {}).get("severity") or ""
        # OSV gives the vector without its score, so the word stands in when the CVE has none.
        guess = {"LOW": 30, "MODERATE": 55, "HIGH": 75, "CRITICAL": 95}.get(word, 0)
        _, letters = severity([(v, {"baseScore": 0, "vectorString": s}) for v, s in scores])
        score = records.get(cve, waiting.get(cve, (0,)))[0] or guess
        day = entry.get("published", "")[:10].replace("-", "")
        for affected in entry.get("affected", []):
            rules = set()
            for r in affected.get("ranges", []):
                start = ""
                for event in r.get("events", []):
                    if "introduced" in event:
                        start = event["introduced"] if event["introduced"] != "0" else ""
                    elif "fixed" in event:
                        rules.add(f"+~[{clean(start)},{clean(event['fixed'])})")
                        start = None
                    elif "last_affected" in event:
                        rules.add(f"+~[{clean(start)},{clean(event['last_affected'])}]")
                        start = None
                if start is not None and not affected.get("versions"):
                    rules.add(f"+~[{clean(start)},)")
            if not rules:
                rules = {f"+~={clean(v)}" for v in affected.get("versions", [])}
            feed.add("nuget:" + affected["package"]["name"].lower(), cve, score, letters, day, rules)
            count += 1
    print(f"OSV: {count} for NuGet", flush=True)

    ends = []
    for slug in sorted({a["eol"] for a in apps if "eol" in a} | {"windows", "electron"}):
        try:
            for cycle in json.loads(fetch(END.format(slug), 3)):
                last = cycle.get("eol")
                if last is True:
                    last = "2000-01-01"
                if isinstance(last, str):
                    ends.append(f"end {slug} {str(cycle['cycle']).replace(' ', '-')} {last}")
        except Exception as error:
            print(f"::warning::endoflife.date, {slug}: {error}")

    for app in apps:
        for key in app["cpe"]:
            if key not in feed.products:
                print(f"::warning::{app['n'][0]}: nothing is known under {key}")

    made = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    lines = [f"winlense 1 {made}"]
    lines += ["app " + json.dumps(a, ensure_ascii=False, separators=(",", ":")) for a in apps]
    lines += ends
    total = 0
    for key in sorted(feed.products):
        found = feed.products[key]
        if found:
            lines.append("= " + key)
            for cve in sorted(found, key=lambda c: [int(n) for n in re.findall(r"\d+", c)] or [0]):
                lines.append("|".join([cve, *map(str, found[cve])]))
                total += 1
    text = ("\n".join(lines) + "\n").encode()
    packed = gzip.compress(text, 9, mtime=0)
    name = f"winlense-{made[:10]}-{made[11:16].replace(':', '')}.gz"
    (out / name).write_bytes(packed)
    about = {"schema": 1, "made": made, "file": name, "size": len(packed), "sha256": hashlib.sha256(packed).hexdigest()}
    (out / "winlense.json").write_text(json.dumps(about, indent=2) + "\n")
    print(f"{len(feed.products)} products, {total} entries, {len(text) >> 20} MB, {len(packed) >> 10} KB packed")


if __name__ == "__main__":
    main(sys.argv[1])
