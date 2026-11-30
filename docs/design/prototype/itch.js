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

/* ==== itch.io Collections (designed 2026-11-29).
   - The itch.io rail group gets a third row, **Collections**, under Installed and
     Available. Its chevron folds the person's collections, nested under it (one row
     each, alphabetical, like RomM's platforms). The fold is remembered with the
     groups' folds (`grid.railClosed`, id `itch:collections`); never seen, it is open.
   - Collections opens an overview of the collections (title, games count, a strip of
     the first covers: collections have no image of their own). A collection opens its
     games in the Library grid, as Available does.
   - The toolbar gets **Show games you don't own**, only in a collection. Off (the
     default): games you can install (owned, or free). On: paid games you don't own
     show too, with **Buy on itch.io**. One switch for every collection, remembered.
   - Collections need an itch.io API key: with a browser sign-in the row has no nested
     collections and the overview says why, with **Use an API key**.
   - Assets, books, soundtracks, browser games and other-system pages are counted in
     the "N not shown" chip, as in Available; tools show (the itch.io library's hide
     rules). ==== */
/* Games that are only in collections: free ones you can install without owning them,
   and paid ones you don't own (`unowned`). `extra` keeps them out of Installed and
   Available until a free one is installed. */
[
  { id: 'x1', t: 'Pebble Post', c: 'hsl(140 30% 34%)', free: true, size: .09, disk: .14, dev: 'Small Stamp', year: 2024, genre: 'Puzzle',
    ups: [{ n: 'pebble-post-linux.zip', os: 'linux', ver: '1.0', size: .09 }] },
  { id: 'x2', t: 'Lumen Drift', c: 'hsl(220 40% 36%)', unowned: true, size: .8, disk: 1.1, dev: 'Glow Works', year: 2025, genre: 'Action', ups: [] },
  { id: 'x4', t: 'Quiet Orchard', c: 'hsl(80 30% 32%)', unowned: true, size: .5, disk: .7, dev: 'Applecart', year: 2023, genre: 'Farming', ups: [] },
  { id: 'x5', t: 'Two Moons Jam', c: 'hsl(300 25% 34%)', free: true, size: .05, disk: .07, dev: 'Jam Crew', year: 2024, genre: 'Arcade',
    ups: [{ n: 'TwoMoons-win.zip', os: 'windows', ver: 'jam', size: .05 }] },
  { id: 'x6', t: 'Lighthouse 48', c: 'hsl(190 35% 30%)', free: true, size: .12, disk: .16, dev: 'Keepers', year: 2023, genre: 'Narrative',
    ups: [{ n: 'lighthouse48-linux.tar.gz', os: 'linux', ver: '1.1', size: .12 }, { n: 'lighthouse48-win.zip', os: 'windows', ver: '1.1', size: .13 }] },
  { id: 'x7', t: 'Copper Tide', c: 'hsl(25 45% 34%)', unowned: true, size: .6, disk: .9, dev: 'Harbour', year: 2024, genre: 'Strategy', ups: [] },
  { id: 'x8', t: 'Velvet Static', c: 'hsl(340 35% 34%)', unowned: true, size: 1.2, disk: 1.7, dev: 'Late Show', year: 2025, genre: 'Horror', ups: [] },
  { id: 'x9', t: 'Snowline', c: 'hsl(205 20% 42%)', unowned: true, size: .4, disk: .55, dev: 'Peak Six', year: 2022, genre: 'Adventure', ups: [] }
].forEach(function (g) { g.s = 'itch'; g.extra = true; g.inst = false; g.builds = g.ups.map(function (u) { return u.os; }).filter(function (o, i, a) { return a.indexOf(o) === i; }); ST.games.push(g); });
/* Installed and Available hold the games you own (and free ones you installed). */
stOf = function (sid) { return ST.games.filter(function (g) { return g.s === sid && (!g.extra || g.inst); }); };
/* The collections, as itch.io lists them: the games in each, and what GRID hides
   (`hidden`: assets, books, soundtracks, browser games, other-system pages; tools show). */
var IT_COLS = [
  { id: 'c1', t: 'Cozy picks', items: ['i1', 'i4', 'x1', 'x2', 'i3', 'x4'], hidden: 3 },
  { id: 'c2', t: 'Game jam gems', items: ['x5', 'x6', 'i5', 'x7'], hidden: 2 },
  { id: 'c3', t: 'Wishlist', items: ['x2', 'x8', 'x9'], hidden: 0 },
  { id: 'c4', t: 'Sound kits', items: [], hidden: 5 },
  { id: 'c5', t: 'Play later', items: [], hidden: 0 }
].sort(function (a, b) { return a.t.localeCompare(b.t); });
/* list: '' (loaded) | 'loading' | 'none' (no collections) | 'fail'
   one: '' | 'loading' | 'fail' (the open collection)
   unowned: the toolbar switch (one for all collections; the app remembers it) */
IT.col = { list: '', one: '', unowned: false };
ST_BASE.stores.itch.via = 'key'; stS('itch').via = 'key';
var IT_FOLD = 'itch:collections';
function itCol(id) { return IT_COLS.filter(function (c) { return c.id === id; })[0]; }
function itColsOn() { return stS('itch').conn === 'ok'; }
function itColsKey() { return stS('itch').via === 'key'; }
function itColAll(c) { return c.items.map(stG); }
function itColShown(c) { return itColAll(c).filter(function (g) { return IT.col.unowned || !g.unowned; }); }
function itColUnowned(c) { return itColAll(c).filter(function (g) { return g.unowned; }).length; }
function itColView() {
  var f = S.libFilter || ''; if (f === 'st:itch:cols') return { all: true };
  var m = /^st:itch:col:(\w+)$/.exec(f); return m ? { c: itCol(m[1]) } : null;
}

/* ---- the rail: Collections under Available, collections nested under it ---- */
var itOrigRail = stRailHTML;
stRailHTML = function (sv) {
  var h = itOrigRail(sv), at = h.indexOf('data-key="st:itch:avail"');
  if (at < 0 || !itColsOn()) return h;
  var end = h.indexOf('</button>', at) + 9, cv = itColView(), open = !rfIsClosed(IT_FOLD), key = itColsKey(), L = IT.col.list;
  var nested = key && !L && open, holds = cv && cv.c && !open;
  var cnt = !key ? '' : L === 'loading' ? '<span class="g-rail-count st-wait" aria-label="Loading"><span class="st-spin"></span></span>'
    : L === 'fail' ? '<span class="g-rail-count st-warn" aria-label="Couldn’t load">!</span>' : '<span class="g-rail-count">' + (L === 'none' ? 0 : IT_COLS.length) + '</span>';
  var sel = cv && cv.all;
  var row = '<div class="g-rail-item st-row it-colrow' + (sel ? ' active' : '') + (holds ? ' holds' : '') + '" data-key="st:itch:cols"' + (sel ? ' aria-current="page"' : '') + (holds ? ' title="Showing Collections › ' + esc(cv.c.t) + '"' : '') + '>' +
    (key && !L ? '<button class="it-colchev" data-it-colfold aria-expanded="' + open + '" aria-label="' + (open ? 'Hide' : 'Show') + ' your collections"><span data-icon="chevronRight" data-size="12"></span></button>' : '<span class="it-colchev" aria-hidden="true"></span>') +
    '<button class="it-colbtn"><span class="g-rail-label">Collections</span>' + cnt + '</button></div>';
  if (nested) row += IT_COLS.map(function (c) {
    var k = 'st:itch:col:' + c.id, on = cv && cv.c && cv.c.id === c.id;
    return '<button class="g-rail-item st-row it-colsub' + (on ? ' active' : '') + '" data-key="' + k + '"' + (on ? ' aria-current="page"' : '') + '><span class="g-rail-label">' + esc(c.t) + '</span><span class="g-rail-count">' + itColShown(c).length + '</span></button>';
  }).join('');
  return h.slice(0, end) + row + h.slice(end);
};
/* A selection that can't show any more falls back: to Collections, or to Installed. */
function itColFix() {
  var cv = itColView(); if (!cv) return;
  if (!itColsOn()) { S.libFilter = 'st:itch:inst'; return; }
  if (cv.c && (!itColsKey() || IT.col.list)) S.libFilter = 'st:itch:cols';
  if (!cv.c && !cv.all) S.libFilter = 'st:itch:cols';
}

/* ---- the overview and a collection's games ---- */
var IT_NOTSHOWN = 'Browser games (HTML5, Flash), games only for other systems, and assets, books and soundtracks don’t show. GRID lists only games and tools it can install.';
function itColProto(which) {
  var o = which === 'list' ? [['', 'normal'], ['loading', 'loading collections'], ['none', 'no collections'], ['browser', 'signed in with the browser'], ['fail', 'collections can’t load']]
    : [['', 'normal'], ['loading', 'loading this collection'], ['fail', 'this collection can’t load']];
  var cur = which === 'list' ? (itColsKey() ? IT.col.list : 'browser') : IT.col.one;
  return itSel('Prototype', o, cur, 'data-it-colproto="' + which + '"');
}
function itColTile(c) {
  var all = itColAll(c), shown = itColShown(c), un = itColUnowned(c);
  var strip = all.slice(0, 4).map(function (g) { return '<i style="background:' + g.c + '"></i>'; }).join('');
  var line = stPlural(shown.length, 'game') + (!IT.col.unowned && un ? ' · ' + un + ' you don’t own' : '') + (c.hidden ? ' · ' + c.hidden + ' not shown' : '');
  return '<button class="it-tile" data-it-opencol="' + c.id + '"><span class="it-strip' + (strip ? '' : ' none') + '">' + (strip || stMark(stS('itch'), 'lg')) + '</span>' +
    '<b>' + esc(c.t) + '</b><span class="note">' + line + '</span></button>';
}
function itSkel(n) { var sk = ''; for (var i = 0; i < n; i++) sk += '<div class="g-card st-skel" aria-hidden="true"><div class="g-cover"></div><span class="g-label">&nbsp;</span></div>'; return sk; }
function itUnownedSwitch(show) {
  var bar = document.querySelector('[data-view=library] .g-toolbar'); if (!bar) return;
  var el = bar.querySelector('.it-unowned'); if (el) el.remove();
  if (!show) return;
  var q = bar.querySelector('.g-search');
  q.insertAdjacentHTML('afterend', '<label class="check it-unowned" title="Paid games in this collection that you don’t own. They can’t install; Buy on itch.io opens their page."><input type="checkbox" data-it-unowned' + (IT.col.unowned ? ' checked' : '') + '> Show games you don’t own</label>');
}
function itRenderCols(cv) {
  var s = stS('itch'), g = $('lib-grid'), chips = $('lib-chips'), mk = stMark(s, 'lg');
  chips.hidden = false; g.className = 'grid'; g.style.setProperty('--card-w', S.cardW + 'px');
  var sel = document.querySelector('[data-view=library] [data-bk-select]'); if (sel) sel.hidden = true;
  if (cv.all) {
    var L = itColsKey() ? IT.col.list : 'browser';
    $('lib-title').innerHTML = 'itch.io <span class="st-sub">· Collections</span>';
    $('lib-count').textContent = L === 'loading' ? 'Your collections · loading' : L === '' ? stPlural(IT_COLS.length, 'collection') + ' · updated ' + s.refreshed : L === 'none' ? 'No collections · updated ' + s.refreshed : 'Your collections on itch.io';
    chips.innerHTML = (L === '' || L === 'none' ? '<button class="small-btn" data-it-colretry>Refresh</button>' : '') + itColProto('list');
    if (L === 'browser') { g.innerHTML = stState({ icon: mk, h: 'Collections need an API key', p: 'You signed in to itch.io in your browser, and itch.io shares collections only with an API key. Switch to an API key to see your collections here. Your games and installs stay as they are.', acts: '<button class="g-btn" data-it-usekey>Use an API key</button>' }); return; }
    if (L === 'loading') { g.innerHTML = '<p class="st-loading-line" style="grid-column:1/-1"><span class="st-spin"></span>Loading your itch.io collections…</p><div class="it-tiles">' + [0, 1, 2].map(function () { return '<div class="it-tile st-skel" aria-hidden="true"></div>'; }).join('') + '</div>'; return; }
    if (L === 'none') { g.innerHTML = stState({ icon: mk, h: 'No collections yet', p: 'Collections are lists of games you make on itch.io. Make one there and it shows here after a refresh.', acts: '<button class="g-btn" data-it-colretry>Refresh</button><button class="g-btn secondary" data-toast="Opens itch.io/my-collections in your browser">Open itch.io</button>' }); return; }
    if (L === 'fail') { g.innerHTML = stState({ tone: 'err', icon: mk, h: 'Couldn’t load your collections', p: 'GRID couldn’t reach itch.io. Check your connection and try again.', acts: '<button class="g-btn" data-it-colretry>Retry</button>' }); return; }
    g.innerHTML = '<div class="it-tiles">' + IT_COLS.map(itColTile).join('') + '</div>';
    gIcons(g); return;
  }
  var c = cv.c, all = itColAll(c), shown = itColShown(c), un = itColUnowned(c), one = IT.col.one;
  var list = shown.filter(stMatch);
  itUnownedSwitch(true);
  $('lib-title').innerHTML = esc(c.t) + ' <span class="st-sub">· itch.io collection</span>';
  $('lib-count').textContent = one === 'loading' ? 'Loading…' : one === 'fail' ? 'An itch.io collection'
    : IT.col.unowned ? stPlural(shown.length, 'game') + (un ? ' · ' + un + ' you don’t own' : '') + ' · updated ' + s.refreshed
    : stPlural(shown.length, 'game') + ' you can install · updated ' + s.refreshed;
  chips.innerHTML = (c.hidden && !one ? '<span class="g-chip-outline" title="' + IT_NOTSHOWN + '">' + c.hidden + ' not shown</span>' : '') +
    (!one ? '<button class="small-btn" data-it-colretry>Refresh</button>' : '') + itColProto('one');
  if (one === 'loading') { g.innerHTML = '<p class="st-loading-line" style="grid-column:1/-1"><span class="st-spin"></span>Loading ' + esc(c.t) + '…</p>' + itSkel(6); return; }
  if (one === 'fail') { g.innerHTML = stState({ tone: 'err', icon: stMark(s, 'lg'), h: 'Couldn’t load ' + esc(c.t), p: 'GRID couldn’t reach itch.io. Check your connection and try again.', acts: '<button class="g-btn" data-it-colretry>Retry</button>' }); return; }
  if (!all.length) {
    g.innerHTML = c.hidden ? stState({ icon: stMark(s, 'lg'), h: 'No games in ' + esc(c.t), p: 'It holds ' + stPlural(c.hidden, 'item') + ' that aren’t games GRID can install, like assets or books.' })
      : stState({ icon: stMark(s, 'lg'), h: esc(c.t) + ' is empty', p: 'Add games to it on itch.io. They show here after a refresh.', acts: '<button class="g-btn secondary" data-it-colretry>Refresh</button>' });
    return;
  }
  if (!shown.length) {
    g.innerHTML = stState({ icon: stMark(s, 'lg'), h: 'No games here you can install', p: esc(c.t) + ' has ' + stPlural(un, 'game') + ' you don’t own. Turn on Show games you don’t own to see ' + (un === 1 ? 'it' : 'them') + ' and buy on itch.io.', acts: '<button class="g-btn" data-it-showun>Show games you don’t own</button>' });
    return;
  }
  if (!list.length) { g.innerHTML = '<p class="g-panel empty">No games in ' + esc(c.t) + ' match “' + esc(S.q.library.trim()) + '”</p>'; return; }
  stGrid(list, false);
}
var itOrigView2 = stRenderView;
stRenderView = function (sv) {
  var cv = sv.s.id === 'itch' && itColView();
  if (cv) { itRenderCols(cv); return; }
  itOrigView2(sv);
};
var itOrigLib = renderLibrary;
renderLibrary = function () { itColFix(); itUnownedSwitch(false); itOrigLib(); };

/* ---- cards: Free, Not owned, Buy on itch.io ---- */
var itOrigPrimary = stPrimary;
stPrimary = function (g) { if (g.unowned) return ['Buy on itch.io', 'buy']; return itOrigPrimary(g); };
var itOrigCard3 = stCard;
stCard = function (g, mixed) {
  var h = itOrigCard3(g, mixed); if (g.s !== 'itch' || !itColView()) return h;
  var tag = g.unowned ? '<span class="g-tag it-not">NOT OWNED</span>' : g.free && !g.inst && !stJob(g) ? '<span class="g-tag it-free">FREE</span>' : '';
  if (g.unowned) h = h.replace('class="g-card', 'class="g-card it-unowned-card').replace(/<button class="g-round" data-st-act="details"[^>]*><\/button>/, '');
  if (!tag) return h;
  if (h.indexOf('g-tag-stack">') >= 0) return h.replace('g-tag-stack">', 'g-tag-stack">' + tag);
  return h.replace('<span>' + esc(g.t) + '</span></div>', '<span>' + esc(g.t) + '</span></div><div class="g-tag-stack">' + tag + '</div>');
};
/* Details for a free game you don't own: one more line. */
var itOrigDet2 = stRenderDetails;
stRenderDetails = function () {
  itOrigDet2();
  var g = S.stDetail; if (!g || !g.free || g.inst) return;
  var first = $('d-left').querySelector('.g-meta-line'); if (first) first.insertAdjacentHTML('beforebegin', '<p class="g-meta-line">Free on itch.io · installs without buying it</p>');
};

/* ---- the card in Settings: switch a browser sign-in to an API key ---- */
var itOrigCard4 = itCard;
itCard = function (s) {
  var h = itOrigCard4(s);
  if (s.conn !== 'ok') return h;
  if (IT.phase === 'key' || IT.phase === 'keybusy') {
    var form = itSignInHTML(s).replace('<button class="g-btn secondary" data-it="browser"', '<button class="g-btn secondary" data-it="cancel"').replace('>Sign in with itch.io instead</button>', '>Cancel</button>')
      .replace('<h4>itch.io API key</h4>', '<h4>itch.io API key</h4><p class="help">With an API key, GRID can show your itch.io collections. Your games and installs stay as they are.</p>');
    h = h.replace('<dl class="kv">', form + '<dl class="kv">');
  }
  if (s.via !== 'key' && !IT.phase) h = h.replace(' · butler keeps the login in GRID’s data folder</dd>', ' · butler keeps the login in GRID’s data folder <button class="small-btn" data-it="key">Use an API key</button></dd>');
  return h;
};
stStoreCard = function (s) { return s.id === 'itch' ? itCard(s) : itOrigCard(s); };
/* An API key replacing a browser sign-in says so, and offers the collections. */
var itOrigConnected = itConnected;
itConnected = function (via) {
  var s = stS('itch'), was = s.conn;
  if (was !== 'ok') return itOrigConnected(via);
  var tj = itToolJob(); if (tj) ST.jobs.splice(ST.jobs.indexOf(tj), 1);
  s.via = via; IT.phase = null; IT.err = null; IT.keyErr = null; IT.key = ''; IT.col.list = '';
  stToast('itch.io now uses your API key', '', ['Show collections', function () { S.view = 'library'; S.libFilter = 'st:itch:cols'; if (rfIsClosed('itch')) rfSet('itch', false); renderAll(); }]);
  renderAll();
};

/* ---- events ---- */
document.addEventListener('click', function (e) {
  var t = e.target, b;
  if (!t.closest) return;
  if ((b = t.closest('[data-it-colfold]'))) { e.stopPropagation(); rfSet(IT_FOLD, !rfIsClosed(IT_FOLD)); renderLibrary(); return; }
  var row = t.closest('.it-colrow');
  if (row) { e.stopPropagation(); if (rfIsClosed(IT_FOLD) && itColsKey() && !IT.col.list) rfSet(IT_FOLD, false); S.view = 'library'; S.libFilter = 'st:itch:cols'; renderAll(); return; }
  if ((b = t.closest('[data-it-opencol]'))) { e.stopPropagation(); rfSet(IT_FOLD, false); IT.col.one = ''; S.libFilter = 'st:itch:col:' + b.getAttribute('data-it-opencol'); renderLibrary(); return; }
  if (t.closest('[data-it-colretry]')) {
    e.stopPropagation(); var cv = itColView(), all = cv && cv.all;
    if (all) IT.col.list = 'loading'; else IT.col.one = 'loading';
    renderLibrary();
    setTimeout(function () { if (all) IT.col.list = ''; else IT.col.one = ''; stS('itch').refreshed = 'just now'; renderLibrary(); }, 1400);
    return;
  }
  if (t.closest('[data-it-showun]')) { e.stopPropagation(); IT.col.unowned = true; renderLibrary(); return; }
  if (t.closest('[data-it-usekey]')) { e.stopPropagation(); IT.phase = 'key'; IT.err = null; IT.keyErr = null; IT.flash = true; S.view = 'settings'; S.setPane = 'stores'; renderAll(); var k = document.querySelectorAll('#it-key'); if (k.length) k[k.length - 1].focus(); return; }
  var card = t.closest('.it-unowned-card');
  if (card) {
    e.stopPropagation();
    if (t.closest('[data-st-act="buy"]')) stToast('Opens ' + stG(card.getAttribute('data-sgame')).t + ' on itch.io in your browser');
  }
}, true);
document.addEventListener('change', function (e) {
  var t = e.target; if (!t.hasAttribute) return;
  if (t.hasAttribute('data-it-unowned')) { IT.col.unowned = t.checked; renderLibrary(); var c = document.querySelector('[data-it-unowned]'); if (c) c.focus(); return; }
  var w = t.getAttribute('data-it-colproto'); if (!w) return;
  e.stopImmediatePropagation();
  var s = stS('itch');
  if (w === 'list') { if (t.value === 'browser') s.via = 'browser'; else { s.via = 'key'; IT.col.list = t.value; } }
  else IT.col.one = t.value;
  renderLibrary();
}, true);

function itBoot() {
  rmBoot();
  /* Opens on Library › itch.io › Available, with a Moss Lantern update finished and a
     Paper Fox Run install queued behind the running GOG install. */
  S.view = 'library'; S.libFilter = 'st:itch:avail';
  var pf = stG('i4'); var j = { id: 'jit1', gid: 'i4', t: pf.t, s: 'itch', kind: 'install', st: 'queued', pct: 0, os: 'linux', up: 0 }; ST.jobs.push(j);
  ST.done.unshift({ t: 'Moss Lantern', s: 'itch', kind: 'update', line: 'Updated to 1.4.2' });
  stRun(); renderAll();
}
