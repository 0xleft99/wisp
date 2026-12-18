(p, report) => {
  // Fixture-only readbacks. Never create a context, simulate an extension or change playback.
  const wrap = (prototype, name, decorate) => {
    if (typeof prototype?.[name] !== "function") {
      report.unsupported.push(name);
      return;
    }
    try { prototype[name] = decorate(prototype[name]); }
    catch { report.unsupported.push(name); }
  };
  if (p.webgl) {
    const gl = p.webgl;
    const types = [window.WebGLRenderingContext, window.WebGL2RenderingContext].filter(Boolean);
    if (!types.length) report.unsupported.push("webgl");
    const debug = new WeakMap();
    for (const type of types) {
      wrap(type.prototype, "getExtension", original => function(name) {
        const ext = original.call(this, name);
        if (ext && String(name).toLowerCase() === "webgl_debug_renderer_info") debug.set(this, ext);
        return ext;
      });
      wrap(type.prototype, "getParameter", original => function(name) {
        const value = original.call(this, name);
        if (value == null) return value;
        if (name === this.VENDOR) return gl.vendor ?? value;
        if (name === this.RENDERER) return gl.renderer ?? value;
        const ext = debug.get(this);
        if (ext && name === ext.UNMASKED_VENDOR_WEBGL) return gl.unmaskedVendor ?? value;
        if (ext && name === ext.UNMASKED_RENDERER_WEBGL) return gl.unmaskedRenderer ?? value;
        return value;
      });
    }
  }
  if (p.canvas?.seed == null) return;
  // Seed arrives as a decimal string, avoiding loss of precision above 2^53.
  let seed = 2166136261;
  for (const digit of p.canvas.seed) seed = Math.imul(seed ^ digit.charCodeAt(0), 16777619);
  const bits = index => {
    let n = Math.imul(seed ^ index, 0x45d9f3b);
    n = Math.imul(n ^ (n >>> 16), 0x45d9f3b);
    return (n ^ (n >>> 16)) >>> 0;
  };
  wrap(window.CanvasRenderingContext2D?.prototype, "getImageData", original => function(...args) {
    const image = original.apply(this, args);
    for (let i = 0; i < image.data.length; i += 4) {
      if (image.data[i + 3]) image.data[i] ^= bits(i) & 1;
    }
    return image;
  });
  wrap(window.AudioBuffer?.prototype, "getChannelData", original => function(channel) {
    const samples = original.call(this, channel).slice();
    for (let i = 0; i < samples.length; i++) samples[i] += (bits(i ^ channel) / 4294967296 - 0.5) * 1e-6;
    return samples;
  });
}
