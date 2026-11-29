// jobs.rs v1.26.307
//! Volatile tool telemetry, independent of AI execution and persistent chat state.
use crate::invalid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, io, sync::{Mutex, OnceLock}, time::{Instant, SystemTime, UNIX_EPOCH}};

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Update { chat_id:String, id:String, text:String, progress:Option<f64> }
impl Update {
    fn parse(value:Value)->io::Result<Self> {
        let update:Self=serde_json::from_value(value).map_err(|_|invalid("Stato lavoro non valido"))?;
        if [&update.id,&update.chat_id].iter().any(|id|id.is_empty()||id.len()>160||!id.bytes().all(|b|b.is_ascii_alphanumeric()||b"_-".contains(&b)))
            || update.text.chars().count()>2000 || update.text.chars().any(|c|c.is_control()&&!matches!(c,'\n'|'\t'))
            || update.progress.is_some_and(|p|!p.is_finite()||!(0.0..=100.0).contains(&p)) {return Err(invalid("Stato lavoro non valido"));}
        Ok(update)
    }
}
struct Record { update:Update, received:Instant, updated_at:u64 }
const TURN_ALERT:&str="oaclis-turn-alert";
struct PeerJobs { name:String, jobs:Vec<(Update,u64,bool)>, received:Instant }
#[derive(Default)]
struct Monitor { jobs:Mutex<BTreeMap<(String,String),Record>>, peers:Mutex<BTreeMap<String,PeerJobs>> }
impl Monitor {
    fn expire(&self) {
        self.jobs.lock().unwrap().retain(|_,record|record.received.elapsed().as_secs()<3600);
        let now=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
        self.peers.lock().unwrap().retain(|_,peer| {
            peer.jobs.retain(|(_,updated_at,_)|now.saturating_sub(*updated_at)<3_600_000);
            peer.received.elapsed().as_secs()<3600
        });
    }
    fn update(&self,value:Value)->io::Result<Value> {
        if value.as_object().is_some_and(|object|object.is_empty()) {
            return Ok(json!({
                "protocol":"oaclis-jobs-v1","method":"POST","endpoint":"/api/jobs/status","content_type":"application/json",
                "identity":["device","chat_id","id"],"additional_fields":false,
                "fields":{
                    "chat_id":{"type":"string","required":true,"max_length":160,"pattern":"^[A-Za-z0-9_-]+$","description":"ID reale della chat che configura il tool, lo stesso usato per riprenderla. La chat lo verifica e lo inserisce direttamente nella configurazione del tool."},
                    "id":{"type":"string","required":true,"max_length":160,"pattern":"^[A-Za-z0-9_-]+$","description":"Nome identificativo stabile del tool. Usa ID diversi per tool diversi nella stessa chat."},
                    "text":{"type":"string","required":true,"max_length":2000,"description":"Testo libero, anche su piu righe. Il tool decide cosa scrivere; viene visualizzato senza interpretazione. Non includere credenziali."},
                    "progress":{"type":["number","null"],"minimum":0,"maximum":100,"default":null,"description":"Percentuale reale; null se non quantificabile. Usa 100 soltanto a conclusione riuscita."}
                },
                "reporting":{"max_updates_per_second":1,"heartbeat_seconds":15,"timeout_seconds":2,"failure_must_not_stop_tool":true,"replace_previous":true,"device_is_implicit":true,"stop_after_progress_100":true,"completion_response":{"ok":true,"stop":true},"delivery":"Invia a Oaclis sullo stesso device. Non inviare al sito pubblico o al relay mobile."},
                "example":{"chat_id":"ID_REALE_DELLA_PROPRIA_CHAT","id":"nome-tool","text":"Elaborazione in corso","progress":42},
                "response":{"ok":true}
            }));
        }
        let update=Update::parse(value)?;if update.id==TURN_ALERT{return Err(invalid("Identificativo riservato"));}self.expire();let key=(update.chat_id.clone(),update.id.clone());
        let mut jobs=self.jobs.lock().unwrap();
        if jobs.len()>=256&&!jobs.contains_key(&key){return Err(invalid("Troppi lavori monitorati"));}
        let finished=update.progress==Some(100.0);
        if finished&&jobs.get(&key).is_some_and(|record|record.update.progress==Some(100.0)){return Ok(json!({"ok":true,"stop":true}));}
        let record=Record{update,received:Instant::now(),updated_at:SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64};
        let alert_key=(key.0.clone(),TURN_ALERT.to_owned());
        if let Some(alert)=jobs.get_mut(&alert_key).filter(|alert|alert.update.progress.is_none()) {
            let target=alert.update.text.strip_prefix("push:").or_else(||alert.update.text.strip_prefix("endpoint:"));
            if target==Some(key.1.as_str()) {
                alert.received=record.received;
                if finished {
                    alert.update.text=if alert.update.text.starts_with("push:"){"push-endpoint"}else{"endpoint-done"}.into();
                    alert.update.progress=Some(100.0);
                    alert.updated_at=record.updated_at;
                }
            }
        }
        jobs.insert(key,record);Ok(if finished{json!({"ok":true,"stop":true})}else{json!({"ok":true})})
    }
    fn receive(&self,device:&crate::devices::Device,value:&Value)->io::Result<()> {
        if value.is_null(){self.peers.lock().unwrap().remove(&device.id);return Ok(());}
        let rows=value["jobs"].as_array().filter(|rows|rows.len()<=256).ok_or_else(||invalid("Stato strumenti non valido"))?;
        let mut jobs=Vec::new();let mut ids=std::collections::BTreeSet::new();
        for row in rows {
            let payload:serde_json::Map<String,Value>=["chat_id","id","text","progress"].into_iter().filter_map(|key|row.get(key).map(|v|(key.into(),v.clone()))).collect();
            let update=Update::parse(Value::Object(payload))?;
            if !ids.insert((update.chat_id.clone(),update.id.clone())){return Err(invalid("Strumento duplicato"));}
            jobs.push((update,row["updated_at"].as_u64().ok_or_else(||invalid("Data strumento non valida"))?,row["stale"].as_bool().ok_or_else(||invalid("Stato strumento non valido"))?));
        }
        self.peers.lock().unwrap().insert(device.id.clone(),PeerJobs{name:device.name.clone(),jobs,received:Instant::now()});Ok(())
    }
    fn rows(&self,chat:Option<&str>)->Vec<Value> {
        self.jobs.lock().unwrap().values().filter(|record|chat.is_none_or(|chat|record.update.chat_id==chat)).map(|record|{
            let mut value=serde_json::to_value(&record.update).unwrap();
            value["updated_at"]=json!(record.updated_at);
            value["stale"]=json!(record.update.progress!=Some(100.0)&&record.received.elapsed().as_secs()>=90);
            value
        }).collect()
    }
    fn snapshot(&self)->Value {json!({"jobs":self.rows(None)})}
    fn for_chat(&self,chat:&str)->Value{Value::Array(self.collected(None,Some(chat)))}
    fn collected(&self,allowed:Option<&[crate::devices::Device]>,chat:Option<&str>)->Vec<Value> {
        let mut rows=self.rows(chat);
        for row in &mut rows{row["device_id"]=json!("master");}
        for (device,peer) in self.peers.lock().unwrap().iter() {
            if allowed.is_some_and(|devices|!devices.iter().any(|item|&item.id==device)){continue;}
            for (update,updated_at,stale) in peer.jobs.iter().filter(|(update,_,_)|chat.is_none_or(|chat|update.chat_id==chat)) {
                let mut row=serde_json::to_value(update).unwrap();
                row["device_id"]=json!(device);row["device_name"]=json!(peer.name);row["updated_at"]=json!(updated_at);
                row["stale"]=json!(*stale||update.progress!=Some(100.0)&&peer.received.elapsed().as_secs()>=30);
                rows.push(row);
            }
        }
        rows
    }
}
fn local()->&'static Monitor {static LOCAL:OnceLock<Monitor>=OnceLock::new();LOCAL.get_or_init(Default::default)}
pub(crate) fn turn_alert(chat:&str,action:&str)->bool {
    let mut jobs=local().jobs.lock().unwrap();
    let key=(chat.to_owned(),TURN_ALERT.to_owned());
    let armed=jobs.get(&key).is_some_and(|record|record.update.progress.is_none()&&record.received.elapsed().as_secs()<3600);
    let mode=jobs.get(&key).map(|record|record.update.text.as_str()).unwrap_or("");
    let endpoint=mode.strip_prefix("endpoint:").or_else(||mode.strip_prefix("push:"));
    let progress=match action {
        "check"=>return armed,
        "watch"=>return armed&&endpoint.is_none(),
        "complete" if armed&&endpoint.is_none()=>Some(100.0),
        "push" if armed=>None,
        "toggle" if !armed=>{if jobs.len()>=256&&!jobs.contains_key(&key){return false;}None},
        "cancel-armed" if armed&&endpoint.is_none()=>{jobs.remove(&key);return false;},
        "cancel"|"toggle"=>{jobs.remove(&key);return false;},
        _=>return false,
    };
    let active_endpoint=||jobs.values()
        .filter(|record|record.update.chat_id==chat&&record.update.id!=TURN_ALERT
            &&record.received.elapsed().as_secs()<90&&record.update.progress.is_some_and(|progress|progress<100.0))
        .max_by_key(|record|record.updated_at).map(|record|record.update.id.as_str());
    let text=match action {
        "push"=>endpoint.or_else(active_endpoint).map_or_else(||"push".into(),|id|format!("push:{id}")),
        "toggle"=>active_endpoint().map_or_else(||"Lavoro concluso".into(),|id|format!("endpoint:{id}")),
        _=>mode.to_owned(),
    };
    let update=Update{chat_id:chat.into(),id:TURN_ALERT.into(),text,progress};
    let updated_at=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
    jobs.insert(key,Record{update,received:Instant::now(),updated_at});
    progress.is_none()
}
pub(crate) fn update(value:Value)->io::Result<Value>{local().update(value)}
pub(crate) fn snapshot()->Value{local().snapshot()}
pub(crate) fn reports()->Vec<Value>{local().collected(None,None)}
pub(crate) fn expire(){local().expire()}
pub(crate) fn receive(device:&crate::devices::Device,value:&Value)->io::Result<()>{local().receive(device,value)}
pub(crate) fn all(devices:&[crate::devices::Device])->Value{json!({"jobs":local().collected(Some(devices),None)})}
pub(crate) fn for_chat(chat:&str)->Value{local().for_chat(chat)}
pub(crate) fn retain(approved:&std::collections::BTreeSet<String>){local().peers.lock().unwrap().retain(|device,_|approved.contains(device));}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoint_push_waits_for_the_selected_job_not_the_codex_turn() {
        let chat="endpoint-alert-fixture";
        update(json!({"chat_id":chat,"id":"translations","text":"Running","progress":40})).unwrap();
        assert!(turn_alert(chat,"toggle"));
        assert!(turn_alert(chat,"push"));
        assert!(!turn_alert(chat,"watch"));
        turn_alert(chat,"complete");
        turn_alert(chat,"cancel-armed");
        update(json!({"chat_id":chat,"id":"other","text":"Done","progress":100})).unwrap();
        assert!(turn_alert(chat,"check"));
        update(json!({"chat_id":chat,"id":"translations","text":"Done","progress":100})).unwrap();
        assert!(!turn_alert(chat,"check"));
        let alerts=for_chat(chat);
        let done=alerts.as_array().unwrap().iter().find(|row|row["id"]==TURN_ALERT).unwrap();
        assert_eq!(done["text"],"push-endpoint");
        assert_eq!(done["progress"],100.0);
    }
    #[test]
    fn turn_alert_completes_once_and_cancellation_is_silent() {
        let chat="turn-alert-fixture";
        assert!(turn_alert(chat,"toggle"));
        assert!(turn_alert(chat,"check"));
        turn_alert(chat,"complete");
        assert!(!turn_alert(chat,"check"));
        let done=for_chat(chat);
        assert_eq!(done[0]["progress"],100.0);
        turn_alert(chat,"complete");
        assert_eq!(for_chat(chat),done);
        assert!(turn_alert(chat,"toggle"));
        turn_alert(chat,"cancel");
        turn_alert(chat,"complete");
        assert_eq!(for_chat(chat),json!([]));
    }
    #[test]
    fn expiry_discards_silent_tools_and_peers_but_keeps_heartbeats() {
        let monitor=Monitor::default();
        for id in ["old","active"] {monitor.update(json!({"chat_id":"chat","id":id,"text":"Running","progress":42})).unwrap();}
        monitor.jobs.lock().unwrap().get_mut(&("chat".into(),"old".into())).unwrap().received=Instant::now()-std::time::Duration::from_secs(3601);
        monitor.peers.lock().unwrap().insert("old".into(),PeerJobs{name:"Old".into(),jobs:vec![],received:Instant::now()-std::time::Duration::from_secs(3601)});
        let now=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
        monitor.peers.lock().unwrap().insert("connected".into(),PeerJobs{name:"Connected".into(),jobs:vec![(Update{chat_id:"chat".into(),id:"silent-peer-tool".into(),text:"Old".into(),progress:Some(100.0)},now-3_600_001,false)],received:Instant::now()});
        monitor.expire();
        assert!(monitor.peers.lock().unwrap()["connected"].jobs.is_empty());
        assert_eq!(monitor.snapshot()["jobs"].as_array().unwrap().len(),1);
        assert_eq!(monitor.snapshot()["jobs"][0]["id"],"active");
        assert!(!monitor.peers.lock().unwrap().contains_key("old"));
        monitor.update(json!({"chat_id":"chat","id":"old","text":"Resumed","progress":43})).unwrap();
        assert_eq!(monitor.snapshot()["jobs"].as_array().unwrap().len(),2);
    }
    #[test]
    fn empty_request_describes_protocol_without_registering_a_tool() {
        let monitor=Monitor::default();
        let contract=monitor.update(json!({})).unwrap();
        assert_eq!(contract["endpoint"],"/api/jobs/status");
        assert_eq!(contract["fields"]["id"]["max_length"],160);
        assert!(monitor.snapshot()["jobs"].as_array().unwrap().is_empty());
        let mut report=contract["example"].clone();report["chat_id"]=json!("chat-a");
        assert_eq!(monitor.update(report.clone()).unwrap(),contract["response"]);
        report["id"]=json!("other-tool");monitor.update(report).unwrap();
        assert_eq!(monitor.for_chat("chat-a").as_array().unwrap().len(),2);
        assert_eq!(monitor.update(json!({})).unwrap(),contract);
        assert_eq!(monitor.snapshot()["jobs"].as_array().unwrap().len(),2);
        assert!(monitor.update(json!(null)).is_err());
        assert!(monitor.update(json!({"chat_id":"chat-a"})).is_err());
    }
    #[test]
    fn completion_requests_stop_and_duplicate_reports_do_not_restart_the_event() {
        let monitor=Monitor::default();let mut report=json!({"chat_id":"chat","id":"tool","text":"Done","progress":100});
        assert_eq!(monitor.update(report.clone()).unwrap(),json!({"ok":true,"stop":true}));
        let snapshot=monitor.snapshot();report["text"]=json!("Repeated");monitor.update(report.clone()).unwrap();assert_eq!(monitor.snapshot(),snapshot);
        report["progress"]=json!(0);assert_eq!(monitor.update(report).unwrap(),json!({"ok":true}));
        assert_eq!(monitor.snapshot()["jobs"][0]["progress"].as_f64(),Some(0.0));
    }
    #[test]
    fn replaces_status_and_keeps_same_tool_separate_for_each_chat() {
        let monitor=Monitor::default();
        monitor.update(json!({"chat_id":"chat-a","id":"tool","text":"First","progress":42})).unwrap();
        monitor.update(json!({"chat_id":"chat-b","id":"tool","text":"Other","progress":null})).unwrap();
        monitor.update(json!({"chat_id":"chat-a","id":"tool","text":"Next","progress":50})).unwrap();
        assert_eq!(monitor.for_chat("chat-a").as_array().unwrap().len(),1);assert!(monitor.for_chat("not-authorized").as_array().unwrap().is_empty());
        let snapshot=monitor.snapshot();assert_eq!(snapshot["jobs"].as_array().unwrap().len(),2);assert_eq!(snapshot["jobs"][0]["text"],"Next");assert_eq!(snapshot["jobs"][0]["progress"].as_f64(),Some(50.0));
        monitor.jobs.lock().unwrap().get_mut(&("chat-a".into(),"tool".into())).unwrap().received=Instant::now()-std::time::Duration::from_secs(91);
        assert_eq!(monitor.snapshot()["jobs"][0]["stale"],true);
        monitor.update(json!({"chat_id":"chat-a","id":"tool","text":"Done","progress":100})).unwrap();assert_eq!(monitor.snapshot()["jobs"][0]["stale"],false);
    }
    #[test]
    fn selected_chat_matches_full_list_with_many_other_tools() {
        let monitor=Monitor::default();
        for n in 0..200 {monitor.update(json!({"chat_id":format!("chat-{n}"),"id":"tool","text":"Working","progress":42})).unwrap();}
        let peer=crate::devices::Device{id:"peer".into(),name:"Peer".into(),ssh_alias:"fixture".into()};
        monitor.receive(&peer,&monitor.snapshot()).unwrap();
        let full=monitor.collected(None,None);
        for chat in ["chat-0","chat-199","missing"] {
            let expected=full.iter().filter(|row|row["chat_id"]==chat).cloned().collect::<Vec<_>>();
            assert_eq!(monitor.for_chat(chat),json!(expected));
        }
        let start=Instant::now();for _ in 0..100 {std::hint::black_box(monitor.collected(None,None).into_iter().filter(|row|row["chat_id"]=="chat-0").collect::<Vec<_>>());}let full_time=start.elapsed();
        let start=Instant::now();for _ in 0..100 {std::hint::black_box(monitor.for_chat("chat-0"));}
        eprintln!("400 tools, 100 reads: prepare all {:?}; select first {:?}",full_time,start.elapsed());
    }
    #[test]
    fn invalid_updates_are_atomic_and_peer_identity_cannot_be_forged() {
        let monitor=Monitor::default();let base=json!({"chat_id":"chat-a","id":"tool","text":"Working","progress":42});monitor.update(base.clone()).unwrap();
        for fields in [json!({"progress":101}),json!({"progress":-1}),json!({"device_id":"other"}),json!({"chat_id":"../chat"}),json!({"text":"bad\u{0}"})] {
            let mut value=base.clone();value.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());assert!(monitor.update(value).is_err());assert_eq!(monitor.snapshot()["jobs"][0]["text"],"Working");
        }
        let device=crate::devices::Device{id:"approved".into(),name:"Peer".into(),ssh_alias:"fixture".into()};
        let mut report=monitor.snapshot();report["jobs"][0]["device_id"]=json!("forged");monitor.receive(&device,&report).unwrap();
        let rows=monitor.collected(Some(std::slice::from_ref(&device)),None);assert_eq!(rows[1]["device_id"],"approved");assert_eq!(rows[1]["device_name"],"Peer");
        assert_eq!(monitor.collected(Some(&[]),None).len(),1);
        report["jobs"][0]["progress"]=json!(101);assert!(monitor.receive(&device,&report).is_err());assert_eq!(monitor.collected(None,None)[1]["progress"].as_f64(),Some(42.0));
        monitor.receive(&device,&Value::Null).unwrap();assert_eq!(monitor.collected(None,None).len(),1);
    }
}
