(() => {
  const nodes = [], text = [], md = [];
  const newline = () => { text.push("\n"); md.push("\n"); };
  const clean = s => s.replace(/\s+/g, " ").trim();
  function visit(e) {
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
    let label = "";
    for (const child of e.childNodes) {
      if (child.nodeType === 1) label += " " + visit(child);
      else if (child.nodeType === 3 && visible) {
        const value = child.data.replace(/\s+/g, " ");
        label += value;
        text.push(value);
        md.push(value.replace(/([\\*_\[\]<>])/g, "\\$1"));
      }
    }
    if (link) md.push("](" + e.href.replace(/\)/g,"%29") + ")");
    if (block) newline();
    const role = e.getAttribute("role") || (heading ? "heading" : {
      a: e.hasAttribute("href") ? "link" : "", button:"button", textarea:"textbox",
      select:"combobox", input:({checkbox:"checkbox",radio:"radio",submit:"button",button:"button"})[e.type] || "textbox"
    }[tag]);
    if (visible && role && e.getAttribute("aria-hidden") !== "true") {
      const {x,y,width,height}=e.getBoundingClientRect();
      const actionable = /^(button|link|textbox|checkbox|radio|combobox|switch|menuitem)$/.test(role)
        && !e.disabled && !e.closest('[inert],[aria-disabled=true]');
      if (width && height) nodes.push({role, name:clean(e.getAttribute("aria-label") || e.placeholder || label),
          rect:{x,y,width,height}, actionable});
    }
    return label;
  }
  if (document.body) visit(document.body);
  const lines = parts => parts.join("").split("\n").map(clean).filter(Boolean).join("\n");
  return {url:location.href,title:document.title,ready:document.readyState,
          text:lines(text),markdown:lines(md),nodes};
})()
