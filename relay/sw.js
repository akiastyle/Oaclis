// sw.js v1.0.25
const AUDIO_CACHE='oaclis-feedback-v2',AUDIO_URL=new URL('/feedback.mp3',self.location.origin).href;
self.addEventListener('install',event=>event.waitUntil(caches.open(AUDIO_CACHE).then(cache=>cache.add(new Request(AUDIO_URL,{cache:'reload'}))).then(()=>self.skipWaiting())));
self.addEventListener('activate',event=>event.waitUntil(caches.delete('oaclis-feedback-v1').then(()=>self.clients.claim())));
self.addEventListener('fetch',event=>event.respondWith(event.request.method==='GET'&&event.request.url===AUDIO_URL?caches.open(AUDIO_CACHE).then(cache=>cache.match(AUDIO_URL)).then(cached=>cached||fetch(event.request)):fetch(event.request)));

self.addEventListener('push',event=>{
 const data=event.data?.json();
 if(!data||!/^[-_a-z0-9]{1,160}$/i.test(data.chat)||typeof data.name!=='string')return;
 event.waitUntil(self.registration.showNotification(data.name,{body:'Lavoro concluso',tag:'oaclis-turn-'+data.chat,silent:true,icon:'/icon-192.png',data:{chat:data.chat}}));
});
self.addEventListener('notificationclick',event=>{
 const chat=event.notification.data?.chat;
 event.notification.close();
 if(typeof chat==='string'&&/^[-_a-z0-9]{1,160}$/i.test(chat))event.waitUntil(self.clients.openWindow('/?chat='+encodeURIComponent(chat)));
});
