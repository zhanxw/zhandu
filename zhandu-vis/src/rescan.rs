//! Server-owned freshness scheduler. Browser polling never starts filesystem scans.
use crate::data;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::PathBuf,
    process::Child,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
const RETRY: u64 = 300;
pub fn interval(value: &str) -> Result<u64, String> {
    let (number, unit) = value.split_at(
        value
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(value.len()),
    );
    let multiplier = match unit {
        "s" | "" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 86400,
        _ => return Err("Use a duration such as 30m, 1h, or 2d".into()),
    };
    number
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(multiplier))
        .filter(|n| *n > 0 && *n <= 365 * 86400)
        .ok_or_else(|| "Duration must be between 1 second and 365 days".into())
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
struct Control {
    target: Option<i64>,
    manual: Option<i64>,
    paused: bool,
    stopped: bool,
    status: Value,
}
pub struct Scheduler {
    control: Arc<Mutex<Control>>,
    child: Arc<Mutex<Option<Child>>>,
    automatic: bool,
    enabled: bool,
}
impl Scheduler {
    pub fn start(
        database: PathBuf,
        scanner: PathBuf,
        automatic: bool,
        manual: bool,
        threshold: u64,
        initial_root: Option<PathBuf>,
    ) -> Self {
        let enabled = automatic || manual;
        let control = Arc::new(Mutex::new(Control {
            target: None,
            manual: None,
            paused: false,
            stopped: false,
            status: json!({"enabled":enabled,"automatic":automatic,"paused":false,"running":false,"message":"","last_completed":null,"next_due":null,"attempts":0,"interval_seconds":threshold,"initial_scan":initial_root.is_some()}),
        }));
        let child = Arc::new(Mutex::new(None::<Child>));
        let c = control.clone();
        let process = child.clone();
        std::thread::spawn(move || {
            let mut target = None;
            let mut scope = None::<String>;
            let mut attempts = HashMap::<String, (Instant, i64)>::new();
            let mut last_tick = Instant::now() - Duration::from_secs(5);
            let mut message = String::new();
            let mut count = 0;
            let mut active_scope = None::<String>;
            let mut bootstrap = initial_root;
            let mut boot_started = false;
            loop {
                std::thread::sleep(Duration::from_millis(100));
                let (selected, manual, paused) = {
                    let mut c = c.lock().unwrap();
                    if c.stopped {
                        break;
                    }
                    (c.target, c.manual.take(), c.paused)
                };
                if let Some(root) = bootstrap.take() {
                    if automatic {
                        let mut p = process.lock().unwrap();
                        if c.lock().unwrap().stopped {
                            break;
                        }
                        match std::process::Command::new(&scanner)
                            .arg("--scan-only")
                            .arg("--cache-db")
                            .arg(&database)
                            .arg("--")
                            .arg(&root)
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .spawn()
                        {
                            Ok(child) => {
                                *p = Some(child);
                                boot_started = true;
                                message = format!(
                                    "Creating the first scan of {}. Results appear when it is saved.",
                                    root.display()
                                );
                            }
                            Err(e) => {
                                message = format!(
                                    "Cannot start the first scan: {e}. Install zhandu 0.8.0+ or use --scanner PATH, then restart this command."
                                )
                            }
                        }
                    } else {
                        message="No saved scan for PATH. Omit --no-auto-rescan to create it, or run zhandu PATH --scan-only first.".into();
                    }
                }
                let mut running = false;
                {
                    let mut p = process.lock().unwrap();
                    if let Some(child) = p.as_mut() {
                        match child.try_wait() {
                            Ok(Some(code)) => {
                                if let Some(key) = active_scope.take() {
                                    if code.success() {
                                        attempts.remove(&key);
                                    } else {
                                        attempts.insert(key, (Instant::now(), now()));
                                    }
                                }
                                message=match code.code(){Some(0)=>"Scan complete; saved snapshot updated".into(),Some(2)=>"Scan incomplete or scanner incompatible; previous complete snapshot retained. Requires zhandu 0.8.0+; see terminal details. Retrying in 5 minutes.".into(),_=>"Scan failed. Install zhandu 0.8.0+ or use --scanner PATH; see terminal output. Retrying in 5 minutes.".into()};
                                if boot_started && !code.success() {
                                    message="Initial scan did not complete. Check terminal details and zhandu 0.8.0+ availability, then restart with PATH.".into();
                                }
                                boot_started = false;
                                *p = None;
                            }
                            Ok(None) => running = true,
                            Err(e) => {
                                message = format!("Cannot check scanner: {e}");
                                running = true;
                            }
                        }
                    }
                }
                if manual.is_none()
                    && selected == target
                    && last_tick.elapsed() < Duration::from_secs(1)
                {
                    continue;
                }
                last_tick = Instant::now();
                if !database.exists() {
                    let mut state = c.lock().unwrap();
                    state.status = json!({"enabled":enabled,"automatic":automatic,"paused":state.paused,"running":running,"message":message,"interval_seconds":threshold,"initial_scan":boot_started,"last_completed":null,"next_due":null,"attempts":count});
                    continue;
                }
                let snapshots = match data::snapshots(&database) {
                    Ok(s) => s,
                    Err(e) => {
                        c.lock().unwrap().status["message"] =
                            json!(format!("Cannot check snapshot freshness: {e}"));
                        continue;
                    }
                };
                if selected != target {
                    target = selected;
                    scope = selected.and_then(|id| {
                        snapshots
                            .iter()
                            .find(|s| s.id == id)
                            .map(|s| s.scope_key.clone())
                    });
                }
                attempts.retain(|key, _| snapshots.iter().any(|s| &s.scope_key == key));
                let latest = scope
                    .as_ref()
                    .and_then(|key| snapshots.iter().find(|s| &s.scope_key == key));
                let completed = scope.as_ref().and_then(|key| {
                    snapshots
                        .iter()
                        .filter(|s| &s.scope_key == key && !s.interrupted && s.errors == 0)
                        .map(|s| s.saved)
                        .max()
                });
                let due = completed
                    .map(|saved| saved.saturating_add(threshold as i64))
                    .unwrap_or(0);
                let retry = scope.as_ref().and_then(|key| attempts.get(key));
                let ready =
                    retry.is_none_or(|(time, _)| time.elapsed() >= Duration::from_secs(RETRY));
                let candidate = manual
                    .and_then(|id| snapshots.iter().find(|s| s.id == id))
                    .or_else(|| {
                        if automatic && !paused && ready && now() >= due {
                            latest
                        } else {
                            None
                        }
                    });
                if !running && let Some(snapshot) = candidate {
                    attempts.insert(snapshot.scope_key.clone(), (Instant::now(), now()));
                    count += 1;
                    let result = data::Store::rescan_command(&database, snapshot.id, &scanner)
                        .and_then(|mut command| {
                            command
                                .stdin(std::process::Stdio::null())
                                .stdout(std::process::Stdio::null());
                            let mut p = process.lock().unwrap();
                            if c.lock().unwrap().stopped {
                                return Err("Viewer stopping".into());
                            }
                            *p = Some(command.spawn()?);
                            Ok(())
                        });
                    match result {
                        Ok(()) => {
                            running = true;
                            active_scope = Some(snapshot.scope_key.clone());
                            message = format!("Refreshing {} in background…", snapshot.root);
                        }
                        Err(e) => {
                            message = format!(
                                "Cannot start scanner: {e}. Install zhandu 0.8.0+ or use --scanner PATH. Retrying in 5 minutes."
                            )
                        }
                    }
                }
                let next_due = scope.as_ref().map(|key| {
                    due.max(attempts.get(key).map_or(0, |(_, time)| time + RETRY as i64))
                });
                let mut state = c.lock().unwrap();
                state.status = json!({"enabled":enabled,"automatic":automatic,"paused":state.paused,"running":running,"message":message,"last_completed":completed,"next_due":if automatic&&!state.paused{next_due}else{None},"attempts":count,"observed":scope.is_some(),"interval_seconds":threshold,"initial_scan":boot_started});
            }
        });
        Self {
            control,
            child,
            automatic,
            enabled,
        }
    }
    pub fn observe(&self, id: i64) {
        self.control.lock().unwrap().target = Some(id);
    }
    pub fn status(&self) -> Value {
        self.control.lock().unwrap().status.clone()
    }
    pub fn pause(&self, paused: bool) -> Result<(), &'static str> {
        if !self.automatic {
            return Err("Automatic refresh is disabled by --no-auto-rescan");
        }
        let mut c = self.control.lock().unwrap();
        c.paused = paused;
        c.status["paused"] = json!(paused);
        Ok(())
    }
    pub fn manual(&self, id: i64) -> Result<(), &'static str> {
        if !self.enabled {
            return Err("Rescans are disabled; omit --no-auto-rescan or add --allow-rescan");
        }
        let mut c = self.control.lock().unwrap();
        if c.manual.is_some() || c.status["running"] == true {
            return Err("A filesystem scan is already running");
        }
        c.manual = Some(id);
        Ok(())
    }
    pub fn stop(&self) {
        self.control.lock().unwrap().stopped = true;
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duration_options() {
        assert_eq!(interval("1h").unwrap(), 3600);
        assert_eq!(interval("6h").unwrap(), 21600);
        assert_eq!(interval("30m").unwrap(), 1800);
        for s in ["0", "-1h", "1.5h", "999999999999999999d", "1w"] {
            assert!(interval(s).is_err());
        }
    }
}
