use crate::i18n::Msg;
use std::process::Command;

#[cfg(windows)]
fn browser(exe: &str, folder: &str) -> Option<std::path::PathBuf> {
    use std::{env, path::PathBuf};
    use winreg::{enums::*, RegKey};
    let usable = |path: &PathBuf| path.is_absolute() && path.is_file();
    if let Some(path) =
        env::var_os("PATH").and_then(|p| env::split_paths(&p).map(|dir| dir.join(exe)).find(usable))
    {
        return Some(path);
    }
    let key = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for view in [0, KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            if let Ok(value) = RegKey::predef(root)
                .open_subkey_with_flags(&key, KEY_READ | view)
                .and_then(|k| k.get_value::<String, _>(""))
            {
                let mut path = value.trim_matches('"').to_string();
                for var in [
                    "ProgramFiles",
                    "ProgramFiles(x86)",
                    "ProgramW6432",
                    "LOCALAPPDATA",
                ] {
                    if let Ok(base) = env::var(var) {
                        path = path.replace(&format!("%{var}%"), &base)
                    }
                }
                let path = PathBuf::from(path);
                if usable(&path) {
                    return Some(path);
                }
            }
        }
    }
    [
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "LOCALAPPDATA",
    ]
    .into_iter()
    .filter_map(env::var_os)
    .map(|dir| {
        PathBuf::from(dir)
            .join(folder)
            .join("Application")
            .join(exe)
    })
    .find(usable)
}

pub fn launch(url: &str) -> Result<(), Msg> {
    std::thread::sleep(std::time::Duration::from_millis(150));
    #[cfg(windows)]
    for (exe, folder) in [
        ("msedge.exe", "Microsoft/Edge"),
        ("chrome.exe", "Google/Chrome"),
    ] {
        if let Some(path) = browser(exe, folder) {
            if Command::new(path)
                .arg(format!("--app={url}"))
                .spawn()
                .is_ok()
            {
                return Ok(());
            }
        }
    }
    #[cfg(target_os = "macos")]
    for app in ["Google Chrome", "Microsoft Edge"] {
        if Command::new("/usr/bin/open")
            .args(["-a", app, url])
            .status()
            .is_ok_and(|s| s.success())
        {
            return Ok(());
        }
    }
    open::that(url).map_err(|_| Msg::Browser)
}
