/* ==== Steam and GOG Collections (designed 2026-11-30; user decisions of that day).
   - Each of the Steam and GOG rail groups gets a **Collections** row under Installed
     and Available, exactly as itch.io's: its own chevron folds the collections nested
     under it (fold ids `steam:collections` / `gog:collections` in `grid.railClosed`,
     shared with TV mode; never seen, open); the row's name opens an overview of tiles;
     a collection shows its games with the store's own cards (Play / Install /
     Install in Steam), installed and not installed mixed.
   - Steam: the collections from the Steam client's own files on this computer (no
     cover, no description). **Favorites** (Steam's star) first, then your collections
     and the dynamic ones GRID can fill, A-Z; **Hidden games** last, after a hairline.
     A dynamic collection wears the funnel and says Steam fills it from its filters; one
     GRID can't fill from what it knows is left out. Non-Steam shortcuts (Steam ROM
     Manager's) and apps GRID doesn't list are counted as "N not shown".
   - GOG: the tags you set on GOG.com, A-Z exactly as GOG.com spells them (often ALL
     CAPS); **Hidden games** (GOG.com's hidden flag) last. GOG Galaxy's own tags can't
     be read; the overview says so in one line.
   - Hidden games show only in Hidden games: never in All games, Recent, Updates,
     Installed, Available, another collection or a search. The store's Installed and
     Available headers carry a quiet "N hidden" chip that opens Hidden games. GRID only
     reads: unhiding happens in Steam / on GOG.com, and the header says how.
   - The Collections row shows while the store can list your games (connected, and
     Available not blocked by a key or tool problem); it reads all collections at once,
     so there is no per-collection loading or failure.
   itch.io's Collections (itch.js) and RomM's (romm_col.js) are the model. ==== */

/* Games only Hidden games shows (`hid`): GRID never lists them anywhere else. */
[
  { id: 'sh1', s: 'steam', t: 'Tin Soldier Arena', c: 'hsl(5 30% 34%)', inst: true, os: 'steam', played: 'last month', size: 2.1, disk: 2.9, dev: 'Toybox', year: 2019, genre: 'Strategy', hid: true },
  { id: 'sh2', s: 'steam', t: 'Pixel Pub Quiz', c: 'hsl(55 35% 34%)', inst: false, size: .4, disk: .6, dev: 'Last Orders', year: 2021, genre: 'Party', hid: true },
  { id: 'gh1', s: 'gog', t: 'Grey Ward', c: 'hsl(220 8% 36%)', inst: false, size: 4.8, disk: 6.5, builds: ['windows'], dev: 'Old Lamp', year: 2016, genre: 'Adventure', hid: true }
].forEach(function (g) { ST.games.push(g); });
/* Hidden games leave every normal list: Installed, Available (and so the rail counts). */
var scOrigOf = stOf;
stOf = function (sid) { return scOrigOf(sid).filter(function (g) { return !g.hid; }); };
function scHid(sid) { return ST.games.filter(function (g) { return g.s === sid && g.hid; }); }

/* The collections. `items`: game ids in the store's order; `dyn`: filled by Steam's
   filters (GRID works it out from what it knows: here, installed games); `notShown`:
   members GRID doesn't list (non-Steam shortcuts, apps that aren't games you own). */
var SC = {
  steam: { list: '', cols: [
    { id: 'fav', t: 'Favorites', fav: 1, items: ['s1', 's5', 's3'] },
    { id: 'cozy', t: 'Cozy evenings', items: ['s1', 's6', 's4'] },
    { id: 'horror', t: 'Horror nights', items: ['s2', 'sh1'], notShown: 1 },
    { id: 'switch', t: 'Nintendo Switch', items: [], notShown: 24 },
    { id: 'ready', t: 'Ready to play', dyn: function () { return stOf('steam').filter(function (g) { return g.inst; }).map(function (g) { return g.id; }); } },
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
  hidNone: { steam: false, gog: false }
};
/* list (prototype state): '' | 'loading' (GOG: loading tags; Steam: reading the file) |
   'none' (no collections) | 'nonehid' (no collections, some hidden games) | 'fail' |
   Steam only: 'noclient' (Steam not installed) | 'nosignin' (the account never signed in
   to Steam on this computer). */
SC.steam.cols.sort(function (a, b) { if (!!a.fav !== !!b.fav) return a.fav ? -1 : 1; return a.t.localeCompare(b.t, undefined, { sensitivity: 'base' }); });
SC.gog.cols.sort(function (a, b) { return a.t.localeCompare(b.t, undefined, { sensitivity: 'base' }); });
var SC_FUNNEL = '<svg class="g-icon" viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5h16l-6.2 7.6v5.2l-3.6 1.8v-7Z"/></svg>';
var SC_EYEOFF = '<svg class="g-icon" viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 3l18 18"/><path d="M10.6 5.1A9.8 9.8 0 0 1 12 5c5 0 8.5 4.3 9.5 7a12 12 0 0 1-2.6 3.7"/><path d="M6.6 6.6C4.4 8 3 10.2 2.5 12c1 2.7 4.5 7 9.5 7a9.6 9.6 0 0 0 5.4-1.6"/><path d="M9.9 9.9a3 3 0 0 0 4.2 4.2"/></svg>';
var SC_WORDS = {
  steam: { where: 'in Steam', place: 'Steam’s Library', open: 'Open Steam', openToast: 'Opens Steam’s Library', kind: 'Steam collection',
    unhide: 'To unhide one, use Manage › Unhide this game in Steam.' },
  gog: { where: 'on GOG.com', place: 'your GOG.com library', open: 'Open GOG.com', openToast: 'Opens your library on GOG.com in your browser', kind: 'GOG tag',
    unhide: 'To unhide one, use Unhide on the game in your GOG.com library.' }
};
var SC_GALAXY = 'GRID shows the tags you set on GOG.com. GOG Galaxy’s tags stay in the Galaxy app.';
var SC_NOTSHOWN = 'Non-Steam shortcuts (like the ones Steam ROM Manager adds), apps that aren’t games you own and hidden games don’t show. GRID lists only Steam games you own here.';
function scFold(sid) { return sid + ':collections'; }
/* The Collections row shows while the store can list your games. */
function scOn(sid) { var s = stS(sid), b = stAvailBlock(s); return s.conn === 'ok' && (b === '' || b === 'loading'); }
/* The state the collections are in: the store's own loading first, then the prototype's. */
function scState(sid) {
  var s = stS(sid);
  if (sid === 'steam' && !s.client) return 'noclient';
  if (stAvailBlock(s) === 'loading') return 'loading';
  return SC[sid].list;
}
function scReady(sid) { var L = scState(sid); return L === '' || L === 'none' || L === 'nonehid'; }
function scCols(sid) { var L = scState(sid); return L === '' ? SC[sid].cols : []; }
function scHidOn(sid) { return scReady(sid) && SC[sid].list !== 'none' && !SC.hidNone[sid] && scHid(sid).length > 0; }
function scItems(c) { return c.dyn ? c.dyn() : c.items; }
/* A collection's games: only games GRID lists for the store; hidden games only in Hidden games. */
function scGames(sid, c) {
  if (c.id === 'hidden') return scHidOn(sid) ? scHid(sid) : [];
  return scItems(c).map(stG).filter(function (g) { return g && !g.hid; });
}
function scNot(sid, c) { if (c.id === 'hidden') return 0; return (c.notShown || 0) + scItems(c).map(stG).filter(function (g) { return g && g.hid; }).length; }
function scHidCol(sid) { return { id: 'hidden', t: 'Hidden games', hid: 1 }; }
function scCol(sid, id) { if (id === 'hidden') return scHidCol(sid); return SC[sid].cols.filter(function (c) { return c.id === id; })[0]; }
function scView() {
  var f = S.view === 'library' ? S.libFilter || '' : '', m = /^st:(steam|gog):cols$/.exec(f);
  if (m) return { sid: m[1], all: true };
  m = /^st:(steam|gog):col:(\w+)$/.exec(f); return m ? { sid: m[1], id: m[2], c: scCol(m[1], m[2]) } : null;
}
function scMarks(c) {
  return (c.fav ? '<span class="rc-mark star" title="Favorites" data-icon="star" data-size="11"></span>' : '') +
    (c.dyn ? '<span class="rc-mark" title="Dynamic: Steam fills it from its filters">' + SC_FUNNEL + '</span>' : '') +
    (c.hid ? '<span class="rc-mark" title="Hidden games">' + SC_EYEOFF + '</span>' : '');
}

/* ---- the rail: Collections under Available; collections, a hairline, Hidden games ---- */
var scOrigRail = stRailHTML;
stRailHTML = function (sv) {
  var h = scOrigRail(sv);
  ['gog', 'steam'].forEach(function (sid) {
    var at = h.indexOf('data-key="st:' + sid + ':avail"');
    if (at < 0 || !scOn(sid)) return;
    var end = h.indexOf('</button>', at) + 9, v = scView(), mine = v && v.sid === sid, L = scState(sid);
    var cols = scCols(sid), hid = scHidOn(sid) || (mine && v.id === 'hidden' && scReady(sid));
    var can = scReady(sid) && (cols.length > 0 || hid), open = !rfIsClosed(scFold(sid));
    var holds = mine && v.c && (!open || !can), sel = (mine && v.all) || holds;
    var cnt = L === 'loading' ? '<span class="g-rail-count st-wait" aria-label="Loading"><span class="st-spin"></span></span>'
      : !scReady(sid) ? '<span class="g-rail-count st-warn" aria-label="Needs attention">!</span>' : '<span class="g-rail-count">' + cols.length + '</span>';
    var row = '<div class="g-rail-item st-row sc-colrow' + (sel ? ' active' : '') + '" data-key="st:' + sid + ':cols" data-sc-row="' + sid + '"' + (sel ? ' aria-current="page"' : '') + (holds ? ' title="Showing Collections › ' + esc(v.c.t) + '"' : '') + '>' +
      (can ? '<button class="sc-colchev" data-sc-fold="' + sid + '" aria-expanded="' + open + '" aria-label="' + (open ? 'Hide' : 'Show') + ' your ' + esc(stS(sid).name) + ' collections"><span data-icon="chevronRight" data-size="12"></span></button>' : '<span class="sc-colchev" aria-hidden="true"></span>') +
      '<button class="sc-colbtn"><span class="g-rail-label">Collections</span>' + cnt + '</button></div>';
    if (can && open) {
      var sub = function (c) {
        var k = 'st:' + sid + ':col:' + c.id, on = mine && v.id === c.id;
        return '<button class="g-rail-item st-row sc-colsub' + (on ? ' active' : '') + '" data-key="' + k + '"' + (on ? ' aria-current="page"' : '') + '><span class="g-rail-label">' + esc(c.t) + '</span>' + scMarks(c) + '<span class="g-rail-count">' + scGames(sid, c).length + '</span></button>';
      };
      row += cols.map(sub).join('');
      if (hid) row += '<div class="g-rail-item sc-sep' + (cols.length ? '' : ' first') + '" role="separator" aria-label="Hidden games"></div>' + sub(scHidCol(sid));
    }
    h = h.slice(0, end) + row + h.slice(end);
  });
  return h;
};
/* A selection that can't show any more falls back: to Collections, or Installed. */
function scFix() {
  var v = scView(); if (!v) return;
  if (!scOn(v.sid)) { S.libFilter = 'st:' + v.sid + ':inst'; return; }
  if (v.id && (!v.c || !scReady(v.sid) || (v.id !== 'hidden' && !scCols(v.sid).length))) S.libFilter = 'st:' + v.sid + ':cols';
}

/* ---- the overview and a collection's games ---- */
function scSel(sid, which) {
  var o = which === 'list'
    ? (sid === 'steam' ? [['', 'Prototype: normal'], ['loading', 'reading collections'], ['none', 'no collections'], ['nonehid', 'no collections, some hidden'], ['noclient', 'Steam not installed'], ['nosignin', 'not signed in to Steam here'], ['fail', 'couldn’t read']]
      : [['', 'Prototype: normal'], ['loading', 'loading tags'], ['none', 'no collections'], ['nonehid', 'no collections, some hidden'], ['fail', 'couldn’t load']])
    : [['', 'Prototype: normal'], ['hidnone', 'no hidden games']];
  var cur = which === 'list' ? (sid === 'steam' && !stS('steam').client ? 'noclient' : SC[sid].list) : SC.hidNone[sid] ? 'hidnone' : '';
  return '<select class="small-btn bk-proto" data-sc-proto="' + sid + ':' + which + '" aria-label="Prototype state">' + o.map(function (x) { return '<option value="' + x[0] + '"' + (x[0] === cur ? ' selected' : '') + '>' + esc(x[1]) + '</option>'; }).join('') + '</select>';
}
function scStrip(sid, list) {
  var s = list.slice(0, 4).map(function (g) { return '<i style="background:' + g.c + '"></i>'; }).join('');
  return '<span class="sc-strip' + (s ? '' : ' none') + '">' + (s || stMark(stS(sid), 'lg')) + '</span>';
}
function scLine(sid, c) {
  var all = scGames(sid, c), n = all.length, inst = all.filter(function (g) { return g.inst; }).length, not = scNot(sid, c);
  return (c.dyn ? '<span class="rc-smart">' + SC_FUNNEL + 'Dynamic</span> · ' : '') + (n ? stPlural(n, 'game') + ' · ' + inst + ' installed' : 'No games') + (not ? ' · ' + not + ' not shown' : '');
}
function scTile(sid, c) {
  var sub = c.hid ? 'Hidden ' + SC_WORDS[sid].where + '. Shown only here.' : c.dyn ? 'Steam fills it from its filters.' : '';
  return '<button class="sc-tile' + (c.hid ? ' hid' : '') + '" data-sc-open="' + sid + ':' + c.id + '">' + scStrip(sid, scGames(sid, c)) +
    '<b>' + esc(c.t) + (c.fav ? '<span class="rc-mark star" data-icon="star" data-size="12"></span>' : '') + (c.hid ? '<span class="rc-mark">' + SC_EYEOFF + '</span>' : '') + '</b>' +
    '<span class="note">' + scLine(sid, c) + '</span>' + (sub ? '<span class="note rc-tsub">' + sub + '</span>' : '') + '</button>';
}
function scLoadingLine(sid) { return sid === 'steam' ? 'Reading your Steam collections…' : 'Loading your GOG.com tags…'; }
function scRender(v) {
  var sid = v.sid, s = stS(sid), W = SC_WORDS[sid], g = $('lib-grid'), chips = $('lib-chips'), mk = stMark(s, 'lg'), L = scState(sid);
  var q = S.q.library.trim(), ql = q.toLowerCase();
  chips.hidden = false; g.className = 'grid'; g.style.setProperty('--card-w', S.cardW + 'px');
  var sel = document.querySelector('[data-view=library] [data-bk-select]'); if (sel) sel.hidden = true;
  var upd = sid === 'gog' ? ' · updated ' + s.refreshed : '';
  if (v.all) {
    var cols = scCols(sid), hid = scHidOn(sid) ? scHid(sid) : [];
    $('lib-title').innerHTML = esc(s.name) + ' <span class="st-sub">· Collections</span>';
    $('lib-count').textContent = L === 'loading' ? 'Your collections · ' + (sid === 'steam' ? 'reading' : 'loading')
      : !scReady(sid) ? 'Your collections ' + W.where
      : (cols.length ? stPlural(cols.length, 'collection') : 'No collections') + (hid.length ? ' · ' + stPlural(hid.length, 'hidden game') : '') + upd;
    chips.innerHTML = (scReady(sid) ? '<button class="small-btn" data-sc-refresh="' + sid + '">Refresh</button>' : '') + scSel(sid, 'list');
    if (L === 'loading') { g.innerHTML = '<p class="st-loading-line" style="grid-column:1/-1"><span class="st-spin"></span>' + scLoadingLine(sid) + '</p><div class="sc-tiles">' + [0, 1, 2].map(function () { return '<div class="sc-tile st-skel" aria-hidden="true"></div>'; }).join('') + '</div>'; return; }
    if (L === 'noclient') { g.innerHTML = stState({ icon: mk, h: 'Steam isn’t installed', p: 'GRID reads your collections from the Steam client on this computer. Install Steam and sign in once, then check again.', acts: '<button class="g-btn" data-sc-recheck>Check again</button>' }); return; }
    if (L === 'nosignin') { g.innerHTML = stState({ icon: mk, h: 'Sign in to Steam on this computer', p: 'GRID reads your collections from Steam’s files on this computer, and ' + esc(s.account) + ' hasn’t signed in to Steam here yet. Sign in to Steam as ' + esc(s.account) + ', then check again.', acts: '<button class="g-btn" data-sc-refresh="steam">Check again</button><button class="g-btn secondary" data-toast="Opens Steam">Open Steam</button>' }); return; }
    if (L === 'fail') {
      g.innerHTML = sid === 'steam' ? stState({ tone: 'err', icon: mk, h: 'Couldn’t read your Steam collections', p: 'GRID couldn’t read Steam’s collections file on this computer. Steam may be saving it right now. Try again in a moment.', acts: '<button class="g-btn" data-sc-refresh="steam">Retry</button>' })
        : stState({ tone: 'err', icon: mk, h: 'Couldn’t load your collections', p: 'GRID couldn’t reach GOG.com. Check your connection and try again.', acts: '<button class="g-btn" data-sc-refresh="gog">Retry</button>' });
      return;
    }
    var how = sid === 'steam' ? 'Collections are lists of games you make in Steam’s Library. Make one there, or mark a game as a favorite, and it shows here after a refresh.'
      : 'GRID shows the tags you set on GOG.com as collections. Tag a game in your GOG.com library and it shows here after a refresh. GOG Galaxy’s tags stay in the Galaxy app.';
    if (!cols.length && !hid.length) { g.innerHTML = stState({ icon: mk, h: 'No collections yet', p: how, acts: '<button class="g-btn" data-sc-refresh="' + sid + '">Refresh</button><button class="g-btn secondary" data-toast="' + W.openToast + '">' + W.open + '</button>' }); return; }
    var hit = function (c) { return !ql || c.t.toLowerCase().indexOf(ql) >= 0; };
    var c2 = cols.filter(hit), h2 = hid.length && hit(scHidCol(sid));
    if ((cols.length || hid.length) && !c2.length && !h2) { g.innerHTML = '<p class="g-panel empty">No collections match “' + esc(q) + '”</p>'; return; }
    g.innerHTML = (cols.length ? (c2.length ? '<div class="sc-tiles">' + c2.map(function (c) { return scTile(sid, c); }).join('') + '</div>' : '')
        : '<p class="g-panel rc-noown">No collections yet. ' + (sid === 'steam' ? 'Make one in Steam’s Library and it shows here after a refresh.' : 'Tag a game in your GOG.com library and it shows here after a refresh.') + '</p>') +
      (h2 ? '<div class="sc-tiles sc-hidrow">' + scTile(sid, scHidCol(sid)) + '</div>' : '') +
      (sid === 'gog' ? '<p class="note sc-foot">' + SC_GALAXY + '</p>' : '');
    gIcons(g); return;
  }
  var c = v.c, all = scGames(sid, c), inst = all.filter(function (x) { return x.inst; }).length, not = scNot(sid, c);
  var list = all.filter(function (x) { return !ql || x.t.toLowerCase().indexOf(ql) >= 0; });
  $('lib-title').innerHTML = esc(c.t) + (c.fav ? ' <span class="rc-mark star" data-icon="star" data-size="14"></span>' : '') + ' <span class="st-sub">· ' + (c.hid ? esc(s.name) : W.kind) + '</span>';
  $('lib-count').textContent = (all.length ? stPlural(all.length, 'game') + ' · ' + inst + ' installed' : 'No games') + upd;
  var cc = [];
  if (c.dyn) cc.push('<span class="g-chip-outline rc-chip" title="Steam fills this collection from its filters. Change them in Steam.">' + SC_FUNNEL + 'Dynamic</span>');
  if (not) cc.push('<span class="g-chip-outline" title="' + SC_NOTSHOWN + '">' + not + ' not shown</span>');
  if (c.hid) cc.push('<button class="small-btn" data-toast="' + W.openToast + '">' + W.open + '</button>');
  cc.push('<button class="small-btn" data-sc-refresh="' + sid + '">Refresh</button>');
  chips.innerHTML = cc.join('') + (c.hid ? scSel(sid, 'one') : '');
  if (!all.length) {
    g.innerHTML = c.hid ? stState({ icon: mk, h: 'No hidden games', p: 'Games you hide ' + W.where + ' show here, and nowhere else in GRID.', acts: '<button class="g-btn secondary" data-sc-refresh="' + sid + '">Refresh</button>' })
      : c.dyn ? stState({ icon: mk, h: esc(c.t) + ' has no games right now', p: 'Steam fills it from its filters. Games show here when they match.', acts: '<button class="g-btn secondary" data-sc-refresh="steam">Refresh</button>' })
      : not ? stState({ icon: mk, h: 'No games in ' + esc(c.t), p: 'It holds ' + stPlural(not, 'item') + ' GRID doesn’t list here, like non-Steam shortcuts that Steam ROM Manager adds. GRID shows only Steam games you own.' })
      : stState({ icon: mk, h: esc(c.t) + ' is empty', p: sid === 'steam' ? 'Add games to it in Steam’s Library. They show here after a refresh.' : 'Tag games with it in your GOG.com library. They show here after a refresh.', acts: '<button class="g-btn secondary" data-sc-refresh="' + sid + '">Refresh</button>' });
    gIcons(g); return;
  }
  if (!list.length) { g.innerHTML = '<p class="g-panel empty">' + (c.hid ? 'No hidden games match “' + esc(q) + '”' : 'No games in ' + esc(c.t) + ' match “' + esc(q) + '”') + '</p>'; return; }
  stGrid(list, false);
}
var scOrigView = stRenderView;
stRenderView = function (sv) {
  var v = scView();
  if (v && v.sid === sv.s.id) { scRender(v); return; }
  scOrigView(sv);
  /* Installed and Available: a quiet chip says how many of this list's games are hidden. */
  if ((sv.s.id === 'steam' || sv.s.id === 'gog') && (sv.part === 'inst' || sv.part === 'avail') && scHidOn(sv.s.id)) {
    var n = scHid(sv.s.id).filter(function (g) { return sv.part === 'inst' ? g.inst : !g.inst; }).length;
    var chips = $('lib-chips'), first = chips.firstElementChild;
    var chip = '<button class="g-chip-outline sc-hidchip" data-sc-open="' + sv.s.id + ':hidden" title="Games you hid ' + SC_WORDS[sv.s.id].where + ' don’t show here. Open Hidden games to see them.">' + SC_EYEOFF + n + ' hidden</button>';
    if (n) { if (first && first.classList.contains('g-chip-outline')) first.insertAdjacentHTML('afterend', chip); else chips.insertAdjacentHTML('afterbegin', chip); }
  }
};
/* The collection header's description line and search placeholder, after RomM's header reset. */
var scOrigLib = renderLibrary;
renderLibrary = function () {
  scFix();
  scOrigLib();
  var v = scView(); if (!v) return;
  if (typeof rcHead === 'function') rcHead(true);
  var W = SC_WORDS[v.sid], d = !v.c ? '' : v.c.hid ? 'Hidden ' + W.where + '. They don’t show anywhere else in GRID. ' + W.unhide : v.c.dyn ? 'Steam fills this collection from its filters. Change them in Steam.' : '';
  if (d) $('lib-count').insertAdjacentHTML('afterend', '<p class="rc-desc">' + d + '</p>');
  if (typeof rcPlaceholder === 'function') rcPlaceholder(v.all ? 'Search collections…' : v.c.hid ? 'Search hidden games…' : 'Search ' + v.c.t + '…');
  gIcons($('lib-head'));
};

/* All games, Recent and Updates never hold a hidden game. */
stMixIn = function () {
  var f = S.libFilter; if (['all', 'recent', 'updates'].indexOf(f) < 0) return;
  var vis = function (g) { return g.inst && !g.hid && stShown(stS(g.s)); };
  var list = ST.games.filter(function (g) { return vis(g) && stMatch(g) && (f === 'all' || (f === 'recent' ? /today|yesterday|days? ago|week ago/.test(g.played || '') : g.upd)); });
  if (!list.length) return;
  var el = $('lib-grid'), empty = el.querySelector('.empty'); if (empty) empty.remove();
  el.insertAdjacentHTML('beforeend', list.map(function (g) { return stCard(g, true); }).join(''));
  gIcons(el);
  var n = el.querySelectorAll('[data-game],[data-sgame]').length;
  $('lib-count').textContent = n + (n === 1 ? ' game' : ' games');
  var rail = $('lib-rail');
  var fix = function (key, add) { var b = rail.querySelector('[data-key="' + key + '"] .g-rail-count'); if (b) b.textContent = +b.textContent + add; };
  fix('all', ST.games.filter(vis).length);
  fix('updates', ST.games.filter(function (g) { return vis(g) && g.upd; }).length);
};

/* Details of a hidden game says where it shows, and where to unhide it. */
var scOrigDet = stRenderDetails;
stRenderDetails = function () {
  scOrigDet();
  var g = S.stDetail; if (!g || !g.hid) return;
  var first = $('d-left').querySelector('.g-meta-line');
  var line = '<p class="g-meta-line">Hidden ' + SC_WORDS[g.s].where + ' · shows only in Collections › Hidden games</p>';
  if (first) first.insertAdjacentHTML('beforebegin', line);
};

/* ---- events ---- */
function scGo(k) { S.view = 'library'; S.libFilter = k; S.q.library = ''; var q = document.querySelector('[data-search=library]'); if (q) q.value = ''; renderAll(); }
document.addEventListener('click', function (e) {
  var t = e.target, b;
  if (!t.closest) return;
  if ((b = t.closest('[data-sc-fold]'))) { e.stopPropagation(); var sid = b.getAttribute('data-sc-fold'); rfSet(scFold(sid), !rfIsClosed(scFold(sid))); renderLibrary(); var f = document.querySelector('#lib-rail [data-sc-fold="' + sid + '"]'); if (f) f.focus(); return; }
  if ((b = t.closest('[data-sc-row]'))) { e.stopPropagation(); var r = b.getAttribute('data-sc-row'); if (rfIsClosed(scFold(r)) && scReady(r)) rfSet(scFold(r), false); scGo('st:' + r + ':cols'); return; }
  if ((b = t.closest('[data-sc-open]'))) {
    e.stopPropagation(); var p = b.getAttribute('data-sc-open').split(':');
    rfSet(scFold(p[0]), false); if (rfIsClosed(p[0])) rfSet(p[0], false);
    scGo('st:' + p[0] + ':col:' + p[1]); return;
  }
  if ((b = t.closest('[data-sc-refresh]'))) {
    e.stopPropagation(); var rs = b.getAttribute('data-sc-refresh'), keep = SC[rs].list === 'nonehid' || SC[rs].list === 'none' ? SC[rs].list : '';
    SC[rs].list = 'loading'; renderLibrary();
    setTimeout(function () { SC[rs].list = keep; stS(rs).refreshed = 'just now'; renderLibrary(); }, rs === 'steam' ? 700 : 1400);
    return;
  }
  if (t.closest('[data-sc-recheck]')) { e.stopPropagation(); stApplyProto('steam', ''); SC.steam.list = ''; renderAll(); stToast('Steam client found'); return; }
}, true);
document.addEventListener('change', function (e) {
  var t = e.target, w = t.getAttribute && t.getAttribute('data-sc-proto'); if (!w) return;
  e.stopImmediatePropagation();
  var p = w.split(':'), sid = p[0];
  if (p[1] === 'one') { SC.hidNone[sid] = t.value === 'hidnone'; renderAll(); return; }
  if (sid === 'steam') { if (t.value === 'noclient') { stApplyProto('steam', 'noclient'); SC.steam.list = ''; } else { if (!stS('steam').client) stApplyProto('steam', ''); SC.steam.list = t.value; } }
  else SC.gog.list = t.value;
  if (t.value === 'none') SC.hidNone[sid] = false;
  renderAll();
}, true);
