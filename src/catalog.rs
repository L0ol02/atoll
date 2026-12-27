//! The list of apps and the packages Atoll can download. No Windows code, so it is tested everywhere.
use serde::Deserialize;
use std::cmp::Ordering;

/// The highest `schema` this version of Atoll understands.
pub const SCHEMA: u32 = 1;
/// A package larger than this is refused before the download starts.
pub const MAX_PACKAGE: u64 = 256 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Catalog {
    pub schema: u32,
    /// The newest Atoll itself, once one has been released.
    #[serde(default)]
    pub atoll: Option<Release>,
    pub apps: Vec<App>,
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Release {
    pub version: String,
    pub package: Package,
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Package {
    /// Absolute `https` address, or a path relative to the catalogue.
    pub url: String,
    pub size: u64,
    pub sha256: String,
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct App {
    /// Short permanent name, used for registry keys and command lines.
    pub id: String,
    pub name: String,
    pub version: String,
    pub about: Words,
    /// PNG, at best 256 × 256.
    #[serde(default)]
    pub icon: Option<String>,
    pub exe: String,
    /// The portable ZIP. Atoll also installs from it when the app has no `setup`.
    pub portable: Package,
    #[serde(default)]
    pub setup: Option<Setup>,
    pub close: Close,
    /// Value the app writes under the user's `Run` key to start with Windows.
    #[serde(default)]
    pub run: Option<String>,
}
/// An app with its own Inno Setup installer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Setup {
    #[serde(flatten)]
    pub package: Package,
    /// Its key under `...\CurrentVersion\Uninstall`.
    pub key: String,
}
/// How to ask a running copy to quit.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Close {
    /// Send `WM_CLOSE` to the window of this class.
    Window(String),
    /// Start the executable with this argument.
    Argument(String),
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Words {
    pub it: String,
    pub en: String,
}

/// Name of one file or folder, safe on Windows.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.ends_with(['.', ' '])
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " .-_".contains(c))
}
impl Package {
    fn check(&self) -> Result<(), String> {
        if self.sha256.len() != 64 || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("{}: sha256", self.url));
        }
        if self.size == 0 || self.size > MAX_PACKAGE {
            return Err(format!("{}: size", self.url));
        }
        Ok(())
    }
    /// Last part of the address, used to name the saved file.
    pub fn file_name(&self) -> Option<&str> {
        self.url.rsplit('/').next().filter(|name| plain_name(name))
    }
}
impl App {
    /// What Atoll downloads to install the app.
    pub fn installer(&self) -> &Package {
        self.setup.as_ref().map_or(&self.portable, |s| &s.package)
    }
    fn check(&self) -> Result<(), String> {
        let id = &self.id;
        let bad = |what: &str| Err(format!("{id}: {what}"));
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        {
            return bad("id");
        }
        if !plain_name(&self.name) || id == "atoll" {
            return bad("name");
        }
        if !plain_name(&self.exe) || !self.exe.to_ascii_lowercase().ends_with(".exe") {
            return bad("exe");
        }
        if Version::parse(&self.version).is_none() {
            return bad("version");
        }
        self.portable.check()?;
        if self.portable.file_name().is_none() {
            return bad("portable");
        }
        if let Some(setup) = &self.setup {
            setup.package.check()?;
            if setup.key.is_empty() || setup.key.contains('\\') {
                return bad("setup key");
            }
        }
        Ok(())
    }
}
impl Catalog {
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Head {
            schema: u32,
        }
        let head: Head = serde_json::from_slice(data).map_err(|e| e.to_string())?;
        if head.schema != SCHEMA {
            return Err(format!("schema {}", head.schema));
        }
        let catalog: Self = serde_json::from_slice(data).map_err(|e| e.to_string())?;
        for (i, app) in catalog.apps.iter().enumerate() {
            app.check()?;
            if catalog.apps[..i].iter().any(|other| other.id == app.id) {
                return Err(format!("{}: duplicate", app.id));
            }
        }
        if let Some(own) = &catalog.atoll {
            own.package.check()?;
            Version::parse(&own.version).ok_or("atoll: version")?;
        }
        Ok(catalog)
    }
    pub fn app(&self, id: &str) -> Option<&App> {
        self.apps.iter().find(|app| app.id == id)
    }
}

/// Resolves an address found in the catalogue against the catalogue's own.
pub fn resolve(base: &str, address: &str) -> String {
    if address.contains("://") {
        return address.to_string();
    }
    let end = base.rfind(['/', '\\']).map_or(0, |i| i + 1);
    format!("{}{address}", &base[..end])
}

/// `0.8.1.5` or `2.0.0-beta.7`: any count of numbers, then an optional pre-release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    numbers: Vec<u64>,
    pre: Vec<Part>,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Number(u64),
    Text(String),
}
impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text.strip_prefix('v').unwrap_or(text);
        let text = text.split('+').next()?;
        let (core, pre) = text
            .split_once('-')
            .map_or((text, None), |(a, b)| (a, Some(b)));
        let mut numbers = core
            .split('.')
            .map(|n| n.parse().ok())
            .collect::<Option<Vec<u64>>>()?;
        while numbers.last() == Some(&0) {
            numbers.pop();
        }
        let pre = pre.map_or(Vec::new(), |pre| {
            pre.split('.')
                .map(|p| {
                    p.parse()
                        .map_or_else(|_| Part::Text(p.into()), Part::Number)
                })
                .collect()
        });
        Some(Self { numbers, pre })
    }
}
impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.numbers.cmp(&other.numbers).then_with(|| {
            match (self.pre.is_empty(), other.pre.is_empty()) {
                // A finished version follows its own pre-releases.
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                _ => self.pre.cmp(&other.pre),
            }
        })
    }
}
impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
/// Whether `offered` should replace `installed`. An unreadable installed version is replaced.
pub fn newer(offered: &str, installed: &str) -> bool {
    match (Version::parse(offered), Version::parse(installed)) {
        (Some(a), Some(b)) => a > b,
        (Some(_), None) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_are_ordered() {
        let sorted = [
            "0.1.1",
            "0.3.0",
            "0.8.1",
            "0.8.1.5",
            "2.0.0-beta.2",
            "2.0.0-beta.10",
            "2.0.0-lab.1",
            "2.0.0",
            "10.0",
        ];
        for pair in sorted.windows(2) {
            assert!(newer(pair[1], pair[0]), "{pair:?}");
            assert!(!newer(pair[0], pair[1]), "{pair:?}");
        }
        assert!(!newer("0.3", "0.3.0") && !newer("v1.0", "1.0.0.0"));
        assert!(newer("1.0", "?") && !newer("?", "1.0"));
    }
    #[test]
    fn the_built_in_catalogue_is_valid() {
        let catalog = Catalog::parse(crate::brand::BUILT_IN_CATALOG).unwrap();
        for (id, _) in crate::brand::BUILT_IN_ICONS {
            assert!(catalog.app(id).is_some(), "{id}");
        }
    }
    #[test]
    fn dangerous_or_unknown_entries_are_refused() {
        let good = String::from_utf8(crate::brand::BUILT_IN_CATALOG.to_vec()).unwrap();
        for (from, to) in [
            ("\"WinReef.exe\"", "\"..\\\\WinReef.exe\""),
            ("\"id\": \"winreef\"", "\"id\": \"winisland\""),
            ("\"id\": \"winreef\"", "\"id\": \"../x\""),
            ("\"name\": \"WinReef\"", "\"name\": \"..\""),
            ("\"schema\": 1", "\"schema\": 2"),
            ("\"sha256\": \"", "\"sha256\": \"zz"),
        ] {
            assert!(good.contains(from), "{from}");
            assert!(
                Catalog::parse(good.replace(from, to).as_bytes()).is_err(),
                "{to}"
            );
        }
    }
    #[test]
    fn addresses_follow_the_catalogue() {
        assert_eq!(
            resolve("https://a.b/c/catalog.json", "icons/x.png"),
            "https://a.b/c/icons/x.png"
        );
        assert_eq!(resolve("C:\\t\\catalog.json", "x.zip"), "C:\\t\\x.zip");
        assert_eq!(resolve("https://a.b/c", "https://d.e/f"), "https://d.e/f");
    }
}
