/* ---- RomM Platforms and Collections in TV mode (designed 2026-11-30): the
   RommStorefront card's romm_col.js for a controller. In the RomM folder: Installed,
   Emulators (when the server has it), then **Platforms** with the platform rows nested
   under it, then **Collections** with your collections, a **Public** caption, and other
   people's public collections. Focus on Platforms or Collections shows its overview (one
   tile each); A opens and closes the nested list; Right goes into the overview. Both
   folds are remembered with the folders (`grid.railClosed`, ids `romm:platforms` and
   `romm:collections`, shared with the desktop). A collection shows its games as a
   platform does: RomM covers, A Details, X Play / Install, RT Select, Y Search. ---- */
PLAT.JAG = 'Atari Jaguar';
G.push({ id: 27, t: 'Cobalt Runner', c: 'hsl(355 45% 30%)', p: 'JAG', rel: 11200, added: 20 }, { id: 28, t: 'Tempest Yard', c: 'hsl(48 30% 28%)', p: 'JAG', rel: 11300, added: 19 });
var TRC_COLS = [
  { id: 'fav', t: 'Favourites', own: 1, fav: 1, items: [1, 5, 16, 9] },
  { id: 'coop', t: 'Couch co-op', own: 1, items: [2, 12, 7, 14, 6], desc: 'Two controllers, one sofa.' },
  { id: 'jag', t: 'Jaguar oddities', own: 1, pub: 1, items: [27, 28], desc: 'Odd Atari Jaguar games for a rainy day.' },
  { id: 'new', t: 'Recently added', own: 1, smart: 1, rule: 'Added in the last 30 days', items: [6, 7, 9, 12], emu: 1 },
  { id: 'snes', t: 'SNES classics', own: 1, smart: 1, rule: 'Platform is Super Nintendo · Rating 95 or higher', items: [] },
  { id: 'next', t: 'To play next', own: 1, items: [] },
  { id: 'family', t: 'Family night', by: 'admin', pub: 1, items: [5, 12, 2, 4, 14], desc: 'Easy to pick up, fun for everyone.', cover: 'linear-gradient(135deg, hsl(32 70% 46%), hsl(350 55% 42%))' },
  { id: 'top', t: 'Top rated', by: 'admin', pub: 1, smart: 1, rule: 'Rating 90 or higher', items: [1, 3, 13, 8, 11] },
  { id: 'saturn', t: 'Saturn shelf', by: 'alex', pub: 1, items: [3, 15] }
].sort(function (a, b) {
  if (!!a.own !== !!b.own) return a.own ? -1 : 1;
  if (a.own && !!a.fav !== !!b.fav) return a.fav ? -1 : 1;
  return a.t < b.t ? -1 : a.t > b.t ? 1 : String(a.by || '') < String(b.by || '') ? -1 : 1;
});
/* list: '' | 'loading' | 'none' | 'public' (only other people's) | 'fail'; one: '' | 'loading' | 'fail' */
var TRC = { list: '', one: '', refreshed: '2 min ago' };
var TRC_FUNNEL = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5h16l-6.2 7.6v5.2l-3.6 1.8v-7Z"/></svg>';
/* The two nested lists' folds, remembered beside the folders' (ids the folders' own
   save keeps untouched). Never seen: open. */
var TRC_IDS = { 'romm-plats': 'romm:platforms', 'romm-cols': 'romm:collections' };
(function () { var v = []; try { v = JSON.parse(localStorage.getItem(TRF_KEY) || '[]'); if (!Array.isArray(v)) v = []; } catch (e) { v = []; } Object.keys(TRC_IDS).forEach(function (f) { S.folds[f] = v.indexOf(TRC_IDS[f]) < 0; }); })();
function trcFoldSave() {
  try { var v = JSON.parse(localStorage.getItem(TRF_KEY) || '[]'); if (!Array.isArray(v)) v = []; Object.keys(TRC_IDS).forEach(function (f) { v = v.filter(function (x) { return x !== TRC_IDS[f]; }); if (S.folds[f] === false) v.push(TRC_IDS[f]); }); localStorage.setItem(TRF_KEY, JSON.stringify(v)); } catch (e) { /* this session only */ }
}
function trcCols() { var L = TRC.list; return L === 'none' || L === 'loading' || L === 'fail' ? [] : L === 'public' ? TRC_COLS.filter(function (c) { return !c.own; }) : TRC_COLS; }
function trcOwn() { return trcCols().filter(function (c) { return c.own; }); }
function trcPub() { return trcCols().filter(function (c) { return !c.own; }); }
function trcCol(id) { return trcCols().filter(function (c) { return c.id === id; })[0]; }
function trcGames(c) { return c.items.map(byId); }
function trcView() {
  var r = S.libRail || '';
  if (r === 'romm:plats') return { plats: 1 };
  if (r === 'romm:cols') return { all: 1 };
  var m = /^romm:col:(\w+)$/.exec(r); return m ? { id: m[1], c: trcCol(m[1]) } : null;
}
function trcMarks(c) { return (c.fav ? '<span class="trc-mark star">' + gIcon('star', 14) + '</span>' : '') + (c.smart ? '<span class="trc-mark" aria-label="Smart collection">' + TRC_FUNNEL + '</span>' : ''); }
/* Systems in a collection with no default emulator (a platform's "No default emulator"). */
function trcNoEmu(L) { var out = []; L.forEach(function (g) { var s = sysOf(g.p); if (!g.native && !(s && s.emu) && out.indexOf(g.p) < 0) out.push(g.p); }); return out; }
function trcPlats() { return rPlats().filter(function (p) { return p !== 'emulators'; }); }

/* ---- the rail ---- */
var trcGroupX = rRailGroup;
rRailGroup = function () {
  var h = trcGroupX();
  if (!rOn() || !h || S.folds.romm === false) return h;
  /* Platforms: pull the platform rows out and nest them under their own row. */
  var rows = [], re = /<button class="ri sub( sel)?" data-f data-k="r-platform:([^"]+)"[\s\S]*?<\/button>/g, m;
  while ((m = re.exec(h))) if (m[2] !== 'emulators') rows.push(m[0]);
  rows.forEach(function (r) { h = h.replace(r, ''); });
  var r = S.libRail || '', inPlat = r.indexOf('platform:') === 0 && r !== 'platform:emulators', pOpen = S.folds['romm-plats'] !== false;
  var pHolds = inPlat && !pOpen, pSel = r === 'romm:plats' || pHolds;
  var add = '<button class="ri sub trc-row' + (pSel ? ' sel' : '') + (pHolds ? ' holds' : '') + '" data-f data-k="r-romm:plats" data-onfocus="trcRow" data-key="romm:plats" data-a="trcFold" data-fold="romm-plats" data-al="' + (pOpen ? 'Close' : 'Open') + '" aria-expanded="' + pOpen + '"' + (pHolds ? ' data-holds-sel' : '') + '>' +
    '<span class="chev' + (pOpen ? ' open' : '') + '">' + gIcon('chevronRight', 14) + '</span>Platforms' + (pHolds ? '<span class="holds">· ' + esc(PLAT[r.slice(9)]) + '</span>' : '') + '<span class="n">' + rows.length + '</span></button>';
  if (pOpen) add += rows.map(function (x) { return x.replace('class="ri sub', 'class="ri sub trc-sub'); }).join('');
  /* Collections */
  var v = trcView(), L = TRC.list, ok = L === '' || L === 'public', n = trcCols().length, cOpen = S.folds['romm-cols'] !== false, can = ok && n > 0;
  var cHolds = v && v.c && (!cOpen || !can), cSel = (v && v.all) || cHolds;
  var cnt = L === 'loading' ? '<span class="n"><span class="sspin"></span></span>' : L === 'fail' ? '<span class="n warn">!</span>' : '<span class="n">' + n + '</span>';
  add += '<button class="ri sub trc-row' + (cSel ? ' sel' : '') + (cHolds ? ' holds' : '') + '" data-f data-k="r-romm:cols" data-onfocus="trcRow" data-key="romm:cols"' +
    (can ? ' data-a="trcFold" data-fold="romm-cols" data-al="' + (cOpen ? 'Close' : 'Open') + '" aria-expanded="' + cOpen + '"' : ' data-a="railOpen" data-al="Open"') + (cHolds ? ' data-holds-sel' : '') + '>' +
    '<span class="chev' + (can && cOpen ? ' open' : '') + '">' + (can ? gIcon('chevronRight', 14) : '') + '</span>Collections' + (cHolds ? '<span class="holds">· ' + esc(v.c.t) + '</span>' : '') + cnt + '</button>';
  if (can && cOpen) {
    var sub = function (c) { var k = 'romm:col:' + c.id; return railItem(k, esc(c.t) + trcMarks(c), c.items.length, S.libRail === k, 'lib').replace('class="ri', 'class="ri sub trc-sub'); };
    add += trcOwn().map(sub).join('');
    if (trcPub().length) add += '<div class="ri-empty trc-sep' + (trcOwn().length ? '' : ' first') + '" role="separator">Public</div>' + trcPub().map(sub).join('');
  }
  return h + add;
};
ONF.trcRow = function (el) { if (el.hasAttribute('data-holds-sel')) return; ONF.lib(el); };
ACT.trcFold = function (el) { var f = el.dataset.fold; S.folds[f] = S.folds[f] === false; trcFoldSave(); repaint(); };
var trcMove = move;
move = function (dir) { if (dir === 'right' && cur && cur.classList.contains('trc-row')) { ACT.railOpen(); return; } return trcMove(dir); };
/* A selection that can't show any more falls back: to Collections, or RomM › Installed. */
var trcFixX = rFixRail;
rFixRail = function () {
  var r = S.libRail || '';
  if (r === 'romm:plats' || r.indexOf('romm:col') === 0) {
    var to = !rInRail() ? 'all' : !rOn() ? 'romm:installed' : r.indexOf('romm:col:') === 0 && !trcCol(r.slice(9)) ? 'romm:cols' : null;
    if (to) { S.libRail = to; S.libQ = ''; if (S.selMode) { S.selMode = false; S.sel = []; } if (TABS.library._k === 'r-' + r || (TABS.library._k || '').indexOf('r-') !== 0) TABS.library._k = 'r-' + to; }
    return;
  }
  trcFixX();
};

/* ---- the overviews and a collection ---- */
var trcListX = libList;
libList = function () {
  var v = trcView(); if (!v) return trcListX();
  if (!v.c || TRC.one) return [];
  var L = trcGames(v.c);
  return S.libQ ? L.filter(function (g) { return g.t.toLowerCase().indexOf(S.libQ.toLowerCase()) >= 0; }) : L;
};
function trcStrip(list, cover) {
  if (cover) return '<span class="trc-strip one"><i style="background:' + cover + '"></i></span>';
  var s = list.slice(0, 4).map(function (g) { return '<i style="background:' + g.c + '"></i>'; }).join('');
  return '<span class="trc-strip' + (s ? '' : ' none') + '">' + (s || rmark('lg')) + '</span>';
}
function trcTile(c) {
  var n = c.items.length, sub = c.smart ? c.rule : c.desc;
  return '<button class="trc-tile" data-f data-k="tc-' + c.id + '" data-a="trcOpen" data-key="romm:col:' + c.id + '" data-al="Open">' + trcStrip(trcGames(c), c.cover) +
    '<b>' + esc(c.t) + (c.fav ? '<span class="trc-mark star">' + gIcon('star', 16) + '</span>' : '') + '</b><span class="muted">' + (c.smart ? '<span class="trc-smart">' + TRC_FUNNEL + 'Smart</span> · ' : '') + (n ? plural(n, 'game') : 'No games') + (c.by ? ' · by ' + esc(c.by) : c.pub ? ' · Public' : '') + '</span>' +
    (sub ? '<span class="muted trc-tsub">' + esc(sub) + '</span>' : '') + '</button>';
}
function trcPlatTile(p) {
  var rm = rOnRomm(p), inst = rm.filter(function (g) { return g.inst; }).length, s = sysOf(p), nat = p === 'WIN' || p === 'LINUX';
  return '<button class="trc-tile" data-f data-k="tp-' + p + '" data-a="trcOpen" data-key="platform:' + p + '" data-al="Open">' + trcStrip(rm) + '<b>' + esc(PLAT[p]) + '</b><span class="muted">' + plural(rm.length, 'game') + ' on RomM · ' + inst + ' installed</span>' +
    (!nat && !(s && s.emu) ? '<span class="trc-warn">No default emulator</span>' : '') + '</button>';
}
function trcPaint(v) {
  var h = $('lib-h'), grid = $('lib-grid'), host = esc(rHost());
  var st = function (o) { return '<div class="sstate' + (o.tone ? ' ' + o.tone : '') + '">' + rmark('lg') + '<h2>' + o.h + '</h2><p>' + o.p + '</p>' + (o.b ? '<div class="btns" data-nav="h">' + o.b + '</div>' : '') + '</div>'; };
  var B = function (lab, a, pri) { return '<button class="btn' + (pri ? ' pri' : '') + '" data-f data-k="tcb-' + a + '" data-a="' + a + '">' + lab + '</button>'; };
  h.className = 'vh two';
  if (v.plats) {
    var ps = trcPlats();
    h.innerHTML = '<div class="vh-top"><h1>' + rmark() + 'RomM <span class="muted">· Platforms</span></h1><span class="cnt">' + plural(ps.length, 'platform') + ' · ' + G.filter(function (g) { return !rLocal(g); }).length + ' games on RomM</span></div>' +
      '<div class="vh-row" data-nav="h"><span class="sp"></span><button class="btn" data-f data-k="tp-sys" data-a="trcSystems" data-al="Open">Settings › Systems</button></div>';
    grid.innerHTML = '<div class="trc-tiles">' + ps.map(trcPlatTile).join('') + '</div>';
    return;
  }
  if (v.all) {
    var L = TRC.list, own = trcOwn(), pub = trcPub();
    h.innerHTML = '<div class="vh-top"><h1>' + rmark() + 'RomM <span class="muted">· Collections</span></h1><span class="cnt">' + (L === 'loading' ? 'Your collections · loading' : L === 'fail' ? 'Your collections on ' + host : !own.length && !pub.length ? 'No collections · updated ' + TRC.refreshed : (own.length ? own.length + ' yours · ' : '') + pub.length + ' public · updated ' + TRC.refreshed) + '</span></div>' +
      '<div class="vh-row" data-nav="h"><span class="sp"></span>' + (L === 'loading' || L === 'fail' ? '' : '<button class="btn" data-f data-k="tch-ref" data-a="trcRefresh" data-al="Refresh">Refresh</button>') + '</div>';
    if (L === 'loading') { grid.innerHTML = '<p class="note" style="grid-column:1/-1;margin:0"><span class="sspin"></span> Loading your RomM collections…</p><div class="trc-tiles"><i class="trc-tile sk"></i><i class="trc-tile sk"></i><i class="trc-tile sk"></i></div>'; return; }
    if (L === 'fail') { grid.innerHTML = st({ tone: 'err', h: 'Couldn\'t load your collections', p: 'GRID couldn\'t reach ' + host + '. Check the connection and try again.', b: B('Retry', 'trcRefresh', 1) }); return; }
    if (!own.length && !pub.length) { grid.innerHTML = st({ h: 'No collections yet', p: 'Collections are lists of games you make in RomM\'s web app, on any device. Make one there and it shows here after a refresh.', b: B('Refresh', 'trcRefresh', 1) }); return; }
    grid.innerHTML = (own.length ? '<h2 class="trc-gh">Yours <span class="muted">' + own.length + '</span></h2><div class="trc-tiles">' + own.map(trcTile).join('') + '</div>'
      : '<p class="trc-noown">None of your own yet. Collections you make in RomM\'s web app show here, first.</p>') +
      (pub.length ? '<h2 class="trc-gh">Public <span class="muted">' + pub.length + ' · shared by other people on ' + host + '</span></h2><div class="trc-tiles">' + pub.map(trcTile).join('') + '</div>' : '');
    return;
  }
  var c = v.c, all = trcGames(c), one = TRC.one, inst = all.filter(function (g) { return g.inst; }).length, L2 = libList(), noemu = trcNoEmu(all);
  var cnt = one === 'loading' ? 'Loading…' : one === 'fail' ? 'A RomM collection' + (c.by ? ' · by ' + esc(c.by) : '') : S.libQ ? L2.length + ' of ' + plural(all.length, 'game') + ' match' : plural(all.length, 'game') + ' · ' + inst + ' installed' + (c.by ? ' · by ' + esc(c.by) : '');
  var chips = '';
  if (!one) {
    if (c.smart) chips += '<span class="chip trc-chip">' + TRC_FUNNEL + 'Smart · <b>' + esc(c.rule) + '</b></span>';
    if (c.own && c.pub) chips += '<span class="chip">Public</span>';
    if (noemu.length) chips += '<button class="chip warn" data-f data-k="ch-emu" data-a="' + (sysOf(noemu[0]) ? 'system' : 'trcSystems') + '" data-id="' + noemu[0] + '" data-al="Open in Systems">No default emulator: ' + (noemu.length <= 2 ? noemu.map(function (p) { return PLAT[p]; }).join(', ') : noemu.length + ' systems') + '</button>';
    if (c.emu) chips += '<span class="chip">' + c.emu + ' not shown</span>';
    if (S.libQ) chips += '<span class="chip">Search: <b>' + esc(S.libQ) + '</b></span>';
  }
  h.innerHTML = '<div class="vh-top"><h1>' + esc(c.t) + (c.fav ? '<span class="trc-mark star">' + gIcon('star', 20) + '</span>' : '') + ' <span class="muted">· RomM collection</span></h1><span class="cnt">' + cnt + '</span></div>' +
    (c.desc && !c.smart && !one ? '<p class="trc-desc">' + esc(c.desc) + '</p>' : '') +
    '<div class="vh-row" data-nav="h">' + chips + '<span class="sp"></span>' +
    (!one ? (all.length ? '<button class="btn" data-f data-k="bk-all" data-a="trcBackup" data-al="Backup">Backup all ' + all.length + '…</button>' : '') + '<button class="btn" data-f data-k="tch-ref" data-a="trcRefresh" data-al="Refresh">Refresh</button>' : '') +
    (!one && all.length ? '<span class="chip">' + gl('RT') + ' Select</span><span class="chip">' + gl('Y') + ' Search</span>' : '') + '</div>';
  if (one === 'loading') { grid.innerHTML = '<p class="note" style="grid-column:1/-1;margin:0"><span class="sspin"></span> Loading ' + esc(c.t) + '…</p><div class="sskel"><i></i><i></i><i></i><i></i><i></i></div>'; return; }
  if (one === 'fail') { grid.innerHTML = st({ tone: 'err', h: 'Couldn\'t load ' + esc(c.t), p: 'GRID couldn\'t reach ' + host + '. Check the connection and try again.', b: B('Retry', 'trcRefresh', 1) }); return; }
  if (!all.length) {
    grid.innerHTML = c.smart ? st({ h: esc(c.t) + ' has no games right now', p: 'RomM fills it from its rules: ' + esc(c.rule) + '. Games show here when they match.', b: B('Refresh', 'trcRefresh') })
      : st({ h: esc(c.t) + ' is empty', p: c.by ? esc(c.by) + ' hasn\'t added games to it yet.' : 'Add games to it in RomM\'s web app, on any device. They show here after a refresh.', b: B('Refresh', 'trcRefresh') });
    return;
  }
  grid.innerHTML = L2.length ? L2.map(function (g) { return cover(g, { k: 'cg', plat: true }); }).join('') : '<div class="empty"><h2>No games in ' + esc(c.t) + ' match “' + esc(S.libQ) + '”</h2>Press ' + gl('Y') + ' to change the search.</div>';
  selPaint(L2);
}
var trcPaintX = libPaint;
libPaint = function () {
  rFixRail();
  var v = trcView(); if (!v) { trcPaintX(); return; }
  var m = document.querySelector('#stage .split .main'); if (!m) return;
  if (!$('lib-grid')) { m.removeAttribute('id'); m.innerHTML = GRIDMAIN; }
  trcPaint(v);
};
var trcHintsX = TABS.library.hints, trcYX = TABS.library.y, trcRtX = TABS.library.rt, trcLtX = TABS.library.lt;
function trcGames2() { var v = trcView(); return v && v.c && !TRC.one && v.c.items.length; }
TABS.library.hints = function (el) { var v = trcView(); if (!v) return trcHintsX(el); return trcGames2() ? [['Y', 'Search'], ['RT', 'Select']] : []; };
TABS.library.y = function () {
  var v = trcView(); if (!v) return trcYX();
  if (!trcGames2()) return;
  openOSK({ title: 'Search ' + v.c.t, value: S.libQ, kind: 'search', onInput: function (q) { S.libQ = q; libPaint(); }, onDone: function (q) { S.libQ = q; libPaint(); } });
};
TABS.library.rt = function () { var v = trcView(); if (!v) return trcRtX(); if (trcGames2()) selToggle(); };
TABS.library.lt = function () { if (trcView()) return; trcLtX(); };

/* ---- actions ---- */
ACT.trcOpen = function (el) {
  var k = el.dataset.key; S.folds[k.indexOf('platform:') === 0 ? 'romm-plats' : 'romm-cols'] = true; trcFoldSave();
  TRC.one = ''; S.libRail = k; S.libQ = ''; TABS.library._k = 'r-' + k; rJump(); ACT.railOpen();
};
ACT.trcRefresh = function () {
  var v = trcView(), all = v && v.all, keep = TRC.list === 'public' ? 'public' : '';
  if (all) TRC.list = 'loading'; else TRC.one = 'loading';
  repaint();
  setTimeout(function () { if (all) TRC.list = keep; else TRC.one = ''; TRC.refreshed = 'just now'; repaint(); }, 1400);
};
ACT.trcSystems = function () { S.pages = []; S.tab = 'settings'; S.setPane = 'systems'; TABS.settings._k = 'r-systems'; rJump(); };
ACT.trcBackup = function () { var c = trcView().c; openBackup(c.items.slice(), 'Backup ' + c.t + ' · ' + plural(c.items.length, 'game')); };
/* Prototype: the collections' states, from the Menu. */
function trcStateSheet() {
  var set = function (fn) { return function () { TRC.list = ''; TRC.one = ''; fn(); repaint(); }; };
  openSheet({ title: 'Show a RomM collections state', sub: 'Prototype only', items: [
    { label: 'Normal', fn: set(function () {}) },
    { label: 'Loading collections', fn: set(function () { TRC.list = 'loading'; }) },
    { label: 'No collections', fn: set(function () { TRC.list = 'none'; }) },
    { label: 'Only public collections (none of your own)', fn: set(function () { TRC.list = 'public'; }) },
    { label: 'Collections can\'t load', fn: set(function () { TRC.list = 'fail'; }) },
    { label: 'This collection is loading', fn: set(function () { TRC.one = 'loading'; }) },
    { label: 'This collection can\'t load', fn: set(function () { TRC.one = 'fail'; }) }] });
}
function trcShow(k) { return function () { if (!rOn()) rState('connected'); S.pages = []; S.tab = 'library'; S.libRail = k; S.folds.romm = true; trfSave(); TABS.library._k = 'r-' + k; rJump(); }; }
var trcGuideX = guideMenu;
guideMenu = function () {
  trcGuideX();
  var L = S.layers[S.layers.length - 1], box = L && L.el.querySelector('.guide'); if (!box || !L.gp) return;
  [['Show: Library › RomM › Platforms', trcShow('romm:plats')], ['Show: Library › RomM › Collections', trcShow('romm:cols')], ['Show: a RomM collections state…', trcStateSheet]].forEach(function (it) {
    var i = L.gp.push(it) - 1; box.insertAdjacentHTML('beforeend', '<button class="opt" data-f data-k="gp' + i + '" data-gp="' + i + '">' + esc(it[0]) + '</button>');
  });
};
