// Tests what runs beside a page, in jsdom, which has no layout of its own: `npm install jsdom`, then `node page.mjs`.
import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
import { JSDOM } from 'jsdom';
const here = new URL('../src/', import.meta.url);
const source = (n) => readFileSync(new URL(n, here), 'utf8');
const page = (html, trusted = true) => {
  const d = new JSDOM(`<!doctype html>${html}`, { runScripts: 'outside-only', url: 'http://localhost/', pretendToBeVisual: true });
  const w = d.window, told = [];
  w.__lmd = (s) => told.push(JSON.parse(s));
  Object.defineProperty(w.HTMLElement.prototype, 'innerText', { get() { return this.textContent; }, configurable: true });
  Object.defineProperty(w.HTMLElement.prototype, 'isContentEditable', { get() { return !!this.closest('[contenteditable]'); }, configurable: true });
  w.Element.prototype.checkVisibility = function () { return !this.closest('[hidden]') && w.getComputedStyle(this).display !== 'none'; };
  w.Element.prototype.getClientRects = function () { return this.closest('[hidden]') ? [] : [{ left: 10, top: 20, width: 100, height: 30, right: 110, bottom: 50 }]; };
  w.Element.prototype.getBoundingClientRect = function () { return { left: 10, top: 20, width: 100, height: 30, right: 110, bottom: 50 }; };
  w.Element.prototype.scrollIntoView = w.Element.prototype.scrollBy = () => {};
  w.document.elementFromPoint = () => w.document.querySelector('[data-top]') ?? w.last ?? null;
  w.document.hasFocus = () => true;
  w.CSS = { escape: (s) => s };
  w.DataTransfer = class { v = {}; items = { add: (f) => { this.file = f; } }; setData(k, t) { this.v[k] = t; } getData(k) { return this.v[k] ?? ''; } };
  w.ClipboardEvent = class extends w.Event { constructor(k, o) { super(k, o); this.clipboardData = o.clipboardData; } };
  // Events made here aren't trusted, as those of a page aren't. Those that stand for the user's are given what the user's have.
  const code = source('page.js');
  w.eval(trusted ? code.replaceAll('!e.isTrusted', 'false') : code);
  return { w, d: w.document, told, last: (k) => told.filter((t) => t[0] === k).at(-1)?.[1] };
};
const fire = (p, e, k, C = 'MouseEvent', o = {}) => { const v = new p.w[C](k, { bubbles: true, cancelable: true, composed: true, clientX: 20, clientY: 30, ...o }); e.dispatchEvent(v); return v; };
const wait = (ms = 50) => new Promise((r) => setTimeout(r, ms));
const tests = {
  'reads what is there, and nothing that is not': () => {
    const p = page('<title>T</title><h1>Head</h1><p>Some <b>bold</b> text with <a href="/x">a link</a> in it.</p><p hidden>unseen</p><script>no()</script><ul><li>one<li>two</ul><button>Go</button><input placeholder="Name" value="Ann"><input type=password value=hunter2><input type=hidden value=h><select><option>a<option selected>b</select><textarea>long</textarea><div onclick="x()">div</div><input type=checkbox checked aria-label=On><img alt=Cat src=c.png><iframe srcdoc="<p>in"></iframe>');
    const r = p.w.__lmd_read(0, 9999), t = r.text;
    assert.match(t, /^# Head\nSome bold text with \[1\] link "a link" → http:\/\/localhost\/x in it\.\n- one\n- two\n/);
    for (const s of ['button "Go"', 'textbox "Name" value="Ann"', 'password "" filled in, not shown', 'list "ab" chosen="b" choices=["a","b"]', 'textbox "long" value="long"', 'button "div"', 'checkbox checked "On"', '(picture: Cat)']) assert.ok(t.includes(s), `${s}\n${t}`);
    for (const s of ['unseen', 'no()', 'hunter2', '"h"']) assert.ok(!t.includes(s), s);
    assert.equal(p.w.__lmd_read(5, 4).text, t.slice(5, 9));
    assert.equal(p.w.__lmd_read(0, 9999).text, t, 'the numbers stay');
  },
  'numbers lead back to what they were given to': () => {
    const p = page('<button>A</button><input id=i><input type=password><input autocomplete=one-time-code><p>x'), [b, i, s, c] = p.d.querySelectorAll('button,input');
    p.w.__lmd_read(0, 999); p.w.last = b;
    assert.deepEqual({ ...p.w.__lmd_at(1) }, { x: 60, y: 35, role: 'button', name: 'A', kind: '', under: '' });
    p.w.last = i; assert.equal(p.w.__lmd_at(2).kind, 'text'); p.w.last = s; assert.equal(p.w.__lmd_at(3).kind, 'secret'); p.w.last = c; assert.equal(p.w.__lmd_at(4).kind, 'secret');
    s.type = 'text'; s.value = 'hunter2'; assert.equal(p.w.__lmd_at(3).kind, 'secret', 'shown ones too'); assert.ok(!p.w.__lmd_read(0, 999).text.includes('hunter2'));
    p.w.last = p.d.querySelector('p'); assert.match(p.w.__lmd_at(1).under, /^p "x"/);
    b.remove(); assert.equal(p.w.__lmd_at(1).no, 'gone'); assert.equal(p.w.__lmd_at(77).no, 'gone'); i.hidden = true; assert.equal(p.w.__lmd_at(2).no, 'hidden');
  },
  'lists of choices': () => {
    const p = page('<select><option>a<option disabled>b<optgroup label=G><option value=3>c</select><select size=3><option>z</select>'), [s, m] = p.d.querySelectorAll('select'), seen = [];
    for (const k of ['input', 'change']) s.addEventListener(k, () => seen.push(k + s.value));
    assert.ok(fire(p, s, 'mousedown').defaultPrevented); const c = p.last('choose');
    assert.deepEqual(c.v.map((o) => [o.t, o.on, o.off, o.g]), [['a', true, false, ''], ['b', false, true, ''], ['c', false, false, 'G']]); assert.deepEqual(c.at, [10, 20, 100, 30]);
    assert.ok(p.w.__lmd_pick(c.n, 2)); assert.deepEqual(seen, ['input3', 'change3']); assert.ok(!p.w.__lmd_pick(c.n, 1)); assert.ok(!p.w.__lmd_pick(99, 0));
    assert.ok(!fire(p, m, 'mousedown').defaultPrevented); assert.ok(fire(p, s, 'keydown', 'KeyboardEvent', { key: 'Enter' }).defaultPrevented);
    p.w.__lmd_read(0, 99); assert.equal(p.w.__lmd_choose(1, 'a').ok, true); assert.equal(p.w.__lmd_choose(1, 'b').no, 'disabled'); assert.deepEqual([...p.w.__lmd_choose(1, 'q').v], ['a', 'b', 'c']);
  },
  'menus': () => {
    const p = page('<a href="/l"><img alt=I src="/i.png"></a><div id=own>own</div><input type=password id=pw>');
    assert.ok(fire(p, p.d.querySelector('img'), 'contextmenu').defaultPrevented); const m = p.last('menu');
    assert.deepEqual([m.link, m.picture, m.writes, m.is.path], ['http://localhost/l', 'http://localhost/i.png', false, 'html > body > a > img']);
    p.d.querySelector('#own').addEventListener('contextmenu', (e) => e.preventDefault()); fire(p, p.d.querySelector('#own'), 'contextmenu'); assert.equal(p.told.filter((t) => t[0] === 'menu').length, 1);
    fire(p, p.d.querySelector('#pw'), 'contextmenu'); assert.deepEqual([p.last('menu').secret, p.last('menu').is.path], [true, '#pw']);
  },
  'fields named like what a form has': () => {
    const p = page('<form class="f g"><input name=children><input name=id><input name=parentElement><b>x</b></form>');
    fire(p, p.d.querySelector('b'), 'contextmenu'); assert.equal(p.last('menu').is.path, 'html > body > form.f.g > b');
  },
  'secrets are known by their names': () => {
    const p = page('<input name=q placeholder=搜索><input name=cardNumber><input id=otp><input name="user[verification_code]"><label>手机验证码<input name=a></label><input name=cvv2><input autocomplete=One-Time-Code><input name=discard placeholder="Postcode"><input name=barcode aria-label="Discount code"><input name=options>');
    assert.deepEqual([...p.d.querySelectorAll('input')].map((e) => { e.focus(); return p.w.__lmd_kind(); }), ['text', 'secret', 'secret', 'secret', 'secret', 'secret', 'secret', 'text', 'text', 'text']);
  },
  'where text is written': async () => {
    const p = page('<input id=a><input type=password id=b><input type=checkbox id=c><textarea id=d></textarea>'), k = async (i) => { p.d.querySelector(i).focus(); await wait(); return p.last('write')?.[0]; };
    assert.equal(await k('#a'), 'text'); assert.deepEqual(p.last('write')[1], [18, 20, 1, 30]); assert.equal(await k('#b'), 'secret'); assert.equal(await k('#c'), ''); assert.equal(await k('#d'), 'text');
  },
  'copying and pasting': () => {
    const p = page('<input id=a value=hello><input type=password id=b value=secret>'), [a, b] = p.d.querySelectorAll('input');
    a.focus(); a.setSelectionRange(1, 3); fire(p, a, 'copy', 'Event'); assert.equal(p.last('copy').text, 'el');
    b.focus(); b.setSelectionRange(0, 6); fire(p, b, 'copy', 'Event'); assert.equal(p.told.length, 1);
    a.focus(); let got; a.addEventListener('paste', (e) => { got = [e.clipboardData.getData('text/plain'), e.clipboardData.file?.size]; }); assert.equal(p.w.__lmd_paste({ text: 'x' }), true); assert.deepEqual(got, ['x', undefined]);
    assert.equal(p.w.__lmd_paste({ picture: 'AAEC' }), false); assert.equal(got[1], 3); a.addEventListener('paste', (e) => e.preventDefault()); assert.equal(p.w.__lmd_paste({ text: 'x' }), false);
  },
  'what a page makes up counts for nothing': () => {
    const p = page('<select><option>a</select><p id=t>t', false);
    fire(p, p.d.querySelector('select'), 'mousedown'); fire(p, p.d.querySelector('p'), 'contextmenu'); fire(p, p.d.querySelector('p'), 'copy', 'Event'); assert.deepEqual(p.told, []);
  },
  'buttons that copy': async () => {
    const p = page('<p>'), C = (p.w.Clipboard = class { writeText() { return Promise.resolve(); } write() { return Promise.resolve(); } });
    p.w.eval(source('own.js')); await new C().writeText('code'); assert.deepEqual(p.last('copy'), { text: 'code' });
    await new C().write([{ types: ['text/plain'], getType: async () => ({ text: async () => 'rich' }) }]); await wait(5); assert.equal(p.last('copy').text, 'rich');
  },
};
let bad = 0;
for (const [n, f] of Object.entries(tests)) try { await f(); console.log('  ok', n); } catch (e) { bad++; console.log('  FAILED', n, '\n', e.message); }
process.exit(bad ? 1 : 0);
