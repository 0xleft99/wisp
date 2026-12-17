(() => {
  // Diagnostic sampling only. Never send resource names, headers or script arguments.
  const n = performance.getEntriesByType("navigation")[0];
  const resources = performance.getEntriesByType("resource");
  const result = {resource_count: resources.length};
  if (resources.length && resources.every(r=>Number.isFinite(r.transferSize)))
    result.resource_transfer_bytes = resources.reduce((sum,r)=>sum+r.transferSize,0);
  if (!n) return result;
  const interval = (name,start,end) => {
    if (Number.isFinite(start) && Number.isFinite(end) && end>=start && end>0)
      result[name]=Math.round((end-start)*1000);
  };
  interval("dns_us", n.domainLookupStart, n.domainLookupEnd);
  interval("connection_us", n.connectStart, n.connectEnd);
  if(n.secureConnectionStart>0) interval("tls_us", n.secureConnectionStart, n.connectEnd);
  interval("ttfb_us", n.requestStart, n.responseStart);
  interval("download_us", n.responseStart, n.responseEnd);
  interval("dom_interactive_us", n.startTime, n.domInteractive);
  interval("dom_ready_us", n.startTime, n.domContentLoadedEventEnd);
  interval("load_complete_us", n.startTime, n.loadEventEnd);
  return result;
})()
