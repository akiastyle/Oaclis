// panels.js v3.144.2990
"use strict";
// Shared controller state and API helpers are defined in app.js.

function openPanel() {
  $("#panel").hidden = false;
  if (!$("#panel").matches(":popover-open")) $("#panel").showPopover();
}

function showLibrary() {
  closeConnectionPopover();
  selected = null;
  $("#details").hidden = true;
  $("#library").hidden = false;
  $("#back").hidden = true;
  $("#refresh").hidden = false;
  $("#edit-device").hidden = sourceId === "master";
  renderLibrary();
}

function closePanel() {
  closeConnectionPopover();
  const origin = sourceId;
  catalogRequest++;
  if ($("#panel").matches(":popover-open")) $("#panel").hidePopover();
  $("#panel").hidden = true;
  $("#panel").tether?.remove();
  sourceId = null;
  selected = null;
  renderConnections();
  [...document.querySelectorAll(".map-node")]
    .find((node) => node.dataset.id === origin)
    ?.focus({ preventScroll: true });
}

function consoleAccessFields(){
  return OaclisSettings.html('<details><summary>Autorizzazione console</summary><label class="field">Autorizzazione<select name="console_access"><option value="default">Configurazione Codex</option><option value="read-only">Sola lettura</option><option value="workspace-write">Modifica nel progetto</option><option value="full">Accesso completo</option></select></label><small>Si applica al prossimo avvio della chat.</small></details>');
}

function appearanceFields(value, defaultIcon = "") {
  const icon = value.icon ?? defaultIcon;
  const colors = [...new Set([...palettes[palette], ...Object.values(palettes).map(colors => colors[3]), ...Object.values(palettes).flat()])].slice(0, 20);
  return OaclisSettings.html('<details><summary>Colori</summary><input type="hidden" name="color" value="') + esc(value.color || "") + OaclisSettings.html('"><div class="color-grid" role="group" aria-label="Colori delle palette">') +
    colors.map(color => '<button type="button" class="color-choice" data-color="' + color + '" aria-label="' + color + '" aria-pressed="' + (value.color === color) + '"></button>').join("") +
    OaclisSettings.html('</div></details><details><summary>Icone</summary><input type="hidden" name="icon" value="') + esc(icon) + OaclisSettings.html('"><div class="icon-grid" role="group" aria-label="Icone"><button type="button" data-icon="" title="Iniziale" aria-label="Iniziale" aria-pressed="') + (icon === "") + '">A</button>' +
    Object.entries(icons).map(([id, svg]) => '<button type="button" data-icon="' + id + '" title="' + iconNames[id] + '" aria-label="' + iconNames[id] + '" aria-pressed="' + (icon === id) + '"><svg viewBox="0 0 24 24" aria-hidden="true">' + svg + '</svg></button>').join("") +
    OaclisSettings.html('</div></details><details><summary>Carica icona</summary><button type="button" class="icon-drop">Trascina o scegli un’immagine</button><input type="file" hidden class="icon-upload" accept="image/png,image/jpeg,image/webp,image/gif" aria-label="Carica o sostituisci icona"><div class="appearance-preview"></div></details>');
}

function bindAppearanceFields(panel) {
  const icon = panel.querySelector('[name="icon"]'), color = panel.querySelector('[name="color"]');
  let uploading = false;
  const refresh = () => {
    panel.querySelectorAll('[data-icon]').forEach(button => button.setAttribute("aria-pressed", String(button.dataset.icon === icon.value)));
    panel.querySelectorAll('[data-color]').forEach(button => {
      button.style.backgroundColor = button.dataset.color;
      button.setAttribute("aria-pressed", String(button.dataset.color === (color.value || automaticColor(panel.dataset.objectId))));
    });
    panel.querySelector('.appearance-preview').innerHTML = icon.value.startsWith("data:") ? iconBody(icon.value, "") : "";
  };
  panel.querySelectorAll('[data-icon]').forEach(button => button.onclick = () => { icon.value = button.dataset.icon; refresh(); });
  panel.querySelectorAll('[data-color]').forEach(button => button.onclick = () => { color.value = button.dataset.color; refresh(); });
  panel.querySelectorAll('details').forEach(section => {
    section.name = 'editor-' + panel.id;
    section.ontoggle = () => positionContext(panel, panel.opener);
  });
  const upload = async file => {
    if (!file) return;
    if (uploading) throw Error(OaclisSettings.text('Attendi il caricamento dell’icona.'));
    if (!["image/png", "image/jpeg", "image/webp", "image/gif"].includes(file.type) || file.size > 5 * 1024 * 1024)
      throw Error(OaclisSettings.text("Scegli un’immagine PNG, JPEG, WebP o GIF fino a 5 MB."));
    uploading = true;
    try {
      const bitmap = await createImageBitmap(file), canvas = document.createElement("canvas");
      canvas.width = canvas.height = 64;
      const scale = Math.min(64 / bitmap.width, 64 / bitmap.height);
      canvas.getContext("2d").drawImage(bitmap, (64 - bitmap.width * scale) / 2, (64 - bitmap.height * scale) / 2, bitmap.width * scale, bitmap.height * scale);
      bitmap.close();
      icon.value = canvas.toDataURL("image/png"); refresh();
    } finally { uploading = false; }
  };
  const input = panel.querySelector('.icon-upload'), zone = panel.querySelector('.icon-drop');
  input.onchange = guard(event => upload(event.target.files[0]));
  zone.onclick = () => input.click();
  zone.ondragover = event => {
    if (!event.dataTransfer.types.includes('Files')) return;
    event.preventDefault(); event.stopPropagation(); zone.dataset.dropOver = "true";
  };
  zone.ondragleave = () => delete zone.dataset.dropOver;
  zone.ondrop = guard(async event => {
    event.preventDefault(); event.stopPropagation(); delete zone.dataset.dropOver;
    await upload(event.dataTransfer.files[0]);
  });
  refresh();
  return () => {
    if (uploading) throw Error(OaclisSettings.text("Attendi il caricamento dell’icona."));
    return { icon: icon.value, color: color.value };
  };
}

function scopeFields(scopes = {}, entry = {}) {
  return OaclisSettings.html('<div class="scope-tools" role="group" aria-label="Cosa sincronizzare">') +
    [["chat", "chat", "Chat"], ["paths", "folder", OaclisSettings.text("Percorsi")], ["apps", "box", OaclisSettings.text("App, plugin e configurazioni")]].map(([scope, icon, label]) =>
      '<div class="scope-row"><button type="button" class="scope-toggle" data-scope="' + scope + '" aria-pressed="' + (scopes[scope] !== false) + '" aria-label="' + label + '" title="' + label + '"><svg viewBox="0 0 24 24" aria-hidden="true">' + icons[icon] + '</svg></button><div class="scope-detail" data-detail="' + scope + '" tabindex="0" aria-label="' + label + '"></div><button type="button" class="icon-button" data-refresh="' + scope + '" aria-label="Aggiorna ' + label + '" title="Aggiorna ' + label + ('">' + OaclisIcon('refresh') + '</button></div>')).join("") + '</div>';
}

function activityState(entry, origin, scope) {
  const key = origin + ":" + entry.id;
  const analysis = data.analyses?.[key] || entry.analysis || {};
  const job = data.job?.chat_id === entry.id ? data.job : data.transfers?.[key] || {};
  const transferring = job.chat_id === entry.id && job.source_device_id === origin &&
    (scope === "all" || job.scopes?.[scope] === true);
  const checking = (scope === "paths" || scope === "all") && analysis.status === "pending" || (scope === "apps" || scope === "all") && data.app_checks?.[key]?.status === "pending";
  const busy = !data.paused && transferring && job === data.job && job.status === "running" || checking;
  return { state: busy ? "busy" : "idle", label: checking ? OaclisSettings.text("Check in corso") : OaclisSettings.text("Sincronizzazione in corso") };
}

function activityIndicator(entry, origin, scope) {
  const value = activityState(entry, origin, scope);
  const indicator = document.createElement("span");
  indicator.className = "operation-indicator";
  indicator.dataset.state = value.state;
  indicator.hidden = value.state === "idle";
  indicator.title = value.label;
  indicator.setAttribute("role", "status");
  indicator.setAttribute("aria-label", value.label);
  return indicator;
}

function updateScopeText(box, lines) {
  const content = JSON.stringify(lines);
  if (box.dataset.content === content) return false;
  const selection = window.getSelection();
  if (selection?.rangeCount && !selection.isCollapsed && selection.getRangeAt(0).intersectsNode(box)) return false;
  box.replaceChildren(...lines.map(text => {
    const line = document.createElement("div"); line.textContent = text; return line;
  }));
  box.dataset.content = content;
  return true;
}

function appCheckLines(check) {
  const label = item => (item.kind === "skill" ? "Skill · " : item.kind === "plugin" ? "Plugin · " : "") + item.label + (item.version ? " " + item.version : "");
  if (!check || check.status === "missing") return [OaclisSettings.text("Requisiti non ancora rilevati")];
  if (check.status === "waiting") return [OaclisSettings.text("In attesa dei percorsi da analizzare")];
  if (check.status === "pending") return [OaclisSettings.text("Rilevamento requisiti in corso…")];
  if (["failed", "unavailable"].includes(check.status)) return [check.error];
  const lines = (check.requirements || []).map(label);
  lines.push(...(check.configs || []).map(config => config.service + " · " + config.path));
  return lines.length ? lines : [OaclisSettings.text("Nessuna app aggiuntiva individuata")];
}

function renderScopeDetails(panel, entry) {
  panel.scopeEntry = entry;
  const scopes = data.chat_settings?.[entry.id]?.scopes;
  if (scopes) panel.querySelectorAll('[data-scope]').forEach(button => {
    const pressed=String(scopes[button.dataset.scope]!==false);if(!button.disabled&&button.getAttribute("aria-pressed")!==pressed)button.setAttribute("aria-pressed",pressed);
  });
  const origin = panel.dataset.sourceDevice || "master";
  const result = data.analyses?.[origin + ":" + entry.id] || entry.analysis || {}, manifest = result.manifest || {};
  const activity = entry.modified_ns ? new Date(Number(entry.modified_ns) / 1e6).toLocaleString("it-IT") : OaclisSettings.text("Non disponibile");
  const chat = panel.querySelector('[data-detail="chat"]');
  if (!chat) return;
  let changed = updateScopeText(chat, [((entry.bytes || 0) / 1048576).toLocaleString("it-IT", { maximumFractionDigits: 2 }) + OaclisSettings.text(" MB · Ultima attività: ") + activity]);
  const state = result.status === "failed" ? OaclisSettings.text("Analisi non riuscita. ") + (result.error || "") : result.status === "pending" ? OaclisSettings.text("Analisi in corso…") : OaclisSettings.text("Analisi da eseguire");
  const write = (scope, items, empty) => {
    const box = panel.querySelector('[data-detail="' + scope + '"]');
    const lines = result.status !== "ready" ? [state] : items.length ? items : [empty];
    changed = updateScopeText(box, lines) || changed;
  };
  const preparation = data.preparations?.[origin + ":" + entry.id];
  const paths = (manifest.paths || []).map(path => {
    const size = preparation?.paths?.find(item => item.path === path);
    return path + (Number.isFinite(size?.bytes) ? " · " + (size.bytes / 1048576).toLocaleString("it-IT", { maximumFractionDigits: 2 }) + " MB" : size?.error ? OaclisSettings.text(" · Dimensione non disponibile: ") + size.error : "");
  });
  write("paths", paths, OaclisSettings.text("Nessun percorso individuato"));
  changed = updateScopeText(panel.querySelector('[data-detail="apps"]'), appCheckLines(data.app_checks?.[origin + ":" + entry.id])) || changed;
  for (const scope of ["chat", "paths", "apps"]) {
    const row = panel.querySelector('[data-detail="' + scope + '"]').parentElement;
    const refresh = row.querySelector('[data-refresh]');
    const pending = scope === 'apps' ? data.app_checks?.[origin + ":" + entry.id]?.status === 'pending' : scope === 'paths' && result.status === 'pending';
    if (panel.manualRefresh?.[scope] && !pending) {
      panel.manualRefresh[scope] = false;
      const error = scope === "apps" ? data.app_checks?.[origin + ":" + entry.id]?.error : result.error || preparation?.paths?.find(item => item.error)?.error;
      if (error) notice(chatLabel(entry) + " · " + OaclisSettings.text("Operazione non riuscita") + "\n" + error.split("\n")[0]);
    }
    if (refresh&&refresh.disabled!==pending) refresh.disabled = pending;
    let indicator=row.querySelector('.operation-indicator');
    if(!indicator){indicator=activityIndicator(entry,origin,scope);row.append(indicator);}
    const activity=activityState(entry,origin,scope),state=panel.manualRefresh?.[scope]?'busy':activity.state;
    if(indicator.dataset.state!==state){indicator.dataset.state=state;indicator.hidden=state==='idle';}
    if(indicator.title!==activity.label){indicator.title=activity.label;indicator.setAttribute('aria-label',activity.label);}
  }
  if (changed) positionContext(panel, panel.opener);
}

async function saveChatScopes(entry, scopes, origin = sourceId || "master") {
  const result = await saveLinkChange(() => api("scopes", { source_device_id: origin, chat_id: entry.id, scopes }));
  data.chat_settings = result.preferences; chatLinks = result.links;
  if (link?.entry.id === entry.id) link.scopes = scopes;
  renderLink(true);
}

async function deleteChat(entry) {
  if(removingPresentation)return;
  const source=sourceId || "master";
  const global=source!=="master" || chatLinks.some(c=>c.entry.id===entry.id);
  if(!window.confirm(OaclisSettings.text('Eliminare definitivamente “')+chatLabel(entry)+OaclisSettings.text('” da Codex')+(global?OaclisSettings.text(' e da tutti i dispositivi'):OaclisSettings.text(' su questo master'))+OaclisSettings.text('?\n\nLa chat e la cronologia saranno cancellate senza possibilità di recupero.')+(global?OaclisSettings.text(' Anche i collegamenti e le azioni associate saranno rimossi. I dispositivi offline la cancelleranno quando torneranno disponibili.'):'')+OaclisSettings.text('\n\nFile e cartelle del progetto resteranno intatti.')))return;
  removingPresentation=true;
  const previous=data.deleted_chats || [];
  const removed=chatLinks.filter(c=>c.entry.id===entry.id);
  const oldLink=link;
  data.deleted_chats=[...new Set([...previous,entry.id])];
  chatLinks=chatLinks.filter(c=>c.entry.id!==entry.id);
  if(link?.entry.id===entry.id)link=null;
  document.querySelectorAll('.chat-editor').forEach(p=>{if(p.dataset.objectId===entry.id)closeChatEditor(p);});
  document.querySelectorAll('.chat-terminal').forEach(p=>{if(p.dataset.chatId===entry.id)closeChatTerminal(p);});
  renderLibrary();renderLink(true);
  try {
    const result=await api("chat/delete",{id:entry.id,source_device_id:source,confirmed:true});
    data.deleted_chats=result.deleted_chats;
    notice(OaclisSettings.text("Eliminazione definitiva richiesta"));
  } catch(error) {
    data.deleted_chats=previous;
    for(const c of removed)if(!chatLinks.some(v=>v.entry.id===c.entry.id&&v.source===c.source&&v.target===c.target))chatLinks.push(c);
    link=oldLink;renderLibrary();renderLink(true);throw error;
  } finally {removingPresentation=false;}
}

async function removePresentation(kind, id) {
  if (removingPresentation) return;
  const entry = visibleChats.find(chat => chat.id === id) || chatLinks.find(link => link.entry.id === id)?.entry || { id, name: id };
  const name = kind === "chat" ? chatLabel(entry) : deviceName(id);
  if (!window.confirm(OaclisSettings.text('Eliminare “') + name + OaclisSettings.text('” da Oaclis e rimuovere tutti i suoi collegamenti?\n\n') +
      (kind === "chat" ? OaclisSettings.text('La chat verrà nascosta da Oaclis.\n') : OaclisSettings.text('Le impostazioni del dispositivo verranno rimosse.\n')) +
      OaclisSettings.text('Le chat Codex, i file trasferiti e le app resteranno intatti.'))) return;
  removingPresentation = true;
  const matches = connection => kind === "chat" ? connection.entry.id === id : [connection.source, connection.target].includes(id);
  const removedLinks = chatLinks.filter(matches);
  const oldDevice = data.devices.find(device => device.id === id);
  const oldPreference = data.chat_settings?.[id];
  const oldLink = link;
  chatLinks = chatLinks.filter(connection => !matches(connection));
  if (link && matches(link)) link = null;
  if (kind === "chat") {
    data.chat_settings ??= {};
    data.chat_settings[id] = { ...oldPreference, hidden: true };
  } else data.devices = data.devices.filter(device => device.id !== id);
  // Remove existing elements directly so the browser can paint before the request finishes.
  document.querySelectorAll(".chat-link .link-badge[data-link-key]").forEach(marker => {
    const [chat, source, target] = JSON.parse(marker.dataset.linkKey);
    if (kind === "chat" ? chat === id : [source, target].includes(id)) disposeChatLink(marker.closest(".chat-link"));
  });
  if (kind === "device") document.querySelectorAll(".map-node").forEach(node => { if (node.dataset.id === id) node.remove(); });
  renderLibrary();
  try {
    const result = await saveLinkChange(() => api(kind === "chat" ? "chat/hide" : "device/delete", { id }));
    data.chat_settings = result.preferences;
    chatLinks = result.links;
  } catch (error) {
    for (const connection of removedLinks) {
      if (!chatLinks.some(current => current.entry.id === connection.entry.id && current.source === connection.source && current.target === connection.target)) chatLinks.push(connection);
    }
    if (kind === "chat") {
      if (oldPreference) data.chat_settings[id] = oldPreference;
      else delete data.chat_settings[id];
    } else if (oldDevice && !data.devices.some(device => device.id === id)) data.devices.push(oldDevice);
    link = oldLink;
    renderMap(); renderLibrary();
    throw error;
  } finally { removingPresentation = false; }
  document.querySelectorAll(".chat-editor").forEach(panel => {
    if (kind === "chat" ? panel.dataset.objectId === id : panel.dataset.sourceDevice === id) closeChatEditor(panel);
  });
  closeDeviceSettings(); closeConnectionPopover();
  if (link && (kind === "chat" ? link.entry.id === id : [link.source, link.target].includes(id))) link = null;
  document.querySelectorAll('.chat-terminal').forEach(panel => {
    if (kind === "chat" ? panel.dataset.chatId === id : panel.dataset.deviceId === id) closeChatTerminal(panel);
  });
  if (kind === "device") {
    delete positions[id]; savePositions();
    if (sourceId === id) closePanel();
  }
  if (kind === "device") delete data.appearance?.["device:" + id];
  renderMap(); renderLibrary();
}

async function removeConnection(connection, panel) {
  if (removingPresentation) return;
  if (!window.confirm(OaclisSettings.text('Eliminare questo collegamento?\n\nLa chat resterà nella lista. Le copie Codex, i file e le app resteranno intatti.'))) return;
  removingPresentation = true;
  closeChatEditor(panel);
  const matches = item => item.entry.id === connection.entry.id && item.source === connection.source && item.target === connection.target;
  const removed = chatLinks.filter(matches);
  chatLinks = chatLinks.filter(item => !matches(item));
  renderLink(true);
  try {
    await saveLinkChange(() => api("links/delete", connection));
  } catch (error) {
    for (const item of removed) if (!chatLinks.some(matches)) chatLinks.push(item);
    renderLink(true);
    throw new Error(OaclisSettings.text("Eliminazione non salvata. Collegamento ripristinato: ") + error.message);
  } finally { removingPresentation = false; }
}

function placePanel(panel,left,top){
  if(panel.matches('.chat-terminal')){
    const heading=panel.querySelector('.console-title'),handle=heading.querySelector('.console-name');
    const visible=Math.min(80,handle.offsetWidth,innerWidth-16);
    panel.style.left=Math.max(8+visible-handle.offsetLeft-handle.offsetWidth,Math.min(left,innerWidth-8-visible-handle.offsetLeft))+'px';
    panel.style.top=Math.max(8-heading.offsetTop,Math.min(top,innerHeight-8-heading.offsetTop-heading.offsetHeight))+'px';
  }else{
    panel.style.left=Math.max(8,Math.min(left,innerWidth-panel.offsetWidth-8))+'px';
    panel.style.top=Math.max(8,Math.min(top,innerHeight-panel.offsetHeight-8))+'px';
  }
  if(panel.tether?.isConnected)followMapMotion();
}

function positionContext(popover, anchor) {
  popover.classList.add("context-popover");
  if(popover.tether?.isConnected)followMapMotion();
  if(popover.dataset.moved==="true"&&popover.matches(".chat-terminal")){placePanel(popover,popover.offsetLeft,popover.offsetTop);return;}
  const opener = anchor || document.activeElement || $("#add-device");
  if (opener.isConnected) {
    popover.anchorRect = opener.getBoundingClientRect();
    popover.anchorToolbar = opener.closest(".toolbar");
  }
  const origin = popover.anchorRect;
  if (!origin) return;
  const toolbar = popover.anchorToolbar;
  const top = toolbar ? toolbar.getBoundingClientRect().bottom + 8 : origin.top;
  popover.style.maxHeight = "calc(100dvh - " + (toolbar ? top + 8 : 16) + "px)";
  const rect = popover.getBoundingClientRect();
  if (popover.dataset.moved === "true") {
    popover.style.left = Math.max(8, Math.min(rect.left, innerWidth - rect.width - 8)) + "px";
    popover.style.top = Math.max(8, Math.min(rect.top, innerHeight - rect.height - 8)) + "px";
    return;
  }
  popover.style.left = Math.max(8, Math.min(toolbar ? origin.left : origin.right + 8, innerWidth - rect.width - 8)) + "px";
  popover.style.top = Math.max(8, Math.min(top, innerHeight - rect.height - 8)) + "px";
}

function bindPanelDrag(panel, reference = false) {
  const heading = panel.querySelector("h2, .panel-bar");
  panel.classList.add("draggable-panel");
  if (panel.matches(".chat-terminal, #orchestrator-log")) {
    panel.classList.add("resizable-panel");
    panel.addEventListener("pointerdown", event => {
      const rect = panel.getBoundingClientRect();
      if(event.clientX<rect.right-18||event.clientY<rect.bottom-18)return;
      if(panel.dataset.snap){delete panel.dataset.snap;panel.freeGeometry=null;}
      const consolePanel=panel.matches(".chat-terminal"),handle=consolePanel?panel.querySelector(".console-name"):null;
      const minWidth=consolePanel?Math.max(280,panel.offsetWidth-handle.offsetWidth+Math.max(80,88-rect.left-handle.offsetLeft)):280;
      const width = Math.max(consolePanel?minWidth:0, innerWidth - rect.left - 8), height = Math.max(consolePanel?320:0, innerHeight - rect.top - 8);
      panel.style.minWidth = Math.min(minWidth, width) + "px";
      panel.style.minHeight = Math.min(panel.matches(".chat-terminal")?320:240, height) + "px";
      panel.style.maxWidth = width + "px";
      panel.style.maxHeight = height + "px";
    });
  }
  const move = (left, top) => {
    if (panel.id === "panel" && panel.dataset.moved !== "true") {
      panel.style.width = panel.offsetWidth + "px"; panel.style.right = "auto";
    }
    panel.dataset.moved = "true";
    placePanel(panel,left,top);
  };
  heading.tabIndex = 0;
  heading.onkeydown = event => {
    const directions = { ArrowLeft: [-10, 0], ArrowRight: [10, 0], ArrowUp: [0, -10], ArrowDown: [0, 10] };
    if (!directions[event.key] || event.target !== heading) return;
    event.preventDefault();
    const [x, y] = directions[event.key];
    move(panel.offsetLeft + x, panel.offsetTop + y);
  };
  heading.onpointerdown = event => {
    if (event.button !== 0 || event.target.closest("button, input, textarea, select")) return;
    event.preventDefault();
    if (panel.hasAttribute("popover")) { panel.hidePopover(); panel.showPopover(); }
    const start = { x: event.clientX, y: event.clientY, left: panel.offsetLeft, top: panel.offsetTop };
    let started=false;
    panel.dataset.dragging = "true";
    heading.setPointerCapture(event.pointerId);
    heading.onpointermove = e => {
      if (!heading.hasPointerCapture(e.pointerId))return;
      if(!started){
        if(Math.hypot(e.clientX-start.x,e.clientY-start.y)<4)return;
        panel.dragStart?.(event);start.left=panel.offsetLeft;start.top=panel.offsetTop;started=true;
      }
      move(start.left+e.clientX-start.x,start.top+e.clientY-start.y);panel.dragMove?.(e);
    };
    const finish = e => {
      delete panel.dataset.dragging;
      panel.dragEnd?.(e);
      if (heading.hasPointerCapture(e.pointerId)) heading.releasePointerCapture(e.pointerId);
    };
    heading.onpointerup = finish;
    heading.onpointercancel = finish;
    heading.onlostpointercapture = () => {delete panel.dataset.dragging;panel.cancelSnap?.();};
  };
  if (reference) bindPanelReference(panel);
}

function bindPanelReference(panel) {
  panel.tether?.remove();
  const original = panel.opener.closest(".map-node, .link-badge, .library-row") || panel.opener;
  const nodeId = original.dataset.id, linkKey = original.dataset.linkKey;
  const chatId = original.querySelector("[data-chat-id]")?.dataset.chatId, chatSource = original.dataset.sourceDevice;
  const resolve = () => nodeId ? [...document.querySelectorAll(".map-node")].find(n => n.dataset.id === nodeId)
    : linkKey ? [...document.querySelectorAll(".chat-link .link-badge[data-link-key]")].find(n => n.dataset.linkKey === linkKey)
    : chatId ? [...document.querySelectorAll(".library-item")].find(n => n.dataset.chatId === chatId && n.closest(".library-row").dataset.sourceDevice === chatSource)?.closest(".library-row") : original;
  const tether = document.createElement("div");
  tether.className = "panel-tether";
  tether.setAttribute("popover", "manual"); tether.setAttribute("aria-hidden", "true");
  tether.innerHTML = '<svg><line/></svg>';
  panel.tether = tether;
  document.body.append(tether); tether.showPopover();
  if (panel.hasAttribute("popover")) { panel.hidePopover(); panel.showPopover(); }
  const line = tether.querySelector("line");
  const edge = (rect, target) => {
    const x = rect.left + rect.width / 2, y = rect.top + rect.height / 2;
    const dx = target.x - x, dy = target.y - y;
    const scale = Math.min(dx ? rect.width / 2 / Math.abs(dx) : Infinity, dy ? rect.height / 2 / Math.abs(dy) : Infinity);
    const ratio = Number.isFinite(scale) ? Math.min(1, scale) : 0;
    return { x: x + dx * ratio, y: y + dy * ratio };
  };
  const update = () => {
    if (!panel.isConnected || panel.hidden || panel.tether !== tether) { tether.remove(); return; }
    const object = original.isConnected?original:resolve();
    const visibility=object?.isConnected?"visible":"hidden";if(tether.style.visibility!==visibility)tether.style.visibility=visibility;
    if (object?.isConnected) {
      const a = object.getBoundingClientRect(), b = panel.getBoundingClientRect();
      const heading = panel.querySelector("h2, .panel-bar").getBoundingClientRect();
      const end = { x: a.left + a.width / 2 <= b.left + b.width / 2 ? b.left : b.right,
        y: heading.top + heading.height / 2 };
      const start = edge(a, end);
      const geometry=[start.x,start.y,end.x,end.y].join(":");if(tether.geometry===geometry)return;tether.geometry=geometry;
      for (const [name, value] of Object.entries({ x1: start.x, y1: start.y, x2: end.x, y2: end.y })) line.setAttribute(name, value);
    }
  };
  tether.updateReference=update;followMapMotion();
}

function closeDeviceSettings() {
  const popover = $("#device-settings");
  if (!popover) return;
  const anchor = popover.opener;
  popover.tether?.remove();popover.remove();
  if (anchor?.isConnected) anchor.focus({ preventScroll: true });
}

function closeConnectionPopover() {
  const popover = $("#connection-popover");
  if (!popover) return;
  const details = $("#details");
  details.hidden = true;
  $("#panel").append(details);
  const anchor = popover.opener;
  popover.tether?.remove();popover.remove();
  selected = null;
  if (anchor?.isConnected) anchor.focus({ preventScroll: true });
}

function closeChatEditor(popover = document.activeElement?.closest(".chat-editor") || [...document.querySelectorAll(".chat-editor")].at(-1)) {
  if (!popover) return;
  const anchor = popover.opener;
  clearInterval(popover.detailsTimer);
  popover.tether?.remove();popover.remove();
  if (anchor?.isConnected) anchor.focus({ preventScroll: true });
}

function editChat(entry, anchor, origin = sourceId || "master", connection = null) {
  const connectionKey = connection ? JSON.stringify([connection.source, connection.target]) : "";
  const existing = [...document.querySelectorAll(".chat-editor")].find(panel => panel.dataset.objectId === entry.id && panel.dataset.sourceDevice === origin && panel.dataset.connectionKey === connectionKey);
  if (existing) {
    existing.opener = anchor; bindPanelReference(existing);
    existing.querySelector('[name="label"]').focus();
    return existing;
  }
  const value = data.appearance?.["chat:" + entry.id] || {};
  const scopes = data.chat_settings?.[entry.id]?.scopes || chatLinks.find(v => v.entry.id === entry.id)?.scopes || {};
  const panel = document.createElement("div");
  panel.id = "chat-editor-" + crypto.randomUUID(); panel.classList.add("chat-editor"); panel.opener = anchor; panel.dataset.objectId = entry.id; panel.dataset.sourceDevice = origin; panel.dataset.connectionKey = connectionKey;
  panel.setAttribute("popover", "manual"); panel.setAttribute("role", "dialog"); panel.setAttribute("aria-label", OaclisSettings.text("Personalizza chat"));
  panel.innerHTML = OaclisSettings.html(('<button type="button" class="icon-button chat-visibility" aria-label="Nascondi chat"></button><button type="button" class="icon-button popover-close" aria-label="Chiudi modifica chat">' + OaclisIcon('close') + '</button><h2>')) + esc(chatLabel(entry)) + OaclisSettings.html('</h2><form><label class="field">Nome visualizzato<input name="label" maxlength="160" value="') + esc(value.label || "") + '" placeholder="' + esc(chatLabel(entry)) + '"></label>' + OaclisSettings.html('<label class="field">URL web<input name="url" type="url" maxlength="2048" value="') + esc(value.url || "") + '" placeholder="https://…"></label>' + appearanceFields(value) + consoleAccessFields()+OaclisSettings.html('<details><summary>Sincronizza</summary>') + scopeFields(scopes, entry) + OaclisSettings.html('</details><button class="primary">Salva</button><button type="button" class="delete-presentation">Elimina</button></form>');
  document.body.append(panel); panel.showPopover(); positionContext(panel, anchor);
  panel.querySelector('[name="console_access"]').value=data.chat_settings?.[entry.id]?.console_access||'default';
  panel.querySelector('.delete-presentation').textContent=connection?OaclisSettings.text("Elimina collegamento"):OaclisSettings.text("Nascondi dalla lista");
  bindPanelDrag(panel, true);
  panel.querySelector('.popover-close').onclick = () => closeChatEditor(panel);
  const visibility = panel.querySelector('.chat-visibility');
  const updateVisibility = () => {
    const hidden = data.chat_settings?.[entry.id]?.hidden === true;
    renderEye(visibility, hidden, hidden ? OaclisSettings.text("Mostra chat") : OaclisSettings.text("Nascondi chat"));
  };
  updateVisibility();
  visibility.onclick = guard(async () => {
    visibility.disabled = true;
    try {
      const result = await api("chat/visibility", { id: entry.id, hidden: data.chat_settings?.[entry.id]?.hidden !== true });
      data.chat_settings = result.preferences;
      updateVisibility(); renderLibrary();
    } finally { visibility.disabled = false; }
  });
  panel.updateVisibility = updateVisibility;
  renderScopeDetails(panel, entry);
  panel.detailsTimer = setInterval(async () => {
    if(document.hidden||sourceId===origin&&!$("#panel").hidden)return;
    try {
      const catalog = await api("catalog", { device_id: origin });
      const fresh = catalog.chats.find(c => c.id === entry.id);
      if (fresh && panel.isConnected) renderScopeDetails(panel, fresh);
    } catch (_) { /* Existing details remain available while the device is offline. */ }
  }, 10000);
  panel.querySelectorAll('[data-refresh]').forEach(button => button.onclick = guard(async () => {
    const scope = button.dataset.refresh;
    button.disabled = true;
    try {
      if (scope === 'chat') {
        const result = await api("catalog", { device_id: origin });
        const fresh = result.chats.find(chat => chat.id === entry.id);
        if (!fresh) throw new Error(OaclisSettings.text("Chat non trovata sul dispositivo"));
        renderScopeDetails(panel, fresh);
      } else {
        const result = await api(scope === 'apps' ? "app-check" : "analyze", { source_device_id: origin, chat_id: entry.id, force: true });
        const collection = scope === 'apps' ? 'app_checks' : 'analyses';
        data[collection] ??= {}; data[collection][origin + ":" + entry.id] = result;
        panel.manualRefresh ??= {}; panel.manualRefresh[scope] = true;
        renderScopeDetails(panel, panel.scopeEntry);
      }
    } finally { if (!panel.manualRefresh?.[scope]) button.disabled = false; }
  }));
  const readAppearance = bindAppearanceFields(panel);
  const save = async value => {
    const key = "chat:" + entry.id;
    const access=panel.querySelector('[name="console_access"]').value;
    const button=panel.querySelector('.primary');button.disabled=true;button.textContent=OaclisSettings.text('Salvataggio…');
    try{await api("appearance",{key,value,source_device_id:origin,console_access:access});}
    finally{button.disabled=false;button.textContent=OaclisSettings.text('Salva');}
    data.appearance??={};data.appearance[key]=value;
    data.chat_settings??={};data.chat_settings[entry.id]={...data.chat_settings[entry.id],console_access:access};
    if (value.label) for (const chat of [entry, ...(data.chats || []), ...visibleChats, ...chatLinks.map(link => link.entry)]) {
      if (chat.id === entry.id) chat.name = value.label;
    }
    closeChatEditor(panel); renderLibrary(); renderLink(true);
  };
  panel.querySelector('form').onsubmit = guard(async event => { event.preventDefault(); const raw=event.target.elements.url.value.trim();
    let url="";
    if(raw){const parsed=new URL(raw);if(!["http:","https:"].includes(parsed.protocol)||parsed.username||parsed.password)throw new Error(OaclisSettings.text("Inserisci un URL http:// o https:// valido"));url=parsed.href;}
    await save({ label: event.target.elements.label.value.trim(), ...readAppearance(), url }); });
  panel.querySelector('.delete-presentation').onclick = guard(() => connection ? removeConnection(connection, panel) : removePresentation("chat", entry.id));
  panel.querySelectorAll('[data-scope]').forEach(button => button.onclick = guard(async () => {
    const previous = button.getAttribute('aria-pressed'); button.setAttribute('aria-pressed', String(previous !== 'true'));
    panel.querySelectorAll('[data-scope]').forEach(b => b.disabled = true);
    try { await saveChatScopes(entry, Object.fromEntries([...panel.querySelectorAll('[data-scope]')].map(b => [b.dataset.scope, b.getAttribute('aria-pressed') === 'true'])), origin); }
    catch (error) { button.setAttribute('aria-pressed', previous); throw error; }
    finally { panel.querySelectorAll('[data-scope]').forEach(b => b.disabled = false); }
  }));
  panel.querySelector('[name="label"]').focus();
  return panel;
}

function focusDetails() {
  const heading = $("#details h2");
  heading.tabIndex = -1;
  heading.focus({ preventScroll: true });
}

function field(label, name, value = "") {
  return (
    '<label class="field">' +
    label +
    '<input name="' +
    name +
    '" value="' +
    esc(value) +
    '" required></label>'
  );
}

function editDevice(device = {}, anchor = $("#add-device")) {
  const settings = data.ssh_settings?.[device.id] || {}, value = data.appearance?.["device:" + device.id] || {};
  const local = device.id === "master";
  const objectId = device.id || "device-" + crypto.randomUUID();
  closeDeviceSettings();
  const panel = document.createElement("div"); panel.id = "device-settings"; panel.opener = anchor; panel.dataset.objectId = objectId;
  panel.setAttribute("popover", "manual"); panel.setAttribute("role", "dialog"); panel.setAttribute("aria-label", device.id ? OaclisSettings.text("Modifica dispositivo") : OaclisSettings.text("Aggiungi dispositivo"));
  panel.innerHTML = OaclisSettings.html(('<button type="button" class="icon-button popover-close" aria-label="Chiudi dispositivo">' + OaclisIcon('close') + '</button><h2>')) + (device.id ? OaclisSettings.text("Modifica dispositivo") : OaclisSettings.text("Aggiungi dispositivo")) + '</h2><form id="device-form" novalidate>' + field(OaclisSettings.text("Nome"), "name", device.name || "") + appearanceFields(value, "desktop") +
    (local ? '' : OaclisSettings.html('<details class="device-advanced"><summary>Avanzato</summary>') + field(OaclisSettings.text("Indirizzo IP o hostname"), "address", settings.address || "") + OaclisSettings.html('<label class="field">Porta SSH<input type="number" name="port" min="1" max="65535" required value="') + esc(settings.port || 22) + '"></label>' + field(OaclisSettings.text("Utente SSH"), "user", settings.user || "") + OaclisSettings.html('<label class="field">Chiave SSH (facoltativa)<input name="identity_file" value="') + esc(settings.identity_file || "") + '" placeholder="~/.ssh/id_ed25519"></label></details>') + OaclisSettings.html('<button class="primary" type="submit">Salva</button>') + (device.id && !local ? OaclisSettings.html('<button type="button" class="delete-presentation">Elimina</button>') : '') + '</form>';
  document.body.append(panel); panel.showPopover(); positionContext(panel, anchor);
  bindPanelDrag(panel, true);
  panel.querySelector('.popover-close').onclick = closeDeviceSettings;
  const readAppearance = bindAppearanceFields(panel);
  panel.querySelector('.delete-presentation')?.addEventListener('click', guard(() => removePresentation("device", device.id)));
  panel.querySelector('form').onsubmit = guard(async event => {
    event.preventDefault(); const form = event.target;
    if (!local && ![form.elements.address, form.elements.port, form.elements.user].every(e => e.checkValidity())) panel.querySelector('.device-advanced').open = true;
    if (!form.reportValidity()) return;
    const appearanceValue = { label: local ? form.elements.name.value : value.label || "", ...readAppearance() };
    if (local) {
      await api("appearance", { key: "device:master", value: appearanceValue });
      data.appearance ??= {}; data.appearance['device:master'] = appearanceValue; master.name = appearanceValue.label;
    } else {
      await api("device", {
        id: objectId, name: form.elements.name.value,
        ...(device.ssh_alias ? { ssh_alias: device.ssh_alias } : {}), appearance: appearanceValue,
        ssh_settings: { address: form.elements.address.value.trim(), port: Number(form.elements.port.value), user: form.elements.user.value.trim(), identity_file: form.elements.identity_file.value.trim() },
      });
      data = await api("state"); chatLinks = data.links || [];
    }
    closeDeviceSettings(); renderMap();
    if (sourceId === device.id) $("#panel-device").textContent = form.elements.name.value;
    await api("check", {});
  });
  panel.querySelector('[name="name"]').focus();
}

function openDiscovery() {
  closeDeviceSettings();
  let panel = $("#discovery-popover");
  if (!panel) {
    panel = document.createElement("div"); panel.id = "discovery-popover"; panel.opener = $("#add-device");
    panel.setAttribute("popover", "manual"); panel.setAttribute("role", "dialog");
    panel.setAttribute("aria-label", OaclisSettings.text("Collega dispositivo"));
    panel.innerHTML = OaclisSettings.html(('<button class="icon-button popover-close" type="button" aria-label="Chiudi">' + OaclisIcon('close') + '</button><h2>Collega dispositivo</h2><div class="discovery-content" aria-live="polite"></div><button class="primary discovery-manual" type="button">' + OaclisIcon('desktop') + '<span>Aggiungi manualmente</span></button><button class="primary discovery-manual discovery-mobile" type="button">' + OaclisIcon('mobile') + '<span>Aggiungi mobile</span></button>'));
    document.body.append(panel); panel.showPopover();
    panel.querySelector('.popover-close').onclick = () => panel.remove();
    panel.querySelector('.discovery-manual').onclick = () => { panel.remove(); editDevice(); };
    panel.querySelector('.discovery-mobile').hidden = data.role === 'client';
    panel.querySelector('.discovery-mobile').onclick = () => { panel.remove(); openMobileInvite(); };
  }
  renderDiscovery(); positionContext(panel, $("#add-device"));
}

function renderDiscovery() {
  const panel = $("#discovery-popover"); if (!panel) return;
  panel.querySelector('.discovery-mobile').hidden = data.role === 'client';
  const content = panel.querySelector('.discovery-content');
  const html = (discovery.setup_needed || discovery.network?.status === 'pending' ? '<button type="button" class="discovery-network" ' + (discovery.network?.status === 'pending' ? 'disabled' : '') + OaclisSettings.html('>Prepara collegamento</button><small>') + (discovery.network?.status === 'pending' ? OaclisSettings.text('Attendi la conferma di Windows…') : OaclisSettings.text('La rete virtuale richiede un inoltro. Windows chiederà la conferma amministrativa.')) + '</small>' : '') +
    (discovery.network?.error ? '<p class="discovery-error">' + esc(discovery.network.error) + '</p>' : '') +
    (discovery.error ? '<p class="discovery-error">' + esc(discovery.error) + '</p>' : '') +
    (discovery.ignored ? OaclisSettings.html('<button type="button" class="discovery-restore">Mostra dispositivi rifiutati</button>') : '') +
    (discovery.peers.length ? discovery.peers.map(peer => '<section class="discovery-peer"><strong>' + esc(peer.name) + '</strong><small>' + esc(peer.address) + '</small>' +
      (peer.connected ? OaclisSettings.html('<p>Collegamento autorizzato</p>') : OaclisSettings.html('<p>Confronta questo codice sui due dispositivi.</p><strong class="pairing-code">') + esc(peer.code) + '</strong>' +
        (peer.accepted ? '<p>' + (peer.remote_accepted ? OaclisSettings.text('Autorizzato. Preparazione SSH in corso.') : OaclisSettings.text('In attesa della conferma sull’altro dispositivo.')) + '</p>' : '<button type="button" class="primary discovery-accept" data-peer="' + esc(peer.id) + OaclisSettings.html('">Il codice coincide · Accetta</button>')) +
        (peer.ssh_ready === false ? OaclisSettings.html('<small>SSH da attivare sul dispositivo.</small>') : '') +
        '<button type="button" class="discovery-reject" data-peer="' + esc(peer.id) + OaclisSettings.html('">Rifiuta</button>')) + '</section>').join('') : OaclisSettings.html('<p>Ricerca dispositivi…</p>'));
  if (content.dataset.view === html) return;
  content.innerHTML = html; content.dataset.view = html;
  content.querySelector('.discovery-network')?.addEventListener('click', guard(async () => {
    const result = await api('peers/network', {}); notice(result.message);
  }));
  content.querySelector('.discovery-restore')?.addEventListener('click', guard(async () => {
    await api('peers/restore', {}); await updateDiscovery(await api('peers'));
  }));
  for (const button of content.querySelectorAll('[data-peer]')) button.onclick = guard(async () => {
    button.disabled = true;
    try { await api('peers/approve', { id: button.dataset.peer, accept: button.classList.contains('discovery-accept') }); await updateDiscovery(await api('peers')); }
    finally { if (button.isConnected) button.disabled = false; }
  });
  positionContext(panel, $("#add-device"));
}

async function updateDiscovery(next) {
  discovery = next;
  const fresh = next.peers.filter(peer => !noticedPeers.has(peer.id));
  for (const peer of fresh) noticedPeers.add(peer.id);
  const newRegistration = next.peers.some(peer => peer.device_id && !data.devices.some(device => device.id === peer.device_id));
  if (newRegistration && !removingPresentation) { data = await api('state'); chatLinks = data.links || []; renderMap(); await api('check', {}); }
  if (fresh.some(peer => !peer.connected)) { notice(OaclisSettings.text('Oaclis trovato nella rete')); beep(); }
  renderDiscovery();
}

let completedPathAuthorization = null;
function renderPathAuthorization(auth) {
  let panel = document.querySelector('#path-authorization');
  if (!auth || auth.id === completedPathAuthorization) {
    if (panel) { panel.querySelector('input').value = ''; panel.close(); panel.remove(); }
    return;
  }
  if (panel?.dataset.request === auth.id) return;
  if (panel) { panel.close(); panel.remove(); }
  panel = document.createElement('dialog');
  panel.id = 'path-authorization'; panel.className = 'context-popover path-authorization'; panel.dataset.request = auth.id;
  panel.setAttribute('aria-labelledby', 'path-authorization-title');
  panel.innerHTML = OaclisSettings.html(('<button type="button" class="icon-button popover-close" aria-label="Annulla autorizzazione">' + OaclisIcon('close') + '</button>')) +
    OaclisSettings.html('<h2 id="path-authorization-title">Prepara cartella</h2><p class="authorization-device"></p><p class="authorization-path"></p>') +
    OaclisSettings.html('<p>Creare il percorso e assegnare la sola cartella finale all’utente indicato. Le cartelle esistenti mantengono proprietario e permessi.</p>') +
    OaclisSettings.html('<form autocomplete="off"><label>Password sudo<input name="password" type="password" required autocomplete="off" maxlength="1024" aria-describedby="path-authorization-note"></label>') +
    OaclisSettings.html('<small id="path-authorization-note">Usata solo per questa operazione, senza salvarla.</small><p class="authorization-error" role="alert"></p>') +
    OaclisSettings.html('<button class="primary" type="submit">Autorizza e continua</button><button class="authorization-cancel" type="button">Annulla</button></form>');
  panel.querySelector('.authorization-device').textContent = auth.device + (auth.user ? ' · ' + auth.user : '');
  panel.querySelector('.authorization-path').textContent = auth.path;
  let busy = false;
  const submit = async cancel => {
    if (busy) return;
    busy = true;
    const field = panel.querySelector('input');
    let password = field.value; field.value = '';
    panel.querySelector('.authorization-error').textContent = '';
    panel.querySelectorAll('button,input').forEach(node => node.disabled = true);
    panel.querySelector('[type="submit"]').textContent = cancel ? OaclisSettings.text('Annullamento…') : OaclisSettings.text('Autorizzazione…');
    try {
      const pending = api('path/authorize', cancel ? {id:auth.id,cancel:true} : {id:auth.id,password});
      password = '';
      await pending;
      completedPathAuthorization = auth.id; panel.close(); panel.remove();
    } catch (error) {
      panel.querySelector('.authorization-error').textContent = error.message;
    } finally {
      password = ''; busy = false;
      if (panel.isConnected) {
        panel.querySelectorAll('button,input').forEach(node => node.disabled = false);
        panel.querySelector('[type="submit"]').textContent = OaclisSettings.text('Autorizza e continua'); field.focus();
      }
    }
  };
  panel.querySelector('form').onsubmit = event => {event.preventDefault(); submit(false);};
  panel.querySelector('.authorization-cancel').onclick = panel.querySelector('.popover-close').onclick = () => submit(true);
  panel.addEventListener('cancel', event => {event.preventDefault(); submit(true);});
  document.body.append(panel); panel.showModal(); panel.querySelector('input').focus();
}


const logPanel = document.querySelector("#orchestrator-log");
let logPolling = false;
bindPanelDrag(logPanel);
async function refreshOrchestratorLog() {
  if (logPanel.hidden || document.hidden || logPolling) return;
  logPolling = true;
  try {
    const rows = await api("log");
    const pre = logPanel.querySelector("pre");
    const text = rows.map(row => new Date(row.time).toLocaleTimeString() + " " + row.text).join("\n");
    if (pre.textContent !== text) {const atBottom=pre.scrollHeight-pre.scrollTop-pre.clientHeight<24;pre.textContent=text;if(atBottom)pre.scrollTop=pre.scrollHeight;}
  } catch (error) { console.error(error); }
  finally { logPolling = false; }
}
document.querySelector("#toggle-log").onclick = () => {
  logPanel.hidden = !logPanel.hidden;
  document.querySelector("#toggle-log").setAttribute("aria-expanded", String(!logPanel.hidden));
  refreshOrchestratorLog();
};
logPanel.querySelector(".popover-close").onclick = () => {
  logPanel.hidden = true;
  document.querySelector("#toggle-log").setAttribute("aria-expanded", "false");
};


function renderMobileApproval(panel, device) {
  const content = panel.querySelector('.mobile-invite-content');
  content.innerHTML = '<h3>' + esc(device.name) + OaclisSettings.html('</h3><p>Abbinamento completato. Autorizzare questo telefono?</p><button class="primary" type="button" data-accept="true">Autorizza</button><button class="delete-presentation" type="button" data-accept="false">Rifiuta</button><p class="mobile-status" role="status"></p>');
  positionContext(panel, panel.opener);
  for (const button of content.querySelectorAll('[data-accept]')) button.onclick = async () => {
    const accept = button.dataset.accept === 'true';
    content.querySelectorAll('button').forEach(b => b.disabled = true);
    content.querySelector('.mobile-status').textContent = accept ? OaclisSettings.text('Autorizzazione…') : OaclisSettings.text('Rifiuto…');
    try {
      const result = await api('mobile/approve', { id: device.id, accept });
      if (Array.isArray(result.devices)) { data.mobile_devices = result.devices; renderMap(true); }
      if (panel.isConnected) content.innerHTML = '<h3>' + esc(device.name) + '</h3><p>' + (accept ? OaclisSettings.text('Telefono autorizzato.') : OaclisSettings.text('Richiesta rifiutata.')) + '</p>';
    } catch (_) {
      if (panel.isConnected) {
        content.querySelector('.mobile-status').textContent = OaclisSettings.text('Conferma non riuscita. Riprova.');
        content.querySelectorAll('button').forEach(b => b.disabled = false);
      }
    }
  };
}

async function openMobileInvite() {
  document.querySelector('#mobile-invite .popover-close')?.click();
  const panel = document.createElement('div');
  panel.id = 'mobile-invite'; panel.opener = $('#add-device');
  panel.setAttribute('popover', 'manual'); panel.setAttribute('role', 'dialog');
  panel.setAttribute('aria-label', OaclisSettings.text('Aggiungi mobile'));
  panel.innerHTML = OaclisSettings.html(('<button class="icon-button popover-close" type="button" aria-label="Chiudi">' + OaclisIcon('close') + '</button><h2>Aggiungi mobile</h2><div class="mobile-invite-content" aria-live="polite"><p>Preparazione…</p></div>'));
  document.body.append(panel); panel.showPopover(); positionContext(panel, panel.opener); bindPanelDrag(panel);
  let expiry, timer, expiresAt;
  panel.querySelector('.popover-close').onclick = () => { clearTimeout(expiry); clearTimeout(timer); panel.remove(); };
  const content = panel.querySelector('.mobile-invite-content');
  const poll = async () => {
    if (!panel.isConnected) return;
    try {
      const pending = await api('mobile/pending');
      if (!panel.isConnected) return;
      if (pending.devices.length) { clearTimeout(expiry); renderMobileApproval(panel, pending.devices[0]); return; }
      content.querySelector('.mobile-status').textContent = '';
    } catch (_) {
      if (!panel.isConnected) return;
      const status = content.querySelector('.mobile-status');
      if (status) status.textContent = OaclisSettings.text('Collegamento momentaneamente non disponibile.');
    }
    if (panel.isConnected && Date.now() < expiresAt) timer = setTimeout(poll, 3000);
  };
  try {
    const pending = await api('mobile/pending');
    if (!panel.isConnected) return;
    if (pending.devices.length) { renderMobileApproval(panel, pending.devices[0]); return; }
    const result = await api('mobile/invite', {});
    if (!panel.isConnected) return;
    content.innerHTML = OaclisSettings.html('<div class="mobile-qr" role="img" aria-label="QR di abbinamento telefono">') + result.qr_svg + OaclisSettings.html('</div><p>Inquadra con il telefono.</p><small>Valido 10 minuti · un solo abbinamento</small><p class="mobile-status" role="status"></p>');
    positionContext(panel, panel.opener);
    expiresAt = Date.now() + result.expires_in * 1000;
    expiry = setTimeout(() => { clearTimeout(timer); if (panel.isConnected) content.innerHTML = OaclisSettings.html('<p>QR scaduto. Chiudi e riapri per generarne uno nuovo.</p>'); }, result.expires_in * 1000);
    timer = setTimeout(poll, 3000);
  } catch (_) {
    if (panel.isConnected) content.innerHTML = OaclisSettings.html('<p>Collegamento non disponibile. Chiudi e riprova.</p>');
  }
}


async function removeMobile(device) {
  if (removingPresentation || !window.confirm(OaclisSettings.text('Eliminare “') + device.name + OaclisSettings.text('”?\n\nL’accesso del telefono verrà revocato e sarà rimosso dalla mappa. Per accedere nuovamente servirà un nuovo abbinamento.'))) return;
  removingPresentation = true;
  document.querySelectorAll('.mobile-chat-editor').forEach(panel => { if (panel.dataset.objectId === device.id) panel.remove(); });
  const previous = data.mobile_devices;
  data.mobile_devices = (previous || []).filter(d => d.id !== device.id);
  renderMap();
  try {
    const result = await api('mobile/delete', { id: device.id });
    data.mobile_devices = result.devices;
    delete positions[device.id]; savePositions();
  } catch (_) {
    data.mobile_devices = previous;
    notice(OaclisSettings.text('Eliminazione non riuscita. Riprova.'));
  } finally { removingPresentation = false; renderMap(); }
}


async function openMobileChats(device, anchor) {
  const existing = [...document.querySelectorAll('.mobile-chat-editor')].find(p => p.dataset.objectId === device.id);
  if (existing) { existing.querySelector('input')?.focus(); return; }
  const panel = document.createElement('div');
  panel.className = 'mobile-chat-editor'; panel.dataset.objectId = device.id; panel.opener = anchor;
  panel.setAttribute('popover', 'manual'); panel.setAttribute('role', 'dialog'); panel.setAttribute('aria-label', OaclisSettings.text('Chat per ') + device.name);
  panel.innerHTML = OaclisSettings.html(('<button type="button" class="icon-button popover-close" aria-label="Chiudi">' + OaclisIcon('close') + '</button><h2>Chat autorizzate</h2><p>')) + esc(device.name) + OaclisSettings.html('</p><div class="mobile-chat-content"><p>Caricamento chat…</p></div>');
  document.body.append(panel); panel.showPopover(); positionContext(panel, anchor); bindPanelDrag(panel, true);
  panel.querySelector('.popover-close').onclick = () => {panel.tether?.remove();panel.remove();};
  panel.querySelector('h2').focus({preventScroll:true});
  const content = panel.querySelector('.mobile-chat-content');
  try {
    const result = await api('mobile/chats', {id:device.id});
    if (!panel.isConnected) return;
    const selected = new Set(result.selected || []);
    const chats = OaclisTerminal.sortChats(result.chats);
    content.innerHTML = OaclisSettings.html('<form><label class="search"><input type="search" aria-label="Cerca chat" placeholder="Cerca chat"></label><div class="mobile-chat-options">') + (chats.length ? chats.map(chat => '<label class="mobile-chat-option"><input type="checkbox" value="' + esc(chat.id) + '" ' + (selected.has(chat.id) ? 'checked' : '') + '><span>' + esc(chat.name) + '</span></label>').join('') : OaclisSettings.html('<p>Nessuna chat disponibile.</p>')) + OaclisSettings.html('</div><p class="mobile-chat-status" role="status"></p><button type="submit" class="primary">Salva</button></form>');
    const search = content.querySelector('input[type="search"]');
    search.oninput = () => { const term = search.value.trim().toLocaleLowerCase(); content.querySelectorAll('.mobile-chat-option').forEach(row => row.hidden = !row.textContent.toLocaleLowerCase().includes(term)); };
    content.querySelector('form').onsubmit = async event => {
      event.preventDefault(); const button = content.querySelector('button[type="submit"]'); button.disabled = true;
      try {
        await api('mobile/chats', {id:device.id,chats:[...content.querySelectorAll('input[type="checkbox"]:checked')].map(input=>input.value)});
        panel.tether?.remove();panel.remove(); notice(OaclisSettings.text('Chat autorizzate aggiornate'));
      } catch (_) { if (panel.isConnected) content.querySelector('.mobile-chat-status').textContent = OaclisSettings.text('Salvataggio non riuscito. Riprova.'); }
      finally { button.disabled = false; }
    };
    positionContext(panel, anchor);
    if (panel.contains(document.activeElement)) search.focus({preventScroll:true});
  } catch (_) { if (panel.isConnected) content.innerHTML = OaclisSettings.html('<p>Chat non disponibili. Chiudi e riprova.</p>'); }
}


async function openMobileAccess(anchor) {
  const previous=document.querySelector('#mobile-access-qr');previous?.tether?.remove();previous?.remove();
  const panel = document.createElement('div'); panel.id = 'mobile-access-qr'; panel.opener = anchor;
  panel.setAttribute('popover','manual'); panel.setAttribute('role','dialog'); panel.setAttribute('aria-label',OaclisSettings.text('QR accesso'));
  panel.innerHTML = OaclisSettings.html(('<button type="button" class="icon-button popover-close" aria-label="Chiudi">' + OaclisIcon('close') + '</button><h2>Apri Oaclis</h2><div class="mobile-access-content" aria-live="polite">Preparazione QR…</div>'));
  document.body.append(panel); panel.showPopover(); positionContext(panel,anchor); bindPanelDrag(panel,true);
  panel.querySelector('.popover-close').onclick = () => {panel.tether?.remove();panel.remove();};
  try {
    const result = await api('mobile/qr');
    if (panel.isConnected) { panel.querySelector('.mobile-access-content').innerHTML = OaclisSettings.html('<div class="mobile-qr" role="img" aria-label="QR accesso Oaclis">') + result.qr_svg + '</div>'; positionContext(panel,anchor); }
  } catch (_) { if (panel.isConnected) panel.querySelector('.mobile-access-content').textContent = OaclisSettings.text('QR non disponibile. Chiudi e riprova.'); }
}

function openNewChat(anchor){
  const device=sourceId||'master',parent=selected?.id||'new-chat';
  const existing=document.querySelector('.new-chat-editor');if(existing){existing.querySelector('[name="label"]').focus();return;}
  const panel=document.createElement('div');panel.className='chat-editor new-chat-editor';panel.id='new-chat-editor';panel.opener=anchor;panel.dataset.objectId=crypto.randomUUID();
  panel.setAttribute('popover','manual');panel.setAttribute('role','dialog');panel.setAttribute('aria-label',OaclisSettings.text('Nuova chat'));
  panel.innerHTML=OaclisSettings.html('<button type="button" class="icon-button popover-close" aria-label="Chiudi">'+OaclisIcon('close')+'</button><h2>Nuova chat</h2><form><label class="field">Nome<input name="label" maxlength="160" value="Nuova chat" required></label>')+OaclisEngines.fields()+OaclisSettings.html('')+appearanceFields({icon:'chat'})+consoleAccessFields()+OaclisSettings.html('<details><summary>Avanzato</summary><label class="field">Cartella di lavoro<input name="cwd" maxlength="2048" placeholder="Predefinita"></label></details><button class="primary">Crea chat</button></form>');
  document.body.append(panel);panel.showPopover();positionContext(panel,anchor);bindAppearanceFields(panel);
  panel.querySelector('[name="console_access"]').value=data.chat_settings?.[parent]?.console_access||'default';
  OaclisEngines.bind(panel.querySelector('form'),async()=>(await api('terminal',{device_id:device,chat_id:parent,action:'engines'})).engines,()=>api('terminal',{device_id:device,chat_id:parent,action:'models'}));
  panel.querySelector('.popover-close').onclick=()=>closeChatEditor(panel);
  panel.querySelector('form').onsubmit=guard(async event=>{
    event.preventDefault();const form=event.target,button=form.querySelector('.primary');if(button.disabled)return;button.disabled=true;
    let creationNotice;
    try{
      const value=Object.fromEntries(new FormData(form));
      const payload={device_id:device,chat_id:parent,text:value.label.trim(),engine:value.engine,model:value.model.trim(),icon:value.icon,color:value.color,cwd:value.cwd.trim(),access:value.console_access};
      panel.hidePopover();creationNotice=notice('Creazione chat in corso…',true);
      let result=await api('chat/create',payload);
      if(result.directory_exists){
        if(!window.confirm(OaclisSettings.text('La cartella esiste già:')+'\n'+result.directory_exists+'\n\n'+OaclisSettings.text('Creare la chat usando questa cartella?')))return;
        result=await api('chat/create',{...payload,use_existing_directory:true});
      }
      const entry=result.new_chat;data.appearance??={};data.appearance['chat:'+entry.id]={label:entry.name,icon:value.icon,color:value.color};
      data.chat_settings??={};data.chat_settings[entry.id]={console_access:entry.console_access||'default'};
      if(device==='master'&&!data.chats.some(chat=>chat.id===entry.id))data.chats.unshift(entry);if(sourceId===device){if(!visibleChats.some(chat=>chat.id===entry.id))visibleChats.unshift(entry);renderLibrary();}
      closeChatEditor(panel);openChatTerminal({entry},anchor,device);
    }finally{
      button.disabled=false;
      if(creationNotice!==undefined)clearNotice(creationNotice);
      if(panel.isConnected){panel.showPopover();positionContext(panel,anchor);}
    }
  });
  panel.querySelector('[name="label"]').value=OaclisSettings.text('Nuova chat');panel.querySelector('[name="label"]').select();
}

async function openEngineSettings(anchor){
  const existing=document.querySelector('.engine-editor');if(existing){existing.querySelector('select')?.focus();return;}
  const panel=document.createElement('div');panel.className='chat-editor engine-editor';panel.opener=anchor;panel.dataset.objectId=crypto.randomUUID();
  panel.setAttribute('popover','manual');panel.setAttribute('role','dialog');panel.setAttribute('aria-label',OaclisSettings.text('Motori AI'));
  panel.innerHTML=OaclisSettings.html('<button type="button" class="icon-button popover-close" aria-label="Chiudi">'+OaclisIcon('close')+'</button><h2>Motori AI</h2><form><label class="field">Motore predefinito<select name="default_engine"></select></label><div data-providers></div><button class="primary" disabled>Salva</button><small role="status"></small></form>');
  document.body.append(panel);panel.showPopover();positionContext(panel,anchor);panel.querySelector('.popover-close').onclick=()=>closeChatEditor(panel);
  const form=panel.querySelector('form'),status=form.querySelector('[role="status"]'),button=form.querySelector('.primary');
  try{
    const settings=await api('engines');if(!panel.isConnected)return;
    const defaults=form.elements.default_engine,providers=form.querySelector('[data-providers]');
    for(const provider of settings.providers){
      const option=document.createElement('option');option.value=provider.id;option.textContent=OaclisEngines.names[provider.id];defaults.append(option);
      const section=document.createElement('details');section.dataset.engine=provider.id;
      const summary=document.createElement('summary');summary.textContent=OaclisEngines.names[provider.id];section.append(summary);
      const enabled=document.createElement('label');enabled.className='engine-enabled';const check=document.createElement('input');check.type='checkbox';check.name='enabled';check.value=provider.id;check.checked=provider.enabled;enabled.append(check,document.createTextNode(OaclisSettings.text('Abilitato')));section.append(enabled);
      const state=document.createElement('small');state.textContent=OaclisSettings.text(provider.id==='codex'?(provider.credentials?'Autenticazione Codex presente':'Accedi da Codex per usare questo motore.'):provider.id==='llamacpp'?(provider.credentials?'Già configurata · lascia vuoto per conservarla':'Configura questo motore nelle impostazioni.'):'Chat per questo motore non ancora disponibili');section.append(state);
      if(provider.id!=='codex'){
        const label=document.createElement('label');label.className='field';label.textContent=OaclisSettings.text('Chiave API');const key=document.createElement('input');key.name='key_'+provider.id;key.type='password';key.autocomplete='new-password';key.maxLength=4096;key.placeholder=OaclisSettings.text(provider.credentials?'Già configurata · lascia vuoto per conservarla':'Inserisci chiave');label.append(key);section.append(label);
      }
      const label=document.createElement('label');label.className='field';label.textContent=OaclisSettings.text('Modello');const model=document.createElement('input');model.name='model_'+provider.id;model.maxLength=160;model.value=provider.model;model.placeholder=OaclisSettings.text('Predefinita');label.append(model);section.append(label);
      if(provider.id==='llamacpp'){
        const list=document.createElement('datalist');list.id='engine-llama-models';model.setAttribute('list',list.id);section.append(list);
        section.addEventListener('toggle',async()=>{
          if(!section.open||list.dataset.loaded)return;list.dataset.loaded='true';
          try{const reply=await api('llama/models');for(const item of reply.models){const option=document.createElement('option');option.value=item.id;list.append(option);}}
          catch(_){list.dataset.loaded='';state.textContent=OaclisSettings.text('Salva la chiave per verificare il collegamento.');}
        });
      }
      section.addEventListener('toggle',()=>{if(section.open)for(const other of providers.children)if(other!==section)other.open=false;});providers.append(section);
    }
    defaults.value=settings.default_engine;button.disabled=false;
    form.onsubmit=async event=>{
      event.preventDefault();if(button.disabled)return;button.disabled=true;status.textContent='';
      const values=new FormData(form),models={},keys={};
      for(const provider of settings.providers){models[provider.id]=String(values.get('model_'+provider.id)||'').trim();if(provider.id!=='codex')keys[provider.id]=String(values.get('key_'+provider.id)||'').trim();}
      try{data.engines=await api('engines/save',{default_engine:values.get('default_engine'),enabled:values.getAll('enabled'),models,keys});closeChatEditor(panel);}
      catch(error){status.textContent=error.message;button.disabled=false;}
      finally{for(const input of form.querySelectorAll('input[type="password"]'))input.value='';}
    };
    positionContext(panel,anchor);
  }catch(error){status.textContent=error.message;}
}
