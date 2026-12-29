#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]
mod brand;
mod catalog;
#[cfg(windows)]
mod command;
mod i18n;
mod mascot;
mod motion;
mod news;
mod package;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod win;

fn main() {
    #[cfg(windows)]
    std::process::exit(command::run(&std::env::args().skip(1).collect::<Vec<_>>()));
    #[cfg(not(windows))]
    eprintln!("Atoll needs Windows. The tests of its catalogue and packages also run here.");
}
