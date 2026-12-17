(({wantText=true,wantMarkdown=true,wantNodes=true,key=null,actionsOnly=false}={}) => {
  const targets = key ? new Map() : null;
  const nodes = [], text = [], md = [];
  let semanticIndex = 0;
  // Keep full-document parent indices for actions(). Only skip branches with
  // no semantic candidates, and never prune descendants that supply a name.
  const relevant = actionsOnly ? new Set() : null;
  if (relevant) {
    // Later siblings cannot change an earlier action's parent index. Children
    // inside the last action are still visited when computing its label.
    const controls = "a[href],button,textarea,select,input,[role]";
    const matches = document.querySelectorAll(controls);
    const last = matches[matches.length - 1];
    if (last) {
      const candidates = "main,nav,article,form,ul,ol,li,h1,h2,h3,h4,h5,h6," + controls;
      for (const el of document.querySelectorAll(candidates)) {
        for (let p=el; p && !relevant.has(p); p=p.parentElement) relevant.add(p);
        if (el === last) break;
      }
    }
  }
  const roles = {
    __proto__: null, main:"main", nav:"navigation", article:"article", form:"form",
    ul:"list", ol:"list", li:"listitem", button:"button", textarea:"textbox", select:"combobox"
  };
  const inputRoles = {__proto__: null, checkbox:"checkbox", radio:"radio", submit:"button", button:"button"};
  function implicitRole(e, tag, heading) {
    if (heading) return "heading";
    if (tag === "a") return e.hasAttribute("href") ? "link" : "";
    if (tag === "input") return inputRoles[e.type] || "textbox";
    return roles[tag];
  }
  const newline = () => { if(wantText)text.push("\n"); if(wantMarkdown)md.push("\n"); };
  const clean = s => s.replace(/\s+/g, " ").trim();
  function visit(e, parent = null, excluded = false, needLabel = false) {
    if (relevant && !needLabel && !relevant.has(e)) return "";
    if (/^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE)$/.test(e.tagName) || e.hidden) return "";
    const style = getComputedStyle(e);
    const display = style.display;
    if (display === "none" || Number(style.opacity) === 0) return "";
    const tag = e.localName;
    const block = (wantText || wantMarkdown) && (!display.startsWith("inline") || tag === "br");
    if (block) newline();
    const heading = /^h[1-6]$/.test(tag);
    const role = wantNodes && (e.getAttribute("role") || implicitRole(e, tag, heading));
    // Visibility can be restored by a child. Query it only for the current
    // element's own output, never use it to discard a subtree.
    let visible;
    if (role || (wantMarkdown && (heading || tag === "li" || tag === "a"))) {
      visible = style.visibility === "visible";
    }
    if (wantMarkdown && visible && heading) md.push("#".repeat(Number(tag[1])) + " ");
    if (wantMarkdown && visible && tag === "li") md.push("- ");
    const link = wantMarkdown && visible && tag === "a" && /^https?:$/.test(e.protocol);
    if (link) md.push("[");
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
    for (let child=e.firstChild; child; child=child.nextSibling) {
      if (child.nodeType === 1) { const part=visit(child,parent,excluded,needLabel); if(needLabel)label+=" "+part; }
      else if (child.nodeType === 3 && (needLabel || wantText || wantMarkdown)) {
        visible ??= style.visibility === "visible";
        if (!visible) continue;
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
