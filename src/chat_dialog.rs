// chat_dialog.rs v1.1.15
use serde_json::{Value,json};
use std::{io::{self,BufRead,Write},process::{ChildStdin,Command,Stdio},sync::Mutex};

const CHAT: &str = "01a0c7f2-3033-7c61-93b9-757ca6aad059";
static RUN: Mutex<(Option<ChildStdin>,Option<Value>)> = Mutex::new((None,None));

pub(crate) fn request(value: &Value) -> io::Result<Value> {
    let invalid = |message| io::Error::other(message);
    if value["chat_id"]!=CHAT { return Err(invalid("Dialogo disponibile solo in AI SPAAIC")); }
    let mut run=RUN.lock().unwrap();
    match value["action"].as_str() {
        Some("open") if run.0.is_none() => {
            let home=std::env::var_os("HOME").ok_or_else(||invalid("HOME non disponibile"))?;
            let script=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/chat-dialog.cjs");
            let core=std::path::Path::new(&home).join("_path/google-images-local/node_modules/playwright-core/lib/coreBundle.js");
            let windows_path = |path: &std::path::Path| -> io::Result<String> {
                let output=Command::new("wslpath").arg("-w").arg(path).output()?;
                if !output.status.success() { return Err(invalid("Percorso Windows non disponibile")); }
                Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
            };
            let mut command=Command::new("/mnt/c/Program Files/nodejs/node.exe");
            command.arg(windows_path(&script)?).arg(CHAT).arg(windows_path(&core)?)
                .env_remove("PLAYWRIGHT_MCP_EXTENSION_TOKEN")
                .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
            let mut child=command.spawn()?;
            run.0=child.stdin.take();
            run.1=Some(json!({"stage":"opening","message":"Attendo la conferma nell’estensione Playwright di Chrome…"}));
            let out=child.stdout.take().unwrap();
            std::thread::spawn(move || {
                for line in io::BufReader::new(out).lines().map_while(Result::ok) {
                    if let Ok(status)=serde_json::from_str::<Value>(&line) { RUN.lock().unwrap().1=Some(status); }
                }
                let _=child.wait();
                let mut run=RUN.lock().unwrap();
                run.0=None;
                if !matches!(run.1.as_ref().and_then(|v|v["stage"].as_str()),Some("error"|"done"|"stopped")) {
                    run.1=Some(json!({"stage":"error","message":"Chrome si è chiuso o non è disponibile."}));
                }
            });
        }
        Some("start") => {
            if run.1.as_ref().is_none_or(|status|status["stage"]!="ready") { return Err(invalid("Attendi l’apertura di Chrome")); }
            let url=value["url"].as_str().filter(|url|url.len()<=200).ok_or_else(||invalid("Link non valido"))?;
            let text=value["text"].as_str().map(str::trim).filter(|text|!text.is_empty()&&text.len()<=8000).ok_or_else(||invalid("Scrivi un primo messaggio fino a 8000 byte"))?;
            let input=run.0.as_mut().ok_or_else(||invalid("Chrome non disponibile"))?;
            writeln!(input,"{}",json!({"action":"start","url":url,"text":text}))?;
            run.1=Some(json!({"stage":"running","message":"Avvio del dialogo…"}));
        }
        Some("stop") => {
            if let Some(input)=run.0.as_mut() { let _=writeln!(input,"{{\"action\":\"stop\"}}"); }
        }
        Some("open"|"status") => {}
        _ => return Err(invalid("Comando dialogo non valido")),
    }
    Ok(run.1.clone().unwrap_or_else(||json!({"stage":"closed"})))
}
