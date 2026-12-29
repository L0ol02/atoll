//! Everything that carries the product's name or address, in one place.
pub const NAME: &str = "Atoll";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// A copy to try beside the real one: it keeps everything in a folder of its own and never
/// touches what is installed. Built with `--features preview`.
pub const PREVIEW: bool = cfg!(feature = "preview");
/// The list of apps. Adding an app to the suite means adding it to this file, not to Atoll.
/// A preview reads the one of the branch it was built from.
pub const CATALOG_URL: &str = match option_env!("ATOLL_PREVIEW_CATALOG") {
    Some(address) if PREVIEW => address,
    _ => "https://raw.githubusercontent.com/L0ol02/atoll/main/catalog.json",
};
/// Shown until the online list has been read for the first time.
pub const BUILT_IN_CATALOG: &[u8] = include_bytes!("../catalog.json");
/// Icons of the apps known at build time, so they show without a connection.
pub const BUILT_IN_ICONS: &[(&str, &[u8])] = &[
    ("winisland", include_bytes!("../icons/winisland.png")),
    ("winreef", include_bytes!("../icons/winreef.png")),
    ("winboard", include_bytes!("../icons/winboard.png")),
    ("winlense", include_bytes!("../icons/winlense.png")),
    ("winshears", include_bytes!("../icons/winshears.png")),
];
