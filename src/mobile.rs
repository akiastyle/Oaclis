// mobile.rs v1.26.797
//! Explicit mobile invitations. Relay credentials never enter browser responses or logs.
use crate::invalid;
use qrcode::{QrCode, render::svg};
use serde_json::{Value, json};
use std::{io::{self, Read}, path::{Path, PathBuf}, sync::{Arc, Mutex, OnceLock}, thread, time::Duration};

const ENDPOINT: &str = "https://oaclis.krprojects.it/auth";
const ACCESS_URL: &str = "https://oaclis.krprojects.it/";
const INVITE_PREFIX: &str = "https://oaclis.krprojects.it/auth#pair=";

fn invitation_qr(url: &str) -> io::Result<String> {
    let code = url.strip_prefix(INVITE_PREFIX).ok_or_else(|| invalid("Invito mobile non valido"))?;
    if code.len() != 64 || !code.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("Invito mobile non valido"));
    }
    use sha2::{Digest,Sha256};
    let id:String=Sha256::digest(code.as_bytes()).iter().map(|byte|format!("{byte:02x}")).collect();
    let target=format!("https://oaclis.krprojects.it/auth/{id}#pair={code}");
    Ok(QrCode::new(target).map_err(io::Error::other)?
        .render::<svg::Color>().min_dimensions(288, 288).build())
}

fn request(config: &Path, payload: Value) -> io::Result<Value> {
    let authority=crate::mobile_auth::at(config)?;
    let admin_key = authority.admin_key();
    let body = serde_json::to_vec(&payload)?;
    if body.len() > 131072 { return Err(invalid("Selezione troppo ampia")); }
    let action = payload["action"].as_str().unwrap_or("");
    let label=match action {"admin-list"=>"Controllo telefoni collegati","chat-access"=>"Lettura chat autorizzate","set-chat-access"=>"Aggiornamento chat autorizzate","invite"=>"Preparazione abbinamento telefono","approve"=>"Approvazione telefono","revoke"=>"Rimozione abbinamento telefono",_=>"Operazione collegamento mobile"};
    let context=payload["id"].as_str().map(|device|format!("PWA · {} · {label}",authority.phone_name(device))).unwrap_or_else(||format!("PWA · {label}"));
    if action!="console-exchange" {crate::state_transport::log(format!("{context}: richiesta inviata"));}
    static CLIENT: OnceLock<ureq::Agent> = OnceLock::new();
    let client = CLIENT.get_or_init(|| ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .timeout_connect(Some(Duration::from_secs(3)))
        .max_redirects(0).build().into());
    let response = client.post(ENDPOINT)
        .header("Origin", "https://oaclis.krprojects.it")
        .header("Content-Type", "application/json")
        .header("X-Admin-Key", &admin_key)
        .send(body);
    let mut response = response.map_err(|_| {
        crate::state_transport::log(format!("{context}: collegamento non disponibile"));
        io::Error::other("Collegamento mobile non disponibile. Riprova.")
    })?;
    let mut bytes = Vec::new();
    response.body_mut().as_reader().take(1048577).read_to_end(&mut bytes)?;
    if bytes.len() > 1048576 { return Err(invalid("Risposta mobile troppo ampia")); }
    let reply: Value = serde_json::from_slice(&bytes).map_err(|_| io::Error::other("Risposta mobile non valida"))?;
    if action!="console-exchange" {crate::state_transport::log(format!("{context}: completato"));}
    Ok(reply)
}

pub(crate) fn access_qr() -> io::Result<Value> {
    let svg = QrCode::new(ACCESS_URL).map_err(io::Error::other)?.render::<svg::Color>().min_dimensions(288,288).build();
    Ok(json!({"qr_svg":svg}))
}

pub(crate) fn invite(config: &Path) -> io::Result<Value> {
    let authority = crate::mobile_auth::at(config)?;
    let (hash, secret) = authority.invitation()?;
    let reply = request(config,json!({"action":"invite","invite_hash":hash}));
    if !reply.as_ref().is_ok_and(|value|value["ok"]==true) {
        let _ = authority.discard_invitation(&hash);
        return Err(io::Error::other("Preparazione abbinamento mobile non riuscita"));
    }
    let qr = invitation_qr(&format!("{INVITE_PREFIX}{secret}"))?;
    Ok(json!({"qr_svg":qr,"expires_in":600}))
}


fn listed_devices(reply: &Value, status: &str) -> io::Result<Value> {
    let devices = reply["devices"].as_array().ok_or_else(|| invalid("Richieste mobile non disponibili"))?;
    let mut pending = Vec::new();
    for device in devices.iter().filter(|d| d["status"] == status) {
        let id = device["id"].as_str().unwrap_or("");
        let name = device["name"].as_str().unwrap_or("");
        if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) || name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
            return Err(invalid("Richiesta mobile non valida"));
        }
        pending.push(if status == "approved" { json!({"id":format!("mobile-{id}"),"name":name,"kind":"mobile","active":device["active"] == true}) } else { json!({"id":id,"name":name}) });
    }
    Ok(json!({"devices":pending}))
}

fn approved_devices(config:&Path,reply:&Value)->io::Result<Value> {
    let mut listed=listed_devices(reply,"approved")?;
    let authority=crate::mobile_auth::at(config)?.authority();
    listed["devices"].as_array_mut().unwrap().retain_mut(|device| {
        let id=device["id"].as_str().unwrap().strip_prefix("mobile-").unwrap();
        if let Some(phone)=authority.phones.get(id){device["name"]=json!(phone.name);device["chat_ids"]=json!(phone.chats);true}else{false}
    });
    Ok(listed)
}
pub(crate) fn pending(config: &Path) -> io::Result<Value> {
    let reply=request(config,json!({"action":"admin-list"}))?;
    let mut listed=listed_devices(&reply,"pending")?;
    let authority=crate::mobile_auth::at(config)?;
    listed["devices"].as_array_mut().unwrap().retain(|device| {
        let remote=reply["devices"].as_array().unwrap().iter().find(|item|item["id"]==device["id"]).unwrap();
        authority.pending(device["id"].as_str().unwrap(),device["name"].as_str().unwrap(),&remote["pairing"])
    });
    Ok(listed)
}

pub(crate) fn approve(config: &Path, value: &Value, registry: &Registry) -> io::Result<Value> {
    let _exchange = registry.exchange.lock().unwrap();
    let id = value["id"].as_str().unwrap_or("");
    let accept = value["accept"].as_bool().ok_or_else(|| invalid("Conferma mobile richiesta"))?;
    if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) { return Err(invalid("Telefono non valido")); }
    let authority=crate::mobile_auth::at(config)?;
    let pending=if accept {
        let roster=request(config,json!({"action":"admin-list"}))?;
        listed_devices(&roster,"pending")?;
        let device=roster["devices"].as_array().unwrap().iter().find(|device|device["id"]==id && device["status"]=="pending").cloned().ok_or_else(||invalid("Richiesta mobile non disponibile"))?;
        if !authority.pending(id,device["name"].as_str().unwrap(),&device["pairing"]){return Err(invalid("Nuovo abbinamento mobile richiesto"));}
        Some(device)
    }else{authority.revoke(id)?;None};
    let reply = request(config, json!({"action":if accept {"approve"} else {"revoke"},"id":id}))?;
    if reply["ok"] != true { return Err(io::Error::other("Conferma non riuscita. Riprova.")); }
    if accept {
        let device=pending.unwrap();authority.approve(id,device["name"].as_str().unwrap(),&device["pairing"])?;
        if let Ok(reply) = request(config, json!({"action":"admin-list"})).and_then(|r| approved_devices(config, &r)) {
            *registry.devices.lock().unwrap() = reply["devices"].as_array().unwrap().clone();
        }
    } else {
        registry.devices.lock().unwrap().retain(|d| d["id"] != format!("mobile-{id}"));
    }
    Ok(json!({"ok":true,"devices":registry.snapshot()}))
}

pub(crate) struct Registry {
    devices: Mutex<Vec<Value>>,
    exchange: Mutex<()>,
}
impl Registry {
    fn expire_flows(device:&mut Value,now:u64) {
        if let Some(flows)=device.get_mut("chat_flows").and_then(Value::as_object_mut){flows.retain(|_,activity|{let directions=activity.as_object_mut().unwrap();directions.retain(|_,time|time.as_u64().is_some_and(|time|now.saturating_sub(time)<10000));!directions.is_empty()});}
    }
    pub(crate) fn snapshot(&self) -> Vec<Value> {
        let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
        let mut devices=self.devices.lock().unwrap();
        for device in devices.iter_mut(){Self::expire_flows(device,now);}
        devices.iter().map(|device| {
            let mut device=device.clone();
            for key in ["flow_in","flow_out"] { device[key]=json!(device[key].as_u64().is_some_and(|time|now.saturating_sub(time)<2150)); }
            device
        }).collect()
    }
    fn flow(&self, id:&str, key:&str, chat:&str) {
        if let Some(device)=self.devices.lock().unwrap().iter_mut().find(|device|device["id"].as_str().is_some_and(|value|value.strip_prefix("mobile-")==Some(id))) {
            let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
            device[key]=json!(now);
            let flows=device.as_object_mut().unwrap().entry("chat_flows").or_insert_with(||json!({})).as_object_mut().unwrap();
            flows.entry(chat).or_insert_with(||json!({}))[key]=json!(now);
            Self::expire_flows(device,now);
        }
    }
}

fn console_peer(config:&Path,chat:&str)->io::Result<Option<crate::devices::Device>> {
    let state=crate::state_store::snapshot(config)?;
    let runtime=crate::shared_settings::runtime(config)?;
    let links=state.links.values().filter(|link|link["entry"]["id"]==chat).collect::<Vec<_>>();
    let peer=|link:&Value| if link["source"]=="master" {link["target"].as_str().map(str::to_owned)}
        else if link["target"]=="master" {link["source"].as_str().map(str::to_owned)} else {None};
    let active=links.iter().filter_map(|link|peer(link)).find(|id|
        runtime[id]["available"]==true && runtime[id]["active_chats"].as_array().is_some_and(|chats|chats.iter().any(|id|id==chat)));
    let selected=active.or_else(||{
        if crate::terminal::active_chats().iter().any(|id|id==chat) {return None;}
        links.iter().find_map(|link|{
            if link["operation"]!="sync" || link["scopes"]["chat"]==false {return None;}
            let side=if link["source"]=="master" {"target"} else {"source"};
            (link["flow"]["newer"]==side && link["flow"]["proofs"][side]["sha256"].is_string()).then(||peer(link)).flatten()
        })
    });
    let Some(id)=selected else {return Ok(None);};
    let device=crate::devices::load(config.join("devices.json"))?.into_iter().find(|d|d.id==id)
        .ok_or_else(||invalid("Dispositivo della chat non disponibile"))?;
    Ok(Some(device))
}

pub(crate) fn start(config: PathBuf, enabled: bool) -> Arc<Registry> {
    let registry = Arc::new(Registry { devices: Mutex::new(Vec::new()), exchange: Mutex::new(()) });
    {
        let console_config = config.clone();
        let console_registry = registry.clone();
        thread::spawn(move || {
            let mut results = Vec::<Value>::new();
            // Keep per-chat animation metadata local; relay packets stay unchanged.
            let mut deliveries=Vec::<(String,String)>::new();
            let mut pending_log:Option<(String,bool)>=None;
            let mut last_read=String::new();
            let mut routes=std::collections::BTreeMap::<String,Option<crate::devices::Device>>::new();
            let mut sent_jobs:Option<Vec<Value>>=None;
            let mut sent_active:Option<Vec<String>>=None;
            let authority = loop {match crate::mobile_auth::at(&console_config) {Ok(authority)=>break authority,Err(_) if enabled=>return,Err(_)=>thread::sleep(Duration::from_secs(5))}};
            let identity=crate::state_store::identity(&console_config).unwrap_or_default();
            let host=if enabled{"master".to_owned()}else if identity.len()==32{identity.clone()}else{return};
            let mut profiles=Value::Null;
            let mut sent_profiles=None;
            let mut profile_checked=std::time::Instant::now()-Duration::from_secs(10);
            let shot_device=std::fs::read_to_string(console_config.join("desktop-shot-device")).ok()
                .map(|value|value.trim().to_owned())
                .filter(|value|value.len()==64&&value.bytes().all(|byte|byte.is_ascii_hexdigit()));
            let mut serving=enabled;
            loop {
                let mut active = false;
                let jobs=if serving{authority.visible_jobs()}else{vec![]};
                let mut active_chats=if serving{authority.active_chats()}else{vec![]};
                if enabled && serving && let Ok(runtime)=crate::shared_settings::runtime(&console_config) {
                    for (peer,chats) in profiles.as_object().into_iter().flatten() {
                        for chat in runtime[format!("peer-{peer}")]["active_chats"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                            if chats.get(chat).is_some() {active_chats.push(chat.to_owned());}
                        }
                    }
                    active_chats.sort();active_chats.dedup();
                }
                let mut packet=json!({"action":"console-exchange","host":host,"results":results,"security":authority.security(),"desktop_shot_device":shot_device});
                if enabled && profile_checked.elapsed()>=Duration::from_secs(2) {
                    if let Ok(backups)=crate::mobile_auth::backup_profiles(&console_config){profiles=json!(backups);}
                    profile_checked=std::time::Instant::now();
                }
                let send_profiles=enabled && profiles.is_object() && sent_profiles.as_ref()!=Some(&profiles) && results.is_empty();
                if send_profiles {packet["backups"]=profiles.clone();packet["primary_host"]=json!(identity);}
                if serving && sent_jobs.as_ref()!=Some(&jobs){packet["jobs"]=json!(jobs);}
                if serving && sent_active.as_ref()!=Some(&active_chats){packet["active_chats"]=json!(active_chats);}
                if let Ok(reply) = request(&console_config, packet) {
                    if send_profiles && reply["host"].is_string(){sent_profiles=Some(profiles.clone());}
                    let owner=reply["host"].as_str().unwrap_or("master");
                    {
                        let mut devices=console_registry.devices.lock().unwrap();
                        if !enabled {
                            let mut next=reply["devices"].as_array().cloned().unwrap_or_default();
                            for phone in &mut next {if let Some(previous)=devices.iter().find(|p|p["id"]==phone["id"]){for key in ["flow_in","flow_out","chat_flows"]{if let Some(value)=previous.get(key){phone[key]=value.clone();}}}}
                            *devices=next;
                        }
                        let gateway=if owner==host{"master"}else if owner=="master"{reply["primary_host"].as_str().unwrap_or("unknown")}else{owner};
                        for phone in devices.iter_mut(){
                            if phone["gateway"]!=gateway {for key in ["flow_in","flow_out","chat_flows"]{phone.as_object_mut().unwrap().remove(key);}}
                            phone["gateway"]=json!(gateway);phone["gateway_chats"]=reply["available_chats"].clone();
                        }
                    }
                    if owner!=host {
                        serving=false;
                        routes.clear();
                        sent_active=None;sent_jobs=None;results.clear();deliveries.clear();pending_log=None;
                        thread::sleep(Duration::from_secs(2));continue;
                    }
                    if serving {sent_active=Some(active_chats);sent_jobs=Some(jobs);}else{sent_active=None;sent_jobs=None;}
                    serving=true;
                    active = reply["console_active"] == true;
                    if let Some((message,read))=pending_log.take() {
                        if !read || message!=last_read {crate::state_transport::log(message.clone());}
                        last_read=if read {message}else{String::new()};
                    }
                    for (device,chat) in deliveries.drain(..){console_registry.flow(&device,"flow_out",&chat);}
                    results.clear();
                    for command in reply["commands"].as_array().into_iter().flatten().take(1) {
                        let Some(device)=command["device"].as_str().filter(|id|id.len()==64 && id.bytes().all(|b|b.is_ascii_hexdigit())) else {continue;};
                        let Some(id)=command["id"].as_str().filter(|id|id.len()==32 && id.bytes().all(|b|b.is_ascii_hexdigit())) else {continue;};
                        let checked=authority.command(command);
                        if checked.is_err() {crate::state_transport::log("PWA: richiesta rifiutata, autorizzazione non valida".into());}
                        let chat_id=checked.as_ref().ok().and_then(|value|value["chat_id"].as_str()).map(str::to_owned);
                        if let Ok(value)=&checked {
                            if value["action"]=="desktop-shot" {
                                let image=(shot_device.as_deref()==Some(device))
                                    .then(||crate::remote_desktop::snapshot(value["text"].as_str().unwrap_or("")))
                                    .and_then(Result::ok);
                                results.push(match image {
                                    Some(image)=>json!({"device":device,"id":id,"desktop_image":image}),
                                    None=>json!({"device":device,"id":id,"error":true}),
                                });
                                continue;
                            }
                        }
                        let result=checked.and_then(|value|{
                            if matches!(value["action"].as_str(),Some("input"|"stop"|"open"|"create")) { console_registry.flow(device,"flow_in",value["chat_id"].as_str().unwrap()); }
                            let chat_id=value["chat_id"].as_str().unwrap();
                            let action=value["action"].as_str().unwrap_or("");
                            let routed=enabled && !matches!(action,"create"|"engines"|"models");
                            if routed && (action=="open" || !routes.contains_key(chat_id)) {
                                routes.insert(chat_id.to_owned(),console_peer(&console_config,chat_id)?);
                            }
                            let destination=if routed {routes.get(chat_id).and_then(Option::as_ref)} else {None};
                            let result=crate::terminal::request(destination,&value).and_then(|result| {
                                if value["action"]=="create"{authority.allow_created(device,value["chat_id"].as_str().unwrap(),result["new_chat"]["id"].as_str().ok_or_else(||invalid("Nuova chat non disponibile"))?)?;}
                                Ok(result)
                            });
                            if action=="stop" && result.is_ok() {routes.remove(chat_id);}
                            let chat=result.as_ref().ok().and_then(|result|result["new_chat"]["name"].as_str()).map(str::to_owned).unwrap_or_else(||crate::state_transport::chat_name(value["chat_id"].as_str().unwrap_or("")));
                            let action=value["action"].as_str().unwrap_or("");
                            pending_log=Some((format!("PWA · {} · {}",authority.phone_name(device),crate::state_transport::console_message(&chat,action,value["image"].is_string(),&result)),action=="read"&&result.as_ref().is_ok_and(|value|value["unchanged"]==true)));
                            result
                        });
                        let mut answer = json!({"device":device,"id":id});
                        match result { Ok(value) if value["project"].is_object()=>{answer["project"]=value["project"].clone();}, Ok(value) if value["engines"].is_object() || value["models"].is_array()=>{if value["engines"].is_object(){answer["engines"]=value["engines"].clone();}else{answer["models"]=value["models"].clone();}}, Ok(value) if value["new_chat"].is_object()=>{answer["new_chat"]=value["new_chat"].clone();}, Ok(value) => { if let Some(jobs)=value.get("jobs") {answer["jobs"]=jobs.clone();} if let Some(speech)=value.get("speech") {answer["speech"]=speech.clone();} let screen=crate::terminal::mobile_screen(&value); answer.as_object_mut().unwrap().extend(screen.as_object().unwrap().clone()); }, Err(_) => answer["error"] = json!(true) }
                        if answer["screen"].is_string() {if let Some(chat)=chat_id {deliveries.push((device.into(),chat));}}
                        results.push(answer);
                    }
                    if !results.is_empty() { continue; }
                }
                thread::sleep(Duration::from_millis(if active { 200 } else { 2000 }));
            }
        });
        if enabled && config.join("mobile-relay.json").is_file() {
        let worker = registry.clone();
        thread::spawn(move || {
         let mut last_appearance=None;
         loop {
            {
                let _exchange = worker.exchange.lock().unwrap();
                match request(&config, json!({"action":"admin-list"})).and_then(|r| approved_devices(&config, &r)) {
                    Ok(reply) => {
                        {
                            let mut devices=worker.devices.lock().unwrap();
                            let mut next=reply["devices"].as_array().unwrap().clone();
                            for device in &mut next {
                                if let Some(previous)=devices.iter().find(|previous|previous["id"]==device["id"]) {
                                    for key in ["flow_in","flow_out","chat_flows","gateway","gateway_chats"] { if let Some(value)=previous.get(key){device[key]=value.clone();} }
                                    Registry::expire_flows(device,std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64);
                                }
                            }
                            *devices=next;
                        }
                        if let Ok(state)=crate::state_store::snapshot(&config) {
                            if last_appearance.as_ref().is_none_or(|previous| !Arc::ptr_eq(previous,&state.appearance)) {
                                if refresh_chat_appearance(&config,&state,&reply["devices"]).is_ok() { last_appearance=Some(state.appearance.clone()); }
                            }
                        }
                    },
                    Err(_) => { for device in worker.devices.lock().unwrap().iter_mut() { device["active"] = json!(false); } }
                }
            }
            thread::sleep(Duration::from_secs(10));
         }
        });
        }
    }
    registry
}

pub(crate) fn remove(config: &Path, value: &Value, registry: &Registry) -> io::Result<Value> {
    let id = value["id"].as_str().and_then(|s| s.strip_prefix("mobile-")).ok_or_else(|| invalid("Telefono non valido"))?;
    approve(config, &json!({"id":id,"accept":false}), registry)
}

fn refresh_chat_appearance(config:&Path,_state:&crate::state_store::State,devices:&Value)->io::Result<()> {
    let home=config.parent().and_then(Path::parent).ok_or_else(||invalid("Configurazione mobile non valida"))?;
    let codex=std::env::var_os("CODEX_HOME").map(PathBuf::from).unwrap_or_else(||home.join(".codex"));
    let choices=chat_choices(config,&codex,&json!([]))?;
    let authority=crate::mobile_auth::at(config)?.authority();
    for device in devices.as_array().into_iter().flatten() {
        let Some(phone)=device["id"].as_str().and_then(|id|id.strip_prefix("mobile-")).and_then(|id|authority.phones.get(id)) else {continue;};
        let id=device["id"].as_str().unwrap().strip_prefix("mobile-").unwrap();
        let chats:Vec<_>=phone.chats.iter().filter_map(|id|choices.get(id)).cloned().collect();
        let saved=request(config,json!({"action":"chat-access","id":id}))?;
        if json!(chats)!=saved["chats"] && request(config,json!({"action":"set-chat-access","id":id,"chats":chats}))?["ok"]!=true {return Err(invalid("Aggiornamento aspetto chat non riuscito"));}
    }
    Ok(())
}

fn chat_choices(config: &Path, codex: &Path, existing: &Value) -> io::Result<std::collections::BTreeMap<String, Value>> {
    let state = crate::state_store::snapshot(config)?;
    let mut choices = std::collections::BTreeMap::new();
    let mut entries = existing.as_array().cloned().unwrap_or_default();
    entries.extend(state.links.values().filter_map(|link| link.get("entry").cloned()));
    entries.extend(crate::catalog::local_at(codex, config)?);
    for entry in entries {
        let id = entry["id"].as_str().unwrap_or("");
        if !crate::devices::identifier(id) || id.len() > 160 { continue; }
        let label = state.appearance.get(&format!("chat:{id}"))
            .and_then(|r| r.value["label"].as_str()).filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| entry["name"].as_str().unwrap_or("Senza titolo"));
        let value=state.appearance.get(&format!("chat:{id}"));
        choices.insert(id.into(), json!({"id":id,"name":label.chars().filter(|c| !c.is_control()).take(320).collect::<String>(),
            "icon":value.and_then(|record|record.value["icon"].as_str()).unwrap_or(""),"color":value.and_then(|record|record.value["color"].as_str()).unwrap_or(""),
            "number":value.and_then(|record|record.sync["chat_number"].as_u64())}));
    }
    Ok(choices)
}

pub(crate) fn chat_access(config: &Path, codex: &Path, value: &Value, registry: &Registry) -> io::Result<Value> {
    let id = value["id"].as_str().and_then(|s| s.strip_prefix("mobile-")).ok_or_else(|| invalid("Telefono non valido"))?;
    if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) { return Err(invalid("Telefono non valido")); }
    let _exchange = registry.exchange.lock().unwrap();
    let authority=crate::mobile_auth::at(config)?;
    let phone=authority.authority().phones.get(id).cloned().ok_or_else(||invalid("Nuovo abbinamento mobile richiesto"))?;
    let choices = chat_choices(config, codex, &json!([]))?;
    if let Some(selected) = value.get("chats") {
        let selected = selected.as_array().filter(|a| a.len() <= 500).ok_or_else(|| invalid("Selezione chat non valida"))?;
        let mut ids = std::collections::BTreeSet::new();
        let mut chats = Vec::new();
        for item in selected {
            let chat_id = item.as_str().ok_or_else(|| invalid("Chat non valida"))?;
            let chat = choices.get(chat_id).ok_or_else(|| invalid("Chat non disponibile"))?;
            if !ids.insert(chat_id) { return Err(invalid("Chat duplicata")); }
            chats.push(chat.clone());
        }
        authority.grants(id,ids.into_iter().map(str::to_owned).collect())?;
        let reply = request(config, json!({"action":"set-chat-access","id":id,"chats":chats}))?;
        if reply["ok"] != true { return Err(io::Error::other("Salvataggio non riuscito. Riprova.")); }
        if let Some(device)=registry.devices.lock().unwrap().iter_mut().find(|device|device["id"]==format!("mobile-{id}")) {device["chat_ids"]=json!(selected);}
        return Ok(json!({"ok":true}));
    }
    Ok(json!({"chats":choices.into_values().collect::<Vec<_>>(),"selected":phone.chats}))
}

#[cfg(test)]
mod tests {
    #[test]
    fn mobile_console_uses_the_peer_running_the_chat() {
        let root=std::env::temp_dir().join(format!("oaclis-mobile-route-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&root).unwrap();
        let device=crate::devices::Device {id:"peer-fixture".into(),name:"Jetson".into(),ssh_alias:"jetson-fixture".into()};
        crate::devices::save(root.join("devices.json"),std::slice::from_ref(&device)).unwrap();
        let chat="mobile-route-fixture";
        crate::state_store::change(&root,|state|{
            Arc::make_mut(&mut state.links).insert("fixture".into(),json!({"source":"master","target":device.id,"operation":"sync","entry":{"id":chat},"flow":{"newer":"source","proofs":{"target":{"sha256":"peer-proof"}}}}));Ok(())
        }).unwrap();
        crate::shared_settings::publish_runtime(&root,&device.id,Ok(json!({"available":true,"active_chats":[chat]}))).unwrap();
        assert_eq!(console_peer(&root,chat).unwrap().unwrap().id,device.id);
        crate::shared_settings::publish_runtime(&root,&device.id,Ok(json!({"available":true,"active_chats":[]}))).unwrap();
        assert!(console_peer(&root,chat).unwrap().is_none());
        crate::state_store::change(&root,|state|{
            Arc::make_mut(&mut state.links).get_mut("fixture").unwrap()["flow"]["newer"]=json!("target");Ok(())
        }).unwrap();
        assert_eq!(console_peer(&root,chat).unwrap().unwrap().id,device.id);
        std::fs::remove_dir_all(root).unwrap();
    }
    use super::*;
    #[test]
    fn pending_filters_public_fields_and_rejects_invalid_identity() {
        let input = json!({"devices":[{"id":"a".repeat(64),"name":"Telefono","status":"pending","key":"private"},{"id":"b".repeat(64),"name":"Altro","status":"approved"}]});
        assert_eq!(listed_devices(&input, "pending").unwrap(), json!({"devices":[{"id":"a".repeat(64),"name":"Telefono"}]}));
        assert!(listed_devices(&json!({"devices":[{"id":"bad","name":"Telefono","status":"pending"}]}), "pending").is_err());
        assert!(listed_devices(&json!({}), "pending").is_err());
    }
    #[test]
    fn approved_roster_contains_only_public_mobile_fields() {
        let input = json!({"devices":[{"id":"c".repeat(64),"name":"Telefono","status":"approved","active":true,"key":"secret"},{"id":"d".repeat(64),"name":"Revocato","status":"revoked"}]});
        assert_eq!(listed_devices(&input,"approved").unwrap(),json!({"devices":[{"id":format!("mobile-{}","c".repeat(64)),"name":"Telefono","kind":"mobile","active":true}]}));
    }
    #[test]
    fn choices_reuse_saved_chats_links_and_local_titles_without_paths() {
        let root = std::env::temp_dir().join(format!("oaclis-mobile-choices-{}", std::process::id()));
        std::fs::create_dir_all(root.join("sessions")).unwrap();
        std::fs::write(root.join("pairing_ed25519.pub"), "ssh-ed25519 mobile-fixture").unwrap();
        let id = "019dc528-3e98-7943-bc6b-fb1a2738d7db";
        std::fs::write(root.join("sessions").join(format!("rollout-{id}.jsonl")), "").unwrap();
        std::fs::write(root.join("session_index.jsonl"), json!({"id":id,"thread_name":"Originale"}).to_string()).unwrap();
        crate::state_store::change(&root, |state| {
            crate::state_store::chat_record(state, id).value = json!({"label":"Rinominata","icon":"code","color":"#12ab34"});
            Arc::make_mut(&mut state.links).insert("remote".into(),json!({"entry":{"id":"remote-chat","name":"Remota"}}));
            Ok(())
        }).unwrap();
        let choices = chat_choices(&root, &root, &json!([{"id":"saved-chat","name":"Salvata"}])).unwrap();
        assert_eq!(choices[id]["name"],"Rinominata");
        assert_eq!(choices["remote-chat"]["name"],"Remota");
        assert_eq!(choices["saved-chat"]["name"],"Salvata");
        assert_eq!(choices[id]["icon"],"code");
        assert_eq!(choices[id]["color"],"#12ab34");
        assert!(choices.values().all(|v|v.as_object().unwrap().len()==5 && v.get("paths").is_none()));
        std::fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn mobile_flow_events_keep_chat_and_direction_and_expire() {
        let id="a".repeat(64);
        let registry=Registry{devices:Mutex::new(vec![json!({"id":format!("mobile-{id}")})]),exchange:Mutex::new(())};
        assert!(registry.snapshot()[0].get("chat_flows").is_none());
        registry.flow(&id,"flow_out","chat-a");registry.flow(&id,"flow_in","chat-b");
        let snapshot=registry.snapshot();
        assert_eq!(snapshot[0]["flow_out"],true);assert_eq!(snapshot[0]["flow_in"],true);
        assert!(snapshot[0]["chat_flows"]["chat-a"]["flow_out"].is_u64());
        assert!(snapshot[0]["chat_flows"]["chat-a"]["flow_in"].is_null());
        assert!(snapshot[0]["chat_flows"]["chat-b"]["flow_in"].is_u64());
        registry.devices.lock().unwrap()[0]["chat_flows"]["chat-a"]["flow_out"]=json!(1);
        registry.devices.lock().unwrap()[0]["chat_flows"]["chat-b"]["flow_out"]=json!(1);
        let snapshot=registry.snapshot();assert!(snapshot[0]["chat_flows"]["chat-a"].is_null());assert!(snapshot[0]["chat_flows"]["chat-b"]["flow_out"].is_null());
        assert_eq!(registry.devices.lock().unwrap()[0]["chat_flows"].as_object().unwrap().len(),1);
    }
    #[test]
    fn qr_accepts_only_the_fixed_relay_and_random_code() {
        let url = format!("{INVITE_PREFIX}{}", "a".repeat(64));
        let qr = invitation_qr(&url).unwrap();
        assert!(qr.contains("<svg"));
        assert!(!qr.contains(&url));
        let access = access_qr().unwrap();
        assert!(access["qr_svg"].as_str().unwrap().contains("<svg"));
        assert!(!access["qr_svg"].as_str().unwrap().contains("#pair="));
        for invalid in ["https://example.com/#pair=abc".to_string(), format!("{INVITE_PREFIX}short"), format!("{INVITE_PREFIX}{}", "g".repeat(64)), format!("{url}&admin=anything")] {
            assert!(invitation_qr(&invalid).is_err());
        }
    }
}

pub(crate) fn forget_chat(config:&Path,id:&str)->io::Result<()> {
    if !config.join("mobile-relay.json").is_file(){return Ok(());}
    crate::mobile_auth::at(config)?.forget_chat(id)?;
    let roster=request(config,json!({"action":"admin-list"}))?;
    listed_devices(&roster,"approved")?;
    for device in roster["devices"].as_array().into_iter().flatten().filter(|d|d["status"]=="approved") {
        let grants=request(config,json!({"action":"chat-access","id":device["id"]}))?;
        let mut chats=grants["chats"].as_array().cloned().ok_or_else(||invalid("Permessi mobile non disponibili"))?;
        let before=chats.len();chats.retain(|c|c["id"]!=id);
        if chats.len()!=before{let result=request(config,json!({"action":"set-chat-access","id":device["id"],"chats":chats}))?;if result["ok"]!=true{return Err(invalid("Rimozione permesso mobile non completata"));}}
    }
    Ok(())
}
