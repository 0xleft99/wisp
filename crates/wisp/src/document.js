(({wantText=true,wantMarkdown=true,wantNodes=true,key=null,actionsOnly=false}={}) => {
  const targets = key ? new Map() : null;
  const nodes = [], text = [], md = [];
  let semanticIndex = 0;
  // Keep full-document parent indices for actions(). Only skip branches with
  // no semantic candidates, and never prune descendants that supply a name.
  const relevant = actionsOnly ? new Set() : null;
  if (relevant) {
    const candidates = "main,nav,article,form,ul,ol,li,a[href],button,textarea,select,input,h1,h2,h3,h4,h5,h6,[role]";
    for (const el of document.querySelectorAll(candidates)) {
      for (let p=el; p && !relevant.has(p); p=p.parentElement) relevant.add(p);
    }
  }
  const newline = () => { if(wantText)text.push("\n"); if(wantMarkdown)md.push("\n"); };
  const clean = s => s.replace(/\s+/g, " ").trim();
  function visit(e, parent = null, excluded = false, needLabel = false) {
    if (relevant && !needLabel && !relevant.has(e)) return "";
    if (/^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE)$/.test(e.tagName) || e.hidden) return "";
    const style = getComputedStyle(e);
    if (style.display === "none" || Number(style.opacity) === 0) return "";
    const visible = style.visibility === "visible";
    const tag = e.localName;
    const block = !style.display.startsWith("inline") || tag === "br";
    if (block) newline();
    const heading = /^h[1-6]$/.test(tag);
    if (wantMarkdown && visible && heading) md.push("#".repeat(Number(tag[1])) + " ");
    if (wantMarkdown && visible && tag === "li") md.push("- ");
    const link = wantMarkdown && visible && tag === "a" && /^https?:$/.test(e.protocol);
    if (link) md.push("[");
    const role = !wantNodes ? null : e.getAttribute("role") || (heading ? "heading" : {
      main:"main", nav:"navigation", article:"article", form:"form", ul:"list", ol:"list", li:"listitem",
      a: e.hasAttribute("href") ? "link" : "", button:"button", textarea:"textbox",
      select:"combobox", input:({checkbox:"checkbox",radio:"radio",submit:"button",button:"button"})[e.type] || "textbox"
    }[tag]);
    if(wantNodes) excluded ||= e.getAttribute("aria-hidden") === "true" || e.inert;
    let node;
    if (visible && role && role !== "none" && role !== "presentation" && !excluded) {
      const {x,y,width,height}=e.getBoundingClientRect();
      const actionable = /^(button|link|textbox|checkbox|radio|combobox|switch|menuitem)$/.test(role)
        && !e.matches(":disabled") && !e.closest('[inert],[aria-disabled=true]');
      if (width && height) {
        if (!actionsOnly || actionable) {
          node = {parent,role,name:"",rect:{x,y,width,height},actionable};
          nodes.push(node);
          needLabel ||= !/^(main|navigation|article|form|list)$/.test(role);
        }
        parent = semanticIndex++;
        if (key && actionable) targets.set(parent, e);
      }
    }
    let label = "";
    for (const child of e.childNodes) {
      if (child.nodeType === 1) { const part=visit(child,parent,excluded,needLabel); if(needLabel)label+=" "+part; }
      else if (child.nodeType === 3 && visible && (needLabel || wantText || wantMarkdown)) {
        const value = child.data.replace(/\s+/g, " ");
        if(needLabel)label += value;
        if(wantText)text.push(value);
        if(wantMarkdown)md.push(value.replace(/([\\*_\[\]<>])/g, "\\$1"));
      }
    }
    if (link) md.push("](" + e.href.replace(/\)/g,"%29") + ")");
    if (block) newline();
    if (node) {
      const fallback = /^(main|navigation|article|form|list)$/.test(role) ? "" : label;
      node.name = clean(e.getAttribute("aria-label") || e.placeholder || fallback);
    }
    return label;
  }
  if (document.body) visit(document.body);
  if (key) {
    const original = document;
    const bindings = new Map();
    for (const [i, e] of targets) {
      const signature = () => JSON.stringify([e.getAttribute("role"), e.getAttribute("aria-label"),
        e.getAttribute("href"), e.placeholder, e.innerText, e.id, e.getAttribute("name")]);
      const saved = signature();
      bindings.set(i, () => e.ownerDocument === original && e.isConnected && saved === signature() ? e : null);
    }
    window.__wispSnapshot = {get: (id,i) => id === key && document === original ? bindings.get(i)?.() : null};
  }
  const lines = parts => parts.join("").split("\n").map(clean).filter(Boolean).join("\n");
  return {url:location.href,title:document.title,ready:document.readyState,
          text:lines(text),markdown:lines(md),nodes};
})()
