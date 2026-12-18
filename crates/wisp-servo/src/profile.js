(p, media) => {
  // Visible test overrides, never a replacement for native identity or a security boundary.
  if (location.protocol !== "http:" || !location.hostname.startsWith("127.") ||
      window.__wispFixture) return;
  const report = window.__wispFixture = { unsupported: [] };
  if (media) media(p, report);
  const define = (object, name, value) => {
    if (value == null) return;
    try { Object.defineProperty(object, name, {value, configurable: true}); }
    catch { report.unsupported.push(name); }
  };
  for (const name of ["platform", "vendor", "hardwareConcurrency", "deviceMemory",
                      "maxTouchPoints", "webdriver"]) define(navigator, name, p[name]);
  if (p.languages) define(navigator, "languages", Object.freeze(p.languages));
  if (p.connectionRtt != null || p.connectionDownlink != null) {
    if (!navigator.connection) define(navigator, "connection", {});
    define(navigator.connection, "rtt", p.connectionRtt);
    define(navigator.connection, "downlink", p.connectionDownlink);
  }
  // Only provide defaults for explicit Intl constructors. Leave explicit arguments alone.
  for (const name of ["DateTimeFormat", "NumberFormat", "Collator", "PluralRules",
                      "RelativeTimeFormat", "ListFormat", "DisplayNames", "Segmenter"]) {
    const native = Intl[name];
    const zone = name === "DateTimeFormat" && p.timezone;
    if (!native || (!p.locale && !zone)) continue;
    const defaults = args => {
      if (p.locale && args[0] === undefined) args[0] = p.locale;
      if (zone && args[1]?.timeZone === undefined) args[1] = {...args[1], timeZone: zone};
      return args;
    };
    define(Intl, name, new Proxy(native, {
      construct: (target, args, ctor) => Reflect.construct(target, defaults(args), ctor),
      apply: (target, self, args) => Reflect.apply(target, self, defaults(args))
    }));
  }
}
