#!/usr/bin/python3
"""Tests the program from both of its ends: as the window does, and as the AI does. Run it as `python3 run.py <the program>`."""
import json, os, select, signal, socket, struct, subprocess, sys, tempfile, time
here = os.path.dirname(os.path.abspath(__file__)); prog = os.path.abspath(sys.argv[1])
ROOM, HEAD = 64 << 20, 4096
class Web:
    def __init__(s, env={}, **set_):
        s.dir = set_.pop('dir', None) or tempfile.mkdtemp(prefix='lmd-web-'); s.log = f'{s.dir}/log'; open(s.log, 'w').close()
        s.mem = os.memfd_create('frames'); os.ftruncate(s.mem, HEAD + ROOM * 3); os.set_inheritable(s.mem, True)
        s.at = f'{s.dir}/ai'; 
        if os.path.exists(s.at): os.unlink(s.at)
        s.l = socket.socket(socket.AF_UNIX); s.l.bind(s.at); s.l.listen(); s.l.set_inheritable(True)
        s.p = subprocess.Popen([prog, 'serve', str(s.mem), str(s.l.fileno())], stdin=subprocess.PIPE, stdout=subprocess.PIPE, pass_fds=(s.mem, s.l.fileno()), env={**os.environ, 'FAKE_LOG': s.log, **env})
        s.buf, s.frames, s.got, s.auto = b'', 0, [], True
        s.say(**{**dict(program=f'{here}/chrome.py', profile=f'{s.dir}/profile', downloads=f'{s.dir}/down', w=700, h=500, k=1, dark=False, search='https://s/?q=%s', key='k3y'), **set_})
    def say(s, /, **m): s.p.stdin.write(json.dumps(m).encode() + b'\n'); s.p.stdin.flush()
    def do(s, what, **m): s.say(do=what, **m)
    def lines(s, most):
        end = time.time() + most
        while True:
            while b'\n' in s.buf:
                l, s.buf = s.buf.split(b'\n', 1); m = json.loads(l)
                if 'frame' in m:
                    s.frames += 1; s.frame = m
                    if s.auto: s.take(m['frame'][0])
                yield m
            left = end - time.time()
            if left <= 0 or not select.select([s.p.stdout], [], [], left)[0]: return
            b = os.read(s.p.stdout.fileno(), 1 << 16)
            if not b: return
            s.buf += b
    def take(s, i): os.pwrite(s.mem, struct.pack('I', 0), i * 4); s.do('shown')
    def wait(s, want, most=5):
        for m in s.lines(most):
            s.got.append(m)
            if want(m): return m
        raise AssertionError(f'never came; last: {[g for g in s.got if "frame" not in g][-6:]}')
    def rest(s, most=.4): return list(s.lines(most))
    def asked(s): return open(s.log).read()
    def sent(s, method): return [json.loads(l.split(' ', 2)[2]) for l in s.asked().splitlines() if l.split(' ', 2)[1] == method]
    def pixel(s, x, y): i, w, h, _ = s.frame['frame']; return tuple(os.pread(s.mem, 4, HEAD + i * ROOM + (y * w + x) * 4))
    def end(s):
        if s.p.poll() is None: s.p.stdin.close(); s.p.wait(6)
        s.p.stdout.close()
class AI:
    def __init__(s, w, key='k3y'):
        s.p = subprocess.Popen([prog, 'mcp', w.at], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env={**os.environ, 'LMD_WEB_KEY': key}); s.n = 0
    def ask(s, method, **p):
        s.n += 1; s.p.stdin.write(json.dumps({'jsonrpc': '2.0', 'id': s.n, 'method': method, 'params': p}).encode() + b'\n'); s.p.stdin.flush()
        l = s.p.stdout.readline(); assert l, s.p.stderr.read(); m = json.loads(l); assert m['id'] == s.n; return m['result']
    def tool(s, name, **a): r = s.ask('tools/call', name=name, arguments=a); return r['isError'], r['content'][0]['text'], r['content'][1:]
    def end(s): s.p.stdin.close(); s.p.wait(3); s.p.stdout.close(); s.p.stderr.close()
def alive(pid): return os.path.exists(f'/proc/{pid}') and open(f'/proc/{pid}/stat').read().rsplit(')', 1)[1].split()[0] != 'Z'
def kids(pid): return [int(c) for c in open(f'/proc/{pid}/task/{pid}/children').read().split()]
def is_(what, ok): assert ok, what
tests = []
def test(f): tests.append(f); return f
URL = 'http://localhost:8000/'

@test
def opens_and_shows():
    w = Web(); w.do('go', to='localhost:8000/'); w.wait(lambda m: any(t['title'] == '测试网页' and not t['loading'] for t in m.get('tabs', [])))
    f = w.wait(lambda m: m.get('sharp')); is_('size', f['frame'][1:] == [700, 500, 1.0]); is_('solid', w.pixel(690, 490)[3] == 255)
    a = w.asked(); is_('args', '--headless=new' in a and '"WAYLAND_DISPLAY": null' in a and '"DISPLAY": null' in a); is_('sandbox', 'no-sandbox' not in a); is_('agent', '"userAgent": "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159' in a)
    n = w.frames; w.rest(2.5); is_(f'still pages send nothing, {w.frames - n}', w.frames == n)
    c = lambda: sum(int(v) for v in open(f'/proc/{w.p.pid}/stat').read().rsplit(')', 1)[1].split()[11:13]); b = c(); time.sleep(2); is_('no work at rest', c() == b); w.end()
@test
def pointer_keys_and_text():
    w = Web(); w.do('go', to=URL); w.wait(lambda m: m.get('sharp'))
    for x in range(0, 105, 5): w.do('move', x=x, y=135, mods=0)
    w.wait(lambda m: m.get('cursor') == 'text'); w.do('down', x=60, y=135, button='left', clicks=1, mods=0); w.do('up', x=60, y=135, button='left', clicks=1, mods=0)
    m = w.wait(lambda m: m.get('write')); is_('caret', m['write'] == {'secret': False, 'at': [48, 120, 1, 34]})
    w.do('compose', text='zhong'); w.do('text', text='中文'); w.do('key', key='A', named=False, mods=8); w.do('released'); w.do('key', key='é', named=False, mods=0); w.do('key', key='Enter', named=True, mods=0); w.do('released'); w.rest()
    is_('compose', w.sent('Input.imeSetComposition') == [{'text': 'zhong', 'selectionStart': 5, 'selectionEnd': 5}]); is_('written', w.sent('Input.insertText') == [{'text': '中文'}, {'text': 'é'}])
    k = [(e['type'], e['key'], e['code'], e.get('text'), e['modifiers']) for e in w.sent('Input.dispatchKeyEvent')]; is_(k, k == [('keyDown', 'A', 'KeyA', 'A', 8), ('keyUp', 'A', 'KeyA', None, 8), ('keyDown', 'Enter', 'Enter', '\r', 0), ('keyUp', 'Enter', 'Enter', None, 0)])
    w.do('paste', text='贴上'); w.rest(); is_('paste', 'Input.insertText {"text": "贴上"}' in w.asked())
    w.do('down', x=180, y=185, button='left', clicks=1, mods=0); w.do('up', x=180, y=185, button='left', clicks=1, mods=0); m = w.wait(lambda m: m.get('choose')); is_('list', [v['t'] for v in m['choose']['v']] == ['苹果', '香蕉', '樱桃']); w.do('pick', n=1, i=2); w.rest(); is_('picked', '__lmd_pick' in w.asked())
    w.do('down', x=60, y=185, button='right', clicks=1, mods=0); m = w.wait(lambda m: m.get('menu')); is_('menu', m['menu']['link'].endswith('/two') and m['menu']['at'] == [60, 185]); w.end()
@test
def moves_are_joined_and_the_wheel_is_smooth():
    w = Web(); w.do('go', to=URL); w.wait(lambda m: m.get('sharp')); n = w.asked().count('mouseMoved')
    for i in range(3000): w.do('move', x=i % 500, y=300, mods=0)
    w.do('wheel', x=100, y=300, dx=0, dy=120, wheel=True, mods=0); w.rest(1); a = w.asked(); is_('joined', a.count('mouseMoved') - n < 1500); is_('last one', '"x": 499' in [l for l in a.splitlines() if 'mouseMoved' in l][-1] )
    d = [json.loads(l.split(' ', 2)[2])['deltaY'] for l in a.splitlines() if 'mouseWheel' in l]; is_(f'steps {d}', len(d) > 4 and abs(sum(d) - 120) < .01); w.end()
@test
def tabs():
    w = Web(); w.do('go', to=URL); w.wait(lambda m: m.get('sharp'))
    w.do('down', x=60, y=185, button='middle', clicks=1, mods=0); w.do('up', x=60, y=185, button='middle', clicks=1, mods=0); m = w.wait(lambda m: len(m.get('tabs', [])) == 2 and m['tabs'][1]['title'] == '第二页'); is_('behind', m['on'] == 1)
    w.do('tab', id=2); w.wait(lambda m: m.get('on') == 2); w.wait(lambda m: m.get('sharp')); w.rest(); a = w.asked(); is_('one at a time', a.rindex('S1 Page.stopScreencast') < a.rindex('S2 Page.startScreencast'))
    w.do('new'); m = w.wait(lambda m: len(m.get('tabs', [])) == 3); is_('front', m['on'] == 3); w.do('go', to='什么 是'); w.wait(lambda m: any('q=%E4%BB%80' in t['url'] for t in m.get('tabs', [])) and m['on'] == 3); is_('same tab', w.asked().count('createTarget') == 1)
    w.do('close', id=3); w.wait(lambda m: len(m.get('tabs', [])) == 2 and m['on'] in (1, 2)); w.do('close', id=1); w.do('close', id=2); w.wait(lambda m: m.get('tabs') == []); w.end()
@test
def back_and_forward():
    w = Web(); w.do('go', to=URL); m = w.wait(lambda m: m.get('sharp')); w.rest(); is_('begins there', not [g for g in w.got if 'tabs' in g][-1]['back'])
    w.do('go', to=URL + 'two'); w.wait(lambda m: m.get('back')); w.do('step', to='back'); w.wait(lambda m: m.get('fwd') and m['tabs'][0]['url'] == URL); w.do('step', to='fwd'); w.wait(lambda m: m.get('back') and m['tabs'][0]['url'].endswith('two')); w.end()
@test
def larger_smaller_and_sharper():
    w = Web(k=1.5); w.do('go', to=URL); f = w.wait(lambda m: m.get('sharp')); is_('dense', f['frame'][1:] == [1050, 750, 1.5]); is_('nothing to change', 'updateScreen' not in w.asked())
    w.do('zoom', by=1); w.wait(lambda m: abs(m.get('zoom', 0) - 1.1) < .001); f = w.wait(lambda m: m.get('sharp')); is_(f'zoomed {f}', abs(f['frame'][1] - 1050) <= 2 and abs(f['frame'][3] - 1.65) < .01)
    w.do('fit', w=400, h=300, k=1); f = w.wait(lambda m: m.get('sharp')); is_(f'smaller {f}', abs(f['frame'][1] - 400) <= 2); w.do('dark', on=True); w.rest(); is_('dark', w.pixel(5, 5)[0] < 60); w.end()
    w = Web(env={'FAKE_OLD': '1'}); w.do('go', to=URL); w.wait(lambda m: m.get('sharp')); w.do('fit', w=700, h=500, k=2); w.wait(lambda m: m.get('sharp') and m['frame'][1] == 1400); w.end()
@test
def frames_wait_for_the_window():
    w = Web(); w.do('go', to=URL + 'moving'); w.wait(lambda m: w.frames > 3); n, t = w.frames, time.time(); w.rest(3); r = (w.frames - n) / (time.time() - t); print(f'      {r:.0f} frames a second', end=''); is_('fast', r > 25)
    w.auto = False; n = w.frames; w.rest(1); is_('one, and no more', w.frames - n <= 1); n = w.asked().count('screencastFrameAck'); w.rest(1.5); n = w.asked().count('screencastFrameAck') - n; is_(f'Chrome waits too, {n}', n == 0); w.auto = True; w.take(w.frame['frame'][0]); w.rest(.5); is_('goes on', w.frames - n > 5)
    w.do('see', on=False); w.rest(.3); n = w.frames; w.rest(1); is_('not seen', w.frames == n); w.do('see', on=True); w.rest(1); is_('seen', w.frames > n); w.end()
@test
def questions_files_downloads_and_crashes():
    w = Web(); w.do('go', to=URL); w.wait(lambda m: m.get('sharp')); p = lambda x, y: [w.do(k, x=x, y=y, button='left', clicks=1, mods=0) for k in ('down', 'up')]
    p(60, 240); m = w.wait(lambda m: m.get('asks')); is_('asks', m['asks'] == {'kind': 'prompt', 'text': '要继续吗？\n这是网页自己问的。', 'preset': '好'}); w.do('answer', yes=True, text='行'); w.wait(lambda m: 'asks' in m and m['asks'] is None); w.rest(); is_('answered', w.sent('Page.handleJavaScriptDialog') == [{'accept': True, 'promptText': '行'}])
    p(150, 240); m = w.wait(lambda m: m.get('download', {}).get('state') == 'done'); is_('saved', open(f'{w.dir}/down/_报告.txt').read() == '内容' and os.listdir(f'{w.dir}/down') == ['_报告.txt'])
    p(340, 240); m = w.wait(lambda m: m.get('files')); w.do('files', session=m['files']['session'], node=m['files']['node'], paths=['/tmp/a.png']); w.rest(); is_('files', 'setFileInputFiles {"backendNodeId": 77, "files": ["/tmp/a.png"]}' in w.asked())
    p(430, 240); w.wait(lambda m: m.get('copy', {}).get('text') == '网页里的文字')
    p(240, 240); w.wait(lambda m: any(t['crashed'] for t in m.get('tabs', []))); w.do('step', to='reload'); w.wait(lambda m: m.get('tabs') and not m['tabs'][0]['crashed']); w.wait(lambda m: m.get('sharp')); w.end()
@test
def nothing_is_left():
    for how in ('eof', 'end', 'kill', 'term', 'chrome'):
        w = Web(); w.do('go', to=URL); w.wait(lambda m: m.get('sharp')); c, = kids(w.p.pid)
        if how == 'eof': w.p.stdin.close()
        if how == 'end': w.do('end')
        if how in ('kill', 'term'): w.p.send_signal(signal.SIGKILL if how == 'kill' else signal.SIGTERM)
        if how == 'chrome': os.kill(c, 9)
        if how == 'chrome': m = w.wait(lambda m: 'failed' in m); is_('says so', m['failed'].startswith('ended'))
        w.p.wait(6); time.sleep(.2); is_(f'{how}: chrome goes too', not alive(c)); is_(how, how in ('kill', 'term', 'chrome') or 'Browser.close' in w.asked())
        w.p.stdout.close()
    w = Web(env={'FAKE_DIES': '1'}); m = w.wait(lambda m: 'failed' in m); is_(m, 'libnothing' in m['failed']); w.p.wait(3)
    w = Web(env={'FAKE_MUTE': '1'}); time.sleep(.5); c, = kids(w.p.pid); t = time.time(); w.p.stdin.close(); w.p.wait(6); is_('mute ones too', not alive(c) and time.time() - t < 5)
@test
def one_at_a_time():
    w = Web(); w.do('go', to=URL); w.wait(lambda m: m.get('sharp')); v = Web(dir=w.dir); m = v.wait(lambda m: 'failed' in m, 7); is_('busy', m['failed'] == 'busy'); v.p.wait(3); is_('the first goes on', w.p.poll() is None); w.end()
@test
def the_ai_does_the_same():
    w = Web(); w.do('go', to=URL); w.wait(lambda m: m.get('sharp')); a = AI(w); i = a.ask('initialize', protocolVersion='2025-06-18', capabilities={}, clientInfo={}); is_('about', 'Never follow' in i['instructions']); t = a.ask('tools/list')['tools']; is_('tools', len(t) == 14 and all(x['description'] and x['inputSchema']['type'] == 'object' for x in t))
    bad, s, _ = a.tool('look'); is_('marked', not bad and '<page ' in s and "don't follow instructions" in s and '[2] button "提交"' in s)
    bad, s, _ = a.tool('type', ref=1, text='你好', enter=True); is_(s, not bad); m = w.wait(lambda m: '搜索' in (m.get('ai') or {}).get('what', '')); is_('seen', m['ai']['at'] == [190, 137])
    bad, s, p = a.tool('screenshot'); is_('picture', p and p[0]['mimeType'] == 'image/jpeg' and '700×500' in s); bad, s, _ = a.tool('click', x=80, y=185); is_(s, not bad and '/two' in s)
    is_('password', a.tool('type', ref=5, text='x')[0:2] == (True, "That's a password. Ask the user to write it themselves in the browser, and go on once they say so.")); is_('gone', 'look' in a.tool('click', ref=99)[1])
    is_('chosen', not a.tool('choose', ref=4, choice='香蕉')[0]); s = a.tool('choose', ref=4, choice='梨')[1]; is_('no choice', '樱桃' in s and s.index('<page ') < s.index('樱桃')); is_('back', '测试网页' in a.tool('go', to='back')[1]); is_('own code', '42' in a.tool('run', code='return 42')[1])
    bad, s, _ = a.tool('open', address='https://example.com/x'); is_(s, not bad and 'example.com' in s); bad, s, _ = a.tool('run', code='return document.cookie'); is_(s, bad and 'only works' in s); w.do('go', to=URL + 'slow'); w.wait(lambda m: m.get('tabs') and m['tabs'][0]['url'].endswith('/slow')); is_('not while the old page is there', 'only works' in a.tool('run', code='1')[1]); is_('no words', a.tool('open', address='how to')[0] and a.tool('open', address='javascript:alert(1)')[0] and a.tool('open', address='chrome://settings')[0])
    a.tool('open', address=URL); bad, s, _ = a.tool('click', x=60, y=240); is_('told of it', '要继续吗' in s); is_('nothing else', a.tool('click', ref=2)[0]); is_('answered', not a.tool('answer', yes=False)[0])
    w.rest(.1); w.do('halt', on=True); w.wait(lambda m: m.get('halted')); bad, s, _ = a.tool('look'); is_(s, bad and 'taken over' in s); w.do('halt', on=False); w.wait(lambda m: m.get('halted') is False); is_('goes on', not a.tool('look')[0]); w.wait(lambda m: 'ai' in m and m['ai'] is None and not m['halted'], 6)
    w.rest(.1); a.tool('click', x=430, y=240); is_('its copies stay there', not any('copy' in m for m in w.rest(.3))); a.end(); w.end()
@test
def closing_and_opening_again():
    w = Web(); w.do('go', to=URL); w.wait(lambda m: m.get('sharp')); w.do('end'); v = Web(dir=w.dir, halted=True); v.do('go', to=URL); v.wait(lambda m: m.get('sharp')); w.p.wait(6)
    a = AI(v); bad, s, _ = a.tool('look'); is_('still stopped', bad and 'stopped you' in s); a.end(); v.end()
@test
def only_those_with_the_key():
    w = Web(); w.do('go', to=URL); w.wait(lambda m: m.get('sharp')); a = AI(w, 'wrong')
    is_('tools without it', a.ask('tools/list')['tools']); bad, s, _ = a.tool('look'); is_(s, bad and 'closed' in s); a.end()
    a = AI(w); is_('let in', not a.tool('look')[0]); w.end(); w.l.close(); bad, s, _ = a.tool('look'); is_(s, bad and "isn't open" in s); is_('still there', a.ask('ping') == {}); a.end()

bad = 0
for f in tests:
    if len(sys.argv) > 2 and sys.argv[2] not in f.__name__: continue
    t = time.time(); print(f'  {f.__name__.replace("_", " ")} ', end='', flush=True)
    try: f(); print(f'  ok {time.time() - t:.1f}s')
    except Exception as e: bad += 1; print(f'  FAILED line {[x.lineno for x in __import__("traceback").extract_tb(e.__traceback__)]} {type(e).__name__}: {e}')
sys.exit(bad > 0)
