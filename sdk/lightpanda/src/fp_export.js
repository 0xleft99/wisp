(function () {
  function text(fn) {
    try {
      return Function.prototype.toString.call(fn);
    } catch (e) {
      return "";
    }
  }

  function protoOf(obj) {
    try {
      return Object.getPrototypeOf(obj);
    } catch (e) {
      return null;
    }
  }

  function namesOf(obj) {
    try {
      return Object.getOwnPropertyNames(obj);
    } catch (e) {
      return [];
    }
  }

  function clip(src) {
    return src.length > 160 ? src.slice(0, 160) : src;
  }

  function dumpCtor(ctor) {
    var proto = null;
    try {
      proto = ctor.prototype;
    } catch (e) {}
    var chain = [];
    var cur = proto;
    var guard = 0;
    var seen = [];
    while (cur && guard < 8) {
      var again = false;
      for (var s = 0; s < seen.length; s++) if (seen[s] === cur) again = true;
      if (again) break;
      seen.push(cur);
      var label = "";
      try {
        label = cur.constructor && cur.constructor.name ? String(cur.constructor.name) : "";
      } catch (e) {}
      chain.push(label || "?");
      cur = protoOf(cur);
      guard++;
    }
    var methods = [];
    var data = [];
    if (proto) {
      var names = namesOf(proto);
      for (var i = 0; i < names.length; i++) {
        var key = names[i];
        var desc = null;
        try {
          desc = Object.getOwnPropertyDescriptor(proto, key);
        } catch (e) {}
        if (!desc) continue;
        if (typeof desc.value === "function") {
          var src = text(desc.value);
          methods.push({ name: key, native: src.indexOf("[native code]") !== -1, text: clip(src) });
        } else if (typeof desc.get === "function" || typeof desc.set === "function") {
          var getter = typeof desc.get === "function" ? text(desc.get) : "";
          methods.push({
            name: key,
            native: getter.indexOf("[native code]") !== -1,
            text: clip(getter),
            kind: "get",
          });
        } else {
          data.push(key);
        }
      }
    }
    return {
      toString: text(ctor),
      toStringToString: text(ctor.toString),
      chain: chain,
      methods: methods,
      data: data,
    };
  }

  var prototypes = {};
  function take(ctor) {
    if (typeof ctor !== "function") return "";
    var name = "";
    try {
      name = String(ctor.name || "");
    } catch (e) {}
    if (!name || prototypes[name]) return name;
    prototypes[name] = dumpCtor(ctor);
    return name;
  }

  function walkInstance(obj) {
    if (!obj) return [];
    var chain = [];
    var cur = obj;
    var guard = 0;
    var seen = [];
    while (cur && guard < 8) {
      var again = false;
      for (var s = 0; s < seen.length; s++) if (seen[s] === cur) again = true;
      if (again) break;
      seen.push(cur);
      var ctor = null;
      try {
        ctor = cur.constructor;
      } catch (e) {}
      var name = take(ctor);
      if (name && chain[chain.length - 1] !== name) chain.push(name);
      cur = protoOf(cur);
      guard++;
    }
    return chain;
  }

  var canvas = null;
  var ctx2d = null;
  var gl = null;
  try {
    canvas = document.createElement("canvas");
    ctx2d = canvas.getContext("2d");
  } catch (e) {}
  try {
    gl = document.createElement("canvas").getContext("webgl");
  } catch (e) {}

  var nav = navigator;
  var plugins = [];
  try {
    for (var p = 0; p < nav.plugins.length; p++) {
      var item = nav.plugins[p];
      plugins.push({
        name: String(item.name || ""),
        filename: String(item.filename || ""),
        description: String(item.description || ""),
      });
    }
  } catch (e) {}
  var mimeTypes = [];
  try {
    for (var m = 0; m < nav.mimeTypes.length; m++) {
      var mime = nav.mimeTypes[m];
      mimeTypes.push({
        type: String(mime.type || ""),
        suffixes: String(mime.suffixes || ""),
        description: String(mime.description || ""),
      });
    }
  } catch (e) {}

  var renderer = "";
  var vendor = "";
  try {
    var ext = gl && gl.getExtension("WEBGL_debug_renderer_info");
    if (ext) {
      renderer = String(gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) || "");
      vendor = String(gl.getParameter(ext.UNMASKED_VENDOR_WEBGL) || "");
    }
  } catch (e) {}

  var chrome = [];
  try {
    chrome = window.chrome ? Object.keys(window.chrome) : [];
  } catch (e) {}

  var languages = [];
  try {
    languages = Array.prototype.slice.call(nav.languages || []);
  } catch (e) {}

  var png = 0;
  try {
    png = canvas && canvas.toDataURL ? canvas.toDataURL().length : 0;
  } catch (e) {}

  return {
    values: {
      userAgent: String(nav.userAgent || ""),
      platform: String(nav.platform || ""),
      language: String(nav.language || ""),
      languages: languages,
      hardwareConcurrency: nav.hardwareConcurrency == null ? null : nav.hardwareConcurrency,
      deviceMemory: nav.deviceMemory == null ? null : nav.deviceMemory,
      maxTouchPoints: nav.maxTouchPoints == null ? 0 : nav.maxTouchPoints,
      webdriver: !!nav.webdriver,
      vendor: String(nav.vendor || ""),
      pdfViewerEnabled: !!nav.pdfViewerEnabled,
      pluginCount: nav.plugins ? nav.plugins.length : 0,
      mimeCount: nav.mimeTypes ? nav.mimeTypes.length : 0,
      plugins: plugins,
      mimeTypes: mimeTypes,
      screen: {
        width: screen.width,
        height: screen.height,
        availWidth: screen.availWidth,
        availHeight: screen.availHeight,
        colorDepth: screen.colorDepth,
      },
      innerWidth: window.innerWidth,
      innerHeight: window.innerHeight,
      outerWidth: window.outerWidth,
      outerHeight: window.outerHeight,
      devicePixelRatio: window.devicePixelRatio,
      chrome: chrome,
      headChildren: document.head ? document.head.childElementCount : 0,
      referrer: String(document.referrer || ""),
      href: String(location.href || ""),
      origin: String(location.origin || ""),
      timezoneOffset: new Date().getTimezoneOffset(),
      webgl: { vendor: vendor, renderer: renderer },
      canvas: { length: png },
    },
    prototypes: prototypes,
    instances: {
      window: walkInstance(window),
      navigator: walkInstance(nav),
      screen: walkInstance(screen),
      document: walkInstance(document),
      location: walkInstance(location),
      canvas: walkInstance(canvas),
      canvas2d: walkInstance(ctx2d),
      webgl: walkInstance(gl),
    },
  };
})()
