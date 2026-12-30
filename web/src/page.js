// What a browser with a window would show around the page itself, told to ours: the pointer's shape, where text is written, menus, the lists of
// choices, what's copied. It runs beside the page in a world of its own, so that the page can neither see nor call any of it.
(() => {
  if (globalThis.__lmd_here) return;
  globalThis.__lmd_here = true;
  const tell = (what, about) => { try { __lmd(JSON.stringify([what, about])); } catch {} };
  const cut = (s, n) => { s = String(s ?? ''); return s.length > n ? s.slice(0, n) + '…' : s; };
  const flat = (s) => String(s ?? '').replace(/\s+/g, ' ').trim();
  // Where this frame is in the whole page. Null if that's another site's business.
  const origin = () => {
    let [x, y, w] = [0, 0, window];
    try {
      while (w !== w.top) { const f = w.frameElement; if (!f) return null; const r = f.getBoundingClientRect(); x += r.left + f.clientLeft; y += r.top + f.clientTop; w = w.parent; }
    } catch { return null; }
    return [x, y];
  };
  const inPage = (r) => { const o = origin(); return o && [r.left + o[0], r.top + o[1], r.width, r.height]; };
  const active = () => { let e = document.activeElement; while (e?.shadowRoot?.activeElement) e = e.shadowRoot.activeElement; return e; };
  const target = (e) => { const t = e.composedPath()[0] ?? e.target; return t?.nodeType === 1 ? t : t?.parentElement ?? null; };
  const LINES = /^(text|search|url|tel|email|number|)$/;
  // '' where nothing is written, or where an input method has no business.
  const kind = (e) => {
    if (!e || e.disabled || e.readOnly) return '';
    if (e.localName === 'textarea') return 'text';
    if (e.localName === 'input') { const t = (e.getAttribute('type') ?? '').toLowerCase(); return t === 'password' || e.type === 'password' ? 'secret' : LINES.test(e.type) ? 'text' : ''; }
    return e.isContentEditable || document.designMode === 'on' ? 'text' : '';
  };
  // What the AI is never to read or write. A password stays one when the page shows it.
  const secrets = new WeakSet();
  // As far as names tell.
  const PRIVATE = / (credit |debit )?(card|cc) ?(number|num|no) |cardnumber| (cvv|cvc|csc)2? | t?otp | one ?time ?(code|password|pin) |(verification|security|authentication|sms|2fa|login) ?code |passcode|密码|口令|验证码|校验码|动态码|安全码|卡号/i;
  const secret = (e) => { if (e?.localName !== 'input') return false; if (e.type === 'password') secrets.add(e); return secrets.has(e) || /password|cc-number|cc-csc|cc-exp|one-time-code/i.test(e.getAttribute('autocomplete') ?? '') || PRIVATE.test([e.getAttribute('name'), e.getAttribute('id'), e.getAttribute('placeholder'), e.getAttribute('aria-label'), ...[...(e.labels ?? [])].map((l) => l.textContent.slice(0, 80))].map((s) => ` ${(s ?? '').replace(/([a-z])([A-Z])/g, '$1 $2').replace(/[\s_\-.[\]]+/g, ' ')} `).join('|')); };
  addEventListener('input', (e) => { if (target(e)?.type === 'password') secrets.add(target(e)); }, { capture: true, passive: true });
  const guarded = (e) => secret(e) ? 'secret' : kind(e);

  // ---------- The pointer ----------
  let shown = '';
  const shape = (e, t) => {
    const own = getComputedStyle(t).cursor.split(',').pop().trim();
    if (own && own !== 'auto') return own;
    if (t.closest('a[href]')) return 'pointer';
    if (kind(t)) return 'text';
    const p = document.caretPositionFromPoint?.(e.clientX, e.clientY);
    const n = p?.offsetNode;
    if (n?.nodeType === 3 && getComputedStyle(n.parentElement ?? t).userSelect !== 'none') {
      const r = document.createRange();
      r.setStart(n, Math.max(0, p.offset - 1));
      r.setEnd(n, Math.min(n.length, p.offset + 1));
      for (const q of r.getClientRects()) if (e.clientX >= q.left - 2 && e.clientX <= q.right + 2 && e.clientY >= q.top && e.clientY <= q.bottom) return 'text';
    }
    return 'default';
  };
  addEventListener('mousemove', (e) => {
    const t = target(e);
    if (!t) return;
    const s = JSON.stringify([shape(e, t), cut(t.closest('a[href]')?.href ?? '', 400)]);
    if (s !== shown) { shown = s; tell('point', JSON.parse(s)); }
  }, { capture: true, passive: true });
  document.addEventListener('mouseleave', () => { shown = ''; }, { passive: true });

  // ---------- Where text is written ----------
  let clicked = null, was = '';
  const place = (e) => {
    const box = e.getBoundingClientRect();
    if (e.isContentEditable) {
      const s = getSelection();
      if (s?.rangeCount) {
        const r = s.getRangeAt(0).cloneRange();
        r.collapse(false);
        const q = [...r.getClientRects()].pop();
        if (q?.height) return q;
      }
    }
    // Fields don't say where their caret is. It's in a line's middle, or where it was put.
    if (clicked && clicked.x >= box.left && clicked.x <= box.right && clicked.y >= box.top && clicked.y <= box.bottom) return { left: clicked.x, top: e.localName === 'input' ? box.top : clicked.y - 10, width: 1, height: e.localName === 'input' ? box.height : 20 };
    return { left: box.left + 8, top: box.top, width: 1, height: Math.min(box.height, 32) };
  };
  const writes = () => {
    const e = active();
    // A frame in here speaks for itself.
    if (e?.localName === 'iframe' || e?.localName === 'frame') { was = ''; return; }
    const k = document.hasFocus() ? kind(e) : '';
    const s = JSON.stringify([k, k ? inPage(place(e)) : null]);
    if (s !== was) { was = s; tell('write', JSON.parse(s)); }
  };
  let soon = 0;
  const later = () => { if (!soon) soon = setTimeout(() => { soon = 0; writes(); }, 30); };
  for (const k of ['focusin', 'focusout', 'input', 'selectionchange', 'scroll', 'resize', 'focus', 'blur']) addEventListener(k, later, { capture: true, passive: true });
  document.addEventListener('selectionchange', later, { passive: true });
  addEventListener('mousedown', (e) => { clicked = { x: e.clientX, y: e.clientY }; }, { capture: true, passive: true });
  // A caret that blinks would have the page drawn again twice a second for ever.
  const still = () => { try { const s = new CSSStyleSheet(); s.replaceSync('*{caret-animation:manual}'); document.adoptedStyleSheets = [...document.adoptedStyleSheets, s]; } catch {} };
  still();

  // ---------- Copying and pasting ----------
  const picked = () => {
    const e = active();
    if (e && (e.localName === 'textarea' || e.localName === 'input')) { if (kind(e) === 'secret') return null; try { const [a, b] = [e.selectionStart, e.selectionEnd]; if (b > a) return { text: e.value.slice(a, b) }; } catch {} }
    const s = getSelection();
    if (!s || s.isCollapsed) return null;
    const d = document.createElement('div');
    for (let i = 0; i < s.rangeCount; i++) d.append(s.getRangeAt(i).cloneContents());
    return { text: s.toString(), html: d.innerHTML.length < 1e6 ? d.innerHTML : undefined };
  };
  const taken = (e) => {
    if (!e.isTrusted) return;
    const own = e.defaultPrevented && e.clipboardData ? { text: e.clipboardData.getData('text/plain'), html: e.clipboardData.getData('text/html') || undefined } : picked();
    if (own?.text) tell('copy', own);
  };
  addEventListener('copy', taken);
  addEventListener('cut', taken);
  // From the part that's in the page's own world, see below.
  document.addEventListener('\u2063lmd-copy', (e) => { if (typeof e.detail === 'string' && e.detail) tell('copy', { text: e.detail }); });
  // Gives the page what it would get from a key. True if the text is still to be written.
  globalThis.__lmd_paste = (d) => {
    const t = new DataTransfer();
    if (d.text != null) t.setData('text/plain', d.text);
    if (d.html) t.setData('text/html', d.html);
    if (d.picture) t.items.add(new File([Uint8Array.from(atob(d.picture), (c) => c.charCodeAt(0))], 'image.png', { type: 'image/png' }));
    const e = active() ?? document.body;
    const goes = e.dispatchEvent(new ClipboardEvent('paste', { clipboardData: t, bubbles: true, cancelable: true, composed: true }));
    return goes && d.text != null && (kind(e) !== '');
  };

  // ---------- Menus ----------
  const [up, inside] = [Object.getOwnPropertyDescriptor(Node.prototype, 'parentElement').get, Object.getOwnPropertyDescriptor(Element.prototype, 'children').get];
  const called = (e) => {
    const path = [];
    for (let n = e; n && n.nodeType === 1 && path.length < 5; n = up.call(n)) {
      // A form has its fields under their names, which may be any of these.
      const id = n.getAttribute('id');
      if (id) { path.unshift('#' + CSS.escape(id)); break; }
      const c = (n.getAttribute('class') ?? '').split(/\s+/).filter(Boolean).slice(0, 2).map((c) => '.' + CSS.escape(c)).join('');
      const p = up.call(n);
      const same = p ? [...inside.call(p)].filter((s) => s.localName === n.localName) : [];
      path.unshift(n.localName + c + (same.length > 1 ? `:nth-of-type(${same.indexOf(n) + 1})` : ''));
    }
    return path.join(' > ');
  };
  addEventListener('contextmenu', (e) => {
    // The page has one of its own.
    if (e.defaultPrevented || !e.isTrusted) return;
    e.preventDefault();
    const t = target(e);
    if (!t) return;
    const a = t.closest('a[href]');
    const k = kind(t);
    tell('menu', {
      link: a ? cut(a.href, 4000) : '', picture: t.localName === 'img' ? cut(t.currentSrc || t.src, 4000) : '',
      text: k === 'secret' ? '' : cut(picked()?.text, 200), writes: k !== '', secret: k === 'secret',
      is: { path: cut(called(t), 300), text: k === 'secret' ? '' : cut(flat(t.innerText || t.alt || t.getAttribute('aria-label')), 160) },
    });
  });

  // ---------- Lists of choices, which Chrome would show in a window of their own ----------
  const lists = new Map();
  let count = 0;
  const opens = (e) => {
    if (!e.isTrusted) return false;
    const s = target(e)?.closest?.('select');
    if (!s || s.multiple || s.size > 1 || s.disabled || getComputedStyle(s).appearance === 'base-select') return false;
    e.preventDefault();
    s.focus();
    const n = ++count;
    lists.clear();
    lists.set(n, s);
    tell('choose', { n, at: inPage(s.getBoundingClientRect()), v: [...s.options].slice(0, 500).map((o) => ({ t: cut(flat(o.label || o.text), 120), on: o.selected, off: o.disabled || !!o.parentElement?.disabled, g: o.parentElement?.localName === 'optgroup' ? cut(o.parentElement.label, 80) : '', no: o.hidden })) });
    return true;
  };
  addEventListener('mousedown', (e) => { if (e.button === 0) opens(e); }, { capture: true });
  addEventListener('keydown', (e) => { if (e.key === ' ' || e.key === 'Enter' || e.key === 'F4' || (e.altKey && (e.key === 'ArrowDown' || e.key === 'ArrowUp'))) opens(e); }, { capture: true });
  const pick = (s, i) => {
    if (!s?.isConnected || !s.options[i] || s.options[i].disabled) return false;
    if (s.selectedIndex !== i) { s.selectedIndex = i; for (const k of ['input', 'change']) s.dispatchEvent(new Event(k, { bubbles: true, composed: k === 'input' })); }
    return true;
  };
  globalThis.__lmd_pick = (n, i) => pick(lists.get(n), i);

  // ---------- What the AI reads and points at ----------
  const refs = [], ids = new WeakMap();
  const number = (e) => { let n = ids.get(e); if (!n) { n = refs.push(new WeakRef(e)); ids.set(e, n); } return n; };
  const seen = (e) => { try { if (e.checkVisibility && !e.checkVisibility({ opacityProperty: true, visibilityProperty: true })) return false; } catch {} return true; };
  const ROLES = new Set(['button', 'link', 'tab', 'menuitem', 'menuitemcheckbox', 'menuitemradio', 'checkbox', 'switch', 'option', 'radio', 'combobox', 'textbox', 'searchbox', 'slider', 'treeitem']);
  const role = (e) => {
    const r = (e.getAttribute('role') ?? '').split(' ')[0];
    if (ROLES.has(r)) return r;
    switch (e.localName) {
      case 'a': return e.hasAttribute('href') ? 'link' : '';
      case 'button': case 'summary': return 'button';
      case 'select': return 'list';
      case 'textarea': return 'textbox';
      case 'input': return e.type === 'hidden' ? '' : /^(button|submit|reset|image)$/.test(e.type) ? 'button' : /^(checkbox|radio|file|range|color)$/.test(e.type) ? e.type : secret(e) ? 'password' : 'textbox';
    }
    if (e.isContentEditable && !e.parentElement?.isContentEditable) return 'textbox';
    if (e.hasAttribute('onclick')) return 'button';
    try { if (getComputedStyle(e).cursor === 'pointer' && (!e.parentElement || getComputedStyle(e.parentElement).cursor !== 'pointer')) return 'button'; } catch {}
    return '';
  };
  const named = (e) => {
    const by = (e.getAttribute('aria-labelledby') ?? '').split(/\s+/).map((i) => i && e.ownerDocument.getElementById(i)?.innerText).filter(Boolean).join(' ');
    return cut(flat(e.getAttribute('aria-label') || by || e.labels?.[0]?.innerText || (/^(button|submit|reset)$/.test(e.type) && e.localName === 'input' ? e.value : '') || e.innerText || e.alt || e.querySelector?.('img[alt]')?.alt || e.placeholder || e.title || e.name || ''), 120);
  };
  const SKIP = new Set(['script', 'style', 'noscript', 'template', 'head', 'svg', 'canvas', 'object', 'embed']);
  const read = (from, most) => {
    const out = [];
    let line = '', deep = 0;
    const end = () => { const l = flat(line); if (l) out.push(l); line = ''; };
    const walk = (n) => {
      if (deep > 400) return;
      if (n.nodeType === 3) { line += n.data; return; }
      if (n.nodeType !== 1 || SKIP.has(n.localName) || !seen(n)) return;
      if (n.localName === 'iframe' || n.localName === 'frame') {
        end();
        let d = null;
        try { d = n.contentDocument; } catch {}
        if (d?.body) { out.push(`(frame ${cut(flat(n.title || n.name || d.location?.href), 80)})`); deep++; walk(d.body); deep--; end(); out.push('(end of frame)'); } else out.push(`(frame of another site: ${cut(n.src, 120)} — not readable, use a screenshot)`);
        return;
      }
      if (n.localName === 'br') { end(); return; }
      if (n.localName === 'img') { if (flat(n.alt)) line += ` (picture: ${cut(flat(n.alt), 80)}) `; return; }
      const r = role(n);
      if (r) {
        const on = (n.checked ?? n.getAttribute('aria-checked') === 'true') ? ' checked' : '';
        const more = [];
        if (r === 'link' && n.href) more.push(`→ ${cut(n.href, 160)}`);
        if (r === 'textbox' && 'value' in n) more.push(`value=${JSON.stringify(cut(n.value, 200))}`);
        if (r === 'password') more.push(n.value ? 'filled in, not shown' : 'empty');
        if (r === 'list') more.push(`chosen=${JSON.stringify(cut(flat(n.selectedOptions[0]?.label), 80))} choices=${JSON.stringify([...n.options].slice(0, 40).map((o) => cut(flat(o.label), 60)))}`);
        if (n.disabled || n.getAttribute('aria-disabled') === 'true') more.push('disabled');
        if (n.getAttribute('aria-expanded')) more.push(n.getAttribute('aria-expanded') === 'true' ? 'open' : 'closed');
        if (n.getAttribute('aria-selected') === 'true') more.push('selected');
        const inline = r === 'link' && getComputedStyle(n).display === 'inline';
        const what = `[${number(n)}] ${r}${on} "${r === 'textbox' && n.isContentEditable ? cut(flat(n.innerText), 200) : named(n)}"${more.length ? ' ' + more.join(' ') : ''}`;
        if (inline) line += ` ${what} `; else { end(); out.push(what); }
        // What can be pressed inside of it is there too.
        if (!inline && r !== 'list' && r !== 'textbox') for (const k of n.querySelectorAll('a[href],button,input,select,textarea')) if (seen(k) && role(k) && k !== n) out.push(`  [${number(k)}] ${role(k)} "${named(k)}"`);
        return;
      }
      const block = !/^(inline|contents)/.test(getComputedStyle(n).display);
      const head = /^h[1-6]$/.test(n.localName);
      if (block) end();
      if (head) line = '#'.repeat(+n.localName[1]) + ' ';
      if (n.localName === 'li') line = '- ';
      deep++;
      for (const k of (n.shadowRoot ?? n).childNodes) walk(k.localName === 'slot' ? { nodeType: 0 } : k);
      if (n.shadowRoot) for (const k of n.childNodes) walk(k);
      deep--;
      if (block) end(); else if (n.localName === 'td' || n.localName === 'th') line += ' | ';
    };
    if (document.body) walk(document.body);
    end();
    const text = out.join('\n');
    return { url: location.href, title: document.title, text: text.slice(from, from + most), all: text.length, w: innerWidth, h: innerHeight, y: Math.round(scrollY), high: document.documentElement?.scrollHeight ?? 0 };
  };
  globalThis.__lmd_read = read;
  const of = (n) => { const e = refs[n - 1]?.deref(); return e?.isConnected ? e : null; };
  const outer = (e) => { let [x, y, w] = [0, 0, e.ownerDocument.defaultView]; while (w && w !== window) { const f = w.frameElement; if (!f) break; const r = f.getBoundingClientRect(); x += r.left + f.clientLeft; y += r.top + f.clientTop; w = f.ownerDocument.defaultView; } return [x, y]; };
  // Brings one of them into sight, and says where it's to be pressed.
  globalThis.__lmd_at = (n) => {
    const e = of(n);
    if (!e) return { no: 'gone' };
    e.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' });
    const r = [...e.getClientRects()].find((r) => r.width > 0 && r.height > 0);
    if (!r) return { no: 'hidden' };
    const [ox, oy] = outer(e);
    const [x, y] = [r.left + r.width / 2, r.top + r.height / 2];
    const d = e.ownerDocument;
    let top = (e.getRootNode().elementFromPoint ? e.getRootNode() : d).elementFromPoint(x, y);
    const under = top && top !== e && !e.contains(top) && !top.contains(e) && !(e.labels && [...e.labels].some((l) => l.contains(top)));
    return { x: x + ox, y: y + oy, role: role(e), name: named(e), kind: guarded(e), under: under ? cut(`${top.localName} "${flat(top.innerText)}"`, 100) : '' };
  };
  globalThis.__lmd_choose = (n, what) => {
    const s = of(n);
    if (s?.localName !== 'select') return { no: 'not a list' };
    const v = [...s.options];
    let i = v.findIndex((o) => flat(o.label) === flat(what));
    if (i < 0) i = v.findIndex((o) => o.value === what);
    if (i < 0) return { no: 'no such choice', v: v.slice(0, 40).map((o) => flat(o.label)) };
    return pick(s, i) ? { ok: true } : { no: 'disabled' };
  };
  // Empties the field that's written in.
  globalThis.__lmd_all = () => { const e = active(); const k = e && guarded(e); if (!k || k === 'secret') return k || ''; if (e.select) e.select(); else getSelection().selectAllChildren(e); return k; };
  globalThis.__lmd_kind = () => guarded(active());
  globalThis.__lmd_scroll = (n, dx, dy) => {
    let e = n ? of(n) : null;
    if (n && !e) return null;
    const goes = (e) => /auto|scroll|overlay/.test(getComputedStyle(e).overflowY + getComputedStyle(e).overflowX) && (e.scrollHeight > e.clientHeight || e.scrollWidth > e.clientWidth);
    if (!e) { const m = document.elementFromPoint(innerWidth / 2, innerHeight / 2); if (document.documentElement.scrollHeight <= innerHeight) e = m; }
    while (e && e !== document.body && !goes(e)) e = e.parentElement;
    const s = e && e !== document.body && e !== document.documentElement ? e : document.scrollingElement ?? document.documentElement;
    s.scrollBy({ left: dx, top: dy, behavior: 'instant' });
    return { y: Math.round(s.scrollTop), high: s.scrollHeight, seen: s === document.scrollingElement ? innerHeight : s.clientHeight };
  };
})();
