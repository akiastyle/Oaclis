// state_store.rs v2.43.1448
//! Oaclis metadata: one in-process owner, memory reads and atomic JSON persistence.
use crate::{invalid, staging};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::File,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock, RwLock,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) const MODULES: [&str; 3] = ["chat", "paths", "apps"];
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Presentation {
    pub value: Value,
    pub hidden: bool,
    pub sync: Value,
}
impl Default for Presentation {
    fn default() -> Self {
        Self {
            value: json!({}),
            hidden: false,
            sync: json!({}),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct State {
    pub schema: u32,
    #[serde(default)]
    pub conversations: Arc<BTreeMap<String, Arc<Value>>>,
    pub appearance: Arc<BTreeMap<String, Arc<Presentation>>>,
    pub analysis: Arc<BTreeMap<String, Value>>,
    pub links: Arc<BTreeMap<String, Value>>,
    pub transfers: Arc<BTreeMap<String, Value>>,
    #[serde(default)]
    pub shared: Arc<Value>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            schema: 1,
            conversations: Default::default(),
            appearance: Default::default(),
            analysis: Default::default(),
            links: Default::default(),
            transfers: Default::default(),
            shared: Arc::new(json!({"records":{},"baseline":{},"mapping":{}})),
        }
    }
}
struct StatusCache {
    state: Arc<State>,
    mapping: Vec<(u64, Option<std::time::SystemTime>)>,
    value: Value,
}
pub(crate) struct Store {
    state: RwLock<Arc<State>>,
    writer: Mutex<()>,
    status: Mutex<Option<StatusCache>>,
    pub shared_lock: Mutex<()>,
    persisted: AtomicBool,
    _lock: File,
}
static STORES: OnceLock<Mutex<BTreeMap<PathBuf, Arc<Store>>>> = OnceLock::new();

pub(crate) fn cached_label(chat: &str) -> Option<String> {
    let stores=STORES.get()?.lock().ok()?;
    stores.values().find_map(|store|store.state.read().ok()?.appearance.get(&format!("chat:{chat}"))?.value["label"].as_str().filter(|name|!name.trim().is_empty()).map(str::to_owned))
}
pub(crate) fn owned_snapshot(config:&Path)->Option<Arc<State>> {
    let stores=STORES.get()?.lock().ok()?;
    let state=stores.get(config)?.state.read().ok()?;
    Some(state.clone())
}

pub(crate) fn read_json(path: &Path, default: Value) -> io::Result<Value> {
    match crate::open_regular(path) {
        Ok((file, _)) => serde_json::from_reader(io::BufReader::new(file)).map_err(io::Error::other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(default),
        Err(error) => Err(error),
    }
}
pub(crate) fn save_changed(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let next = serde_json::to_value(value)?;
    if read_json(path, Value::Null)? != next {
        staging::save_json(path, &next)?;
    }
    Ok(())
}
pub(crate) fn store(config: &Path) -> io::Result<Arc<Store>> {
    let mut stores = STORES
        .get_or_init(Default::default)
        .lock()
        .map_err(|_| io::Error::other("Archivio non disponibile"))?;
    if let Some(store) = stores.get(config) {
        return Ok(store.clone());
    }
    crate::rules::ensure_local(config)?;
    let path = config.join("state.lock");
    if path.symlink_metadata().is_ok_and(|m| !m.is_file()) {
        return Err(invalid("Lock non regolare"));
    }
    use std::os::unix::fs::OpenOptionsExt;
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?;
    lock.try_lock()
        .map_err(|_| io::Error::other("Lo stato Oaclis e' gia' gestito da un'altra istanza"))?;
    recover_commit(config)?;
    let native = [
        "appearance.json",
        "analysis.json",
        "chat_links.json",
        "transfers.json",
    ]
    .iter()
    .all(|name| config.join(name).is_file());
    let state = if native {
        read_tables(config)?
    } else {
        crate::state_migration::load(config)?
    };
    if state
        .appearance
        .values()
        .any(|r| !r.value.is_object() || !r.sync.is_object())
    {
        return Err(invalid("Record personalizzazioni JSON non valido"));
    }
    if state.appearance.values().any(|r| {
        MODULES
            .iter()
            .any(|name| r.sync.get(*name).is_some_and(|v| !v.is_object()))
    }) {
        return Err(invalid("Moduli JSON non validi"));
    }
    let result = Arc::new(Store {
        state: RwLock::new(Arc::new(state)),
        writer: Mutex::new(()),
        status: Mutex::new(None),
        shared_lock: Mutex::new(()),
        persisted: AtomicBool::new(native),
        _lock: lock,
    });
    stores.insert(config.into(), result.clone());
    Ok(result)
}
fn read_tables(config: &Path) -> io::Result<State> {
    Ok(State {
        schema: 1,
        conversations: serde_json::from_value(read_json(&config.join("llama-chats.json"), json!({}))?)?,
        appearance: serde_json::from_value(read_json(&config.join("appearance.json"), json!({}))?)?,
        analysis: serde_json::from_value(read_json(&config.join("analysis.json"), json!({}))?)?,
        links: serde_json::from_value(read_json(&config.join("chat_links.json"), json!({}))?)?,
        transfers: serde_json::from_value(read_json(&config.join("transfers.json"), json!({}))?)?,
        shared: Arc::new(read_json(
            &config.join("shared-settings.json"),
            json!({"records":{},"baseline":{},"mapping":{}}),
        )?),
    })
}
fn external(config: &Path) -> bool {
    let owned = STORES
        .get_or_init(Default::default)
        .lock()
        .map(|v| v.contains_key(config))
        .unwrap_or(false);
    !owned && std::os::unix::net::UnixStream::connect(config.join("state.sock")).is_ok()
}
pub(crate) fn snapshot(config: &Path) -> io::Result<Arc<State>> {
    if let Some(state)=owned_snapshot(config){return Ok(state);}
    if external(config) {
        return serde_json::from_value(crate::state_transport::local(
            config,
            &json!({"kind":"snapshot"}),
        )?)
        .map(Arc::new)
        .map_err(io::Error::other);
    }
    Ok(store(config)?
        .state
        .read()
        .map_err(|_| io::Error::other("Stato non disponibile"))?
        .clone())
}
pub(crate) fn change<T>(
    config: &Path,
    action: impl FnOnce(&mut State) -> io::Result<T>,
) -> io::Result<T> {
    change_with_files(config, |state, _| action(state))
}
pub(crate) fn change_with_files<T>(
    config: &Path,
    action: impl FnOnce(&mut State, &mut Value) -> io::Result<T>,
) -> io::Result<T> {
    let store = store(config)?;
    let _writer = store
        .writer
        .lock()
        .map_err(|_| io::Error::other("Scrittura stato non disponibile"))?;
    if config.join(".state-commit.json").exists() {
        recover_commit(config)?;
        *store
            .state
            .write()
            .map_err(|_| io::Error::other("Stato non disponibile"))? =
            Arc::new(read_tables(config)?);
    }
    let current = store
        .state
        .read()
        .map_err(|_| io::Error::other("Stato non disponibile"))?
        .clone();
    let mut next = (*current).clone();
    let mut files = json!({});
    let result = action(&mut next, &mut files)?;
    crate::chat_deletion::purge(&mut next,&mut files);
    let state_changed = next != *current;
    if state_changed
        || !files.as_object().unwrap().is_empty()
        || !store.persisted.load(Ordering::Relaxed)
    {
        // Readers retain the last committed snapshot while disk writes complete.
        persist(
            config,
            &current,
            &next,
            !store.persisted.load(Ordering::Relaxed),
            files,
        )?;
        if state_changed {
            *store.state.write().map_err(|_| io::Error::other("Stato non disponibile"))? = Arc::new(next);
        }
        store.persisted.store(true, Ordering::Relaxed);
    }
    Ok(result)
}
fn recover_commit(config: &Path) -> io::Result<()> {
    let journal = config.join(".state-commit.json");
    let pending = read_json(&journal, Value::Null)?;
    if pending.is_null() {
        return Ok(());
    }
    let files = pending
        .as_object()
        .ok_or_else(|| invalid("Salvataggio JSON interrotto non valido"))?;
    if files.keys().any(|name| {
        ![
            "llama-chats.json",
            "appearance.json",
            "analysis.json",
            "chat_links.json",
            "transfers.json",
            "shared-settings.json",
            "devices.json",
            "positions.json",
            "link-positions.json",
        ]
        .contains(&name.as_str())
    }) {
        return Err(invalid("File stato non valido"));
    }
    for (name, value) in files {
        staging::save_json(&config.join(name), value)?;
    }
    std::fs::remove_file(journal)?;
    File::open(config)?.sync_all()
}
fn persist(
    config: &Path,
    before: &State,
    after: &State,
    force: bool,
    related: Value,
) -> io::Result<()> {
    let changed = [
        ("llama-chats.json", before.conversations != after.conversations),
        ("appearance.json", force || before.appearance != after.appearance),
        ("analysis.json", force || before.analysis != after.analysis),
        ("chat_links.json", force || before.links != after.links),
        ("transfers.json", force || before.transfers != after.transfers),
        ("shared-settings.json", force || before.shared != after.shared),
    ];
    let mut files = json!({});
    // The common single-table write serializes directly from the memory snapshot.
    if related.as_object().unwrap().is_empty() && changed.iter().filter(|(_, dirty)| *dirty).count() == 1 {
        let name = changed.iter().find(|(_, dirty)| *dirty).unwrap().0;
        let path = config.join(name);
        return match name {
            "llama-chats.json" => staging::save_json(&path, &after.conversations),
            "appearance.json" => staging::save_json(&path, &after.appearance),
            "analysis.json" => staging::save_json(&path, &after.analysis),
            "chat_links.json" => staging::save_json(&path, &after.links),
            "transfers.json" => staging::save_json(&path, &after.transfers),
            _ => staging::save_json(&path, &after.shared),
        };
    }
    for (name, dirty) in changed {
        if dirty {
            files[name] = match name {
                "llama-chats.json" => serde_json::to_value(&after.conversations)?,
                "appearance.json" => serde_json::to_value(&after.appearance)?,
                "analysis.json" => serde_json::to_value(&after.analysis)?,
                "chat_links.json" => serde_json::to_value(&after.links)?,
                "transfers.json" => serde_json::to_value(&after.transfers)?,
                _ => serde_json::to_value(&after.shared)?,
            };
        }
    }
    for (name, value) in related.as_object().unwrap() {
        if read_json(&config.join(name), Value::Null)? != *value {
            files[name] = value.clone();
        }
    }
    if files.as_object().unwrap().len() == 1 {
        let (name, value) = files.as_object().unwrap().iter().next().unwrap();
        return staging::save_json(&config.join(name), value);
    }
    if !files.as_object().unwrap().is_empty() {
        staging::save_json(&config.join(".state-commit.json"), &files)?;
        recover_commit(config)?;
    }
    Ok(())
}
pub(crate) fn identity(config: &Path) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    match std::fs::read_to_string(config.join("pairing_ed25519.pub")) {
        Ok(key) => Ok(Sha256::digest(
            key.split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" ")
                .as_bytes(),
        )
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()[..32]
            .to_owned()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok("local".into()),
        Err(error) => Err(error),
    }
}
pub(crate) fn mapping(config: &Path, shared: &Value) -> io::Result<BTreeMap<String, String>> {
    let mut result: BTreeMap<String, String> = serde_json::from_value(
        shared["mapping"]
            .as_object()
            .cloned()
            .map(Value::Object)
            .unwrap_or(json!({})),
    )?;
    result.insert("master".into(), identity(config)?);
    let pairing = read_json(&config.join("pairing.json"), json!({}))?;
    for (peer, approval) in pairing["approved"].as_object().into_iter().flatten() {
        if let Some(id) = approval["device_id"].as_str() {
            result.insert(id.into(), peer.clone());
        }
    }
    Ok(result)
}
pub(crate) fn scopes(record: &Presentation) -> Value {
    MODULES
        .iter()
        .map(|&name| {
            (
                name.to_owned(),
                json!(name != "apps" && match &record.sync[name]["enabled"] {
                    Value::Null => !record.sync[name]
                        .as_object()
                        .is_some_and(|v| v.contains_key("enabled")),
                    Value::Bool(v) => *v,
                    Value::Number(v) => v.as_i64() != Some(0),
                    _ => true,
                }),
            )
        })
        .collect()
}
fn preferences(state: &State) -> Value {
    state
        .appearance
        .iter()
        .filter_map(|(key, record)| {
            key.strip_prefix("chat:").map(|id| {
                let mut value=json!({"hidden":record.hidden,"scopes":scopes(record)});
                if let Some(number)=record.sync.get("chat_number"){value["number"]=number.clone();}
                if let Some(access)=record.sync.get("console_access") { value["console_access"]=access.clone(); }
                if let Some(model)=record.sync.get("console_model") { value["console_model"]=model.clone(); }
                (id.to_owned(),value)
            })
        })
        .collect()
}
fn measurements(config: &Path, state: &State) -> io::Result<(Value, Value)> {
    let reverse: BTreeMap<_, _> = mapping(config, &state.shared)?
        .into_iter()
        .map(|(a, b)| (b, a))
        .collect();
    let mut inventories = json!({});
    let mut preparations = json!({});
    for (key, record) in state.appearance.iter() {
        let Some(chat) = key.strip_prefix("chat:") else {
            continue;
        };
        for (source, value) in record.sync["apps"]["sources"]
            .as_object()
            .into_iter()
            .flatten()
        {
            inventories[format!("{}:{chat}", reverse.get(source).unwrap_or(source))] =
                value.clone();
        }
        for (source, value) in record.sync["paths"]["sources"]
            .as_object()
            .into_iter()
            .flatten()
        {
            let c = &record.sync["chat"]["sources"][source];
            if !c.is_object() {
                continue;
            }
            preparations[format!("{}:{chat}", reverse.get(source).unwrap_or(source))] = json!({"status":value["status"],"chat_bytes":c["bytes"],"chat_modified_ns":c["modified_ns"],"measured_at":value["measured_at"],"paths":value["items"],"paths_bytes":value["bytes"],"path_files":value["files"]});
        }
    }
    Ok((inventories, preparations))
}
fn read_operation(config: &Path, state: &State, key: &str, operation: &str) -> io::Result<Value> {
    let missing = || json!({"status":"missing"});
    match operation {
        "load" => Ok(state
            .appearance
            .iter()
            .map(|(key, record)| (key.clone(), record.value.clone()))
            .collect()),
        "links-get" => Ok(json!(state.links.values().collect::<Vec<_>>())),
        "preferences-get" => Ok(
            json!({"preferences":preferences(state),"links":state.links.values().collect::<Vec<_>>()}),
        ),
        "analysis-list" => Ok(json!(state.analysis)),
        "transfer-list" => Ok(json!(state.transfers)),
        "analysis-get" => {
            let mut result = state.analysis.get(key).cloned().unwrap_or_else(missing);
            let chat = key.split_once(':').map(|(_, v)| v).unwrap_or(key);
            result["scopes"] = state
                .appearance
                .get(&format!("chat:{chat}"))
                .map(|record| scopes(record))
                .unwrap_or(json!({"chat":true,"paths":true,"apps":false}));
            Ok(result)
        }
        "inventory-list" | "inventory-get" | "preparation-get" | "status-read" => {
            let (inventories, mut preparations) = measurements(config, state)?;
            if operation == "inventory-list" {
                return Ok(inventories);
            }
            if operation == "inventory-get" {
                return Ok(inventories.get(key).cloned().unwrap_or_else(missing));
            }
            if operation == "preparation-get" {
                return Ok(preparations.get(key).cloned().unwrap_or_else(missing));
            }
            strip_entries(&mut preparations);
            Ok(
                json!({"preferences":preferences(state),"links":state.links.values().collect::<Vec<_>>(),"analyses":state.analysis,"app_checks":inventories,"preparations":preparations,"transfers":state.transfers}),
            )
        }
        _ => Err(invalid("Operazione di lettura non valida")),
    }
}
// Omit acknowledged sections before cloning the cached JSON, not after allocating it.
fn status_response(status: &Value, known: Option<&Value>) -> Value {
    status.as_object().unwrap().iter().filter(|(field, _)| {
        !["analyses", "app_checks", "transfers", "preparations"].contains(&field.as_str())
            || !known.is_some_and(|known|known[*field].is_string() && known[*field] == status["revisions"][*field])
    }).map(|(field, value)|(field.clone(), value.clone())).collect()
}
pub(crate) fn strip_entries(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("entries");
            for v in map.values_mut() {
                strip_entries(v);
            }
        }
        Value::Array(values) => {
            for v in values {
                strip_entries(v);
            }
        }
        _ => {}
    }
}
pub(crate) fn chat_record<'a>(state: &'a mut State, chat: &str) -> &'a mut Presentation {
    Arc::make_mut(Arc::make_mut(&mut state.appearance).entry(format!("chat:{chat}")).or_default())
}
pub(crate) fn set_scopes(record: &mut Presentation, value: &Value) -> io::Result<()> {
    if !value.as_object().is_some_and(|v| {
        v.len() == 3
            && MODULES
                .iter()
                .all(|k| v.get(*k).is_some_and(Value::is_boolean))
    }) {
        return Err(invalid("Moduli non validi"));
    }
    for module in MODULES {
        record.sync[module]["enabled"] = json!(u8::from(module != "apps" && value[module] == true));
    }
    Ok(())
}
fn write_operation(
    config: &Path,
    state: &mut State,
    key: &str,
    operation: &str,
    value: &Value,
) -> io::Result<Value> {
    match operation {
        "migrate" => Ok(json!({"ok":true})),
        "save" => {
            let entries = value
                .as_object()
                .ok_or_else(|| invalid("Personalizzazioni non valide"))?;
            for (key, value) in entries {
                Arc::make_mut(Arc::make_mut(&mut state.appearance).entry(key.clone()).or_default()).value = value.clone();
            }
            Ok(Value::Null)
        }
        "chat-observed" | "inventory-save" | "preparation-save" => {
            let (source, chat) = key
                .split_once(':')
                .ok_or_else(|| invalid("Sorgente chat non valida"))?;
            let sources = mapping(config, &state.shared)?;
            let source = sources.get(source).map(String::as_str).unwrap_or(source);
            let record = chat_record(state, chat);
            match operation {
                "inventory-save" => record.sync["apps"]["sources"][source] = value.clone(),
                "chat-observed" => {
                    for field in ["bytes", "modified_ns", "sha256"] {
                        record.sync["chat"]["sources"][source][field] = value[field].clone();
                    }
                }
                _ => {
                    record.sync["chat"]["sources"][source] = json!({"bytes":value["chat_bytes"],"modified_ns":value["chat_modified_ns"],"measured_at":value["measured_at"]});
                    record.sync["paths"]["sources"][source] = json!({"status":value["status"],"items":value["paths"],"bytes":value["paths_bytes"],"files":value["path_files"],"measured_at":value["measured_at"]});
                }
            }
            Ok(value.clone())
        }
        "analysis-save" | "analysis-scopes" => {
            let chat = key.split_once(':').map(|(_, v)| v).unwrap_or(key);
            if operation == "analysis-save" {
                Arc::make_mut(&mut state.analysis).insert(key.into(), value.clone());
                let record = chat_record(state, chat);
                for name in MODULES {
                    record.sync[name]
                        .as_object_mut()
                        .map(|v| v.entry("enabled").or_insert(json!(1)));
                    if record.sync[name].is_null() {
                        record.sync[name] = json!({"enabled":1});
                    }
                }
            } else {
                set_scopes(chat_record(state, chat), value)?;
            }
            read_operation(config, state, key, "analysis-get")
        }
        "transfer-save" => {
            Arc::make_mut(&mut state.transfers).insert(key.into(), value.clone());
            Ok(json!(state.transfers))
        }
        "links-save" => {
            let mut link = value.clone();
            if let Some(saved) = state.links.get(key) {
                if ["source", "target", "operation"]
                    .iter()
                    .any(|&name| saved[name] != link[name])
                {
                    return Err(invalid(
                        "Elimina e ricrea il collegamento per cambiarne la direzione",
                    ));
                }
                if saved.get("flow").is_some() {
                    link["flow"] = saved["flow"].clone();
                }
            }
            if let Some(record) = state.appearance.get(&format!(
                "chat:{}",
                link["entry"]["id"]
                    .as_str()
                    .ok_or_else(|| invalid("Chat mancante"))?
            )) {
                link["scopes"] = scopes(record);
            }
            if link["flow"].is_object() {
                link["transfer_pending"] = json!(link["flow"]["initialized"] != true);
            }
            Arc::make_mut(&mut state.links).insert(key.into(), link);
            read_operation(config, state, key, "links-get")
        }
        "links-flow" => {
            if let Some(link) = Arc::make_mut(&mut state.links).get_mut(key) {
                if link["flow"]["generation"] == value["generation"] {
                    link["flow"] = value.clone();
                    link["transfer_pending"] = json!(value["initialized"] != true);
                }
            }
            read_operation(config, state, key, "links-get")
        }
        "links-delete" => {
            Arc::make_mut(&mut state.links).remove(key);
            read_operation(config, state, key, "links-get")
        }
        "chat-settings" => {
            if !crate::devices::identifier(key){return Err(invalid("Chat non valida"));}
            let appearance:crate::appearance::Appearance=serde_json::from_value(value["value"].clone()).map_err(io::Error::other)?;appearance.validate()?;
            let access=value["console_access"].as_str().ok_or_else(||invalid("Autorizzazione console non valida"))?;crate::terminal::access_flags(access)?;
            let model=value.get("console_model").map(|v|v.as_str().ok_or_else(||invalid("Modello non valido"))).transpose()?;
            if let Some(model)=model{crate::terminal::validate_model(model)?;}
            let record=chat_record(state,key);record.value=serde_json::to_value(appearance)?;record.sync["console_access"]=json!(access);
            if let Some(model)=model{record.sync["console_model"]=json!(model);}
            Ok(json!({"ok":true}))
        }
        "console-access" => {
            let access=value.as_str().ok_or_else(||invalid("Autorizzazione console non valida"))?;
            crate::terminal::access_flags(access)?;
            chat_record(state,key).sync["console_access"]=json!(access);
            read_operation(config,state,key,"preferences-get")
        }
        "chat-visibility" | "chat-hide" | "chat-scopes" | "device-forget" => {
            if operation != "device-forget" {
                let record = chat_record(state, key);
                record.sync.as_object_mut().map(|v| v.remove("removed"));
                if operation == "chat-scopes" {
                    set_scopes(record, value)?;
                } else {
                    record.hidden = if operation == "chat-hide" {
                        true
                    } else {
                        value["hidden"]
                            .as_bool()
                            .ok_or_else(|| invalid("Visibilita' non valida"))?
                    };
                }
            }
            Arc::make_mut(&mut state.links).retain(|_, link| {
                let matched = if operation == "device-forget" {
                    link["source"] == key || link["target"] == key
                } else {
                    link["entry"]["id"] == key
                };
                if matched && operation == "chat-scopes" {
                    link["scopes"] = value.clone();
                    link["scopes"]["apps"] = json!(false);
                }
                !matched || !matches!(operation, "device-forget" | "chat-hide")
            });
            if operation == "device-forget" {
                Arc::make_mut(&mut state.appearance).remove(&format!("device:{key}"));
                Arc::make_mut(&mut state.analysis).retain(|k, _| k.split_once(':').is_none_or(|(source, _)| source != key));
            }
            read_operation(config, state, key, "preferences-get")
        }
        _ => Err(invalid("Operazione stato non valida")),
    }
}
pub fn database(
    config: &Path,
    key: &str,
    operation: &str,
    value: Option<&Value>,
) -> io::Result<Value> {
    if external(config) {
        return crate::state_transport::local(
            config,
            &json!({"kind":"database","operation":operation,"key":key,"value":value}),
        );
    }
    let reads = [
        "load",
        "links-get",
        "preferences-get",
        "analysis-list",
        "analysis-get",
        "inventory-list",
        "inventory-get",
        "preparation-get",
        "status-read",
        "transfer-list",
    ];
    if reads.contains(&operation) {
        let state = snapshot(config)?;
        if operation == "status-read" {
            let store = store(config)?;
            let mapping = ["pairing.json", "pairing_ed25519.pub"].into_iter().map(|name|
                std::fs::metadata(config.join(name)).map(|m|(m.len(),m.modified().ok())).unwrap_or_default()
            ).collect::<Vec<_>>();
            let mut cache = store.status.lock().map_err(|_|io::Error::other("Stato non disponibile"))?;
            if let Some(saved) = cache.as_ref().filter(|saved|Arc::ptr_eq(&saved.state,&state) && saved.mapping == mapping) {
                return Ok(status_response(&saved.value, value));
            }
            let value_known = value;
            let mut value = read_operation(config, &state, key, operation)?;
            use sha2::{Digest,Sha256};
            for field in ["analyses","app_checks","transfers","preparations"] {
                value["revisions"][field]=json!(Sha256::digest(serde_json::to_vec(&value[field])?).iter().map(|byte|format!("{byte:02x}")).collect::<String>());
            }
            let response = status_response(&value, value_known);
            *cache = Some(StatusCache { state, mapping, value });
            return Ok(response);
        }
        read_operation(config, &state, key, operation)
    } else {
        change(config, |state| {
            write_operation(config, state, key, operation, value.unwrap_or(&Value::Null))
        })
    }
}

#[cfg(test)]
mod console_access_tests {
    use super::*;
    #[test]
    fn console_permissions_persist_without_changing_presentation_or_scopes() {
        let root=std::env::temp_dir().join(format!("oaclis-console-access-{}",std::process::id()));
        let _=std::fs::remove_dir_all(&root);
        database(&root,"abc","chat-scopes",Some(&json!({"chat":true,"paths":false,"apps":true}))).unwrap();
        let before=snapshot(&root).unwrap().appearance["chat:abc"].clone();
        database(&root,"abc","console-access",Some(&json!("full"))).unwrap();
        let preferences=database(&root,"","preferences-get",None).unwrap();
        assert_eq!(preferences["preferences"]["abc"]["console_access"],"full");
        let after=snapshot(&root).unwrap().appearance["chat:abc"].clone();
        assert_eq!(before.value,after.value);assert_eq!(before.hidden,after.hidden);
        assert_eq!(scopes(&before),scopes(&after));
        let persisted:Value=serde_json::from_reader(File::open(root.join("appearance.json")).unwrap()).unwrap();
        assert_eq!(persisted["chat:abc"]["sync"]["console_access"],"full");
        assert!(database(&root,"abc","console-access",Some(&json!("bogus"))).is_err());
        assert_eq!(snapshot(&root).unwrap().appearance["chat:abc"].sync["console_access"],"full");
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod optimization_tests {
    use super::*;
    #[test]
    fn buffered_json_reads_keep_values_without_byte_by_byte_io() {
        struct Counted { input:io::Cursor<Vec<u8>>, reads:usize }
        impl io::Read for Counted {fn read(&mut self,buffer:&mut [u8])->io::Result<usize>{self.reads+=1;self.input.read(buffer)}}
        let bytes=serde_json::to_vec(&json!({"label":"x".repeat(262144)})).unwrap();
        let mut direct=Counted{input:io::Cursor::new(bytes.clone()),reads:0};
        let expected:Value=serde_json::from_reader(&mut direct).unwrap();
        let mut buffered=Counted{input:io::Cursor::new(bytes),reads:0};
        let value:Value=serde_json::from_reader(io::BufReader::new(&mut buffered)).unwrap();
        assert_eq!(expected,value);assert!(buffered.reads*1000<direct.reads);
        eprintln!("JSON reader calls: {} -> {}",direct.reads,buffered.reads);
    }
    #[test]
    fn status_cache_reuses_snapshots_and_invalidates_after_a_change() {
        let root=std::env::temp_dir().join(format!("oaclis-status-cache-{}",std::process::id()));
        database(&root,"","migrate",None).unwrap();
        let first=snapshot(&root).unwrap();
        let before=database(&root,"","status-read",None).unwrap();
        change(&root,|_|Ok(())).unwrap();
        assert!(Arc::ptr_eq(&first,&snapshot(&root).unwrap()));
        assert_eq!(before,database(&root,"","status-read",None).unwrap());
        let compact=database(&root,"","status-read",Some(&before["revisions"])).unwrap();
        for field in ["analyses","app_checks","transfers","preparations"] {assert!(compact.get(field).is_none());}
        assert_eq!(compact["revisions"],before["revisions"]);
        assert!(Arc::ptr_eq(&store(&root).unwrap().status.lock().unwrap().as_ref().unwrap().state,&first));
        database(&root,"chat","console-access",Some(&json!("full"))).unwrap();
        let after=database(&root,"","status-read",None).unwrap();
        assert_eq!(after["preferences"]["chat"]["console_access"],"full");
        assert!(!Arc::ptr_eq(&store(&root).unwrap().status.lock().unwrap().as_ref().unwrap().state,&first));
        change(&root,|state|{Arc::make_mut(&mut state.analysis).insert("fixture".into(),json!({"status":"ready"}));Ok(())}).unwrap();
        let changed=database(&root,"","status-read",None).unwrap();
        let delta=database(&root,"","status-read",Some(&before["revisions"])).unwrap();
        assert_eq!(delta["analyses"],changed["analyses"]);
        assert!(delta.get("transfers").is_none());
        assert_eq!(database(&root,"","status-read",None).unwrap(),changed);
        assert_ne!(changed["revisions"]["analyses"],before["revisions"]["analyses"]);
        assert_eq!(changed["revisions"]["transfers"],before["revisions"]["transfers"]);
        std::fs::write(root.join("pairing.json"),"invalid mapping").unwrap();
        assert!(database(&root,"","status-read",None).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
