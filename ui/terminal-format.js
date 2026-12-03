// terminal-format.js v1.47.476
"use strict";
const OaclisTerminal = (() => {
  const chatOrder=new Intl.Collator('it',{numeric:true,sensitivity:'base'});
  function sortChats(chats,label=chat=>chat.name){return [...chats].sort((a,b)=>chatOrder.compare(label(a),label(b))||a.id.localeCompare(b.id));}
  const palette=['#000000','#cd3131','#0dbc79','#e5e510','#2472c8','#bc3fbc','#11a8cd','#e5e5e5','#666666','#f14c4c','#23d18b','#f5f543','#3b8eea','#d670d6','#29b8db','#ffffff'];
  function color(index) {
    if(index<16)return palette[index];
    if(index<232){const n=index-16,v=[0,95,135,175,215,255];return `rgb(${v[Math.floor(n/36)]},${v[Math.floor(n/6)%6]},${v[n%6]})`;}
    const gray=8+(index-232)*10;return `rgb(${gray},${gray},${gray})`;
  }
  function parse(ansi) {
    const runs=[];let state={},href=null,position=0,cursor=0;
    const pattern=/\x1b\[([0-9;:]*)m|\x1b\]8;[^;\x07\x1b]*;([^\x07\x1b]*)(?:\x07|\x1b\\)|\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)/g;
    const push = text => {if(text){runs.push({text,start:position,end:position+text.length,style:{...state},href});position+=text.length;}};
    for(const match of ansi.matchAll(pattern)){
      push(ansi.slice(cursor,match.index));cursor=match.index+match[0].length;
      if(match[2]!==undefined){href=/^https?:\/\//i.test(match[2])?match[2]:null;continue;}
      if(match[1]===undefined)continue;
      const values=(match[1]||'0').replaceAll(':',';').split(';').map(Number);
      for(let i=0;i<values.length;i++){
        const n=values[i];
        if(n===0)state={};
        else if(n===1)state.fontWeight='700';
        else if(n===2)state.opacity='0.7';
        else if(n===3)state.fontStyle='italic';
        else if(n===4)state.textDecorationLine='underline';
        else if(n===7)state.inverse=true;
        else if(n===9)state.textDecorationLine='line-through';
        else if(n===22){delete state.fontWeight;delete state.opacity;}
        else if(n===23)delete state.fontStyle;
        else if(n===24||n===29)delete state.textDecorationLine;
        else if(n===27)delete state.inverse;
        else if(n===39)delete state.color;
        else if(n===49)delete state.backgroundColor;
        else if(n>=30&&n<=37)state.color=color(n-30);
        else if(n>=40&&n<=47)state.backgroundColor=color(n-40);
        else if(n>=90&&n<=97)state.color=color(n-90+8);
        else if(n>=100&&n<=107)state.backgroundColor=color(n-100+8);
        else if(n===38||n===48){
          const key=n===38?'color':'backgroundColor',mode=values[++i];
          if(mode===5){const v=values[++i];if(Number.isInteger(v)&&v>=0&&v<=255)state[key]=color(v);}
          else if(mode===2){
            if(match[1].includes(':')&&values[i+1]===0&&values.length-i>=5)i++;
            const rgb=values.slice(i+1,i+4);i+=3;
            if(rgb.length===3&&rgb.every(v=>Number.isInteger(v)&&v>=0&&v<=255))state[key]=`rgb(${rgb.join(',')})`;
          }
        }
      }
    }
    push(ansi.slice(cursor));return runs;
  }
  function render(element,text,ansi) {
    text=String(text??'').replace(/\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)/g,'');ansi=typeof ansi==='string'?ansi:'';
    if(element.terminalText===text&&element.terminalAnsi===ansi&&element.textContent===text)return;
    const runs=ansi?parse(ansi):[{text,start:0,end:text.length,style:{}}],plain=runs.map(run=>run.text).join('');
    const ranges=[];let cursor=0,valid=true;
    for(const [index,line] of text.split('\n').entries()){
      const at=plain.indexOf(line,cursor);
      if(at<0){valid=false;break;}
      if(index)ranges.push({start:-1,end:-1,newline:true});
      ranges.push({start:at,end:at+line.length});cursor=at+line.length+1;
    }
    const chunks=[];
    if(valid){
      let index=0;
      for(const range of ranges){
        if(range.newline){chunks.push({text:'\n',style:{}});continue;}
        while(index<runs.length&&runs[index].end<=range.start)index++;
        for(let j=index;j<runs.length&&runs[j].start<range.end;j++){
          const run=runs[j];chunks.push({text:run.text.slice(Math.max(0,range.start-run.start),range.end-run.start),style:run.style,href:run.href});
        }
      }
    }else chunks.push({text,style:{}});
    for(const [index,chunk] of chunks.entries()){
      let span=element.childNodes[index];
      if(span?.nodeType!==1||span.tagName!=='SPAN'){const replacement=document.createElement('span');if(span)span.replaceWith(replacement);else element.append(replacement);span=replacement;}
      const style={...chunk.style};
      if(style.inverse){delete style.inverse;const fg=style.color||'var(--text, var(--ink))';style.color=style.backgroundColor||'var(--bg)';style.backgroundColor=fg;}
      const signature=JSON.stringify(style);
      if(span.dataset.sgr!==signature){span.removeAttribute('style');Object.assign(span.style,style);span.dataset.sgr=signature;}
      if(span.textContent!==chunk.text||span.dataset.href!==(chunk.href||'')){
        if(!chunk.href&&!/https?:\/\//i.test(chunk.text)&&span.firstChild?.nodeType===3&&chunk.text.startsWith(span.textContent)){span.firstChild.appendData(chunk.text.slice(span.textContent.length));continue;}
        span.replaceChildren();span.dataset.href=chunk.href||'';
        const links=chunk.href?[{index:0,0:chunk.text,href:chunk.href}]:[...chunk.text.matchAll(/https?:\/\/[^\s<>"\x00-\x20]+/gi)];let cursor=0;
        for(const match of links){
          const label=match.href?match[0]:match[0].replace(/[.,;:!?)\]]+$/,'');
          span.append(document.createTextNode(chunk.text.slice(cursor,match.index)));
          const link=document.createElement('a');link.href=match.href||label;link.target='_blank';link.rel='noopener noreferrer';link.textContent=label;span.append(link);cursor=match.index+label.length;
        }
        span.append(document.createTextNode(chunk.text.slice(cursor)));
      }
    }
    while(element.childNodes.length>chunks.length)element.lastChild.remove();
    element.terminalText=text;element.terminalAnsi=ansi;
  }
  function renderConsole(element,screen,ansi){
    if(element.consoleSource===screen&&element.consoleSourceAnsi===ansi&&element.textContent===element.terminalText)return false;
    render(element,consoleScreen(screen),ansi);element.consoleSource=screen;element.consoleSourceAnsi=ansi;return true;
  }
function consoleScreen(value){
 const lines=String(value??'').split('\n');
 const prompt=lines.findLastIndex(line=>/^\s*[›>]\s*Ask Codex to do anything[.!?]?\s*$/i.test(line));
 if(prompt>=0){
  let end=prompt+1;
  while(end<lines.length&&!lines[end].trim())end++;
  while(end<lines.length&&lines[end].trim())end++;
  lines.splice(prompt,end-prompt);
 }
 for(let i=0;i<Math.min(12,lines.length);i++){
  if(!/^\s*[╭┌].*[╮┐]\s*$/.test(lines[i])||!/^\s*[│┃]\s*>_ OpenAI Codex\b/.test(lines[i+1]||''))continue;
  const end=lines.findIndex((line,index)=>index>i&&index<=i+12&&/^\s*[╰└].*[╯┘]\s*$/.test(line));
  if(end>i&&lines.slice(i,end).some(line=>/^\s*[│┃]\s*(?:model|directory):/i.test(line)))lines.splice(i,end-i+1);
  break;
 }
 while(lines.length&&!lines.at(-1).trim())lines.pop();
 while(lines.length&&!lines[0].trim())lines.shift();
 return lines.join('\n');
}
  async function imageData(file){
    if(!file.type.startsWith('image/')||file.size>25*1024*1024)throw Error(OaclisSettings.text('Scegli un’immagine fino a 25 MB.'));
    const bitmap=await createImageBitmap(file,{imageOrientation:'from-image'});
    let result;
    try{
     const ratio=Math.min(1,1600/Math.max(bitmap.width,bitmap.height)),canvas=document.createElement('canvas');
     canvas.width=Math.max(1,Math.round(bitmap.width*ratio));canvas.height=Math.max(1,Math.round(bitmap.height*ratio));
     const context=canvas.getContext('2d');context.fillStyle='#fff';context.fillRect(0,0,canvas.width,canvas.height);context.drawImage(bitmap,0,0,canvas.width,canvas.height);
     for(const quality of [.85,.7,.5]){result=canvas.toDataURL('image/jpeg',quality);if(result.length<=699075)break;}
    }finally{bitmap.close();}
    if(result.length>699075)throw Error();
    return result;
  }
  function attachImages(root,target,changed){
   const form=root.querySelector('form'),preview=form.querySelector('.console-attachment'),send=form.querySelector('.console-send');
   const thumbnail=preview.querySelector('img'),fileIcon=document.createElement('span');
   fileIcon.innerHTML=OaclisIcon('folder');preview.prepend(fileIcon);
   function paint(){
    const attachment=target().image,photo=attachment?.startsWith('data:image/jpeg;base64,');
    preview.hidden=!attachment;fileIcon.hidden=!!photo;thumbnail.hidden=!photo;
    if(photo)thumbnail.src=attachment;else thumbnail.removeAttribute('src');
   }
   function set(image,chat=target()){chat.image=image;if(chat===target())paint();changed(chat);}
   async function receive(file,chat){
    chat.preparingImage=true;if(chat===target())send.disabled=true;
    try{
     let attachment;
     if(file.type.startsWith('image/'))attachment=await imageData(file);
     else {
      if(file.size>512*1024)throw Error('File troppo grande. Limite: 512 KB.');
      const extension=file.name.match(/\.([a-z0-9]{1,12})$/i)?.[1]||'bin';
      const data=await new Promise((resolve,reject)=>{
       const reader=new FileReader();reader.onload=()=>resolve(reader.result.split(',')[1]);reader.onerror=reject;reader.readAsDataURL(file);
      });
      attachment='data:application/octet-stream;ext='+extension+';base64,'+data;
      if(attachment.length>699075)throw Error('File troppo grande. Limite: 512 KB.');
     }
     if(!chat.closed)set(attachment,chat);
    }catch(error){if(!chat.closed)window.alert(error.message||'Allegato non valido.');}
    finally{chat.preparingImage=false;if(!chat.closed&&chat===target())send.disabled=false;}
   }
   function pick(camera){
    const chat=target();
    if(navigator.userActivation&&!navigator.userActivation.isActive){menu.show(camera?0:1);return;}
    const input=document.createElement('input');input.type='file';if(camera){input.accept='image/*';input.setAttribute('capture','environment');}
    input.onchange=()=>{if(input.files.length)receive(input.files[0],chat);};input.click();
   }
   preview.querySelector('button').onclick=()=>set(null);
   const menu=attachSendMenu(form,send,{pickImage:pick,submit:()=>root.command('send'),closed:()=>!root.isConnected});
   const accept=event=>{
    const data=event.clipboardData||event.dataTransfer;
    const files=[...(data?.files||[])];
    if(!files.length)for(const item of data?.items||[]){if(item.kind==='file'){const file=item.getAsFile();if(file)files.push(file);}}
    const image=files.find(file=>file.type.startsWith('image/'));if(!image)return;
    event.preventDefault();event.stopPropagation();receive(image,target(event.target));
   };
   const drag=event=>{if([...event.dataTransfer?.types||[]].includes('Files')){event.preventDefault();event.stopPropagation();event.dataTransfer.dropEffect='copy';}};
   const drop=event=>{drag(event);accept(event);};
   root.addEventListener('paste',accept);root.addEventListener('dragover',drag);root.addEventListener('drop',drop);
   return {paint,set,remove:()=>set(null),pick,destroy(){root.removeEventListener('paste',accept);root.removeEventListener('dragover',drag);root.removeEventListener('drop',drop);menu();}};
  }
  function attachSendMenu(form,sendButton,{pickImage,submit,closed}){
 const sendMenu=document.createElement('div');sendMenu.className='console-send-menu';sendMenu.setAttribute('popover','manual');sendMenu.setAttribute('role','menu');sendMenu.setAttribute('aria-label',OaclisSettings.text('Allega o invia'));
 for(const [label,icon,action]of [['Scatta foto','image',()=>pickImage(true)],['Archivio','folder',()=>pickImage(false)],['Invia','arrowUp',()=>submit()]]){
  const button=document.createElement('button');button.type='button';button.setAttribute('role','menuitem');button.innerHTML=OaclisIcon(icon);button.append(document.createTextNode(OaclisSettings.text(label)));button.onclick=()=>{sendMenu.hidePopover();action();};sendMenu.append(button);
 }
 form.append(sendMenu);
 const dismissSendMenu=event=>{
  if(!sendMenu.matches(':popover-open'))return;
  if(event.type==='keydown'?event.key==='Escape':!sendMenu.contains(event.target)&&!sendButton.contains(event.target)){
   sendMenu.hidePopover();if(event.type==='keydown'){event.preventDefault();sendButton.focus({preventScroll:true});}
  }
 };
 document.addEventListener('pointerdown',dismissSendMenu);document.addEventListener('keydown',dismissSendMenu);
 function showSendMenu(choice=0){
  if(sendButton.disabled||closed())return;
  sendMenu.showPopover();sendButton.setAttribute('aria-expanded','true');
  const rect=sendButton.getBoundingClientRect();sendMenu.style.left=Math.max(8,Math.min(innerWidth-sendMenu.offsetWidth-8,rect.right-sendMenu.offsetWidth))+'px';sendMenu.style.top=Math.max(8,rect.top-sendMenu.offsetHeight-8)+'px';
  sendMenu.querySelectorAll('button')[choice].focus({preventScroll:true});
 }
 sendMenu.addEventListener('toggle',event=>sendButton.setAttribute('aria-expanded',String(event.newState==='open')));
 let holdTimer=null,longPressed=false,holdStart;
 const cancelHold=()=>{clearTimeout(holdTimer);holdTimer=null;};
 sendButton.onpointerdown=event=>{if(event.button!==0||sendButton.disabled)return;cancelHold();longPressed=false;holdStart={x:event.clientX,y:event.clientY};holdTimer=setTimeout(()=>{holdTimer=null;longPressed=true;showSendMenu();},500);};
 sendButton.onpointermove=event=>{if(holdStart&&Math.hypot(event.clientX-holdStart.x,event.clientY-holdStart.y)>10)cancelHold();};
 sendButton.onpointerup=sendButton.onpointercancel=sendButton.onpointerleave=cancelHold;
 sendButton.onclick=event=>{if(longPressed){event.preventDefault();event.stopPropagation();longPressed=false;}};
 sendButton.oncontextmenu=event=>{event.preventDefault();cancelHold();longPressed=true;showSendMenu();};
 sendButton.onkeydown=event=>{if(event.key==='ArrowDown'||event.key==='ContextMenu'||event.shiftKey&&event.key==='F10'){event.preventDefault();showSendMenu();}};
 return Object.assign(()=>{document.removeEventListener('pointerdown',dismissSendMenu);document.removeEventListener('keydown',dismissSendMenu);cancelHold();sendMenu.remove();},{show:showSendMenu});
  }
  function chatIcon(chat){
 const icon=document.createElement('span');icon.className='authorized-icon';icon.setAttribute('aria-hidden','true');
 if(typeof chat.icon==='string'&&/^data:image\/png;base64,iVBORw0KGgo[A-Za-z0-9+/=]*$/.test(chat.icon)&&chat.icon.length<=48000){const image=document.createElement('img');image.src=chat.icon;image.alt='';icon.append(image);}
 else if(Object.hasOwn(OaclisIcons,chat.icon))icon.innerHTML=OaclisIcon(chat.icon);
 else icon.textContent=[...chat.name.trim()][0]?.toLocaleUpperCase()||'?';
 if(/^#[a-f0-9]{6}$/i.test(chat.color||''))icon.style.color=chat.color;
 return icon;
}
  function createConsole(){
   const view=document.createElement('section');view.className='oaclis-console';
   view.innerHTML=OaclisSettings.html('<div class="console-panes"></div><form class="terminal-input"><div class="console-draft"><div class="console-attachment" hidden><img alt=""><button type="button" data-console-action="remove-image" aria-label="Rimuovi immagine">'+OaclisIcon('close')+'</button></div><textarea name="text" maxlength="8000" aria-label="Messaggio" rows="2" placeholder="Scrivi un messaggio" disabled></textarea></div><button type="submit" class="console-send icon-button" data-console-action="send" aria-label="Invia messaggio" aria-haspopup="menu" aria-expanded="false" disabled>'+OaclisIcon('arrowUp')+'</button></form><div class="terminal-keys"></div>');
   const keys=view.querySelector('.terminal-keys');
   for(const [key,label]of [['Escape','Esc'],['1','1'],['2','2'],['3','3'],['C-c','Ctrl+C'],['S-Left','⇧←'],['C-t','Ctrl+T'],['/model','Mod'],['clearText','Canc']]){
    const button=document.createElement('button');button.type='button';button.className='icon-button';button.textContent=label;button.dataset.key=key;button.title=key==='/model'?'/model':key==='S-Left'?'Shift+←':key==='C-t'?'Ctrl+T · Transcript':label;button.setAttribute('aria-label',button.title);keys.append(button);
   }
   const alert=document.createElement('button');alert.type='button';alert.className='icon-button console-alert';alert.innerHTML=OaclisIcon('bell');
   alert.title=OaclisSettings.text('Avvisami a fine lavoro');alert.setAttribute('aria-label',alert.title);alert.setAttribute('aria-pressed','false');
   alert.onclick=async()=>{alert.disabled=true;try{await view.command('alert');}catch(error){window.alert(error.message);}finally{alert.disabled=false;}};
   keys.append(alert);view.alertButton=alert;
   const voice=document.createElement('span');voice.className='voice-controls';keys.append(voice);
   view.command=(action,value,chat=view.activeConsole)=>{
    switch(action){
     case 'send':return chat.send('input',{text:view.querySelector('textarea').value,key:'Enter'});
     case 'alert':return chat.send('alert',{});
     case 'stopConsole':return chat.send('stop',{});
     case 'key':return value==='/model'?chat.send('command',{text:'/model',key:'Enter'}):chat.send(value==='C-c'?'stop':'input',{key:value});
     case 'clearText':
     case 'clearDraft':{const field=view.querySelector('textarea');field.value='';field.dispatchEvent(new Event('input',{bubbles:true}));if(action==='clearDraft')view.files.remove();return;}
     case 'takePhoto':return view.files.pick(true);
     case 'pickImage':return view.files.pick(false);
     case 'removeImage':return view.files.remove();
     default:throw Error('Unknown console action: '+action);
    }
   };
   keys.addEventListener('click',event=>{
    const button=event.target.closest('button[data-key]');
    if(!button)return;
    if(button.dataset.key==='clearText')view.command('clearText');
    else view.command('key',button.dataset.key);
    if(document.activeElement!==button)return;
    const input=view.querySelector('textarea');
    if(button.dataset.key==='C-c'||input.disabled||window.getSelection()?.isCollapsed===false)button.blur();
    else input.focus({preventScroll:true});
   });
   view.querySelector('form').onsubmit=event=>{event.preventDefault();view.command('send');};
   view.querySelector('textarea').onkeydown=event=>{if(event.key==='Enter'&&!event.shiftKey&&!event.isComposing){event.preventDefault();view.querySelector('form').requestSubmit();}};
   return view;
  }
  function projectFiles(transport,{mode='dialog',container=document.body,onClose}={}){
   const existing=container.querySelector('.console-project');if(existing){existing.querySelector('button').focus();return existing;}
   const panel=document.createElement(mode==='dialog'?'dialog':'section');panel.className='console-project'+(mode==='dialog'?' voice-dialog':' console-project-'+mode);panel.setAttribute('aria-label',OaclisSettings.text('File del progetto'));
   panel.innerHTML=OaclisSettings.html('<header><strong>File del progetto</strong><button type="button" class="icon-button" aria-label="Chiudi">'+OaclisIcon('close')+'</button></header><div class="console-project-content" aria-live="polite"></div>');
   panel.querySelector('header button').onclick=()=>{panel.remove();onClose?.();};panel.addEventListener('cancel',event=>event.preventDefault());container.append(panel);
   if(mode==='dialog')panel.showModal();
    const content=panel.querySelector('.console-project-content');
    async function load(path=''){
     content.textContent=OaclisSettings.text('Caricamento…');
     try{
      const {project:data}=await transport('project',{text:path});if(!panel.isConnected)return;
      content.replaceChildren();const root=document.createElement('small');root.className='console-project-path';root.textContent=data.root+(data.path?'/'+data.path:'');content.append(root);
      if(data.url){const link=document.createElement('a');const url=new URL(data.url);if(['http:','https:'].includes(url.protocol)){link.href=url.href;link.target='_blank';link.rel='noopener noreferrer';link.textContent=data.url;content.append(link);}}
      if(data.path){const up=document.createElement('button');up.type='button';up.className='console-project-entry';up.textContent='..';up.setAttribute('aria-label',OaclisSettings.text('Cartella superiore'));up.onclick=()=>load(data.path.split('/').slice(0,-1).join('/'));content.append(up);}
      for(const entry of data.entries){const row=document.createElement(entry.directory?'button':'span');row.className='console-project-entry';row.textContent=entry.name+(entry.directory?'/':'');if(entry.directory){row.type='button';row.onclick=()=>load((data.path?data.path+'/':'')+entry.name);}content.append(row);}
      if(!data.entries.length){const empty=document.createElement('p');empty.textContent=OaclisSettings.text('Cartella vuota');content.append(empty);}
      if(data.more){const more=document.createElement('small');more.textContent=OaclisSettings.text('Sono mostrati i primi 200 elementi');content.append(more);}
     }catch(error){if(panel.isConnected)content.textContent=OaclisSettings.text('Lettura del progetto non riuscita');}
    }
    load();return panel;
  }
  function createPane({id,name,icon,openProject,onSplit,windowAction,onClose},transport){
   const pane=document.createElement('article');pane.className='console-pane';pane.setAttribute('aria-label',name);
   pane.innerHTML=OaclisSettings.html('<h2 class="console-title"><span class="console-name"></span></h2><pre class="console-screen" tabindex="0" aria-label="Console">Connessione…</pre>');
   pane.querySelector('.console-name').textContent=name;if(icon)pane.querySelector('h2').prepend(icon);
   const jobs=document.createElement('span');pane.querySelector('h2').append(jobs);pane.jobsStatus=OaclisJobs.inline(jobs);
   const actions=document.createElement('span');actions.className='console-header-actions';pane.querySelector('h2').append(actions);
   const buttons=[
    ['console-project-button','folder','File del progetto',openProject||(()=>projectFiles(transport,{container:pane}))],
    ['console-split secondary','split','Affianca chat',onSplit],
    ['console-window '+(windowAction?.className||''),'externalLink',windowAction?.label,windowAction?.run],
    ['console-close popover-close','close','Chiudi chat',onClose],
   ];
   for(const [className,icon,label,run] of buttons){
    if(!run)continue;
    const button=document.createElement('button');button.type='button';button.className='icon-button '+className;button.innerHTML=OaclisIcon(icon);
    button.title=OaclisSettings.text(label);button.setAttribute('aria-label',button.title);
    button.onclick=run;actions.append(button);
   }
   const screen=pane.querySelector('pre');
   const chat=pane.console={id,send:transport,follow:true,revision:'',image:null,preparingImage:false,closed:false,pendingScreen:null,
    render(result,operation='read',saved=null){
     if(typeof result.screen_revision==='string')chat.revision=result.screen_revision;
     const selection=window.getSelection();
     if(operation==='input'&&selection?.isCollapsed===false&&selection.containsNode(screen,true))selection.removeAllRanges();
     if(operation==='read'&&selection?.isCollapsed===false&&selection.containsNode(screen,true)){
      if(result.unchanged!==true)chat.pendingScreen={screen:result.screen,screen_ansi:result.screen_ansi};
      return;
     }
     if(result.unchanged===true&&chat.pendingScreen)result=chat.pendingScreen;
     chat.pendingScreen=null;
     if(operation==='open'||operation==='input')chat.follow=saved?.follow??true;
     const top=saved?.top??screen.scrollTop,left=saved?.left??screen.scrollLeft;
     const changed=result.unchanged===true?false:renderConsole(screen,result.screen,result.screen_ansi);
     if(changed||saved||operation!=='read'){if(chat.follow)screen.scrollTop=screen.scrollHeight;else{screen.scrollTop=top;screen.scrollLeft=left;}}
    },
    reset(){chat.revision='';chat.pendingScreen=null;screen.replaceChildren();for(const key of ['consoleSource','consoleSourceAnsi','terminalText','terminalAnsi'])delete screen[key];}
   };
   screen.addEventListener('scroll',()=>{chat.follow=screen.scrollHeight-screen.clientHeight-screen.scrollTop<=24;},{passive:true});
   screen.onkeydown=event=>{
    const key=event.ctrlKey&&event.key.toLowerCase()==='c'&&!String(window.getSelection())?'C-c':({ArrowUp:'Up',ArrowDown:'Down',ArrowLeft:'Left',ArrowRight:'Right',Enter:'Enter',Tab:'Tab',Backspace:'BSpace'})[event.key];
    if(key){event.preventDefault();pane.closest('.oaclis-console').command('key',key,chat);}
   };
   return pane;
  }
  function remainingDraft(value,sent){return sent&&value.startsWith(sent)?value.slice(sent.length).trimStart():value;}
  async function gatherIce(peer, description){
   await peer.setLocalDescription(description);
   if(peer.iceGatheringState==='complete')return peer.localDescription.sdp;
   await new Promise(resolve=>{
    const timer=setTimeout(done,1500);
    function done(){clearTimeout(timer);peer.removeEventListener('icegatheringstatechange',changed);resolve();}
    function changed(){if(peer.iceGatheringState==='complete')done();}
    peer.addEventListener('icegatheringstatechange',changed);
   });
   return peer.localDescription.sdp;
  }
  return {gatherIce,remainingDraft,sortChats,render,renderConsole,parse,consoleScreen,imageData,attachImages,attachSendMenu,chatIcon,createConsole,createPane,projectFiles};
})();
