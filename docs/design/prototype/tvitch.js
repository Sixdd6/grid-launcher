/* ------------------------------------------------------------------ itch.io
   itch.io in TV mode (docs/stores-itch-plan.md, Phase 4): the ItchStore card's design
   for a controller, complete in TV mode. Settings › Game stores › itch.io is a page:
   Sign in with itch.io (Start) opens itch.io in the web browser over TV mode and shows
   "Finish signing in on this computer's browser" until the browser is done; Use an API
   key instead is a page whose key is typed with the on-screen keyboard. The Library
   group, the Build choice and the game page follow the other stores. TV mode runs
   setup programs silently only (TVStores decision 24): a setup program with no silent
   mode fails with its reason and keeps the installer. Placeholder titles; the mark is
   a monogram tile, never itch.io's logo. */
STV.stores.itch = { id: 'itch', name: 'itch.io', mono: 'i', hue: 'hsl(0 75% 52%)', conn: 'ok', account: 'sam-plays', tool: 'ok', toolName: 'butler', toolPkg: 'butler', toolVer: '15.32.0', toolSize: '11 MB', license: 'MIT', src: 'github.com/itchio/butler', host: 'itch.io', folder: '/home/sam/Games/GRID/stores/itch', refreshed: '5 min ago', via: 'browser' };
STV.order.splice(STV.order.indexOf('steam'), 0, 'itch');
STV_BASE.itch = JSON.parse(JSON.stringify(STV.stores.itch));
STOREFRONT_ORDER.splice(STOREFRONT_ORDER.indexOf('romm'), 0, 'itch');
TRF_IDS.splice(TRF_IDS.indexOf('romm'), 0, 'itch');
S.folds['st-itch'] = (function () { try { var v = JSON.parse(localStorage.getItem(TRF_KEY) || '[]'); return !(Array.isArray(v) && v.indexOf('itch') >= 0); } catch (e) { return true; } })();
SNOBK.itch = 'itch.io games can\'t be backed up yet.';
var TIT_HIDDEN = '2 browser games (HTML5 or Flash), 1 macOS-only game, 1 page that isn\'t a game';
[
  { id: 'i1', s: 'itch', t: 'Moss Lantern', c: 'hsl(95 35% 32%)', inst: 1, os: 'linux', ver: '1.4.2', size: '610 MB', played: 'yesterday', ups: [{ n: 'moss-lantern-linux.zip', os: 'linux', ver: '1.4.2', size: '420 MB' }, { n: 'moss-lantern-win.zip', os: 'windows', ver: '1.4.2', size: '440 MB' }], up: 0 },
  { id: 'i2', s: 'itch', t: 'Tin Moon Diner', c: 'hsl(205 45% 34%)', inst: 1, os: 'windows', ver: '0.9', size: '1.4 GB', played: '5 days ago', setupRan: 1, ups: [{ n: 'TinMoonDiner-Setup-0.9.exe', os: 'windows', ver: '0.9', size: '950 MB', setup: 1 }], up: 0 },
  { id: 'i3', s: 'itch', t: 'Kiln & Kettle', c: 'hsl(18 50% 36%)', inst: 1, os: 'linux', ver: '1.0', upd: '1.1', size: '300 MB', played: '2 weeks ago', ups: [{ n: 'kiln-and-kettle-linux.tar.gz', os: 'linux', ver: '1.1', size: '230 MB' }], up: 0 },
  { id: 'i4', s: 'itch', t: 'Paper Fox Run', c: 'hsl(30 70% 40%)', size: '180 MB', ups: [{ n: 'paper-fox-run-linux.zip', os: 'linux', ver: '1.2', size: '180 MB' }, { n: 'paper-fox-run-linux-32bit.zip', os: 'linux', ver: '1.2', size: '170 MB', label: 'Linux build (32-bit)' }, { n: 'PaperFoxRun-win64.zip', os: 'windows', ver: '1.2', size: '200 MB' }] },
  { id: 'i5', s: 'itch', t: 'Glasswing', c: 'hsl(180 35% 30%)', size: '1.6 GB', ups: [{ n: 'Glasswing-Windows.zip', os: 'windows', ver: '2.0.3', size: '1.6 GB' }] },
  { id: 'i6', s: 'itch', t: 'Saltmarsh Radio', c: 'hsl(48 40% 34%)', size: '700 MB', ups: [{ n: 'SaltmarshRadio_Setup.exe', os: 'windows', ver: '1.3', size: '700 MB', setup: 1, nosilent: 1 }] },
  { id: 'i7', s: 'itch', t: 'Hollow Bell', c: 'hsl(265 30% 34%)', size: '310 MB', ups: [{ n: 'hollow-bell-linux.zip', os: 'linux', ver: '3.1', size: '310 MB' }, { n: 'HollowBell-Setup.exe', os: 'windows', ver: '3.1', size: '330 MB', setup: 1 }] }
].forEach(function (g) { g.builds = g.ups.map(function (u) { return u.os; }).filter(function (o, i, a) { return a.indexOf(o) === i; }); STV.games.push(g); });
function titDefault(g) { for (var i = 0; i < g.ups.length; i++) if (g.ups[i].os === 'linux') return i; return 0; }
function titLabel(u) { return u.os === 'linux' ? (u.label || 'Linux build') + ' · runs natively' : 'Windows build · runs with Proton'; }

/* ---- sign-in (the itch.io page) ---- */
var TIT = { err: null, keyErr: null, key: '', next: 'ok', keyNext: 'ok' };
var TIT_NEXT = [['ok', 'Works'], ['port', 'Port 41275 is busy'], ['denied', 'Denied in the browser'], ['timeout', 'Times out (5 minutes)'], ['net', 'Can\'t reach itch.io'], ['toolfail', 'butler download fails']];
var TIT_ERR = {
  port: 'itch.io sign-in needs port 41275, but another app is using it. Close that app and try again, or sign in with an API key.',
  denied: 'You didn\'t allow GRID on itch.io, so nothing changed. Try again, or sign in with an API key.',
  timeout: 'GRID stopped waiting after 5 minutes without hearing from the browser. Try again, or sign in with an API key.',
  net: 'Couldn\'t finish signing in: GRID couldn\'t reach itch.io. Check the connection and try again.',
  toolfail: 'Couldn\'t install butler, which itch.io sign-in needs: the download didn\'t match its checksum, so GRID deleted it. Try again.'
};
function titToolJob() { return DL.filter(function (d) { return d.skind === 'tool' && d.store === 'itch' && d.st === 'sactive'; })[0]; }
function titEnsureTool() { var s = sst('itch'); if (s.tool !== 'ok' && !titToolJob()) { s.tool = 'installing'; sQueue(null, 'tool', { t: 'butler', store: 'itch' }); } }
function titPage() {
  var s = sst('itch');
  push(rowsPage({
    title: 'itch.io', key: 'ip', h1: function () { return smark(s, 'lg') + ' itch.io'; },
    sub: function () { return s.conn === 'off' ? (sInst(s).length ? 'Not signed in · ' + plural(sInst(s).length, 'game') + ' installed here' : 'Not signed in') : 'Signed in as <b>' + esc(s.account) + '</b>'; },
    rows: function () {
      var R = [];
      if (s.conn !== 'ok') {
        if (s.conn === 'expired') R.push({ warn: 1, note: '<b>Your itch.io login expired.</b> Sign in again to see new games, install and update. Installed games still play.' });
        else R.push({ note: 'Sign in to itch.io to see the games you own in the Library and install them. GRID installs with butler (itch.io\'s own tool, MIT, ' + s.toolSize + '), which it downloads when you connect. Browser games (HTML5, Flash) and pages that aren\'t games don\'t show.' });
        if (TIT.err) R.push({ warn: 1, note: TIT_ERR[TIT.err] });
        R.push({ label: 'Use an API key instead', sub: 'Make a key on itch.io on any device, then type it here with the on-screen keyboard', fn: titKeyPage });
        R.push({ info: 1, label: 'Store tool', val: s.tool === 'ok' ? 'butler ' + s.toolVer + ' · installed' : titToolJob() ? 'Installing butler…' : 'Installs when you connect · ' + s.toolSize });
        R.push({ info: 1, label: 'License', sub: s.src, val: 'butler · MIT' });
        if (s.conn === 'off') return R;
      }
      R.push({ info: 1, label: 'Account', val: esc(s.account) });
      R.push({ info: 1, label: 'Signed in with', sub: 'butler keeps the login in GRID\'s data folder', val: s.via === 'key' ? 'An API key' : 'itch.io in the browser' });
      R.push({ info: 1, label: 'Games you own', val: s.loading ? '<span class="sspin"></span> Loading…' : sOf('itch').length + ' · ' + sInst(s).length + ' installed · updated ' + s.refreshed });
      R.push({ info: 1, label: 'Not shown', sub: TIT_HIDDEN + '. GRID lists only games it can install.', val: '4' });
      if (s.tool === 'ok') R.push({ info: 1, label: 'Store tool', val: 'butler ' + s.toolVer + ' · installed' });
      else R.push({ label: s.tool === 'failed' ? 'Couldn\'t install butler' : 'Store tool', sub: s.tool === 'failed' ? 'The download didn\'t match its checksum, so GRID deleted it' : s.tool === 'installing' ? 'Installing…' : 'Not installed · ' + s.toolSize, val: s.tool === 'failed' ? 'Try again' : 'Install', warn: 1, fn: function () { sTool(s); } });
      if (s.conn === 'ok') R.push({ info: 1, label: 'License', sub: s.src, val: 'butler · MIT' });
      R.push({ label: 'Install folder', sub: 'New itch.io installs go here', val: esc(s.folder), fn: function () { openBrowser({ title: 'Folder for new itch.io games', start: '/home/sam/Games', onPick: function (p) { s.folder = p; toast('New itch.io games install in ' + p); } }); } });
      if (s.conn === 'ok') R.push({ label: 'Show in Library', fn: function () { S.pages = []; S.tab = 'library'; S.libRail = 'st:itch:inst'; S.folds['st-itch'] = true; TABS.library._k = 'r-st:itch:inst'; rJump(); } });
      R.push({ label: 'Refresh games', fn: function () { sLoad(s); } });
      R.push({ label: 'Disconnect…', danger: 1, fn: function () { confirmBox({ title: 'Disconnect itch.io?', body: 'GRID signs butler out of itch.io and deletes butler and its files, your itch.io login with them, from this computer. ' + (sInst(s).length ? 'The ' + sInst(s).length + ' installed games stay and still play; they can\'t install or update until you connect again.' : ''), ok: 'Disconnect', danger: 1, fn: function () { s.conn = 'off'; s.tool = 'missing'; toast('itch.io disconnected', { s: 'Its login and butler were deleted; installed games stay.' }); pop(); } }); } });
      return R;
    },
    main: function () { return s.conn === 'ok' ? null : { label: TIT.err && TIT.err !== 'port' ? 'Try again' : 'Sign in with itch.io', summary: 'Opens itch.io in the web browser', fn: titStart }; },
    mainHint: 'Sign in'
  }));
}
/* Start, or the main button: port busy stops here; otherwise the browser opens over TV
   mode and the waiting screen shows until it comes back. */
function titStart() {
  TIT.err = null;
  if (TIT.next === 'port') { TIT.err = 'port'; toast('itch.io sign-in can\'t start', { err: 1, s: 'Port 41275 is in use by another app.' }); repaint(); return; }
  titEnsureTool();
  toast('Opening itch.io in the browser…', { s: 'It opens over TV mode.' });
  var done = false;
  push({
    title: 'Sign in to itch.io', titWait: 1,
    render: function () {
      var s = sst('itch'), tj = titToolJob();
      return '<div class="playing tit-wait"><div class="box">' + smark(s, 'lg') +
        '<h1>Finish signing in on this computer\'s browser</h1>' +
        '<p>GRID opened itch.io in your web browser, over TV mode. Sign in there and allow GRID. This screen moves on by itself when you\'re done.</p>' +
        '<p class="note">The browser needs a mouse and keyboard. No mouse or keyboard nearby? Use an API key instead: you type it here with the on-screen keyboard.</p>' +
        '<p class="tit-spin"><span class="sspin"></span> Waiting for the browser…</p>' +
        (s.tool !== 'ok' ? '<p class="note">' + (tj ? 'Installing butler (' + s.toolSize + ') meanwhile · ' + tj.pct + '%' : 'butler ' + s.toolVer + ' · installed') + '</p>' : '') +
        '<div class="btns" data-nav="h"><button class="btn" data-f data-k="tw-key" data-a="titWaitKey" data-al="Select">Use an API key instead</button><button class="btn" data-f data-k="tw-x" data-a="titWaitCancel" data-al="Cancel" data-autofocus>Cancel</button>' +
        '<button class="btn proto" data-f data-k="tw-ok" data-a="titWaitFinish" data-al="Select">Prototype: finish in the browser</button></div></div></div>';
    },
    hints: function () { return []; },
    onClose: function () { if (!done) toast('itch.io sign-in cancelled'); },
    finish: function () { done = true; }
  });
}
function titWaitTop() { var p = S.pages[S.pages.length - 1]; return p && p.titWait ? p : null; }
ACT.titWaitCancel = function () { if (titWaitTop()) pop(); };
ACT.titWaitKey = function () { var p = titWaitTop(); if (p) { p.finish(); pop(); } titKeyPage(); };
ACT.titWaitFinish = function () {
  var p = titWaitTop(); if (!p) return; p.finish(); pop();
  var s = sst('itch'), r = TIT.next;
  if (r === 'ok') { titConnected('browser'); return; }
  TIT.err = r;
  if (r === 'toolfail') { var tj = titToolJob(); if (tj) DL.splice(DL.indexOf(tj), 1); s.tool = 'failed'; }
  toast(r === 'denied' ? 'itch.io sign-in was denied' : r === 'timeout' ? 'Stopped waiting for itch.io sign-in' : r === 'net' ? 'Couldn\'t sign in to itch.io' : 'Couldn\'t install butler', { err: 1, s: r === 'denied' ? 'GRID wasn\'t allowed on itch.io.' : r === 'timeout' ? 'Nothing came back from the browser in 5 minutes.' : r === 'net' ? 'itch.io didn\'t answer.' : 'Its download didn\'t match its checksum.', act: ['Try again', titStart] });
  repaint();
};
function titConnected(via) {
  var s = sst('itch'), was = s.conn, tj = titToolJob();
  if (tj) { tj.st = 'done'; tj.line = 'Installed · ' + s.toolVer; }
  s.tool = 'ok'; s.conn = 'ok'; s.via = via; TIT.err = null; TIT.keyErr = null; TIT.key = '';
  toast((was === 'expired' ? 'Signed in to itch.io as ' : 'Connected to itch.io as ') + s.account);
  sLoad(s);
}
/* The API key page: the key is typed with the on-screen keyboard (masked). */
function titKeyPage() {
  var busy = false;
  push(rowsPage({
    title: 'itch.io API key', key: 'ik', h1: function () { return smark(sst('itch'), 'lg') + ' itch.io API key'; },
    sub: function () { return 'Make one on itch.io, on any device: Settings › API keys › Generate new API key. Then enter it here.'; },
    rows: function () {
      var R = [{ label: 'API key', sub: 'butler keeps it in GRID\'s data folder. Disconnect deletes it.', val: TIT.key ? '••••••••' + esc(TIT.key.slice(-4)) : '<i>Not set</i>', al: 'Type', fn: function () { openOSK({ title: 'itch.io API key', mask: 1, onDone: function (v) { TIT.key = v; TIT.keyErr = null; repaint(); } }); } }];
      if (busy) R.push({ note: '<span class="sspin"></span> Checking the key with itch.io…' });
      else if (TIT.keyErr === 'bad') R.push({ warn: 1, note: 'itch.io didn\'t accept that key. Check that you entered all of it, or make a new one.' });
      else if (TIT.keyErr === 'net') R.push({ warn: 1, note: 'Couldn\'t reach itch.io. Check the connection and try again.' });
      R.push({ label: 'Prototype: next key', sub: 'Accepted, not accepted, or itch.io can\'t be reached', val: { ok: 'Accepted', bad: 'Not accepted', net: 'Can\'t reach itch.io' }[TIT.keyNext], fn: function () { TIT.keyNext = { ok: 'bad', bad: 'net', net: 'ok' }[TIT.keyNext]; repaint(); } });
      return R;
    },
    main: function () {
      if (busy) return { label: 'Connecting…', disabled: 1, why: 'GRID is checking the key with itch.io.' };
      if (!TIT.key.trim()) return { label: 'Connect', disabled: 1, why: 'Enter your API key first.' };
      return { label: 'Connect', fn: function () {
        busy = true; TIT.keyErr = null; titEnsureTool(); repaint();
        setTimeout(function () {
          busy = false;
          if (TIT.keyNext === 'ok') { S.pages = S.pages.filter(function (p) { return p.title !== 'itch.io API key'; }); titConnected('key'); render(); return; }
          TIT.keyErr = TIT.keyNext;
          toast(TIT.keyNext === 'bad' ? 'itch.io didn\'t accept that key' : 'Couldn\'t reach itch.io', { err: 1, s: TIT.keyNext === 'bad' ? 'Check that you entered all of it, or make a new one.' : 'Check the connection and try again.' });
          repaint();
        }, 900);
      } };
    },
    mainHint: 'Connect'
  }));
}
/* Settings › Game stores › itch.io, Connect itch.io…, Sign in again… and the welcome's
   itch.io row all open the itch.io page. */
var titStorePage = sStorePage;
sStorePage = function (s) { if (s.id === 'itch') return titPage(); return titStorePage(s); };
var titLogin = sLogin;
sLogin = function (s) { if (s.id === 'itch') return titPage(); return titLogin(s); };

/* ---- the install page: Build, then the options ---- */
var titInstall = sInstallPage;
sInstallPage = function (g) {
  if (g.s !== 'itch') return titInstall(g);
  var s = sst('itch'), F = { up: titDefault(g), compat: STV.compat, folder: s.folder + '/' + g.t.replace(/[^A-Za-z0-9]+/g, '') };
  push(rowsPage({
    title: 'Install ' + g.t, key: 'ii',
    h1: function () { return 'Install ' + esc(g.t); }, sub: function () { return 'itch.io · ' + g.ups[F.up].size + ' download'; },
    rows: function () {
      var R = [{ heading: 'Build' }], u = g.ups[F.up];
      if (g.ups.length > 1) {
        g.ups.forEach(function (x, i) { R.push({ radio: F.up === i, al: 'Choose', label: esc(titLabel(x)) + (i === titDefault(g) ? ' <span class="muted">· recommended</span>' : ''), sub: esc(x.n) + ' · v' + x.ver + ' · ' + x.size + (x.setup ? ' · setup program' : ''), fn: function () { F.up = i; repaint(); } }); });
        R.push({ note: 'Soundtracks, art books and other files that aren\'t the game aren\'t listed.' });
      } else R.push({ info: 1, label: esc(titLabel(u)), sub: esc(u.n) + ' · v' + u.ver + (u.setup ? ' · setup program' : ''), val: u.size });
      if (u.setup) R.push({ note: 'This build is a setup program. GRID downloads it, then runs it silently under ' + esc(F.compat) + ' and adds the game when it finishes. If it can\'t run silently, the install stops and says why; the downloaded setup program is kept.' });
      R.push({ heading: 'Options' });
      if (u.os === 'windows') R.push({ label: 'Compatibility tool', sub: 'The default from Settings › Systems › Windows', val: esc(F.compat), fn: function () { openSheet({ title: 'Compatibility tool', items: ['GE-Proton9-20', 'Proton 9.0 (Steam)', 'System Wine'].map(function (t) { return { label: t, checked: F.compat === t, fn: function () { F.compat = t; repaint(); } }; }) }); } });
      R.push({ label: 'Install folder', sub: 'The default for itch.io games is in Settings › Game stores', val: esc(F.folder), fn: function () { openBrowser({ title: 'Install ' + g.t + ' in', start: '/home/sam/Games', onPick: function (p) { F.folder = p + '/' + g.t.replace(/[^A-Za-z0-9]+/g, ''); } }); } });
      return R;
    },
    main: function () { var u = g.ups[F.up]; return { label: 'Install', summary: u.size + ' to download · 412 GB free on /home', fn: function () {
      pop(); var d = sQueue(g, 'install', { os: u.os }); d.setup = u.setup; d.nosilent = u.nosilent; d.up = F.up;
      toast(g.t + ' added to download queue', { act: ['Open Downloads', function () { S.pages = []; S.tab = 'downloads'; render(); }] });
    } }; },
    mainHint: 'Install'
  }));
};
/* Downloads: the download, then the silent run; no silent mode fails with its reason. */
var titLine = sLine;
sLine = function (d) { if (d.store === 'itch' && d.setup && d.st === 'sactive' && d.pct >= 60) return 'Running the setup program silently · ' + Math.round((d.pct - 60) / 40 * 100) + '%'; return titLine(d); };
var titFinish = sFinish;
sFinish = function (d) {
  var g = d.sgid && sG(d.sgid);
  titFinish(d);
  if (!g || g.s !== 'itch' || d.skind !== 'install') return;
  g.up = d.up || 0; g.ver = g.ups[g.up].ver; g.os = g.ups[g.up].os;
  if (d.setup) { g.setupRan = 1; d.line = 'Installed · ran its setup program'; }
};
setInterval(function () {
  /* The waiting screen's butler line moves while butler downloads. */
  if (titWaitTop() && titToolJob() && !S.layers.length) repaint();
  DL.forEach(function (d) {
    if (d.store !== 'itch' || !d.nosilent || d.st !== 'sactive' || d.pct < 62) return;
    d.st = 'failed'; d.noSilent = 1;
    d.line = 'Failed · This setup program has no silent mode, and TV mode installs silently only. The setup program was kept.';
    toast('Couldn\'t install ' + d.t + ' silently', { err: 1, s: 'Its setup program has no silent mode.' });
    if (!S.layers.length) repaint();
  });
}, 400);
var titDlrow = ACT.dlrow;
ACT.dlrow = function (el) {
  var d = DL.filter(function (x) { return x.id === el.dataset.id; })[0];
  if (!d || !d.noSilent) return titDlrow(el);
  var g = sG(d.sgid);
  openSheet({ title: d.t, sub: 'itch.io · This setup program has no silent mode, and TV mode installs silently only.', items: [
    { label: 'Delete setup program', danger: 1, fn: function () { sDeleteInstaller(d); } },
    { label: 'Dismiss', fn: function () { DL.splice(DL.indexOf(d), 1); renderStage(); restoreFocus(); } },
    { label: 'Open ' + g.t, fn: function () { push(sdetails(g)); } }] });
};

/* ---- the game page: build lines, no Verify, why it can't be backed up ---- */
var titDetails = sdetails;
sdetails = function (g, drv) {
  var p = titDetails(g, drv); if (g.s !== 'itch') return p;
  var r = p.render;
  p.render = function () {
    var h = r.apply(this, arguments), up = g.ups[g.inst ? g.up || 0 : titDefault(g)];
    h = h.replace(/<button class="btn" data-f data-k="sd-sverify"[^>]*>Verify and repair<\/button>/, '');
    var line = g.inst ? (g.os === 'linux' ? 'Runs natively · <b>Linux build</b>' : '<b>Windows build</b> · runs with Proton') + (g.setupRan ? '<br>Installed with its setup program' : '')
      : esc(titLabel(up)).replace(/^(.*?) ·/, '<b>$1</b> ·') + (g.ups.length > 1 ? '<br>' + g.ups.length + ' builds to choose from' : '');
    h = h.replace(/Runs natively · <b>Linux version<\/b>|Runs through <b>[^<]*<\/b> · Windows version|Has a <b>Linux version<\/b>|Windows only · runs through <b>[^<]*<\/b>/, line);
    h = h.replace('<dt>Size</dt>', '<dt>Build</dt><dd>' + esc(up.n) + '</dd></div><div><dt>Size</dt>');
    return h;
  };
  return p;
};

/* ---- Available: how many entries GRID hides ---- */
var titPaint = libPaint;
libPaint = function () {
  titPaint();
  var v = sView(); if (!v || v.s.id !== 'itch' || v.inst || sBlock(v.s)) return;
  var row = $('lib-h') && $('lib-h').querySelector('.vh-row .chip'); if (row) row.insertAdjacentHTML('afterend', '<span class="chip">4 not shown</span>');
};

/* ---- prototype: itch.io states and the next sign-in, from the Menu ---- */
function titStateSheet() {
  var set = function (fn) { return function () { var b = JSON.parse(JSON.stringify(STV_BASE.itch)), s = sst('itch'); Object.keys(b).forEach(function (k) { s[k] = b[k]; }); delete s.loading; TIT.err = null; fn(s); repaint(); }; };
  openSheet({ title: 'Show an itch.io state', sub: 'Prototype only', items: [
    { label: 'Connected', fn: set(function () {}) },
    { label: 'Not connected (installed games stay)', fn: set(function (s) { s.conn = 'off'; s.tool = 'missing'; }) },
    { label: 'Login expired', fn: set(function (s) { s.conn = 'expired'; }) },
    { label: 'Loading owned games', fn: set(function (s) { s.loading = true; }) },
    { label: 'butler not installed', fn: set(function (s) { s.tool = 'missing'; }) },
    { label: 'butler install failed', fn: set(function (s) { s.tool = 'failed'; }) }] });
}
function titNextSheet() {
  openSheet({ title: 'The next itch.io sign-in', sub: 'Prototype only', items: TIT_NEXT.map(function (x) { return { label: x[1], checked: TIT.next === x[0], fn: function () { TIT.next = x[0]; } }; }) });
}
var titGuide = guideMenu;
guideMenu = function () {
  titGuide();
  var L = S.layers[S.layers.length - 1], box = L && L.el.querySelector('.guide'); if (!box || !L.gp) return;
  [['Show: Settings › Game stores › itch.io', function () { ACT.sgoset(); titPage(); }], ['Show: an itch.io state…', titStateSheet], ['Show: the next itch.io sign-in…', titNextSheet]].forEach(function (it) {
    var i = L.gp.push(it) - 1; box.insertAdjacentHTML('beforeend', '<button class="opt" data-f data-k="gp' + i + '" data-gp="' + i + '">' + esc(it[0]) + '</button>');
  });
};
/* The card opens on Library › itch.io › Available, with a Paper Fox Run install queued
   behind the running GOG install. */
function titBoot() {
  rBoot();
  DL.push({ id: 'it1', sgid: 'i4', t: 'Paper Fox Run', store: 'itch', skind: 'install', kind: '', st: 'squeued', pct: 0, os: 'linux', up: 0 });
  DL.push({ id: 'it2', t: 'Moss Lantern', store: 'itch', skind: 'update', kind: 'Update', st: 'done', line: 'Updated to 1.4.2' });
  S.pages = []; S.tab = 'library'; S.libRail = 'st:itch:avail'; S.folds['st-itch'] = true; TABS.library._k = 'r-st:itch:avail'; rJump();
}
