(() => {
  const nodes = [], text = [], md = [];
  const newline = () => { text.push("\n"); md.push("\n"); };
  const clean = s => s.replace(/\s+/g, " ").trim();
  function visit(e, parent = null, excluded = false) {
    if (/^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE)$/.test(e.tagName) || e.hidden) return "";
    const style = getComputedStyle(e);
    if (style.display === "none" || Number(style.opacity) === 0) return "";
    const visible = style.visibility === "visible";
    const tag = e.localName;
    const block = !style.display.startsWith("inline") || tag === "br";
    if (block) newline();
    const heading = /^h[1-6]$/.test(tag);
    if (visible && heading) md.push("#".repeat(Number(tag[1])) + " ");
    if (visible && tag === "li") md.push("- ");
    const link = visible && tag === "a" && /^https?:$/.test(e.protocol);
    if (link) md.push("[");
    const role = e.getAttribute("role") || (heading ? "heading" : {
      main:"main", nav:"navigation", article:"article", form:"form", ul:"list", ol:"list", li:"listitem",
      a: e.hasAttribute("href") ? "link" : "", button:"button", textarea:"textbox",
      select:"combobox", input:({checkbox:"checkbox",radio:"radio",submit:"button",button:"button"})[e.type] || "textbox"
    }[tag]);
    excluded ||= e.getAttribute("aria-hidden") === "true" || e.inert;
    let node;
    if (visible && role && role !== "none" && role !== "presentation" && !excluded) {
      const {x,y,width,height}=e.getBoundingClientRect();
      const actionable = /^(button|link|textbox|checkbox|radio|combobox|switch|menuitem)$/.test(role)
        && !e.matches(":disabled") && !e.closest('[inert],[aria-disabled=true]');
      if (width && height) {
        node = {parent,role,name:"",rect:{x,y,width,height},actionable};
        parent = nodes.push(node)-1;
      }
    }
    let label = "";
    for (const child of e.childNodes) {
      if (child.nodeType === 1) label += " " + visit(child, parent, excluded);
      else if (child.nodeType === 3 && visible) {
        const value = child.data.replace(/\s+/g, " ");
        label += value;
        text.push(value);
        md.push(value.replace(/([\\*_\[\]<>])/g, "\\$1"));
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
  const lines = parts => parts.join("").split("\n").map(clean).filter(Boolean).join("\n");
  return {url:location.href,title:document.title,ready:document.readyState,
          text:lines(text),markdown:lines(md),nodes};
})()
