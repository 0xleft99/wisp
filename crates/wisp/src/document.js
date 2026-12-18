(({wantText=true,wantMarkdown=true,wantNodes=true,key=null,actionsOnly=false}={}) => {
  const targets = key ? new Map() : null;
  const nodes = [], text = [], md = [];
  let semanticIndex = 0;
  const roles = {
    __proto__: null, main:"main", nav:"navigation", article:"article", form:"form",
    ul:"list", ol:"list", li:"listitem", button:"button", textarea:"textbox", select:"combobox"
  };
  const inputRoles = {__proto__: null, checkbox:"checkbox", radio:"radio", submit:"button", button:"button"};
  // Parent indices refer to the full document, including preceding headings
  // and list items. Walk only the prefix through the last possible action;
  // avoid creating wrappers for a large, non-interactive suffix.
  const relevant = actionsOnly ? new Set() : null;
  let lastControl, pastControls = false;
  if (relevant) {
    const controls = document.querySelectorAll("a[href],button,textarea,select,input,[role]");
    lastControl = controls[controls.length - 1];
    if (lastControl) {
      const walker = document.createTreeWalker(document, 1); // SHOW_ELEMENT
      for (let el = walker.nextNode(); el; el = walker.nextNode()) {
        const tag = el.localName;
        if (roles[tag] || tag === "input" || tag === "a" || /^h[1-6]$/.test(tag) || el.hasAttribute("role")) {
          for (let p=el; p && !relevant.has(p); p=p.parentElement) relevant.add(p);
        }
        if (el === lastControl) break;
      }
    }
  }
  function implicitRole(e, tag, heading) {
    if (heading) return "heading";
    if (tag === "a") return e.hasAttribute("href") ? "link" : "";
    if (tag === "input") return inputRoles[e.type] || "textbox";
    return roles[tag];
  }
  const newline = () => {
    if (wantText && text.length && text[text.length-1] !== "\n") text.push("\n");
    if (wantMarkdown && md.length && md[md.length-1] !== "\n") md.push("\n");
  };
  // Query the native disabled state only once per snapshot. :disabled also
  // covers fieldset inheritance; aria-disabled affects the entire subtree.
  let disabled, hasDisabledAncestor, checked = 0;
  function enabled(e) {
    // Sparse pages should not pay for two global scans for a single link.
    if (++checked <= 8) return !e.matches(":disabled") && !e.closest('[inert],[aria-disabled=true]');
    disabled ??= new Set(document.querySelectorAll(":disabled"));
    if (disabled.has(e)) return false;
    hasDisabledAncestor ??= !!document.querySelector('[inert],[aria-disabled=true]');
    return !hasDisabledAncestor || !e.closest('[inert],[aria-disabled=true]');
  }
  const collapse = s => /[^\S ]|  /.test(s) ? s.replace(/\s+/g, " ") : s;
  const clean = s => collapse(s).trim();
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
    const attrs = wantNodes && e.hasAttributes();
    const role = wantNodes && ((attrs && e.getAttribute("role")) || implicitRole(e, tag, heading));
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
    if (attrs) excluded ||= e.getAttribute("aria-hidden") === "true" || e.inert;
    let node, explicitName;
    if (visible && role && role !== "none" && role !== "presentation" && !excluded) {
      const {x,y,width,height}=e.getBoundingClientRect();
      const actionable = /^(button|link|textbox|checkbox|radio|combobox|switch|menuitem)$/.test(role)
        && enabled(e);
      if (width && height) {
        if (!actionsOnly || actionable) {
          // Private JS → typed Serde bridge only. Field order follows Node and
          // Rect. Public document JSON and the worker wire remain named objects.
          node = [parent,role,"",[x,y,width,height],actionable];
          nodes.push(node);
          explicitName = (attrs && e.getAttribute("aria-label")) || e.placeholder;
          needLabel ||= !explicitName && !/^(main|navigation|article|form|list)$/.test(role);
        }
        parent = semanticIndex++;
        if (key && actionable) targets.set(parent, e);
      }
    }
    let label = "";
    for (let child=e.firstChild; child; child=child.nextSibling) {
      if (child.nodeType === 1) {
        const part = visit(child,parent,excluded,needLabel);
        if (needLabel) label += " " + part;
        if (child === lastControl) pastControls = true;
        // An enclosing control may still need following text for its label.
        if (pastControls && !needLabel) break;
      }
      else if (child.nodeType === 3 && (needLabel || wantText || wantMarkdown)) {
        visible ??= style.visibility === "visible";
        if (!visible) continue;
        const value = collapse(child.data);
        if(needLabel)label += value;
        if(wantText)text.push(value);
        if(wantMarkdown)md.push(!/[\\*_\[\]<>]/.test(value) ? value : value.replace(/([\\*_\[\]<>])/g, "\\$1"));
      }
    }
    if (link) md.push("](" + e.href.replace(/\)/g,"%29") + ")");
    if (block) newline();
    if (node) {
      const fallback = /^(main|navigation|article|form|list)$/.test(role) ? "" : label;
      node[2] = clean(explicitName || fallback);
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
  // Compact one projection at a time instead of retaining a joined string
  // and three arrays for the whole document. Newlines delimit block runs.
  function lines(parts) {
    let output = 0, start = 0;
    for (let i = 0; i <= parts.length; i++) {
      if (i !== parts.length && parts[i] !== "\n") continue;
      if (i > start) {
        // Most blocks contain only a few pieces. Avoid a new array per line.
        let joined = parts[start];
        for (let j=start+1; j<i; j++) joined += parts[j];
        const line = clean(joined);
        if (line) parts[output++] = line;
      }
      start = i + 1;
    }
    parts.length = output;
    return parts.join("\n");
  }
  return {url:location.href,title:document.title,ready:document.readyState,
          text:lines(text),markdown:lines(md),nodes};
})()
