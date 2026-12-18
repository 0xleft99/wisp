([root,fields,one]) => {
  const rows = one ? [document.querySelector(root)].filter(Boolean) :
    Array.from(document.querySelectorAll(root));
  return rows.map(row => Object.fromEntries(fields.map(({name,selector,attr}) => {
    const el = selector === ":scope" ? row : row.querySelector(selector);
    if (!el) return [name,null];
    if (!attr) return [name,el.innerText ?? el.textContent];
    return [name,el.getAttribute(attr)];
  })));
}
