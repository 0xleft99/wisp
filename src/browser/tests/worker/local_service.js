self.addEventListener("install",event=>{
  event.waitUntil(caches.open("test").then(c=>c.put("/installed",new Response("installed"))));
});
self.addEventListener("activate",event=>{
  event.waitUntil(self.clients.claim());
});
self.addEventListener("fetch",event=>{
  if (event.request.url.endsWith("/intercepted")) {
    event.respondWith(Promise.resolve(new Response("activated response",{status:202})));
  }
});
