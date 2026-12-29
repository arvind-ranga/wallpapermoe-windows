use std::process::Command;

const TASK_NAME: &str = "WallpaperMoeNext";

fn exe_path() -> Result<String, String> {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .map_err(|e| e.to_string())
}

/// Creates/replaces the scheduled task that runs `WallpaperMoe.exe --next`.
/// This is how auto-rotation works with zero idle RAM: no tray, no service —
/// Windows Task Scheduler wakes the exe briefly, it changes the wallpaper and exits.
pub fn set_schedule(minutes: u32) -> Result<String, String> {
    if minutes == 0 {
        return remove_schedule();
    }
    let exe = exe_path()?;
    let tr = format!("\"{exe}\" --next");
    let (sc, mo): (&str, Option<String>) = if minutes % 10080 == 0 && minutes >= 10080 {
        ("WEEKLY", Some((minutes / 10080).to_string()))
    } else if minutes % 1440 == 0 {
        ("DAILY", Some((minutes / 1440).to_string()))
    } else if minutes % 60 == 0 && minutes <= 744 * 60 {
        ("HOURLY", Some((minutes / 60).to_string()))
    } else if minutes < 1440 {
        ("MINUTE", Some(minutes.to_string()))
    } else {
        ("DAILY", Some(((minutes + 1439) / 1440).to_string()))
    };

    let mut cmd = Command::new("schtasks");
    cmd.args(["/Create", "/TN", TASK_NAME, "/TR", &tr, "/SC", sc, "/F"]);
    if let Some(mo) = &mo {
        cmd.args(["/MO", mo]);
    }
    let out = cmd.output().map_err(|e| format!("Could not run schtasks: {e}"))?;
    if out.status.success() {
        Ok(format!(
            "Auto-rotation ON (every {minutes} min) via Task Scheduler \"{TASK_NAME}\". \
             WallpaperMoe uses no background RAM — Windows wakes it only to change the picture."
        ))
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Err(format!(
            "Task Scheduler refused: {} {}",
            err,
            stdout
        ))
    }
}

pub fn remove_schedule() -> Result<String, String> {
    let out = Command::new("schtasks")
        .args(["/Delete", "/TN", TASK_NAME, "/F"])
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok("Auto-rotation OFF. Scheduled task removed.".into())
    } else {
        Ok("Auto-rotation OFF (no scheduled task was found).".into())
    }
}

pub fn schedule_status() -> String {
    let out = Command::new("schtasks")
        .args(["/Query", "/TN", TASK_NAME, "/FO", "LIST"])
        .output();
    match out {
        Ok(o) if o.status.success() => {
            let text = String::from_utf8_lossy(&o.stdout).to_string();
            let next = text
                .lines()
                .find(|l| l.contains("Next Run"))
                .map(|l| l.trim().to_string())
                .unwrap_or_else(|| "Scheduled".into());
            format!("Active — {TASK_NAME} · {next}")
        }
        _ => "Not scheduled".into(),
    }
}
