// The one thing that has to be in the page's own world: buttons that copy do it with this, and what they write goes to a clipboard that only this
// Chrome has. Ours is told as well. Whether the page may is decided there: only right after a press or a key.
(() => {
  const C = globalThis.Clipboard?.prototype;
  if (!C?.writeText) return;
  const say = (t) => document.dispatchEvent(new CustomEvent('\u2063lmd-copy', { detail: String(t) }));
  const [text, all] = [C.writeText, C.write];
  C.writeText = { writeText(t) { say(t); return text.apply(this, arguments).catch((e) => { if (!navigator.userActivation?.hasBeenActive) throw e; }); } }.writeText;
  if (all) C.write = { write(v) { try { for (const i of v) if (i.types.includes('text/plain')) i.getType('text/plain').then((b) => b.text()).then(say, () => {}); } catch {} return all.apply(this, arguments); } }.write;
})();
