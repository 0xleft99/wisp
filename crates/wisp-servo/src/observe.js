(test, box) => {
  if (test()) return true;
  if (typeof MutationObserver !== "function") return false;
  return new Promise((resolve, reject) => {
    let timer, observer;
    const stop = () => {
      clearTimeout(timer);
      observer?.disconnect();
      box.dispose = null;
    };
    const check = () => {
      try {
        if (test()) { stop(); resolve(true); }
      } catch (err) { stop(); reject(err); }
    };
    observer = new MutationObserver(check);
    box.dispose = stop;
    observer.observe(document, {subtree:true, childList:true, attributes:true, characterData:true});
    // CSS transitions, changes inside frames and shadow trees need a fallback.
    timer = setTimeout(() => { stop(); resolve(false); }, 80);
    check();
  });
}
