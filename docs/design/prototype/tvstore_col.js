/* ---- Steam and GOG Collections in TV mode (designed 2026-11-30): the ItchStore card's
   store_col.js for a controller, built like itch.io's and RomM's TV Collections. In the
   Steam and GOG folders: Installed, Available, **Collections**, then the collections
   nested under it (Steam: Favorites, then A-Z; GOG: its GOG.com tags A-Z), a hairline,
   and **Hidden games**. Focus on Collections shows the overview (one tile each); A opens
   and closes the nested list; Right goes into the overview. The folds are remembered
   with the folders (`grid.railClosed`, ids `steam:collections`, `gog:collections`,
   shared with the desktop). A collection shows the store's own covers: A Details,
   X Play / Install… / Install in Steam, Y Search. Hidden games never show anywhere
   else: not in All games, Recent, Updates, Installed, Available, other collections or
   search. Nothing here says "finish in desktop mode". ---- */
[
  { id: 'sh1', s: 'steam', t: 'Tin Soldier Arena', c: 'hsl(5 30% 34%)', inst: 1, played: 'last month', size: '2.1 GB', hid: 1 },
  { id: 'sh2', s: 'steam', t: 'Pixel Pub Quiz', c: 'hsl(55 35% 34%)', size: '400 MB', hid: 1 },
  { id: 'gh1', s: 'gog', t: 'Grey Ward', c: 'hsl(220 8% 36%)', size: '4.8 GB', builds: ['windows'], hid: 1 }
].forEach(function (g) { STV.games.push(g); });
var tscOf = sOf;
sOf = function (sid) { return tscOf(sid).filter(function (g) { return !g.hid; }); };
function tscHid(sid) { return STV.games.filter(function (g) { return g.s === sid && g.hid; }); }
var TSC = {
  steam: { list: '', cols: [
    { id: 'fav', t: 'Favorites', fav: 1, items: ['s1', 's5', 's3'] },
    { id: 'cozy', t: 'Cozy evenings', items: ['s1', 's6', 's4'] },
    { id: 'horror', t: 'Horror nights', items: ['s2', 'sh1'], notShown: 1 },
    { id: 'switch', t: 'Nintendo Switch', items: [], notShown: 24 },
    { id: 'ready', t: 'Ready to play', dyn: function () { return sOf('steam').filter(function (g) { return g.inst; }).map(function (g) { return g.id; }); } },
    { id: 'puzzles', t: 'Unplayed puzzles', dyn: function () { return []; } },
    { id: 'weekend', t: 'Weekend list', items: [] }
  ] },
  gog: { list: '', cols: [
    { id: 'backlog', t: 'BACKLOG', items: ['g4', 'g6', 'g8', 'g5'] },
    { id: 'completed', t: 'COMPLETED', items: ['g3'] },
    { id: 'favorite', t: 'FAVORITE', items: ['g1', 'g2'] },
    { id: 'next', t: 'NEXT TO PLAY', items: ['g7', 'g4'] },
    { id: 'coop', t: 'co-op', items: [] }
  ] },
  hidNone: { steam: false, gog: false }, nosignin: false
};
/* list: '' | 'loading' | 'none' | 'nonehid' | 'fail' | 'nosignin' (Steam). Steam not
   installed is the store's own `client: false`. */
TSC.steam.cols.sort(function (a, b) { if (!!a.fav !== !!b.fav) return a.fav ? -1 : 1; return a.t.toLowerCase() < b.t.toLowerCase() ? -1 : 1; });
TSC.gog.cols.sort(function (a, b) { return a.t.toLowerCase() < b.t.toLowerCase() ? -1 : 1; });
var TSC_FUNNEL = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5h16l-6.2 7.6v5.2l-3.6 1.8v-7Z"/></svg>';
var TSC_EYEOFF = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 3l18 18"/><path d="M10.6 5.1A9.8 9.8 0 0 1 12 5c5 0 8.5 4.3 9.5 7a12 12 0 0 1-2.6 3.7"/><path d="M6.6 6.6C4.4 8 3 10.2 2.5 12c1 2.7 4.5 7 9.5 7a9.6 9.6 0 0 0 5.4-1.6"/><path d="M9.9 9.9a3 3 0 0 0 4.2 4.2"/></svg>';
var TSC_W = {
  steam: { where: 'in Steam', kind: 'Steam collection', open: 'Open Steam', opening: ['Opening Steam…', 'It opens over TV mode.'], unhide: 'To unhide one, use Manage › Unhide this game in Steam.' },
  gog: { where: 'on GOG.com', kind: 'GOG tag', open: 'Open GOG.com', opening: ['Opening your GOG.com library in the browser…', 'It opens over TV mode.'], unhide: 'To unhide one, use Unhide on the game in your GOG.com library.' }
};
var TSC_FOLDS = { 'steam-cols': 'steam:collections', 'gog-cols': 'gog:collections' };
(function () { var v = []; try { v = JSON.parse(localStorage.getItem(TRF_KEY) || '[]'); if (!Array.isArray(v)) v = []; } catch (e) { v = []; } Object.keys(TSC_FOLDS).forEach(function (f) { S.folds[f] = v.indexOf(TSC_FOLDS[f]) < 0; }); })();
function tscFoldSave() {
  try { var v = JSON.parse(localStorage.getItem(TRF_KEY) || '[]'); if (!Array.isArray(v)) v = []; Object.keys(TSC_FOLDS).forEach(function (f) { v = v.filter(function (x) { return x !== TSC_FOLDS[f]; }); if (S.folds[f] === false) v.push(TSC_FOLDS[f]); }); localStorage.setItem(TRF_KEY, JSON.stringify(v)); } catch (e) { /* this session only */ }
}
function tscOn(sid) { var s = sst(sid), b = sBlock(s); return s.conn === 'ok' && (b === '' || b === 'loading'); }
function tscState(sid) { var s = sst(sid); if (sid === 'steam' && !s.client) return 'noclient'; if (s.loading) return 'loading'; return TSC[sid].list; }
function tscReady(sid) { var L = tscState(sid); return L === '' || L === 'none' || L === 'nonehid'; }
function tscCols(sid) { return tscState(sid) === '' ? TSC[sid].cols : []; }
function tscHidOn(sid) { return tscReady(sid) && TSC[sid].list !== 'none' && !TSC.hidNone[sid] && tscHid(sid).length > 0; }
function tscItems(c) { return c.dyn ? c.dyn() : c.items; }
function tscGames(sid, c) { if (c.hid) return tscHidOn(sid) ? tscHid(sid) : []; return tscItems(c).map(sG).filter(function (g) { return g && !g.hid; }); }
function tscNot(c) { if (c.hid) return 0; return (c.notShown || 0) + tscItems(c).map(sG).filter(function (g) { return g && g.hid; }).length; }
var TSC_HIDCOL = { id: 'hidden', t: 'Hidden games', hid: 1 };
function tscCol(sid, id) { return id === 'hidden' ? TSC_HIDCOL : TSC[sid].cols.filter(function (c) { return c.id === id; })[0]; }
function tscView() {
  var r = S.libRail || '', m = /^st:(steam|gog):cols$/.exec(r); if (m) return { sid: m[1], all: 1 };
  m = /^st:(steam|gog):col:(\w+)$/.exec(r); return m ? { sid: m[1], id: m[2], c: tscCol(m[1], m[2]) } : null;
}
function tscFix() {
  var v = tscView(); if (!v) return;
  var to = !tscOn(v.sid) ? 'st:' + v.sid + ':inst' : v.id && (!v.c || !tscReady(v.sid) || (!v.c.hid && !tscCols(v.sid).length)) ? 'st:' + v.sid + ':cols' : null;
  if (to) { if (TABS.library._k === 'r-' + S.libRail) TABS.library._k = 'r-' + to; S.libRail = to; S.libQ = ''; }
}
function tscMarks(c) { return (c.fav ? '<span class="trc-mark star">' + gIcon('star', 14) + '</span>' : '') + (c.dyn ? '<span class="trc-mark" aria-label="Dynamic collection">' + TSC_FUNNEL + '</span>' : '') + (c.hid ? '<span class="trc-mark" aria-label="Hidden games">' + TSC_EYEOFF + '</span>' : ''); }

/* ---- the rail ---- */
var tscRailX = libRailHTML;
libRailHTML = function () {
  tscFix();
  var h = tscRailX();
  ['gog', 'steam'].forEach(function (sid) {
    var at = h.indexOf('data-key="st:' + sid + ':avail"'); if (at < 0 || !tscOn(sid)) return;
    var end = h.indexOf('</button>', at) + 9, v = tscView(), mine = v && v.sid === sid, L = tscState(sid), fk = sid + '-cols';
    var cols = tscCols(sid), hid = tscHidOn(sid) || (mine && v.id === 'hidden' && tscReady(sid));
    var can = tscReady(sid) && (cols.length > 0 || hid), open = S.folds[fk] !== false;
    var holds = mine && v.c && (!open || !can), sel = (mine && v.all) || holds;
    var n = L === 'loading' ? '<span class="n"><span class="sspin"></span></span>' : !tscReady(sid) ? '<span class="n warn">!</span>' : '<span class="n">' + cols.length + '</span>';
    var row = '<button class="ri sub tsc-row' + (sel ? ' sel' : '') + (holds ? ' holds' : '') + '" data-f data-k="r-st:' + sid + ':cols" data-onfocus="tscRow" data-key="st:' + sid + ':cols"' +
      (can ? ' data-a="tscFold" data-fold="' + fk + '" data-al="' + (open ? 'Close' : 'Open') + '" aria-expanded="' + open + '"' : ' data-a="railOpen" data-al="Open"') + (holds ? ' data-holds-sel' : '') + '>' +
      '<span class="chev' + (can && open ? ' open' : '') + '">' + (can ? gIcon('chevronRight', 14) : '') + '</span>Collections' + (holds ? '<span class="holds">· ' + esc(v.c.t) + '</span>' : '') + n + '</button>';
    if (can && open) {
      var sub = function (c) { var k = 'st:' + sid + ':col:' + c.id; return railItem(k, esc(c.t) + tscMarks(c), tscGames(sid, c).length, S.libRail === k, 'lib').replace('class="ri', 'class="ri sub tsc-sub'); };
      row += cols.map(sub).join('');
      if (hid) row += (cols.length ? '<div class="ri-empty tsc-sep" role="separator" aria-label="Hidden games"></div>' : '') + sub(TSC_HIDCOL);
    }
    h = h.slice(0, end) + row + h.slice(end);
  });
  return h;
};
ONF.tscRow = function (el) { if (el.hasAttribute('data-holds-sel')) return; ONF.lib(el); };
ACT.tscFold = function (el) { var f = el.dataset.fold; S.folds[f] = S.folds[f] === false; tscFoldSave(); repaint(); };
var tscMove = move;
move = function (dir) { if (dir === 'right' && cur && cur.classList.contains('tsc-row')) { ACT.railOpen(); return; } return tscMove(dir); };

/* ---- the overview and a collection ---- */
function tscStrip(sid, list) {
  var s = list.slice(0, 4).map(function (g) { return '<i style="background:' + g.c + '"></i>'; }).join('');
  return '<span class="trc-strip' + (s ? '' : ' none') + '">' + (s || smark(sst(sid), 'lg')) + '</span>';
}
function tscTile(sid, c) {
  var all = tscGames(sid, c), n = all.length, inst = all.filter(function (g) { return g.inst; }).length, not = tscNot(c);
  var sub = c.hid ? 'Hidden ' + TSC_W[sid].where + '. Shown only here.' : c.dyn ? 'Steam fills it from its filters.' : '';
  return '<button class="trc-tile tsc-tile' + (c.hid ? ' hid' : '') + '" data-f data-k="tsc-' + sid + '-' + c.id + '" data-a="tscOpen" data-key="st:' + sid + ':col:' + c.id + '" data-al="Open">' + tscStrip(sid, all) +
    '<b>' + esc(c.t) + (c.fav ? '<span class="trc-mark star">' + gIcon('star', 16) + '</span>' : '') + (c.hid ? '<span class="trc-mark">' + TSC_EYEOFF + '</span>' : '') + '</b>' +
    '<span class="muted">' + (c.dyn ? '<span class="trc-smart">' + TSC_FUNNEL + 'Dynamic</span> · ' : '') + (n ? plural(n, 'game') + ' · ' + inst + ' installed' : 'No games') + (not ? ' · ' + not + ' not shown' : '') + '</span>' +
    (sub ? '<span class="muted trc-tsub">' + sub + '</span>' : '') + '</button>';
}
var tscListX = libList;
libList = function () {
  var v = tscView(); if (!v) return tscListX();
  if (!v.c || !tscReady(v.sid)) return [];
  var L = tscGames(v.sid, v.c);
  return S.libQ ? L.filter(function (g) { return g.t.toLowerCase().indexOf(S.libQ.toLowerCase()) >= 0; }) : L;
};
function tscPaint(v) {
  var sid = v.sid, s = sst(sid), W = TSC_W[sid], h = $('lib-h'), grid = $('lib-grid'), L = tscState(sid);
  var st = function (o) { return '<div class="sstate' + (o.tone ? ' ' + o.tone : '') + '">' + smark(s, 'lg') + '<h2>' + o.h + '</h2><p>' + o.p + '</p>' + (o.b ? '<div class="btns" data-nav="h">' + o.b + '</div>' : '') + '</div>'; };
  var B = function (lab, a, pri) { return '<button class="btn' + (pri ? ' pri' : '') + '" data-f data-k="tscb-' + a + '" data-a="' + a + '" data-id="' + sid + '">' + lab + '</button>'; };
  var upd = sid === 'gog' ? ' · updated ' + s.refreshed : '';
  h.className = 'vh two';
  if (v.all) {
    var cols = tscCols(sid), hid = tscHidOn(sid) ? tscHid(sid) : [];
    h.innerHTML = '<div class="vh-top"><h1>' + smark(s) + esc(s.name) + ' <span class="muted">· Collections</span></h1><span class="cnt">' +
      (L === 'loading' ? 'Your collections · ' + (sid === 'steam' ? 'reading' : 'loading') : !tscReady(sid) ? 'Your collections ' + W.where : (cols.length ? plural(cols.length, 'collection') : 'No collections') + (hid.length ? ' · ' + plural(hid.length, 'hidden game') : '') + upd) + '</span></div>' +
      '<div class="vh-row" data-nav="h"><span class="sp"></span>' + (tscReady(sid) ? '<button class="btn" data-f data-k="tsch-ref" data-a="tscRefresh" data-id="' + sid + '" data-al="Refresh">Refresh</button>' : '') + '</div>';
    if (L === 'loading') { grid.innerHTML = '<p class="note" style="grid-column:1/-1;margin:0"><span class="sspin"></span> ' + (sid === 'steam' ? 'Reading your Steam collections…' : 'Loading your GOG.com tags…') + '</p><div class="trc-tiles"><i class="trc-tile sk"></i><i class="trc-tile sk"></i><i class="trc-tile sk"></i></div>'; return; }
    if (L === 'noclient') { grid.innerHTML = st({ h: 'Steam isn\'t installed', p: 'GRID reads your collections from the Steam client on this PC. Install Steam and sign in once, then press Check again.', b: B('Check again', 'tscRecheck', 1) }); return; }
    if (L === 'nosignin') { grid.innerHTML = st({ h: 'Sign in to Steam on this PC', p: 'GRID reads your collections from Steam\'s files on this PC, and ' + esc(s.account) + ' hasn\'t signed in to Steam here yet. Sign in to Steam as ' + esc(s.account) + ', then press Check again.', b: B('Check again', 'tscRefresh', 1) + B('Open Steam', 'tscOpenStore') }); return; }
    if (L === 'fail') {
      grid.innerHTML = sid === 'steam' ? st({ tone: 'err', h: 'Couldn\'t read your Steam collections', p: 'GRID couldn\'t read Steam\'s collections file on this PC. Steam may be saving it right now. Try again in a moment.', b: B('Retry', 'tscRefresh', 1) })
        : st({ tone: 'err', h: 'Couldn\'t load your collections', p: 'GRID couldn\'t reach GOG.com. Check the connection and try again.', b: B('Retry', 'tscRefresh', 1) });
      return;
    }
    if (!cols.length && !hid.length) {
      grid.innerHTML = st({ h: 'No collections yet', p: sid === 'steam' ? 'Collections are lists of games you make in Steam\'s Library, on any device. Make one there, or mark a game as a favorite, and it shows here after a refresh.'
        : 'GRID shows the tags you set on GOG.com as collections. Tag a game in your GOG.com library, on any device, and it shows here after a refresh. GOG Galaxy\'s tags stay in the Galaxy app.', b: B('Refresh', 'tscRefresh', 1) });
      return;
    }
    grid.innerHTML = (cols.length ? '<div class="trc-tiles">' + cols.map(function (c) { return tscTile(sid, c); }).join('') + '</div>'
        : '<p class="trc-noown">No collections yet. ' + (sid === 'steam' ? 'Make one in Steam\'s Library, on any device, and it shows here after a refresh.' : 'Tag a game in your GOG.com library, on any device, and it shows here after a refresh.') + '</p>') +
      (hid.length ? '<div class="trc-tiles tsc-hidrow">' + tscTile(sid, TSC_HIDCOL) + '</div>' : '') +
      (sid === 'gog' ? '<p class="tsc-foot">GRID shows the tags you set on GOG.com. GOG Galaxy\'s tags stay in the Galaxy app.</p>' : '');
    return;
  }
  var c = v.c, all = tscGames(sid, c), inst = all.filter(function (g) { return g.inst; }).length, not = tscNot(c), L2 = libList();
  var cnt = S.libQ ? L2.length + ' of ' + plural(all.length, 'game') + ' match' : (all.length ? plural(all.length, 'game') + ' · ' + inst + ' installed' : 'No games') + upd;
  var desc = c.hid ? 'Hidden ' + W.where + '. They don\'t show anywhere else in GRID. ' + W.unhide : c.dyn ? 'Steam fills this collection from its filters. Change them in Steam.' : '';
  var chips = (c.dyn ? '<span class="chip trc-chip">' + TSC_FUNNEL + 'Dynamic</span>' : '') + (not ? '<span class="chip">' + not + ' not shown</span>' : '') + (S.libQ ? '<span class="chip">Search: <b>' + esc(S.libQ) + '</b></span>' : '');
  h.innerHTML = '<div class="vh-top"><h1>' + esc(c.t) + (c.fav ? '<span class="trc-mark star">' + gIcon('star', 20) + '</span>' : '') + ' <span class="muted">· ' + (c.hid ? esc(s.name) : W.kind) + '</span></h1><span class="cnt">' + cnt + '</span></div>' +
    (desc ? '<p class="trc-desc">' + desc + '</p>' : '') +
    '<div class="vh-row" data-nav="h">' + chips + '<span class="sp"></span>' +
    (c.hid ? '<button class="btn" data-f data-k="tsch-open" data-a="tscOpenStore" data-id="' + sid + '" data-al="Open">' + W.open + '</button>' : '') +
    '<button class="btn" data-f data-k="tsch-ref" data-a="tscRefresh" data-id="' + sid + '" data-al="Refresh">Refresh</button>' + (all.length ? '<span class="chip">' + gl('Y') + ' Search</span>' : '') + '</div>';
  if (!all.length) {
    grid.innerHTML = c.hid ? st({ h: 'No hidden games', p: 'Games you hide ' + W.where + ' show here, and nowhere else in GRID.', b: B('Refresh', 'tscRefresh') })
      : c.dyn ? st({ h: esc(c.t) + ' has no games right now', p: 'Steam fills it from its filters. Games show here when they match.', b: B('Refresh', 'tscRefresh') })
      : not ? st({ h: 'No games in ' + esc(c.t), p: 'It holds ' + plural(not, 'item') + ' GRID doesn\'t list here, like non-Steam shortcuts that Steam ROM Manager adds. GRID shows only Steam games you own.' })
      : st({ h: esc(c.t) + ' is empty', p: sid === 'steam' ? 'Add games to it in Steam\'s Library, on any device. They show here after a refresh.' : 'Tag games with it in your GOG.com library, on any device. They show here after a refresh.', b: B('Refresh', 'tscRefresh') });
    return;
  }
  grid.innerHTML = L2.length ? L2.map(function (g) { return scover(g, { k: 'tscg' }); }).join('') : '<div class="empty"><h2>' + (c.hid ? 'No hidden games match “' + esc(S.libQ) + '”' : 'No games in ' + esc(c.t) + ' match “' + esc(S.libQ) + '”') + '</h2>Press ' + gl('Y') + ' to change the search.</div>';
}
var tscPaintX = libPaint;
libPaint = function () {
  tscFix();
  var v = tscView();
  if (v) {
    var m = document.querySelector('#stage .split .main'); if (!m) return;
    if (!$('lib-grid')) { m.removeAttribute('id'); m.innerHTML = GRIDMAIN; }
    tscPaint(v); return;
  }
  tscPaintX();
  var r = S.libRail || '';
  /* All games, Recent and Updates never hold a hidden game. */
  if (['all', 'recent', 'updates'].indexOf(r) >= 0) {
    var grid = $('lib-grid'), gone = 0;
    if (grid) STV.games.forEach(function (g) { if (!g.hid) return; grid.querySelectorAll('.cv[data-sid="' + g.id + '"]').forEach(function (el) { el.remove(); gone++; }); });
    if (gone) { var c = $('lib-h').querySelector('.cnt'), n = grid.querySelectorAll('.cv').length; if (c) c.textContent = n + ' game' + (n === 1 ? '' : 's'); }
  }
  /* Installed and Available: a quiet chip says how many of this list's games are hidden. */
  var m2 = /^st:(steam|gog):(inst|avail)$/.exec(r);
  if (m2 && tscHidOn(m2[1])) {
    var n2 = tscHid(m2[1]).filter(function (g) { return m2[2] === 'inst' ? g.inst : !g.inst; }).length, row = $('lib-h') && $('lib-h').querySelector('.vh-row'), first = row && row.querySelector('.chip');
    var chip = '<button class="chip tsc-hidchip" data-f data-k="sh-hid" data-a="tscOpen" data-key="st:' + m2[1] + ':col:hidden" data-al="Open">' + TSC_EYEOFF + n2 + ' hidden</button>';
    if (n2 && row) { if (first) first.insertAdjacentHTML('afterend', chip); else row.insertAdjacentHTML('afterbegin', chip); }
  }
};
var tscHintsX = TABS.library.hints, tscYX = TABS.library.y, tscLtX = TABS.library.lt;
function tscGamesOn() { var v = tscView(); return v && v.c && tscReady(v.sid) && tscGames(v.sid, v.c).length; }
TABS.library.hints = function (el) { if (!tscView()) return tscHintsX(el); return tscGamesOn() ? [['Y', 'Search']] : []; };
TABS.library.y = function () {
  var v = tscView(); if (!v) return tscYX();
  if (!tscGamesOn()) return;
  openOSK({ title: v.c.hid ? 'Search hidden games' : 'Search ' + v.c.t, value: S.libQ, kind: 'search', onInput: function (q) { S.libQ = q; libPaint(); }, onDone: function (q) { S.libQ = q; libPaint(); } });
};
TABS.library.lt = function () { if (tscView()) return; tscLtX(); };

/* The game page of a hidden game says where it shows, and where to unhide it. */
var tscDetPage = sdetails;
sdetails = function (g, drv) {
  var p = tscDetPage(g, drv); if (!g.hid) return p;
  var r = p.render; p.render = function () { return r.apply(this, arguments).replace('<div class="lp">', '<div class="lp">Hidden ' + TSC_W[g.s].where + ' · shows only in <b>Collections › Hidden games</b><br>'); };
  return p;
};

/* ---- actions ---- */
ACT.tscOpen = function (el) {
  var k = el.dataset.key, sid = k.split(':')[1];
  S.folds[sid + '-cols'] = true; S.folds['st-' + sid] = true; tscFoldSave(); trfSave();
  S.libRail = k; S.libQ = ''; TABS.library._k = 'r-' + k; rJump(); ACT.railOpen();
};
ACT.tscRefresh = function (el) {
  var sid = el.dataset.id, keep = TSC[sid].list === 'none' || TSC[sid].list === 'nonehid' ? TSC[sid].list : '';
  TSC[sid].list = 'loading'; repaint();
  setTimeout(function () { TSC[sid].list = keep; sst(sid).refreshed = 'just now'; repaint(); }, sid === 'steam' ? 700 : 1400);
};
ACT.tscRecheck = function () { sst('steam').client = true; TSC.steam.list = ''; toast('Steam client found'); repaint(); };
ACT.tscOpenStore = function (el) { var o = TSC_W[el.dataset.id].opening; toast(o[0], { s: o[1] }); };
/* Prototype: the collections' states, from the Menu. */
function tscStateSheet(sid) {
  var set = function (fn) { return function () { var s = sst(sid); if (sid === 'steam') s.client = true; TSC[sid].list = ''; TSC.hidNone[sid] = false; fn(s); repaint(); }; };
  var items = [{ label: 'Normal', fn: set(function () {}) },
    { label: sid === 'steam' ? 'Reading collections' : 'Loading tags', fn: set(function () { TSC[sid].list = 'loading'; }) },
    { label: 'No collections', fn: set(function () { TSC[sid].list = 'none'; }) },
    { label: 'No collections, some games hidden', fn: set(function () { TSC[sid].list = 'nonehid'; }) }];
  if (sid === 'steam') items.push({ label: 'Steam not installed', fn: set(function (s) { s.client = false; }) }, { label: 'Not signed in to Steam on this PC', fn: set(function () { TSC.steam.list = 'nosignin'; }) });
  items.push({ label: sid === 'steam' ? 'Couldn\'t read the collections' : 'Couldn\'t load the collections', fn: set(function () { TSC[sid].list = 'fail'; }) },
    { label: 'No hidden games (on Hidden games)', fn: set(function () { TSC.hidNone[sid] = true; }) });
  openSheet({ title: 'Show a ' + sst(sid).name + ' collections state', sub: 'Prototype only', items: items });
}
function tscShow(k) { return function () { var sid = k.split(':')[1]; S.pages = []; S.tab = 'library'; S.libRail = k; S.folds['st-' + sid] = true; trfSave(); TABS.library._k = 'r-' + k; rJump(); }; }
var tscGuideX = guideMenu;
guideMenu = function () {
  tscGuideX();
  var L = S.layers[S.layers.length - 1], box = L && L.el.querySelector('.guide'); if (!box || !L.gp) return;
  [['Show: Library › Steam › Collections', tscShow('st:steam:cols')], ['Show: Library › GOG › Collections', tscShow('st:gog:cols')],
    ['Show: a Steam collections state…', function () { tscStateSheet('steam'); }], ['Show: a GOG collections state…', function () { tscStateSheet('gog'); }]].forEach(function (it) {
    var i = L.gp.push(it) - 1; box.insertAdjacentHTML('beforeend', '<button class="opt" data-f data-k="gp' + i + '" data-gp="' + i + '">' + esc(it[0]) + '</button>');
  });
};
