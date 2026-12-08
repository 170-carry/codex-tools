use super::{credentials::Credentials, keychain, store};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
#[cfg(not(target_os = "windows"))]
use sysinfo::Signal;
use sysinfo::{Process, System};

pub(super) fn installed_executable() -> Result<PathBuf, String> {
    #[cfg(target_os = "macos")]
    let candidates = vec![PathBuf::from(
        "/Applications/Antigravity.app/Contents/MacOS/Antigravity",
    )];
    #[cfg(target_os = "windows")]
    let candidates = ["LOCALAPPDATA", "PROGRAMFILES"]
        .iter()
        .filter_map(std::env::var_os)
        .flat_map(|root| {
            [
                PathBuf::from(&root).join("Programs/Antigravity/Antigravity.exe"),
                PathBuf::from(root).join("Antigravity/Antigravity.exe"),
            ]
        })
        .collect::<Vec<_>>();
    #[cfg(target_os = "linux")]
    let candidates = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|root| root.join("antigravity"))
        .collect::<Vec<_>>();
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .ok_or_else(|| "未找到 Antigravity，请先安装并打开一次桌面 App".into())
}

fn is_main(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        let name = name.to_string_lossy().to_ascii_lowercase();
        name == "antigravity" || name == "antigravity.exe"
    })
}

fn terminate(process: &Process) -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("taskkill.exe")
            .args(["/PID", &process.pid().to_string(), "/T"])
            .creation_flags(0x08000000)
            .output()
            .is_ok_and(|output| output.status.success())
    }
    #[cfg(not(target_os = "windows"))]
    process.kill_with(Signal::Term).unwrap_or(false)
}

fn stop() -> Result<PathBuf, String> {
    let mut system = System::new_all();
    let candidates = system
        .processes()
        .iter()
        .filter(|(_, p)| p.exe().is_some_and(is_main))
        .map(|(id, p)| (*id, p.exe().unwrap().to_path_buf()))
        .collect::<Vec<_>>();
    let main = candidates
        .iter()
        .filter(|(id, _)| {
            !system
                .process(*id)
                .and_then(|p| p.parent())
                .is_some_and(|parent| candidates.iter().any(|(id, _)| *id == parent))
        })
        .cloned()
        .collect::<Vec<_>>();
    let executable = match main.first() {
        Some((_, executable)) => executable.clone(),
        None => installed_executable()?,
    };
    let mut ids = main.iter().map(|(id, _)| *id).collect::<Vec<_>>();
    loop {
        let children = system
            .processes()
            .iter()
            .filter(|(id, p)| {
                !ids.contains(id)
                    && (p.parent().is_some_and(|parent| ids.contains(&parent))
                        || p.exe().is_some_and(|path| {
                            path.to_string_lossy().contains("/Antigravity.app/")
                        }))
            })
            .map(|(id, _)| *id)
            .collect::<Vec<_>>();
        if children.is_empty() {
            break;
        }
        ids.extend(children);
    }
    for (id, _) in &main {
        if !terminate(system.process(*id).unwrap()) {
            return Err("无法退出 Antigravity，请手动退出后再切换".into());
        }
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        system.refresh_processes();
        if ids.iter().all(|id| system.process(*id).is_none()) {
            return Ok(executable);
        }
        if main.iter().all(|(id, _)| system.process(*id).is_none()) {
            for id in &ids {
                if let Some(p) = system.process(*id) {
                    terminate(p);
                }
            }
        }
        if Instant::now() >= deadline {
            return Err("Antigravity 尚未退出，请结束当前操作后重试".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn launch(executable: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open")
        .arg(
            executable
                .ancestors()
                .nth(3)
                .ok_or("Antigravity 安装路径无效")?,
        )
        .status()
        .and_then(|status| {
            if status.success() {
                Ok(())
            } else {
                Err(std::io::Error::other("macOS 无法启动 Antigravity"))
            }
        });
    #[cfg(not(target_os = "macos"))]
    let result = std::process::Command::new(executable).spawn().map(|_| ());
    result.map_err(|e| format!("启动 Antigravity 失败: {e}"))
}

pub fn switch(credentials: &Credentials, backup: &Path) -> Result<(), String> {
    let executable = stop()?;
    let result = replace_login(
        backup,
        keychain::snapshot,
        || keychain::write(credentials),
        keychain::restore,
    );
    let launched = launch(&executable);
    result.and(launched)
}

fn replace_login(
    backup: &Path,
    capture: impl FnOnce() -> Result<keychain::Snapshot, String>,
    apply: impl FnOnce() -> Result<(), String>,
    restore: impl FnOnce(&keychain::Snapshot) -> Result<(), String>,
) -> Result<(), String> {
    let previous = capture()?;
    store::write_json(backup, &previous)?;
    if let Err(error) = apply() {
        return Err(match restore(&previous) {
            Ok(()) => format!("{error}；已恢复原登录"),
            Err(recovery) => format!("{error}；恢复原登录失败: {recovery}"),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::Cell;

    #[test]
    fn failed_switch_restores_exact_credentials_and_backs_up_before_writing() {
        let root =
            std::env::temp_dir().join(format!("antigravity-switch-test-{}", uuid::Uuid::new_v4()));
        let backup = root.join("login.json");
        let original = json!({"system": [1, 2, 3], "file": null});
        let restored = Cell::new(false);
        let error = replace_login(
            &backup,
            || Ok(serde_json::from_value(original.clone()).unwrap()),
            || {
                assert_eq!(
                    serde_json::from_slice::<serde_json::Value>(&std::fs::read(&backup).unwrap())
                        .unwrap(),
                    original
                );
                Err("simulated file write failure".into())
            },
            |snapshot| {
                assert_eq!(serde_json::to_value(snapshot).unwrap(), original);
                restored.set(true);
                Ok(())
            },
        )
        .unwrap_err();
        assert!(restored.get());
        assert!(error.contains("已恢复原登录"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&backup).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn snapshot_failure_never_mutates_credentials() {
        let result = replace_login(
            Path::new("unused"),
            || Err("keychain denied".into()),
            || panic!("must not change login without backup"),
            |_| panic!("nothing changed"),
        );
        assert_eq!(result.unwrap_err(), "keychain denied");
    }
}
