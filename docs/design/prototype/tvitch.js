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
      if (s.conn === 'ok' && s.via !== 'key') R.push({ label: 'Use an API key', sub: 'Collections need an API key. Your games and installs stay as they are.', fn: titKeyPage });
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
/* ---- Collections (designed 2026-11-29): the ItchStore card's Collections for a
   controller. In the itch.io folder, a **Collections** row under Installed and
   Available, its collections nested under it. Focus on Collections shows the overview
   (one tile per collection); A opens and closes the nested list, Right goes into the
   overview. A collection shows its games in the grid. **LT** shows or hides games you
   don't own (the header chip says which); off by default, one switch for every
   collection. A browser sign-in shows a note with **Use an API key**, which opens the
   itch.io API key page (on-screen keyboard). ---- */
[
  { id: 'x1', t: 'Pebble Post', c: 'hsl(140 30% 34%)', free: 1, size: '140 MB', ups: [{ n: 'pebble-post-linux.zip', os: 'linux', ver: '1.0', size: '90 MB' }] },
  { id: 'x2', t: 'Lumen Drift', c: 'hsl(220 40% 36%)', unowned: 1, size: '1.1 GB', ups: [] },
  { id: 'x4', t: 'Quiet Orchard', c: 'hsl(80 30% 32%)', unowned: 1, size: '700 MB', ups: [] },
  { id: 'x5', t: 'Two Moons Jam', c: 'hsl(300 25% 34%)', free: 1, size: '70 MB', ups: [{ n: 'TwoMoons-win.zip', os: 'windows', ver: 'jam', size: '50 MB' }] },
  { id: 'x6', t: 'Lighthouse 48', c: 'hsl(190 35% 30%)', free: 1, size: '160 MB', ups: [{ n: 'lighthouse48-linux.tar.gz', os: 'linux', ver: '1.1', size: '120 MB' }, { n: 'lighthouse48-win.zip', os: 'windows', ver: '1.1', size: '130 MB' }] },
  { id: 'x7', t: 'Copper Tide', c: 'hsl(25 45% 34%)', unowned: 1, size: '900 MB', ups: [] },
  { id: 'x8', t: 'Velvet Static', c: 'hsl(340 35% 34%)', unowned: 1, size: '1.7 GB', ups: [] },
  { id: 'x9', t: 'Snowline', c: 'hsl(205 20% 42%)', unowned: 1, size: '550 MB', ups: [] }
].forEach(function (g) { g.s = 'itch'; g.extra = 1; g.builds = g.ups.map(function (u) { return u.os; }).filter(function (o, i, a) { return a.indexOf(o) === i; }); STV.games.push(g); });
/* Installed and Available hold the games you own (and free ones you installed). */
sOf = function (sid) { return STV.games.filter(function (g) { return g.s === sid && (!g.extra || g.inst); }); };
var TIT_COLS = [
  { id: 'c1', t: 'Cozy picks', items: ['i1', 'i4', 'x1', 'x2', 'i3', 'x4'], hidden: 3 },
  { id: 'c2', t: 'Game jam gems', items: ['x5', 'x6', 'i5', 'x7'], hidden: 2 },
  { id: 'c3', t: 'Wishlist', items: ['x2', 'x8', 'x9'], hidden: 0 },
  { id: 'c4', t: 'Sound kits', items: [], hidden: 5 },
  { id: 'c5', t: 'Play later', items: [], hidden: 0 }
].sort(function (a, b) { return a.t.localeCompare(b.t); });
/* list: '' | 'loading' | 'none' | 'fail'; one: '' | 'loading' | 'fail'; unowned: LT */
TIT.col = { list: '', one: '', unowned: false };
STV_BASE.itch.via = 'key'; sst('itch').via = 'key';
var TIT_FOLD = 'itch:collections';
S.folds['itch-cols'] = (function () { try { var v = JSON.parse(localStorage.getItem(TRF_KEY) || '[]'); return !(Array.isArray(v) && v.indexOf(TIT_FOLD) >= 0); } catch (e) { return true; } })();
function titFoldSave() {
  try { var v = JSON.parse(localStorage.getItem(TRF_KEY) || '[]'); if (!Array.isArray(v)) v = []; v = v.filter(function (x) { return x !== TIT_FOLD; }); if (!S.folds['itch-cols']) v.push(TIT_FOLD); localStorage.setItem(TRF_KEY, JSON.stringify(v)); } catch (e) { /* this session only */ }
}
function titCol(id) { return TIT_COLS.filter(function (c) { return c.id === id; })[0]; }
function titColsKey() { return sst('itch').via === 'key'; }
function titColAll(c) { return c.items.map(sG); }
function titColShown(c) { return titColAll(c).filter(function (g) { return TIT.col.unowned || !g.unowned; }); }
function titColUnowned(c) { return titColAll(c).filter(function (g) { return g.unowned; }).length; }
function titColView() {
  var r = S.libRail || ''; if (r === 'st:itch:cols') return { all: 1 };
  var m = /^st:itch:col:(\w+)$/.exec(r); return m ? { c: titCol(m[1]) } : null;
}
function titColFix() {
  var v = titColView(); if (!v) return;
  if (sst('itch').conn !== 'ok') { S.libRail = 'st:itch:inst'; return; }
  if ((v.c && (!titColsKey() || TIT.col.list)) || (!v.c && !v.all)) S.libRail = 'st:itch:cols';
}

/* ---- the rail ---- */
var titRailX = libRailHTML;
libRailHTML = function () {
  titColFix();
  var h = titRailX(), at = h.indexOf('data-key="st:itch:avail"');
  if (at < 0 || sst('itch').conn !== 'ok') return h;
  var end = h.indexOf('</button>', at) + 9, v = titColView(), key = titColsKey(), L = TIT.col.list, can = key && !L, open = S.folds['itch-cols'] !== false;
  var holds = v && v.c && !open, sel = (v && v.all) || holds;
  var n = !key ? '' : L === 'loading' ? '<span class="n"><span class="sspin"></span></span>' : L === 'fail' ? '<span class="n warn">!</span>' : '<span class="n">' + (L === 'none' ? 0 : TIT_COLS.length) + '</span>';
  var row = '<button class="ri sub tit-colrow' + (sel ? ' sel' : '') + (holds ? ' holds' : '') + '" data-f data-k="r-st:itch:cols" data-onfocus="titColRow" data-key="st:itch:cols"' +
    (can ? ' data-a="titColFold" data-al="' + (open ? 'Close' : 'Open') + '" aria-expanded="' + open + '"' : ' data-a="railOpen" data-al="Open"') + (holds ? ' data-holds-sel' : '') + '>' +
    '<span class="chev' + (can && open ? ' open' : '') + '">' + (can ? gIcon('chevronRight', 14) : '') + '</span>Collections' + (holds ? '<span class="holds">· ' + esc(v.c.t) + '</span>' : '') + n + '</button>';
  if (can && open) row += TIT_COLS.map(function (c) { var k = 'st:itch:col:' + c.id; return railItem(k, esc(c.t), titColShown(c).length, S.libRail === k, 'lib').replace('class="ri', 'class="ri sub tit-colsub'); }).join('');
  return h.slice(0, end) + row + h.slice(end);
};
/* Focus on Collections shows the overview, except when its closed list holds the
   collection you're in (B / Left into the rail lands there and keeps the view). */
ONF.titColRow = function (el) { if (el.hasAttribute('data-holds-sel')) return; ONF.lib(el); };
ACT.titColFold = function () { S.folds['itch-cols'] = !S.folds['itch-cols']; titFoldSave(); repaint(); };
var titMove = move;
move = function (dir) { if (dir === 'right' && cur && cur.classList.contains('tit-colrow')) { ACT.railOpen(); return; } return titMove(dir); };

/* ---- the overview and a collection ---- */
function titColTile(c) {
  var all = titColAll(c), shown = titColShown(c), un = titColUnowned(c);
  var strip = all.slice(0, 4).map(function (g) { return '<i style="background:' + g.c + '"></i>'; }).join('');
  return '<button class="tit-tile" data-f data-k="tc-' + c.id + '" data-a="titOpenCol" data-id="' + c.id + '" data-al="Open"><span class="tit-strip' + (strip ? '' : ' none') + '">' + (strip || smark(sst('itch'), 'lg')) + '</span>' +
    '<b>' + esc(c.t) + '</b><span class="muted">' + plural(shown.length, 'game') + (!TIT.col.unowned && un ? ' · ' + un + ' you don\'t own' : '') + (c.hidden ? ' · ' + c.hidden + ' not shown' : '') + '</span></button>';
}
function titColPaint(v) {
  var s = sst('itch'), h = $('lib-h'), grid = $('lib-grid');
  var st = function (o) { return '<div class="sstate' + (o.tone ? ' ' + o.tone : '') + '">' + smark(s, 'lg') + '<h2>' + o.h + '</h2><p>' + o.p + '</p>' + (o.b ? '<div class="btns" data-nav="h">' + o.b + '</div>' : '') + '</div>'; };
  var B = function (lab, a, pri) { return '<button class="btn' + (pri ? ' pri' : '') + '" data-f data-k="tcb-' + a + '" data-a="' + a + '">' + lab + '</button>'; };
  h.className = 'vh two';
  if (v.all) {
    var L = titColsKey() ? TIT.col.list : 'browser';
    h.innerHTML = '<div class="vh-top"><h1>itch.io <span class="muted">· Collections</span></h1><span class="cnt">' + (L === 'loading' ? 'Your collections · loading' : L === '' ? plural(TIT_COLS.length, 'collection') + ' · updated ' + s.refreshed : L === 'none' ? 'No collections · updated ' + s.refreshed : 'Your collections on itch.io') + '</span></div>' +
      '<div class="vh-row" data-nav="h"><span class="sp"></span>' + (L === '' || L === 'none' ? '<button class="btn" data-f data-k="tch-ref" data-a="titColRefresh" data-al="Refresh">Refresh</button>' : '') + '</div>';
    if (L === 'browser') { grid.innerHTML = st({ h: 'Collections need an API key', p: 'You signed in to itch.io in the browser, and itch.io shares collections only with an API key. Switch to an API key to see your collections here; you type it with the on-screen keyboard. Your games and installs stay as they are.', b: B('Use an API key', 'titColKey', 1) }); return; }
    if (L === 'loading') { grid.innerHTML = '<p class="note" style="grid-column:1/-1;margin:0"><span class="sspin"></span> Loading your itch.io collections…</p><div class="tit-tiles"><i class="tit-tile sk"></i><i class="tit-tile sk"></i><i class="tit-tile sk"></i></div>'; return; }
    if (L === 'none') { grid.innerHTML = st({ h: 'No collections yet', p: 'Collections are lists of games you make on itch.io, on any device. Make one there and it shows here after a refresh.', b: B('Refresh', 'titColRefresh', 1) }); return; }
    if (L === 'fail') { grid.innerHTML = st({ tone: 'err', h: 'Couldn\'t load your collections', p: 'GRID couldn\'t reach itch.io. Check the connection and try again.', b: B('Retry', 'titColRefresh', 1) }); return; }
    grid.innerHTML = '<div class="tit-tiles">' + TIT_COLS.map(titColTile).join('') + '</div>';
    return;
  }
  var c = v.c, all = titColAll(c), shown = titColShown(c), un = titColUnowned(c), one = TIT.col.one;
  var list = shown.filter(function (g) { return !S.libQ || g.t.toLowerCase().indexOf(S.libQ.toLowerCase()) >= 0; });
  var cnt = one === 'loading' ? 'Loading…' : one === 'fail' ? 'An itch.io collection' : TIT.col.unowned ? plural(shown.length, 'game') + (un ? ' · ' + un + ' you don\'t own' : '') + ' · updated ' + s.refreshed : plural(shown.length, 'game') + ' you can install · updated ' + s.refreshed;
  h.innerHTML = '<div class="vh-top"><h1>' + esc(c.t) + ' <span class="muted">· itch.io collection</span></h1><span class="cnt">' + cnt + '</span></div><div class="vh-row" data-nav="h">' +
    (c.hidden && !one ? '<span class="chip">' + c.hidden + ' not shown</span>' : '') + (S.libQ ? '<span class="chip">Search: <b>' + esc(S.libQ) + '</b></span>' : '') + '<span class="sp"></span>' +
    (!one ? '<button class="btn" data-f data-k="tch-ref" data-a="titColRefresh" data-al="Refresh">Refresh</button>' : '') +
    '<span class="chip">' + gl('LT') + ' Games you don\'t own: <b>' + (TIT.col.unowned ? 'Shown' : 'Hidden') + '</b></span><span class="chip">' + gl('Y') + ' Search</span></div>';
  if (one === 'loading') { grid.innerHTML = '<p class="note" style="grid-column:1/-1;margin:0"><span class="sspin"></span> Loading ' + esc(c.t) + '…</p><div class="sskel"><i></i><i></i><i></i><i></i><i></i></div>'; return; }
  if (one === 'fail') { grid.innerHTML = st({ tone: 'err', h: 'Couldn\'t load ' + esc(c.t), p: 'GRID couldn\'t reach itch.io. Check the connection and try again.', b: B('Retry', 'titColRefresh', 1) }); return; }
  if (!all.length) { grid.innerHTML = c.hidden ? st({ h: 'No games in ' + esc(c.t), p: 'It holds ' + plural(c.hidden, 'item') + ' that aren\'t games GRID can install, like assets or books.' }) : st({ h: esc(c.t) + ' is empty', p: 'Add games to it on itch.io, on any device. They show here after a refresh.', b: B('Refresh', 'titColRefresh') }); return; }
  if (!shown.length) { grid.innerHTML = st({ h: 'No games here you can install', p: esc(c.t) + ' has ' + plural(un, 'game') + ' you don\'t own. Press ' + gl('LT') + ' to show ' + (un === 1 ? 'it' : 'them') + ' and buy on itch.io.', b: B('Show games you don\'t own', 'titShowUn', 1) }); return; }
  grid.innerHTML = list.length ? list.map(function (g) { return scover(g); }).join('') : '<div class="empty"><h2>No games in ' + esc(c.t) + ' match “' + esc(S.libQ) + '”</h2>Press ' + gl('Y') + ' to change the search.</div>';
}
var titPaintX = libPaint;
libPaint = function () { titColFix(); var v = titColView(); if (v) { titColPaint(v); return; } titPaintX(); };
var titHintsX = TABS.library.hints, titLtX = TABS.library.lt, titYX = TABS.library.y;
TABS.library.hints = function (el) {
  var v = titColView(); if (!v) return titHintsX(el);
  if (v.all || TIT.col.one || !v.c.items.length) return [];
  return [['Y', 'Search'], ['LT', TIT.col.unowned ? 'Hide games you don\'t own' : 'Show games you don\'t own']];
};
function titToggleUn() { TIT.col.unowned = !TIT.col.unowned; toast(TIT.col.unowned ? 'Showing games you don\'t own' : 'Hiding games you don\'t own'); repaint(); }
TABS.library.lt = function () { var v = titColView(); if (!v) return titLtX && titLtX(); if (v.c && !TIT.col.one && v.c.items.length) titToggleUn(); };
TABS.library.y = function () { var v = titColView(); if (v && (v.all || TIT.col.one || !v.c.items.length)) return; titYX(); };

/* ---- cards: Free, Not owned; A on a game you don't own opens its itch.io page ---- */
var titQuickX = sQuick;
sQuick = function (g) { if (g.unowned) return null; return titQuickX(g); };
var titCoverX = scover;
scover = function (g, o) {
  var h = titCoverX(g, o); if (g.s !== 'itch' || !titColView()) return h;
  if (g.unowned) return h.replace('data-al="Details"', 'data-al="Buy on itch.io"').replace('class="cv', 'class="cv tit-un').replace('<span class="cv-art">', '<span class="cv-art"><span class="tag tnot">NOT OWNED</span>');
  if (g.free && !g.inst && !sJob(g)) return h.replace('<span class="cv-art">', '<span class="cv-art"><span class="tag tfree">FREE</span>');
  return h;
};
var titDetX = ACT.sdetails;
ACT.sdetails = function (el) {
  var g = sG(el.dataset.sid);
  if (g && g.unowned) { toast('Opening ' + g.t + ' on itch.io in the browser…', { s: 'It opens over TV mode.' }); return; }
  titDetX(el);
};
var titDetPage = sdetails;
sdetails = function (g, drv) {
  var p = titDetPage(g, drv); if (!g.free || g.inst) return p;
  var r = p.render; p.render = function () { var h = r.apply(this, arguments); return h.replace(/(<b>(Linux|Windows) build<\/b>)/, 'Free on itch.io · installs without buying it<br>$1'); };
  return p;
};

/* ---- actions ---- */
ACT.titOpenCol = function (el) { S.folds['itch-cols'] = true; titFoldSave(); TIT.col.one = ''; S.libRail = 'st:itch:col:' + el.dataset.id; S.libQ = ''; TABS.library._k = 'r-' + S.libRail; rJump(); ACT.railOpen(); };
ACT.titColRefresh = function () {
  var v = titColView(), all = v && v.all; if (all) TIT.col.list = 'loading'; else TIT.col.one = 'loading';
  repaint();
  setTimeout(function () { if (all) TIT.col.list = ''; else TIT.col.one = ''; sst('itch').refreshed = 'just now'; repaint(); }, 1400);
};
ACT.titShowUn = function () { TIT.col.unowned = true; repaint(); };
ACT.titColKey = function () { titKeyPage(); };
/* An API key replacing a browser sign-in says so, and offers the collections. */
var titConnectedX = titConnected;
titConnected = function (via) {
  var s = sst('itch');
  if (s.conn !== 'ok') return titConnectedX(via);
  s.via = via; TIT.err = null; TIT.keyErr = null; TIT.key = ''; TIT.col.list = '';
  /* From the Collections note: back on Collections, now with the collections. */
  if (titColView()) TABS.library._k = 'r-st:itch:cols';
  toast('itch.io now uses your API key', { s: 'Your collections show in the Library.', act: ['Show', function () { S.pages = []; S.tab = 'library'; S.libRail = 'st:itch:cols'; S.folds['st-itch'] = true; TABS.library._k = 'r-st:itch:cols'; rJump(); }] });
};
/* Prototype: the collections' states, from the Menu. */
function titColStateSheet() {
  var set = function (fn) { return function () { var s = sst('itch'); s.via = 'key'; TIT.col.list = ''; TIT.col.one = ''; fn(s); repaint(); }; };
  openSheet({ title: 'Show an itch.io collections state', sub: 'Prototype only', items: [
    { label: 'Normal', fn: set(function () {}) },
    { label: 'Loading collections', fn: set(function () { TIT.col.list = 'loading'; }) },
    { label: 'No collections', fn: set(function () { TIT.col.list = 'none'; }) },
    { label: 'Signed in with the browser', fn: set(function (s) { s.via = 'browser'; }) },
    { label: 'Collections can\'t load', fn: set(function () { TIT.col.list = 'fail'; }) },
    { label: 'This collection is loading', fn: set(function () { TIT.col.one = 'loading'; }) },
    { label: 'This collection can\'t load', fn: set(function () { TIT.col.one = 'fail'; }) }] });
}
var titGuideX = guideMenu;
guideMenu = function () {
  titGuideX();
  var L = S.layers[S.layers.length - 1], box = L && L.el.querySelector('.guide'); if (!box || !L.gp) return;
  [['Show: Library › itch.io › Collections', function () { S.pages = []; S.tab = 'library'; S.libRail = 'st:itch:cols'; S.folds['st-itch'] = true; TABS.library._k = 'r-st:itch:cols'; rJump(); }], ['Show: an itch.io collections state…', titColStateSheet]].forEach(function (it) {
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
