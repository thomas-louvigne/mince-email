//! The browsers installed on this computer, to open the links of the mails with
//! another than that of the system.

#[cfg(target_os = "linux")]
use gio::prelude::AppInfoExt;

/// The programs of the system that open web pages.
#[cfg(target_os = "linux")]
fn installed() -> Vec<gio::AppInfo> {
    gio::AppInfo::all_for_type("x-scheme-handler/https").into_iter().filter(|a| a.should_show()).collect()
}

/// The names of the browsers installed, each once.
#[cfg(target_os = "linux")]
pub fn names() -> Vec<String> {
    let mut names: Vec<String> = installed().iter().map(|a| a.name().to_string()).collect();
    names.sort();
    names.dedup();
    names
}

/// `url` opened with the browser `name`; false when it is not there, or doesn't start.
#[cfg(target_os = "linux")]
pub fn open(name: &str, url: &str) -> bool {
    installed().iter().find(|a| a.name() == name).is_some_and(|a| a.launch_uris(&[url], None::<&gio::AppLaunchContext>).is_ok())
}

// shortcut: only Linux lists its browsers, the others use that of the system; to write when the program is packaged for them
#[cfg(not(target_os = "linux"))]
pub fn names() -> Vec<String> { vec![] }
#[cfg(not(target_os = "linux"))]
pub fn open(_name: &str, _url: &str) -> bool { false }

#[cfg(test)]
#[test]
fn browsers_are_named_once_and_one_gone_opens_nothing() {
    let names = names();
    assert!(names.windows(2).all(|w| w[0] < w[1]), "{names:?}");
    assert!(!open("No such browser", "https://x.org"));
}
