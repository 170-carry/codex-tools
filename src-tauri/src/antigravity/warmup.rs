use super::store::write_json;
use chrono::{Local, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path, time::Duration};
use tauri::{AppHandle, Manager, State};
use tokio::sync::{Mutex, Notify};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Schedule {
    minute: Option<u16>,
    last_attempt: Option<String>,
    completed: Option<bool>,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            minute: Some(9 * 60),
            last_attempt: None,
            completed: None,
        }
    }
}

impl Schedule {
    fn read(path: &Path) -> Result<Self, String> {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.to_string()),
        }
    }

    fn claim(&mut self, now: NaiveDateTime) -> bool {
        if self.minute != Some((now.hour() * 60 + now.minute()) as u16) {
            return false;
        }
        let day = now.date().to_string();
        if self
            .last_attempt
            .as_ref()
            .is_some_and(|last| last.starts_with(&day))
        {
            return false;
        }
        self.last_attempt = Some(now.format("%Y-%m-%d %H:%M").to_string());
        self.completed = None;
        true
    }
}

#[derive(Default)]
pub(crate) struct Scheduler {
    lock: Mutex<()>,
    changed: Notify,
}

fn path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(crate::app_paths::app_data_dir(app)?.join("antigravity-warmup.json"))
}

#[tauri::command]
pub(crate) async fn antigravity_get_warmup(
    app: AppHandle,
    state: State<'_, Scheduler>,
) -> Result<Schedule, String> {
    let _guard = state.lock.lock().await;
    Schedule::read(&path(&app)?)
}

#[tauri::command]
pub(crate) async fn antigravity_set_warmup(
    app: AppHandle,
    state: State<'_, Scheduler>,
    minute: Option<u16>,
) -> Result<Schedule, String> {
    let _guard = state.lock.lock().await;
    let path = path(&app)?;
    let mut schedule = Schedule::read(&path)?;
    schedule.minute = minute;
    write_json(&path, &schedule)?;
    state.changed.notify_one();
    Ok(schedule)
}

async fn tick(app: &AppHandle, state: &Scheduler) -> Result<bool, String> {
    let path = path(app)?;
    {
        let _guard = state.lock.lock().await;
        let mut schedule = Schedule::read(&path)?;
        if !schedule.claim(Local::now().naive_local()) {
            return Ok(schedule.minute.is_some());
        }
        // Persist before launching so restarting during a turn cannot spend quota twice.
        write_json(&path, &schedule)?;
    }
    let cwd = crate::app_paths::app_data_dir(app)?.join("agy-warmup");
    let result = crate::proxy_service::warmup_agy(&cwd).await;
    if let Err(error) = &result {
        log::warn!("Antigravity warm-up failed: {error}");
    }
    let _guard = state.lock.lock().await;
    let mut schedule = Schedule::read(&path)?;
    schedule.completed = Some(result.is_ok());
    write_json(&path, &schedule)?;
    Ok(schedule.minute.is_some())
}

pub(crate) fn start(app: AppHandle) {
    app.manage(Scheduler::default());
    tauri::async_runtime::spawn(async move {
        let scheduler = app.state::<Scheduler>();
        loop {
            match tick(&app, &scheduler).await {
                Ok(true) => {
                    let delay = Duration::from_secs(60 - u64::from(Local::now().second()));
                    tokio::select! {
                        _ = scheduler.changed.notified() => (),
                        _ = tokio::time::sleep(delay) => (),
                    }
                }
                Ok(false) => scheduler.changed.notified().await,
                Err(error) => {
                    log::warn!("Antigravity schedule: {error}");
                    scheduler.changed.notified().await;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_run_defaults_to_nine_and_saved_off_survives_restart() {
        let path = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let mut schedule = Schedule::read(&path).unwrap();
        assert_eq!(schedule.minute, Some(540));
        assert!(schedule.claim("2026-12-17T09:00:00".parse().unwrap()));
        schedule.minute = None;
        write_json(&path, &schedule).unwrap();
        let mut saved = Schedule::read(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(saved.minute, None);
        assert!(!saved.claim("2026-12-18T09:00:00".parse().unwrap()));
    }

    #[test]
    fn outside_selected_minute_does_not_run() {
        let mut schedule = Schedule::default();
        let now = "2026-12-17T09:15:30".parse().unwrap();
        assert!(!schedule.claim(now));
        schedule.minute = Some(555);
        assert!(!schedule.claim("2026-12-17T09:14:59".parse().unwrap()));
        assert!(!schedule.claim("2026-12-17T09:16:00".parse().unwrap()));
        assert!(schedule.claim(now));
    }

    #[test]
    fn restart_and_edits_preserve_the_daily_attempt() {
        let path = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let mut schedule = Schedule::read(&path).unwrap();
        schedule.minute = Some(0);
        let midnight = "2026-12-17T00:00:00".parse().unwrap();
        assert!(schedule.claim(midnight));
        write_json(&path, &schedule).unwrap();
        let mut loaded = Schedule::read(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(loaded, schedule);
        assert!(!loaded.claim(midnight));
        loaded.completed = Some(false);
        loaded.minute = Some(1439);
        assert!(!loaded.claim("2026-12-17T23:59:00".parse().unwrap()));
        assert!(loaded.claim("2026-12-18T23:59:00".parse().unwrap()));
        assert_eq!(loaded.completed, None);
    }
}
