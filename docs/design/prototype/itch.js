/* ==== itch.io as a game store (docs/stores-itch-plan.md, Phase 4 desktop design).

   itch.io joins the stores beside Amazon, Epic, GOG, RomM and Steam:
   - Library: an itch.io group (Installed, Available) between GOG and RomM, like the
     other tool stores. HTML5, Flash and other browser-only entries, macOS-only games
     and pages that aren't games never show; Available says how many are hidden.
   - Sign-in lives on the itch.io card in Settings › Game stores. **Sign in with
     itch.io** opens itch.io in the system browser (OAuth, loopback 127.0.0.1:41275);
     the card waits for the browser. **Use an API key instead** opens a key form on
     the same card. There is no paste-a-code step.
   - GRID installs with butler (itch.io's own tool, MIT), downloaded when you connect;
     butler keeps the itch.io login in its own files in GRID's data folder.
   - Install: a game with several builds (itch.io "uploads") gets a Build choice,
     the build for this computer preselected. A Windows build on Linux reads
     "Windows build · runs with Proton". A build that is a setup program runs silently.
   - No cloud saves, no Backup to drive, no DLC for itch.io games (v1): like Amazon,
     the cloud and DLC parts are simply absent; Details says why it can't be backed up.
   Placeholder titles only; the mark is a monogram tile, never itch.io's logo. ==== */
ST.stores.itch = { id: 'itch', name: 'itch.io', mono: 'i', hue: 'hsl(0 75% 52%)', conn: 'ok', account: 'sam-plays', tool: 'ok', loading: false,
  toolName: 'butler', toolPkg: 'butler', toolVer: '15.32.0', toolSize: '11 MB', license: 'MIT', src: 'github.com/itchio/butler', host: 'itch.io', cloud: false,
  folder: '~/Games/GRID/stores/itch', refreshed: '5 min ago', via: 'browser' };
ST.order = ['amazon', 'epic', 'gog', 'itch', 'steam'];
RM_ORDER.splice(RM_ORDER.indexOf('romm'), 0, 'itch');
RF_NAMES.itch = 'itch.io';
ST_NOBK.itch = 'itch.io games can’t be backed up yet.';
/* What itch.io lists that GRID hides (counted for the "4 not shown" chip and the card). */
var IT_HIDDEN = [['2 browser games', 'HTML5 or Flash'], ['1 macOS-only game', ''], ['1 page that isn’t a game', 'a soundtrack']];
/* Each itch.io game's builds GRID can run here ("uploads" on itch.io). Soundtracks, art
   books and other files that aren't the game are never listed. `setup` marks a build
   that is a setup program (.exe / .msi); `nosilent` one with no silent mode. */
[
  { id: 'i1', s: 'itch', t: 'Moss Lantern', c: 'hsl(95 35% 32%)', inst: true, os: 'linux', ver: '1.4.2', size: .42, disk: .61, played: 'yesterday', dev: 'Fernbrook', year: 2023, genre: 'Adventure',
    ups: [{ n: 'moss-lantern-linux.zip', os: 'linux', ver: '1.4.2', size: .42 }, { n: 'moss-lantern-win.zip', os: 'windows', ver: '1.4.2', size: .44 }], up: 0 },
  { id: 'i2', s: 'itch', t: 'Tin Moon Diner', c: 'hsl(205 45% 34%)', inst: true, os: 'windows', ver: '0.9', size: .95, disk: 1.4, played: '5 days ago', dev: 'Night Shift', year: 2022, genre: 'Simulation', setupRan: true,
    ups: [{ n: 'TinMoonDiner-Setup-0.9.exe', os: 'windows', ver: '0.9', size: .95, setup: true }], up: 0 },
  { id: 'i3', s: 'itch', t: 'Kiln & Kettle', c: 'hsl(18 50% 36%)', inst: true, os: 'linux', ver: '1.0', upd: '1.1', size: .23, disk: .3, played: '2 weeks ago', dev: 'Pottery Club', year: 2024, genre: 'Puzzle',
    ups: [{ n: 'kiln-and-kettle-linux.tar.gz', os: 'linux', ver: '1.1', size: .23 }], up: 0 },
  { id: 'i4', s: 'itch', t: 'Paper Fox Run', c: 'hsl(30 70% 40%)', inst: false, size: .18, disk: .26, dev: 'Origami Pals', year: 2021, genre: 'Platformer',
    ups: [{ n: 'paper-fox-run-linux.zip', os: 'linux', ver: '1.2', size: .18 }, { n: 'paper-fox-run-linux-32bit.zip', os: 'linux', ver: '1.2', size: .17, label: 'Linux build (32-bit)' }, { n: 'PaperFoxRun-win64.zip', os: 'windows', ver: '1.2', size: .2 }] },
  { id: 'i5', s: 'itch', t: 'Glasswing', c: 'hsl(180 35% 30%)', inst: false, size: 1.6, disk: 2.2, dev: 'Prism Hall', year: 2025, genre: 'Action',
    ups: [{ n: 'Glasswing-Windows.zip', os: 'windows', ver: '2.0.3', size: 1.6 }] },
  { id: 'i6', s: 'itch', t: 'Saltmarsh Radio', c: 'hsl(48 40% 34%)', inst: false, size: .7, disk: 1.1, dev: 'Tidal FM', year: 2020, genre: 'Narrative',
    ups: [{ n: 'SaltmarshRadio_Setup.exe', os: 'windows', ver: '1.3', size: .7, setup: true, nosilent: true }] },
  { id: 'i7', s: 'itch', t: 'Hollow Bell', c: 'hsl(265 30% 34%)', inst: false, size: .31, disk: .45, dev: 'Belfry', year: 2022, genre: 'Horror',
    ups: [{ n: 'hollow-bell-linux.zip', os: 'linux', ver: '3.1', size: .31 }, { n: 'HollowBell-Setup.exe', os: 'windows', ver: '3.1', size: .33, setup: true }] }
].forEach(function (g) { g.builds = g.ups.map(function (u) { return u.os; }).filter(function (o, i, a) { return a.indexOf(o) === i; }); ST.games.push(g); });
ST_BASE.stores.itch = JSON.parse(JSON.stringify(ST.stores.itch));

/* The build picked by default: the first native build for this computer, else the
   first Windows build (it runs with Proton). */
function itDefaultUp(g) { for (var i = 0; i < g.ups.length; i++) if (g.ups[i].os === 'linux') return i; return 0; }
/* The words for a build. On Windows, a Windows build reads "Windows build · runs natively". */
function itUpLabel(u) { return u.os === 'linux' ? (u.label || 'Linux build') + ' · runs natively' : 'Windows build · runs with Proton'; }

/* ---- sign-in state (the itch.io card) ----
   phase: null (choose) | 'waiting' (browser open) | 'key' | 'keybusy'
   err: null | 'port' | 'denied' | 'timeout' | 'net' | 'toolfail' (shown on the card)
   keyErr: null | 'bad' | 'net' */
var IT = { phase: null, err: null, keyErr: null, key: '', next: 'ok', keyNext: 'ok', flash: false };
var IT_NEXT = [['ok', 'works'], ['port', 'port 41275 is busy'], ['denied', 'denied in the browser'], ['timeout', 'times out (5 min)'], ['net', 'can’t reach itch.io'], ['toolfail', 'butler download fails']];
var IT_ERR = {
  port: 'itch.io sign-in needs port 41275, but another app is using it. Close that app and try again, or sign in with an API key.',
  denied: 'You didn’t allow GRID on itch.io, so nothing changed. Try again, or sign in with an API key.',
  timeout: 'GRID stopped waiting after 5 minutes without hearing from your browser. Try again, or sign in with an API key.',
  net: 'Couldn’t finish signing in: GRID couldn’t reach itch.io. Check your connection and try again.',
  toolfail: 'Couldn’t install butler, which itch.io sign-in needs: the download didn’t match its checksum, so GRID deleted it. Try again.'
};
function itSel(name, opts, cur, attr) {
  return '<select class="small-btn bk-proto" ' + attr + ' aria-label="' + name + '">' + opts.map(function (o) { return '<option value="' + o[0] + '"' + (o[0] === cur ? ' selected' : '') + '>' + esc(name + ': ' + o[1]) + '</option>'; }).join('') + '</select>';
}
function itToolJob() { return ST.jobs.filter(function (x) { return x.kind === 'tool' && x.s === 'itch'; })[0]; }

/* The card's sign-in part: the two ways in, the browser wait, or the key form. */
function itSignInHTML(s) {
  var tj = itToolJob();
  if (IT.phase === 'waiting') {
    return '<div class="st-managed it-wait" role="status"><span class="it-wait-h"><span class="st-spin"></span><b>Waiting for your browser</b></span>' +
      '<span>GRID opened itch.io in your browser. Sign in there and allow GRID; this card updates on its own.</span>' +
      (s.tool !== 'ok' ? '<span class="it-tool">' + (tj ? 'Installing butler (' + s.toolSize + ') meanwhile · ' + Math.round(tj.pct) + '%' : 'butler ' + s.toolVer + ' · installed') + '</span>' + (tj ? '<div class="bar"><b style="width:' + Math.round(tj.pct) + '%"></b></div>' : '') : '') + '</div>' +
      '<div class="form-actions"><button class="g-btn secondary" data-it="cancel">Cancel</button><button class="g-btn secondary" data-it="key">Use an API key instead</button>' +
      '<button class="small-btn bk-proto" data-it="finish">Prototype: finish in the browser</button></div>';
  }
  if (IT.phase === 'key' || IT.phase === 'keybusy') {
    var busy = IT.phase === 'keybusy';
    return '<div class="sub it-key"><h4>itch.io API key</h4>' +
      '<p class="help">Make one on itch.io: Settings › API keys › Generate new API key. Copy it, then paste it here.</p>' +
      '<div class="st-keyrow"><input class="field" id="it-key" type="password" placeholder="Paste your API key" value="' + syEsc(IT.key) + '" autocomplete="off" aria-label="itch.io API key"' + (busy ? ' disabled' : '') + '></div>' +
      '<span class="help">butler keeps it in its own files in GRID’s data folder. Disconnect deletes them.</span>' +
      (busy ? '<p class="note"><span class="st-spin"></span> Checking the key with itch.io…</p>' : IT.keyErr === 'bad' ? '<p class="st-errline" role="alert">itch.io didn’t accept that key. Check that you copied all of it, or make a new one.</p>'
        : IT.keyErr === 'net' ? '<p class="st-errline" role="alert">Couldn’t reach itch.io. Check your connection and try again.</p>' : '') +
      '<div class="form-actions"><button class="g-btn" data-it="connect"' + (busy || !IT.key.trim() ? ' disabled' : '') + '>' + (busy ? 'Connecting…' : 'Connect') + '</button>' +
      '<button class="g-btn secondary" data-it="browser"' + (busy ? ' disabled' : '') + '>Sign in with itch.io instead</button>' +
      itSel('Prototype: next key', [['ok', 'accepted'], ['bad', 'not accepted'], ['net', 'can’t reach itch.io']], IT.keyNext, 'data-it-keynext') + '</div></div>';
  }
  return (IT.err ? '<p class="st-errline" role="alert">' + IT_ERR[IT.err] + '</p>' : '') +
    '<div class="form-actions"><button class="g-btn" data-it="start">' + (IT.err && IT.err !== 'port' ? 'Try again' : 'Sign in with itch.io') + '</button><button class="g-btn secondary" data-it="key">Use an API key instead</button>' +
    itSel('Prototype: next sign-in', IT_NEXT, IT.next, 'data-it-next') + '</div>';
}
function itCard(s) {
  var on = s.conn !== 'off';
  var pill = s.conn === 'ok' ? '<span class="pill-s ok"><span data-icon="check" data-size="12"></span>Connected</span>' : s.conn === 'expired' ? '<span class="pill-s warn">Login expired</span>'
    : IT.phase === 'waiting' ? '<span class="pill-s"><span class="st-spin"></span> Signing in…</span>' : '<span class="pill-s">Not connected</span>';
  var head = '<header class="st-store-head">' + stMark(s, 'lg') + '<div class="st-store-id"><b>itch.io</b><span class="note">' + (on ? 'Signed in as ' + esc(s.account) : stInst(s).length ? 'Not signed in · ' + stPlural(stInst(s).length, 'game') + ' installed here' : 'Not signed in') + '</span></div>' + pill + '</header>';
  var src = '<a href="#" class="linkish" data-toast="Opens https://' + s.src + ' in your browser">' + s.src + '</a>';
  var lic = '<div><dt>License</dt><dd>butler · MIT · ' + src + '</dd></div>';
  var hidden = '<div><dt>Not shown</dt><dd>' + IT_HIDDEN.map(function (h) { return esc(h[0]) + (h[1] ? ' (' + esc(h[1]) + ')' : ''); }).join(', ') + '. GRID lists only games it can install.</dd></div>';
  var body;
  if (ST.confirm === 'disc:itch') {
    body = '<div class="bk-confirm"><p><b>Disconnect itch.io?</b> GRID signs butler out of itch.io and deletes butler and its files, your itch.io login with them, from this computer. ' + (stInst(s).length ? 'The ' + stPlural(stInst(s).length, 'installed game') + ' stay and still play; they can’t install or update until you connect again.' : '') + '</p>' +
      '<div class="form-actions"><button class="g-btn destructive" data-st-disc-go="itch">Disconnect</button><button class="g-btn secondary" data-st-confirm-cancel>Cancel</button></div></div>';
  } else if (!on) {
    body = (IT.phase ? '' : '<p class="note st-lede">Sign in to itch.io to see the games you own in the Library and install them. GRID installs with butler (itch.io’s own tool, MIT, ' + s.toolSize + '), which it downloads when you connect. Browser games (HTML5, Flash) and pages that aren’t games don’t show.</p>') +
      itSignInHTML(s) +
      '<dl class="kv"><div><dt>Store tool</dt><dd>' + (s.tool === 'ok' ? stToolLine(s) : itToolJob() ? '<span class="st-tool"><span>Installing butler…</span></span>' : '<span class="st-tool"><span>Installs when you connect · ' + s.toolSize + '</span></span>') + '</dd></div>' + lic + '</dl>';
  } else {
    var expired = s.conn === 'expired';
    body = (expired ? '<p class="bk-warn"><b>Your itch.io login expired.</b> Sign in again to see new games, install and update. Installed games still play.</p>' + itSignInHTML(s) : '') +
      '<dl class="kv"><div><dt>Account</dt><dd>' + esc(s.account) + '</dd></div>' +
      '<div><dt>Signed in with</dt><dd>' + (s.via === 'key' ? 'An API key' : 'itch.io in your browser') + ' · butler keeps the login in GRID’s data folder</dd></div>' +
      '<div><dt>Games you own</dt><dd>' + (s.loading ? '<span class="st-spin"></span> Loading…' : stOf('itch').length + ' · ' + stInst(s).length + ' installed · updated ' + s.refreshed) + '</dd></div>' + hidden +
      '<div><dt>Store tool</dt><dd>' + stToolLine(s) + '</dd></div>' + lic +
      '<div><dt>Install folder</dt><dd><code>' + esc(s.folder) + '</code><button class="small-btn" data-toast="Opens the folder chooser; new itch.io installs go there">Change…</button></dd></div></dl>' +
      '<div class="form-actions">' + (expired ? '' : '<button class="g-btn" data-st-show="itch">Show in Library</button>') +
      '<button class="g-btn secondary" data-st-refresh="itch">Refresh games</button><button class="g-btn secondary destructive" data-st-disc="itch">Disconnect…</button></div>';
  }
  return '<article class="st-store it-card' + (on ? '' : ' off') + (IT.flash ? ' it-flash' : '') + '" id="it-card">' + head + body + '<span class="bk-proto-corner">' + stProtoSelect(s) + '</span></article>';
}
var itOrigCard = stStoreCard;
stStoreCard = function (s) { return s.id === 'itch' ? itCard(s) : itOrigCard(s); };
/* The lede names butler beside Heroic's tools. */
var itOrigPane = renderStoresPane;
renderStoresPane = function (el) {
  itOrigPane(el);
  var p = el.querySelector('.st-lede');
  if (p) p.textContent = p.textContent.replace(' Steam games install', ' itch.io games install with butler, itch.io’s own open-source tool, which keeps its login the same way. Steam games install');
  if (IT.flash) { var c = $('it-card'); if (c) c.scrollIntoView({ block: 'center' }); setTimeout(function () { IT.flash = false; var c2 = $('it-card'); if (c2) c2.classList.remove('it-flash'); }, 1600); }
};

/* Every "Connect itch.io…" / "Sign in again…" elsewhere (Library panels, chips, error
   cards, Details) opens Settings › Game stores at the itch.io card. Nothing opens the
   browser until the person picks Sign in with itch.io there. */
var itOrigLogin = stLoginOpen;
stLoginOpen = function (sid) {
  if (sid !== 'itch') return itOrigLogin(sid);
  stClose(); closeDetails(); IT.flash = true; S.view = 'settings'; S.setPane = 'stores'; renderAll();
};
function itStart() {
  var s = stS('itch');
  IT.err = null; IT.keyErr = null;
  if (IT.next === 'port') { IT.err = 'port'; renderAll(); return; }
  IT.phase = 'waiting';
  if (s.tool !== 'ok' && !itToolJob()) { s.tool = 'installing'; stQueue(null, 'tool', { t: 'butler', s: 'itch' }); }
  stToast('Opening itch.io in your browser…');
  renderAll();
}
function itFinish() {
  var s = stS('itch'), r = IT.next;
  IT.phase = null;
  if (r === 'denied' || r === 'timeout' || r === 'net' || r === 'toolfail') {
    IT.err = r;
    if (r === 'toolfail') { var tj = itToolJob(); if (tj) ST.jobs.splice(ST.jobs.indexOf(tj), 1); s.tool = 'failed'; }
    stToast(r === 'denied' ? 'itch.io sign-in was denied' : r === 'timeout' ? 'Stopped waiting for itch.io sign-in' : r === 'net' ? 'Couldn’t sign in to itch.io' : 'Couldn’t install butler', 'error', ['Try again', itStart]);
    renderAll(); return;
  }
  itConnected('browser');
}
function itConnected(via) {
  var s = stS('itch'), was = s.conn, tj = itToolJob();
  if (tj) { ST.jobs.splice(ST.jobs.indexOf(tj), 1); ST.done.unshift({ t: 'butler', s: 'itch', kind: 'tool', line: 'Installed · ' + s.toolVer }); }
  s.tool = 'ok'; s.conn = 'ok'; s.via = via; IT.phase = null; IT.err = null; IT.keyErr = null; IT.key = ''; ST.proto.itch = '';
  stToast((was === 'expired' ? 'Signed in to itch.io as ' : 'Connected to itch.io as ') + s.account);
  stLoadOwned(s);
}
function itConnectKey() {
  if (!IT.key.trim()) return;
  var s = stS('itch');
  IT.phase = 'keybusy'; IT.keyErr = null;
  if (s.tool !== 'ok' && !itToolJob()) { s.tool = 'installing'; stQueue(null, 'tool', { t: 'butler', s: 'itch' }); }
  renderAll();
  setTimeout(function () {
    if (IT.phase !== 'keybusy') return;
    if (IT.keyNext === 'ok') { itConnected('key'); return; }
    IT.phase = 'key'; IT.keyErr = IT.keyNext; renderAll();
  }, 900);
}

/* ---- the install dialog: Build, then the usual options ---- */
var itOrigOpen = stOpenInstall;
stOpenInstall = function (g) {
  if (ST.dlg) ST.dlg = null;
  itOrigOpen(g);
};
var itOrigInstallHTML = stInstallHTML;
stInstallHTML = function (d) {
  var g = stG(d.gid); if (g.s !== 'itch') return itOrigInstallHTML(d);
  if (d.up == null) { d.up = itDefaultUp(g); d.os = g.ups[d.up].os; }
  var s = stS('itch'), u = g.ups[d.up], free = d.small ? .12 : 412, disk = u.size * 1.45, over = disk > free;
  var build = g.ups.length > 1 ? '<div class="sub"><h4>Build</h4><div class="bk-opts" role="radiogroup" aria-label="Build">' + g.ups.map(function (x, i) {
      return '<label class="bk-opt' + (d.up === i ? ' on' : '') + '"><input type="radio" name="it-up" value="' + i + '"' + (d.up === i ? ' checked' : '') + '><span class="bk-opt-main"><b>' + esc(itUpLabel(x)) + '</b><span class="note"><code>' + esc(x.n) + '</code> · v' + esc(x.ver) + ' · ' + stFmt(x.size) + (x.setup ? ' · setup program' : '') + '</span></span>' + (i === itDefaultUp(g) ? '<span class="bk-opt-free">Recommended</span>' : '') + '</label>';
    }).join('') + '</div><p class="help">Soundtracks, art books and other files that aren’t the game aren’t listed.</p></div>'
    : '<div class="sub"><h4>Build</h4><p class="it-one"><b>' + esc(itUpLabel(u)) + '</b><span class="note"><code>' + esc(u.n) + '</code> · v' + esc(u.ver) + ' · ' + stFmt(u.size) + (u.setup ? ' · setup program' : '') + '</span></p></div>';
  var compat = u.os === 'windows' ? '<label class="st-field"><span>Compatibility tool</span><span class="g-control"><select data-st-f="compat">' + ['GE-Proton10-17', 'Proton Experimental (umu)', 'Wine 10.0 (system)'].map(function (t) { return '<option' + (d.compat === t ? ' selected' : '') + '>' + t + '</option>'; }).join('') + '</select></span></label>' +
    '<p class="help">The default from Settings › Systems › Windows. GRID makes a Wine prefix for this game.</p>' : '';
  var setup = u.setup ? '<p class="it-setup"><span>This build is a setup program. GRID downloads it, then runs it silently under ' + esc(d.compat) + ' and adds the game when it finishes. If it can’t run silently, its setup window opens: finish it there and GRID adds the game when it closes.</span></p>' : '';
  return stHead(g, 'Install ' + esc(g.t), stMark(s) + ' itch.io · ' + stFmt(u.size) + ' download') + build + setup +
    '<div class="sub"><h4>Options</h4>' + compat +
    '<div class="st-field"><span>Install folder</span><span class="inline"><code>' + esc(d.folder) + '</code><button class="small-btn" data-st-folder>Change…</button></span></div>' +
    '<p class="help">The default folder for itch.io games is set in Settings › Game stores.</p></div>' +
    '<div class="st-space"><p class="note' + (over ? ' warn' : '') + '">' + (over ? 'Needs ' + stFmt(disk) + ' · ' + stFmt(free) + ' free on /home' : stFmt(disk) + ' on disk · ' + stFmt(free) + ' free on /home') + '</p>' +
    '<button class="small-btn bk-proto" data-st-small>' + (d.small ? 'Prototype: plenty of space' : 'Prototype: not enough space') + '</button></div>' +
    '<div class="form-actions bk-foot"><span class="note">' + stFmt(u.size) + ' to download</span><button class="g-btn secondary" data-st-dlg="close">Cancel</button><button class="g-btn" data-it="install"' + (over ? ' disabled' : '') + '>' + (over ? 'Not enough space' : 'Install') + '</button></div>';
};
function itQueueInstall() {
  var d = ST.dlg, g = stG(d.gid), u = g.ups[d.up]; stClose();
  var j = stQueue(g, 'install', { os: u.os });
  j.setup = !!u.setup; j.nosilent = !!u.nosilent; j.up = d.up;
  stToast(g.t + ' added to download queue', '', ['Open Downloads', function () { S.view = 'downloads'; renderAll(); }]);
}
/* Download, then (for a setup program) the silent run, and for Saltmarsh Radio its
   setup window, as GOG offline installers do on the desktop. */
var itOrigLine = stJobLine;
stJobLine = function (j) {
  if (j.s !== 'itch' || !j.setup || j.st !== 'active' || j.pct < 60) return itOrigLine(j);
  return 'Running the setup program silently · ' + Math.round((j.pct - 60) / 40 * 100) + '%';
};
var itOrigTick = stTick;
stTick = function () {
  ST.jobs.forEach(function (j) {
    if (j.s === 'itch' && j.nosilent && !j.wizard && j.st === 'active' && j.pct >= 64) {
      j.wizard = true; j.pct = 64;
      stToast('The ' + j.t + ' setup program couldn’t run silently, so its setup window opened. Finish it there; GRID adds the game when it closes.');
      setTimeout(function () { j.wizard = false; j.nosilent = false; j.pct = 99; }, 7000);
    }
  });
  ST.jobs.forEach(function (j) { if (j.wizard) j._hold = j.pct; });
  itOrigTick();
  ST.jobs.forEach(function (j) { if (j.wizard && j._hold != null) j.pct = j._hold; });
  /* The card's butler line moves while the browser wait shows it. */
  if (IT.phase === 'waiting' && itToolJob()) { if (FR.phase === 'welcome') rwRender(); else if (S.view === 'settings') renderSettings(); }
};
clearInterval(ST.timer); ST.timer = null;
var itOrigFinish = stFinish;
stFinish = function (j) {
  var g = j.gid && stG(j.gid);
  itOrigFinish(j);
  if (!g || g.s !== 'itch' || j.kind !== 'install') return;
  g.up = j.up || 0; g.ver = g.ups[g.up].ver;
  if (j.setup) { g.setupRan = true; if (ST.done[0]) ST.done[0].line = 'Installed · ran its setup program'; renderDownloads(); }
};

/* ---- Details: build lines, no Verify, why it can't be backed up ---- */
var itOrigDet = stRenderDetails;
stRenderDetails = function () {
  itOrigDet();
  var g = S.stDetail; if (!g || g.s !== 'itch') return;
  var left = $('d-left'), up = g.ups[g.inst ? g.up || 0 : itDefaultUp(g)];
  left.querySelectorAll('[data-st-d="verify"]').forEach(function (b) { b.remove(); });
  left.querySelectorAll('.g-meta-line').forEach(function (p) {
    var t = p.textContent;
    if (/^Runs natively|^Runs through|^Has a Linux|^Windows only/.test(t)) {
      p.textContent = g.inst ? (g.os === 'linux' ? 'Runs natively · Linux build' : 'Windows build · runs with Proton')
        : itUpLabel(up) + (g.ups.length > 1 ? ' · ' + g.ups.length + ' builds to choose from' : '');
      if (g.inst && g.setupRan) p.insertAdjacentHTML('afterend', '<p class="g-meta-line">Installed with its setup program</p>');
    }
  });
  var head = $('d-head');
  head.innerHTML = head.innerHTML.replace('>Linux version<', '>Linux build<').replace('>Windows version<', '>Windows build<');
  if (S.tab === 'overview') {
    var dl = $('d-panel').querySelector('.g-facts');
    if (dl) dl.insertAdjacentHTML('beforeend', '<div><dt>Build</dt><dd><code style="font-size:11px;overflow-wrap:anywhere">' + esc(up.n) + '</code></dd></div>');
  }
};
/* Game Settings: a setup-program build's launch file was found by GRID, not set by itch.io. */
var itOrigSet = stSettingsHTML;
stSettingsHTML = function (d) {
  var g = stG(d.gid), h = itOrigSet(d); if (g.s !== 'itch') return h;
  return h.replace('Set by itch.io. Picking another one makes it your choice; itch.io updates won’t change it.',
    g.setupRan ? 'Found by GRID after the setup program ran. Picking another one makes it your choice; updates won’t change it.' : 'Picked by butler from the game’s files. Picking another one makes it your choice; updates won’t change it.');
};

/* ---- Available: how many entries itch.io lists that GRID hides ---- */
var itOrigView = stRenderView;
stRenderView = function (sv) {
  itOrigView(sv);
  if (sv.s.id !== 'itch' || sv.part !== 'avail' || stAvailBlock(sv.s)) return;
  var chips = $('lib-chips'), first = chips.firstElementChild;
  var chip = '<button class="g-chip-outline" data-st-goset="itch" title="Browser games (HTML5, Flash), macOS-only games and pages that aren’t games don’t show. Settings › Game stores lists them.">4 not shown</button>';
  if (first) first.insertAdjacentHTML('afterend', chip); else chips.insertAdjacentHTML('afterbegin', chip);
};

/* ---- the welcome: itch.io sets up in place, like Steam ---- */
var itOrigRw = rwRow;
rwRow = function (id) {
  var h = itOrigRw(id); if (id !== 'itch') return h;
  var s = stS('itch'), open = RW.open === 'itch';
  h = h.replace('Sign in on itch.io’s own page. GRID never sees your password.', 'Sign in on itch.io in your browser, or use an API key.')
    .replace('<button class="small-btn" data-st-connect="itch">Connect…</button>', open ? '' : '<button class="small-btn" data-rw-open="itch">Set up…</button>');
  if (open && s.conn !== 'ok') h = h.replace('</div></li>', '</div><div class="rw-body">' + itCard(s) + '<div class="form-actions"><button class="g-btn secondary" data-rw-close>Close</button></div></div></li>');
  return h;
};

/* The prototype's welcome starts with itch.io not connected too. */
var itOrigRwShow = rwShow;
rwShow = function (imported) { itOrigRwShow(imported); stApplyProto('itch', 'off'); renderAll(); };

/* ---- events ---- */
document.addEventListener('click', function (e) {
  var b = e.target.closest && e.target.closest('[data-it]'); if (!b) return;
  e.stopPropagation();
  var a = b.getAttribute('data-it');
  if (a === 'start' || a === 'browser') itStart();
  else if (a === 'cancel') { IT.phase = null; renderAll(); }
  else if (a === 'key') { IT.phase = 'key'; IT.err = null; IT.keyErr = null; renderAll(); var ks = document.querySelectorAll('#it-key'); if (ks.length) ks[ks.length - 1].focus(); }
  else if (a === 'finish') itFinish();
  else if (a === 'connect') itConnectKey();
  else if (a === 'install') itQueueInstall();
}, true);
document.addEventListener('input', function (e) {
  if (e.target.id !== 'it-key') return;
  IT.key = e.target.value; IT.keyErr = null;
  var c = document.querySelector('[data-it="connect"]'); if (c) c.disabled = !IT.key.trim();
});
document.addEventListener('keydown', function (e) {
  if (e.target.id === 'it-key' && e.key === 'Enter') { e.preventDefault(); itConnectKey(); }
});
document.addEventListener('change', function (e) {
  var t = e.target;
  if (t.hasAttribute && t.hasAttribute('data-it-next')) { IT.next = t.value; return; }
  if (t.hasAttribute && t.hasAttribute('data-it-keynext')) { IT.keyNext = t.value; return; }
  if (t.name === 'it-up' && ST.dlg) { e.stopImmediatePropagation(); ST.dlg.up = +t.value; ST.dlg.os = stG(ST.dlg.gid).ups[ST.dlg.up].os; stRenderDlg(); }
}, true);
/* A store state from the dashed select also resets the sign-in part. */
var itOrigProto = stApplyProto;
stApplyProto = function (sid, v) { itOrigProto(sid, v); if (sid === 'itch') { IT.phase = null; IT.err = null; IT.keyErr = null; if (v === 'off') stS('itch').tool = 'missing'; } };

function itBoot() {
  rmBoot();
  /* Opens on Library › itch.io › Available, with a Moss Lantern update finished and a
     Paper Fox Run install queued behind the running GOG install. */
  S.view = 'library'; S.libFilter = 'st:itch:avail';
  var pf = stG('i4'); var j = { id: 'jit1', gid: 'i4', t: pf.t, s: 'itch', kind: 'install', st: 'queued', pct: 0, os: 'linux', up: 0 }; ST.jobs.push(j);
  ST.done.unshift({ t: 'Moss Lantern', s: 'itch', kind: 'update', line: 'Updated to 1.4.2' });
  stRun(); renderAll();
}
