async ([path, method, pairs, query, body, mime, ms]) => {
  const url = new URL(path, document.baseURI);
  if (query) url.search += (url.search ? "&" : "?") + query;
  const headers = new Headers();
  for (const [k, v] of pairs) headers.set(k, v);
  if (mime && !headers.has("Content-Type")) headers.set("Content-Type", mime);
  const controller = typeof AbortController === "function" ? new AbortController() : null;
  const timer = controller && setTimeout(() => controller.abort(), ms);
  try {
    const response = await fetch(url.href, {method, headers, body, signal: controller?.signal});
    return {url: response.url, status: response.status, body: await response.text()};
  } catch (e) {
    if (controller?.signal.aborted) return null;
    throw e;
  } finally {
    if (timer) clearTimeout(timer);
  }
}
