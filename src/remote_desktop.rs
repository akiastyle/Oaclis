// remote_desktop.rs v1.14.250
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

pub(crate) fn page_url(value:&str)->bool {
    value.starts_with("http://localhost/")&&value.len()<=2048&&!value.contains(['\r','\n','\\','\0'])
}

pub(crate) fn snapshot(url:&str)->std::io::Result<String> {
    use std::{fs,io,net::TcpStream,process::{Child,Stdio},time::Instant};
    use tungstenite::Message;
    if !page_url(url){return Err(crate::invalid("Link locale non valido"));}
    let config=Path::new(&std::env::var_os("HOME").unwrap_or_default()).join(".config/oaclis/screenshot-chrome");
    let chrome=fs::read_to_string(config).map_err(|_|crate::invalid("Browser per cattura non configurato"))?;
    let chrome=chrome.trim();
    struct Browser {child:Option<Child>,dir:std::path::PathBuf}
    impl Drop for Browser {
        fn drop(&mut self){
            if let Some(child)=self.child.as_mut(){
                let _=Command::new("kill").args(["-KILL","--",&format!("-{}",child.id())]).status();
                let _=child.kill();let _=child.wait();
            }
            let _=fs::remove_dir_all(&self.dir);
        }
    }
    let dir=Path::new("/dev/shm").join(format!("oaclis-page-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(io::Error::other)?.as_nanos()));
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(&dir)?;
    let mut browser=Browser{child:None,dir};
    use std::os::unix::process::CommandExt;
    browser.child=Some(Command::new(chrome).process_group(0).args(["--headless","--no-sandbox","--disable-gpu",
        "--no-first-run","--disable-background-networking","--no-default-browser-check",
        "--remote-debugging-port=0","--window-size=1080,900","--proxy-server=http://127.0.0.1:9"])
        .arg(format!("--user-data-dir={}",browser.dir.display())).arg(url)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?);
    let deadline=Instant::now()+Duration::from_secs(8);
    let port=loop{
        if let Ok(value)=fs::read_to_string(browser.dir.join("DevToolsActivePort")) {
            if let Some(port)=value.lines().next().and_then(|line|line.parse::<u16>().ok()){break port;}
        }
        if Instant::now()>=deadline{return Err(crate::invalid("Browser non disponibile"));}
        std::thread::sleep(Duration::from_millis(50));
    };
    let agent=ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(2))).build().new_agent();
    let mut response=agent.get(format!("http://127.0.0.1:{port}/json/list")).call().map_err(io::Error::other)?;
    let tabs:Value=serde_json::from_str(&response.body_mut().read_to_string().map_err(io::Error::other)?)?;
    let ws=tabs.as_array().and_then(|tabs|tabs.iter().find(|tab|tab["type"]=="page"))
        .and_then(|tab|tab["webSocketDebuggerUrl"].as_str()).ok_or_else(||crate::invalid("Pagina non disponibile"))?;
    let stream=TcpStream::connect(("127.0.0.1",port))?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let (mut socket,_)=tungstenite::client(ws,stream).map_err(io::Error::other)?;
    let mut id=0;
    let mut call=|method:&str,params:Value|->io::Result<Value>{
        id+=1;
        socket.send(Message::Text(json!({"id":id,"method":method,"params":params}).to_string().into())).map_err(io::Error::other)?;
        loop{
            if Instant::now()>=deadline{return Err(crate::invalid("Cattura scaduta"));}
            if let Message::Text(text)=socket.read().map_err(io::Error::other)? {
                let value:Value=serde_json::from_str(text.as_str())?;
                if value["id"]==id{return Ok(value["result"].clone());}
            }
        }
    };
    loop{
        let loaded=call("Runtime.evaluate",json!({"expression":"document.readyState === 'complete' && location.origin === 'http://localhost'","returnByValue":true}))?;
        if loaded["result"]["value"]==true{break;}
        std::thread::sleep(Duration::from_millis(80));
    }
    let shot=call("Page.captureScreenshot",json!({"format":"jpeg","quality":65,"captureBeyondViewport":false}))?;
    let bytes=shot["data"].as_str().filter(|data|data.len()<=524288).ok_or_else(||crate::invalid("Immagine non disponibile o troppo grande"))?;
    let image=format!("data:image/jpeg;base64,{bytes}");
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
