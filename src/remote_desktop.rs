// remote_desktop.rs v1.8.119
//! Optional installed desktop client, discovered once at app startup.
use serde_json::{Value, json};
use std::{path::Path, process::Command, time::Duration};

fn client_id(text: &str) -> Option<String> {
    let id = text.trim();
    (id.len() >= 6 && id.len() <= 16 && id.bytes().all(|c| c.is_ascii_digit())).then(|| id.into())
}

pub(crate) fn discover() -> Value {
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let wsl = std::env::var_os("WSL_DISTRO_NAME").is_some() || kernel.to_lowercase().contains("microsoft");
    let mut command;
    if wsl || cfg!(target_os = "windows") {
        command = Command::new(if wsl { "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe" } else { "powershell.exe" });
        command.args(["-NoProfile", "-NonInteractive", "-Command", "$ErrorActionPreference='Stop'; $paths=@((Join-Path $env:ProgramFiles 'RustDesk\\rustdesk.exe'),(Join-Path $env:LOCALAPPDATA 'Programs\\RustDesk\\rustdesk.exe')); $client=$paths | Where-Object {Test-Path -LiteralPath $_ -PathType Leaf} | Select-Object -First 1; if(-not $client){exit 1}; & $client --get-id"]);
    } else if cfg!(target_os = "macos") {
        let home = std::env::var_os("HOME").unwrap_or_default();
        let local = Path::new(&home).join("Applications/RustDesk.app/Contents/MacOS/RustDesk");
        command = Command::new(if local.is_file() { local } else { "/Applications/RustDesk.app/Contents/MacOS/RustDesk".into() });
        command.arg("--get-id");
    } else {
        let Ok(sessions) = crate::app_update::run(Command::new("loginctl").args(["list-sessions", "--no-legend"]), Duration::from_secs(3)) else { return Value::Null; };
        let graphical = sessions.lines().take(32).filter_map(|line| line.split_whitespace().next()).any(|session| {
            crate::app_update::run(Command::new("loginctl").args(["show-session", session, "-p", "Type", "--value"]), Duration::from_secs(2))
                .is_ok_and(|kind| matches!(kind.trim(), "x11" | "wayland"))
        });
        if !graphical { return Value::Null; }
        command = Command::new("rustdesk");
        command.arg("--get-id");
    }
    crate::app_update::run(&mut command, Duration::from_secs(15)).ok()
        .and_then(|output| client_id(&output)).map_or(Value::Null, |id| json!({"id":id}))
}

struct Shot {
    device:String,
    id:String,
    offer:Option<String>,
    answer:Option<String>,
    started:std::time::Instant,
}
static SHOT:std::sync::Mutex<Option<Shot>>=std::sync::Mutex::new(None);

pub(crate) fn offer(device:&str,id:&str,sdp:&str)->bool {
    let mut slot=SHOT.lock().unwrap();
    if slot.as_ref().is_some_and(|shot|shot.started.elapsed().as_secs()<18){return false;}
    if !sdp.starts_with("v=0")||sdp.len()>8000{return false;}
    *slot=Some(Shot{device:device.into(),id:id.into(),offer:Some(sdp.into()),answer:None,started:std::time::Instant::now()});
    true
}

pub(crate) fn pending()->Value {
    let mut slot=SHOT.lock().unwrap();
    if slot.as_ref().is_some_and(|shot|shot.started.elapsed().as_secs()>=18){*slot=None;}
    slot.as_mut().and_then(|shot|shot.offer.take().map(|offer|json!({"id":shot.id,"sdp":offer}))).unwrap_or(Value::Null)
}

pub(crate) fn take_answer()->Option<Value> {
    let mut slot=SHOT.lock().unwrap();
    let shot=slot.as_mut()?;
    let answer=shot.answer.take()?;
    Some(json!({"device":shot.device,"id":shot.id,"desktop_answer":answer}))
}

pub(crate) fn handle_shot(value:&Value)->std::io::Result<Value> {
    let mut slot=SHOT.lock().unwrap();
    let shot=slot.as_mut().filter(|shot|value["id"]==shot.id&&shot.started.elapsed().as_secs()<18)
        .ok_or_else(||crate::invalid("Richiesta schermata scaduta"))?;
    if let Some(sdp)=value["sdp"].as_str(){
        if !sdp.starts_with("v=0")||sdp.len()>16000{return Err(crate::invalid("Risposta schermata non valida"));}
        shot.answer=Some(sdp.into());
        return Ok(json!({"ok":true}));
    }
    *slot=None;
    drop(slot);
    snapshot().map(|image|json!({"image":image}))
}

fn snapshot() -> std::io::Result<String> {
    let script=r#"
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
$r=[Windows.Forms.SystemInformation]::VirtualScreen
$b=[Drawing.Bitmap]::new($r.Width,$r.Height)
$g=[Drawing.Graphics]::FromImage($b)
$m=[IO.MemoryStream]::new()
$small=$null
try {
    $g.CopyFromScreen($r.Location,[Drawing.Point]::Empty,$r.Size)
    $scale=[Math]::Min(1.0,1280.0/[Math]::Max($r.Width,$r.Height))
    $small=[Drawing.Bitmap]::new($b,[int]($r.Width*$scale),[int]($r.Height*$scale))
    $small.Save($m,[Drawing.Imaging.ImageFormat]::Jpeg)
    if($m.Length -gt 190000){throw 'Screenshot troppo grande'}
    [Console]::Write([Convert]::ToBase64String($m.ToArray()))
} finally {
    if($small){$small.Dispose()}
    $m.Dispose();$g.Dispose();$b.Dispose()
}
"#;
    let mut command=Command::new("/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe");
    command.args(["-NoProfile","-NonInteractive","-Command",script]);
    let data=String::from_utf8(crate::ssh_settings::command(&mut command,None,Duration::from_secs(8))?).map_err(std::io::Error::other)?;
    let image=format!("data:image/jpeg;base64,{data}");
    crate::terminal::image_bytes(&image)?;
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_only_plain_desktop_ids() {
        assert_eq!(client_id(" 96335341\r\n"), Some("96335341".into()));
        for invalid in ["", "12345", "123456?password=secret", "123456/", "a123456", "123456\nnoise", "12345678901234567"] {
            assert_eq!(client_id(invalid), None);
        }
    }
}
