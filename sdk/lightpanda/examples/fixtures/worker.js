self.addEventListener("install",e=>{
  e.waitUntil(caches.open("local-v1").then(c=>c.put("/app/value",new Response("offline"))));
});
self.addEventListener("activate",e=>e.waitUntil(self.clients.claim()));
self.addEventListener("fetch",e=>{
  if(e.request.url.endsWith("/app/value"))e.respondWith(caches.match(e.request));
});
