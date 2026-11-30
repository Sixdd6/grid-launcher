/* ==== RomM Collections (designed 2026-11-30; user decisions of that day).
   - The RomM group gets a **Collections** row under its platform rows while RomM is
     connected. Its own chevron folds the collections nested under it; the row's name
     opens the overview. The fold is remembered with the groups' folds
     (`grid.railClosed`, id `romm:collections`, shared with TV mode); never seen, open.
   - Nested and in the overview: **your own** collections first (Favourites, then A-Z),
     then a separator captioned **Public**, then other people's public collections (A-Z
     by name, then owner). RomM's virtual collections (genres, franchises…) never show.
   - A collection shows its games in the Library grid: RomM's own cards, installed and
     server games mixed, Install / Play exactly as a platform row. Platform tags on.
   - Smart collections wear a small funnel mark and their rule (`filter_summary`);
     Favourites a small star; a public collection by someone else says "by <owner>";
     your own public collection stays in your group with a "Public" note.
   - Not connected (any state but Connected): no Collections row, as no platform rows.
     Can't load while connected: "!" on the row, "Couldn't load your collections".
   The itch.io Collections (itch.js) are the model; words and layout follow them. ==== */

/* An Atari Jaguar shelf on the server: a platform GRID has no emulator for (the
   Systems row says "No emulator GRID installs plays this system"). Its games show in
   its platform row and in collections like any other RomM game. */
PLAT.JAG = 'Atari Jaguar'; EMU.JAG = 'none'; BK_SIZE.JAG = 0.005;
[['Cobalt Runner', 'hsl(355 45% 30%)', '1995-03-02', '2026-10-20'], ['Tempest Yard', 'hsl(48 30% 28%)', '1994-11-23', '2026-10-21']].forEach(function (x) {
  G.push({ id: G.length, t: x[0], c: x[1], p: 'JAG', rel: x[2], added: x[3], installed: false, update: false, missing: false, cloud: false, local: '' });
});
var RC_J1 = G.length - 2, RC_J2 = G.length - 1;
/* The collections, as RomM lists them for the signed-in user (handmade and smart, own
   or public; `own` = user_id is yours). `items` are rom ids in RomM's order; `emu` counts
   Emulators-platform files in the collection, which never show (they aren't games).
   `cover`: the collection's own cover (`path_cover_small`); else the strip shows the
   first four game covers (`path_covers_small`). */
var RC_COLS = [
  { id: 'fav', t: 'Favourites', own: 1, fav: 1, items: [0, 4, 15, 8] },
  { id: 'coop', t: 'Couch co-op', own: 1, items: [1, 11, 6, 13, 5], desc: 'Two controllers, one sofa.' },
  { id: 'jag', t: 'Jaguar oddities', own: 1, pub: 1, items: [RC_J1, RC_J2], desc: 'Odd Atari Jaguar games for a rainy day.' },
  { id: 'new', t: 'Recently added', own: 1, smart: 1, rule: 'Added in the last 30 days', items: [5, 6, 8, 11], emu: 1 },
  { id: 'snes', t: 'SNES classics', own: 1, smart: 1, rule: 'Platform is Super Nintendo · Rating 95 or higher', items: [] },
  { id: 'next', t: 'To play next', own: 1, items: [] },
  { id: 'family', t: 'Family night', by: 'admin', pub: 1, items: [4, 11, 1, 3, 13], desc: 'Easy to pick up, fun for everyone.', cover: 'linear-gradient(135deg, hsl(32 70% 46%), hsl(350 55% 42%))' },
  { id: 'top', t: 'Top rated', by: 'admin', pub: 1, smart: 1, rule: 'Rating 90 or higher', items: [0, 2, 12, 7, 10] },
  { id: 'saturn', t: 'Saturn shelf', by: 'alex', pub: 1, items: [2, 9, 14] }
];
/* Order: your own, Favourites first then by name; then public ones by name, then owner. */
function rcSort(a, b) {
  if (!!a.own !== !!b.own) return a.own ? -1 : 1;
  if (a.own && !!a.fav !== !!b.fav) return a.fav ? -1 : 1;
  return a.t.localeCompare(b.t) || String(a.by || '').localeCompare(String(b.by || ''));
}
RC_COLS.sort(rcSort);
/* list: '' (loaded) | 'loading' | 'none' (no collections) | 'public' (only other people's) | 'fail'
   one: '' | 'loading' | 'fail' (the open collection) */
var RC = { list: '', one: '', refreshed: '2 min ago' };
var RC_FOLD = 'romm:collections';
var RC_FUNNEL = '<svg class="g-icon" viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5h16l-6.2 7.6v5.2l-3.6 1.8v-7Z"/></svg>';
function rcCols() { return RC.list === 'none' || RC.list === 'loading' || RC.list === 'fail' ? [] : RC.list === 'public' ? RC_COLS.filter(function (c) { return !c.own; }) : RC_COLS; }
function rcOwn() { return rcCols().filter(function (c) { return c.own; }); }
function rcPub() { return rcCols().filter(function (c) { return !c.own; }); }
function rcCol(id) { return rcCols().filter(function (c) { return c.id === id; })[0]; }
function rcGames(c) { return c.items.map(function (i) { return G[i]; }); }
function rcView() {
  var f = S.view === 'library' ? S.libFilter || '' : ''; if (f === 'romm:cols') return { all: true };
  var m = /^romm:col:(\w+)$/.exec(f); return m ? { id: m[1], c: rcCol(m[1]) } : null;
}
/* Systems in a collection with no default emulator (a platform row's "No default
   emulator" chip). Native and Windows games need none. */
function rcNoEmu(c) {
  var out = [];
  rcGames(c).forEach(function (g) { if (g.p !== 'LINUX' && g.p !== 'WIN' && (!EMU[g.p] || EMU[g.p] === 'none') && out.indexOf(g.p) < 0) out.push(g.p); });
  return out;
}
function rcMarks(c, size) {
  return (c.fav ? '<span class="rc-mark star" title="Favourites" data-icon="star" data-size="' + (size || 11) + '"></span>' : '') +
    (c.smart ? '<span class="rc-mark" title="Smart collection: RomM fills it from its rules">' + RC_FUNNEL + '</span>' : '');
}

/* ---- Platforms (user addition 2026-11-30): the platform rows fold under their own
   **Platforms** row, exactly like Collections: its own chevron (fold id
   `romm:platforms`, remembered with the groups), its name opens an overview of platform
   tiles. Installed and Emulators stay top-level rows: Emulators isn't a game platform. ---- */
var RP_FOLD = 'romm:platforms';
function rpPlats() { return rmPlats().filter(function (p) { return p !== 'emulators'; }); }
function rpCur() { return S.view === 'server' && S.platform !== 'emulators' && S.platform !== 'DISCOVER' ? S.platform : null; }
function rcPlatRail(h) {
  if (!rmOn() || !h) return h;
  var rows = [], re = /<button class="g-rail-item st-row( active)?" data-key="platform:([^"]+)"[\s\S]*?<\/button>/g, m;
  while ((m = re.exec(h))) if (m[2] !== 'emulators') rows.push(m[0]);
  if (!rows.length) return h;
  rows.forEach(function (r) { h = h.replace(r, ''); });
  var open = !rfIsClosed(RP_FOLD), cur = rpCur(), all = S.view === 'library' && S.libFilter === 'romm:plats', holds = cur && !open, sel = all || holds;
  var row = '<div class="g-rail-item st-row rc-colrow rp-row' + (sel ? ' active' : '') + '" data-key="romm:plats"' + (sel ? ' aria-current="page"' : '') + (holds ? ' title="Showing Platforms › ' + esc(PLAT[cur] || '') + '"' : '') + '>' +
    '<button class="rc-colchev" data-rp-fold aria-expanded="' + open + '" aria-label="' + (open ? 'Hide' : 'Show') + ' platforms"><span data-icon="chevronRight" data-size="12"></span></button>' +
    '<button class="rc-colbtn"><span class="g-rail-label">Platforms</span><span class="g-rail-count">' + rows.length + '</span></button></div>';
  if (open) row += rows.map(function (r) { return r.replace('class="g-rail-item st-row', 'class="g-rail-item st-row rc-colsub'); }).join('');
  return h + row;
}
/* The platform screens copy the rail: a folded Platforms row keeps holding the platform. */
var rpOrigSync = rmSyncSrvRail;
rmSyncSrvRail = function () {
  rpOrigSync();
  var sr = $('srv-rail'), r = sr && sr.querySelector('.rp-row'); if (!r || !rpCur() || !rfIsClosed(RP_FOLD)) return;
  r.classList.add('active'); r.setAttribute('aria-current', 'page');
  var g = r.closest('.rf-group'); if (g && g.classList.contains('closed')) g.classList.add('holds');
};
function rpTile(p) {
  var all = G.filter(function (g) { return g.p === p; }), rm = all.filter(function (g) { return !g.local; }), inst = rm.filter(function (g) { return g.installed; }).length;
  var strip = rm.slice(0, 4).map(function (g) { return '<i style="background:' + g.c + '"></i>'; }).join('');
  var noemu = p !== 'LINUX' && p !== 'WIN' && (!EMU[p] || EMU[p] === 'none');
  return '<button class="rc-tile" data-rp-open="' + p + '"><span class="rc-strip' + (strip ? '' : ' none') + '">' + (strip || rmMark('lg')) + '</span><b>' + esc(PLAT[p]) + '</b>' +
    '<span class="note">' + bkPlural(rm.length, 'game') + ' on RomM · ' + inst + ' installed</span>' + (noemu ? '<span class="note rc-warn">No default emulator</span>' : '') + '</button>';
}
function rpRender() {
  var g = $('lib-grid'), chips = $('lib-chips'), ps = rpPlats(), q = S.q.library.trim().toLowerCase();
  chips.hidden = false; g.className = 'grid'; rcHead(true);
  $('lib-title').innerHTML = 'RomM <span class="st-sub">· Platforms</span>';
  $('lib-count').textContent = bkPlural(ps.length, 'platform') + ' · ' + G.filter(function (x) { return !x.local && x.p !== 'emulators'; }).length + ' games on RomM';
  chips.innerHTML = '<button class="small-btn" data-rp-systems>Settings › Systems</button>';
  rcPlaceholder('Search platforms…');
  var hit = ps.filter(function (p) { return !q || PLAT[p].toLowerCase().indexOf(q) >= 0; });
  g.innerHTML = hit.length ? '<div class="rc-tiles">' + hit.map(rpTile).join('') + '</div>' : '<p class="g-panel empty">No platforms match “' + esc(S.q.library.trim()) + '”</p>';
  gIcons(g);
}

/* ---- the rail: Collections under the platform rows, collections nested under it ---- */
var rcOrigRail = rmRailHTML;
rmRailHTML = function () {
  var h = rcPlatRail(rcOrigRail());
  if (!rmOn() || !h) return h;
  var v = rcView(), open = !rfIsClosed(RC_FOLD), L = RC.list, ok = L === '' || L === 'public', n = rcCols().length;
  var holds = v && v.c && !open, sel = (v && v.all) || holds;
  var cnt = L === 'loading' ? '<span class="g-rail-count st-wait" aria-label="Loading"><span class="st-spin"></span></span>'
    : L === 'fail' ? '<span class="g-rail-count st-warn" aria-label="Couldn’t load">!</span>' : '<span class="g-rail-count">' + n + '</span>';
  var row = '<div class="g-rail-item st-row rc-colrow' + (sel ? ' active' : '') + '" data-key="romm:cols"' + (sel ? ' aria-current="page"' : '') + (holds ? ' title="Showing Collections › ' + esc(v.c.t) + '"' : '') + '>' +
    (ok && n ? '<button class="rc-colchev" data-rc-colfold aria-expanded="' + open + '" aria-label="' + (open ? 'Hide' : 'Show') + ' collections"><span data-icon="chevronRight" data-size="12"></span></button>' : '<span class="rc-colchev" aria-hidden="true"></span>') +
    '<button class="rc-colbtn"><span class="g-rail-label">Collections</span>' + cnt + '</button></div>';
  if (ok && open) {
    var sub = function (c) {
      var k = 'romm:col:' + c.id, on = v && v.c && v.c.id === c.id;
      return '<button class="g-rail-item st-row rc-colsub' + (on ? ' active' : '') + '" data-key="' + k + '"' + (on ? ' aria-current="page"' : '') + (c.by ? ' title="' + esc(c.t) + ' · by ' + esc(c.by) + '"' : '') + '>' +
        '<span class="g-rail-label">' + esc(c.t) + '</span>' + rcMarks(c) + '<span class="g-rail-count">' + c.items.length + '</span></button>';
    };
    row += rcOwn().map(sub).join('');
    if (rcPub().length) row += '<div class="g-rail-item rc-sep' + (rcOwn().length ? '' : ' first') + '" role="separator" aria-label="Public collections"><span>Public</span></div>' + rcPub().map(sub).join('');
  }
  return h + row;
};
/* A selection that can't show any more falls back: to Collections, or RomM › Installed. */
function rcFix() {
  var f = S.libFilter || '';
  if (f === 'romm:plats' && !rmOn()) { S.libFilter = rmInRail() ? 'romm:installed' : 'all'; return; }
  if (f.indexOf('romm:col') !== 0) return;
  if (!rmOn()) { S.libFilter = rmInRail() ? 'romm:installed' : 'all'; return; }
  var v = rcView(); if (v && v.id && !v.c) S.libFilter = 'romm:cols';
}

/* ---- the overview and a collection's games ---- */
function rcSel(o, cur, which) {
  return '<select class="small-btn bk-proto" data-rc-proto="' + which + '" aria-label="Prototype state">' + o.map(function (x) { return '<option value="' + x[0] + '"' + (x[0] === cur ? ' selected' : '') + '>' + esc(x[1]) + '</option>'; }).join('') + '</select>';
}
function rcProto(which) {
  return which === 'list' ? rcSel([['', 'Prototype: normal'], ['loading', 'loading collections'], ['none', 'no collections'], ['public', 'only public collections'], ['fail', 'collections can’t load']], RC.list, 'list')
    : rcSel([['', 'Prototype: normal'], ['loading', 'loading this collection'], ['fail', 'this collection can’t load']], RC.one, 'one');
}
function rcStrip(c) {
  if (c.cover) return '<span class="rc-strip one"><i style="background:' + c.cover + '"></i></span>';
  var s = rcGames(c).slice(0, 4).map(function (g) { return '<i style="background:' + g.c + '"></i>'; }).join('');
  return '<span class="rc-strip' + (s ? '' : ' none') + '">' + (s || rmMark('lg')) + '</span>';
}
function rcMeta(c) {
  var n = c.items.length;
  return (c.smart ? '<span class="rc-smart">' + RC_FUNNEL + 'Smart</span> · ' : '') + (n ? bkPlural(n, 'game') : 'No games') + (c.by ? ' · by ' + esc(c.by) : c.pub ? ' · Public' : '');
}
function rcTile(c) {
  var sub = c.smart ? c.rule : c.desc;
  return '<button class="rc-tile" data-rc-opencol="' + c.id + '">' + rcStrip(c) +
    '<b>' + esc(c.t) + (c.fav ? '<span class="rc-mark star" data-icon="star" data-size="12"></span>' : '') + '</b><span class="note">' + rcMeta(c) + '</span>' +
    (sub ? '<span class="note rc-tsub">' + esc(sub) + '</span>' : '') + '</button>';
}
function rcGroup(h, note, list) {
  return '<section class="rc-group" aria-label="' + h + '"><h3 class="rc-gh">' + h + '<span class="rc-gn">' + list.length + '</span></h3>' + (note ? '<p class="note rc-gnote">' + note + '</p>' : '') +
    '<div class="rc-tiles">' + list.map(rcTile).join('') + '</div></section>';
}
function rcHead(on) {
  var head = $('lib-head'); if (head) head.classList.toggle('rc-on', !!on);
  var d = document.querySelector('#lib-head .rc-desc'); if (d) d.remove();
}
function rcPlaceholder(t) {
  var head = $('lib-head'), q = head && head.querySelector('.g-search'); if (!q) return;
  q.placeholder = head.classList.contains('folded') ? t : 'Search by title';
}
function rcRender(v) {
  var g = $('lib-grid'), chips = $('lib-chips'), mk = rmMark('lg'), host = esc(rmHost());
  chips.hidden = false; g.className = 'grid'; g.style.setProperty('--card-w', S.cardW + 'px');
  rcHead(true);
  if (v.all) {
    var L = RC.list, own = rcOwn(), pub = rcPub();
    $('lib-title').innerHTML = 'RomM <span class="st-sub">· Collections</span>';
    $('lib-count').textContent = L === 'loading' ? 'Your collections · loading' : L === 'fail' ? 'Your collections on ' + rmHost()
      : !own.length && !pub.length ? 'No collections · updated ' + RC.refreshed
      : (own.length ? own.length + ' yours · ' : '') + pub.length + ' public · updated ' + RC.refreshed;
    chips.innerHTML = (L === 'loading' || L === 'fail' ? '' : '<button class="small-btn" data-rc-retry>Refresh</button>') + rcProto('list');
    rcPlaceholder('Search collections…');
    if (L === 'loading') { g.innerHTML = '<p class="st-loading-line" style="grid-column:1/-1"><span class="st-spin"></span>Loading your RomM collections…</p><div class="rc-tiles">' + [0, 1, 2].map(function () { return '<div class="rc-tile st-skel" aria-hidden="true"></div>'; }).join('') + '</div>'; return; }
    if (L === 'fail') { g.innerHTML = stState({ tone: 'err', icon: mk, h: 'Couldn’t load your collections', p: 'GRID couldn’t reach ' + host + '. Check your connection and try again.', acts: '<button class="g-btn" data-rc-retry>Retry</button>' }); return; }
    if (!own.length && !pub.length) { g.innerHTML = stState({ icon: mk, h: 'No collections yet', p: 'Collections are lists of games you make in RomM’s web app. Make one there and it shows here after a refresh.', acts: '<button class="g-btn" data-rc-retry>Refresh</button><button class="g-btn secondary" data-rc-openromm>Open RomM</button>' }); return; }
    var q = S.q.library.trim().toLowerCase(), hit = function (c) { return !q || c.t.toLowerCase().indexOf(q) >= 0 || String(c.by || '').toLowerCase().indexOf(q) >= 0; };
    var o2 = own.filter(hit), p2 = pub.filter(hit);
    if (!o2.length && !p2.length) { g.innerHTML = '<p class="g-panel empty">No collections match “' + esc(S.q.library.trim()) + '”</p>'; return; }
    g.innerHTML = (own.length ? (o2.length ? rcGroup('Yours', '', o2) : '') : '<p class="g-panel rc-noown">None of your own yet. Collections you make in RomM’s web app show here, first.</p>') +
      (p2.length ? rcGroup('Public', 'Shared by other people on ' + host + '.', p2) : '');
    gIcons(g); return;
  }
  var c = v.c, all = rcGames(c), one = RC.one, inst = all.filter(function (x) { return x.installed; }).length;
  var list = all.filter(function (x) { return match(x, S.q.library); }), noemu = rcNoEmu(c);
  $('lib-title').innerHTML = esc(c.t) + (c.fav ? ' <span class="rc-mark star" data-icon="star" data-size="14"></span>' : '') + ' <span class="st-sub">· RomM collection</span>';
  $('lib-count').textContent = one === 'loading' ? 'Loading…' : one === 'fail' ? 'A RomM collection' + (c.by ? ' · by ' + c.by : '')
    : bkPlural(all.length, 'game') + ' · ' + inst + ' installed' + (c.by ? ' · by ' + c.by : '');
  var desc = c.smart ? '' : c.desc;
  if (desc && !one) $('lib-count').insertAdjacentHTML('afterend', '<p class="rc-desc">' + esc(desc) + '</p>');
  var cc = [];
  if (!one) {
    if (c.smart) cc.push('<span class="g-chip-outline rc-chip" title="RomM fills this collection from its rules. Change them in RomM’s web app.">' + RC_FUNNEL + 'Smart · ' + esc(c.rule) + '</span>');
    if (c.own && c.pub) cc.push('<span class="g-chip-outline" title="Other people on ' + host + ' can see this collection. Change it in RomM’s web app.">Public</span>');
    if (noemu.length) cc.push('<button class="g-chip-outline st-chip-warn" data-rc-sys="' + noemu[0] + '" title="These games install, and play once their system has an emulator. Opens Settings › Systems.">No default emulator: ' + (noemu.length <= 2 ? noemu.map(function (p) { return esc(PLAT[p]); }).join(', ') : noemu.length + ' systems') + '</button>');
    if (c.emu) cc.push('<span class="g-chip-outline" title="Emulator files don’t show in collections. They’re in RomM › Emulators.">' + c.emu + ' not shown</span>');
    if (all.length) cc.push('<button class="small-btn bk-plat" data-rc-bkall>Backup all ' + all.length + '…</button>');
    cc.push('<button class="small-btn" data-rc-retry>Refresh</button>');
  }
  chips.innerHTML = cc.join('') + rcProto('one');
  rcPlaceholder('Search ' + c.t + '…');
  if (one === 'loading') {
    var sk = ''; for (var i = 0; i < 6; i++) sk += '<div class="g-card st-skel" aria-hidden="true"><div class="g-cover"></div><span class="g-label">&nbsp;</span></div>';
    g.innerHTML = '<p class="st-loading-line" style="grid-column:1/-1"><span class="st-spin"></span>Loading ' + esc(c.t) + '…</p>' + sk; return;
  }
  if (one === 'fail') { g.innerHTML = stState({ tone: 'err', icon: mk, h: 'Couldn’t load ' + esc(c.t), p: 'GRID couldn’t reach ' + host + '. Check your connection and try again.', acts: '<button class="g-btn" data-rc-retry>Retry</button>' }); return; }
  if (!all.length) {
    g.innerHTML = c.smart ? stState({ icon: mk, h: esc(c.t) + ' has no games right now', p: 'RomM fills it from its rules: ' + esc(c.rule) + '. Games show here when they match.', acts: '<button class="g-btn secondary" data-rc-retry>Refresh</button>' })
      : stState({ icon: mk, h: esc(c.t) + ' is empty', p: (c.by ? esc(c.by) + ' hasn’t added games to it yet.' : 'Add games to it in RomM’s web app. They show here after a refresh.'), acts: '<button class="g-btn secondary" data-rc-retry>Refresh</button>' });
    gIcons(g); return;
  }
  fillGrid('lib-grid', list, true, 'No games in ' + c.t + ' match “' + S.q.library.trim() + '”');
}
var rcOrigLib = renderLibrary;
renderLibrary = function () {
  rcFix();
  rcOrigLib();
  var v = rcView();
  if (v) rcRender(v); else if (S.view === 'library' && S.libFilter === 'romm:plats') rpRender(); else rcHead(false);
  gIcons($('lib-head'));
};

/* ---- events ---- */
document.addEventListener('click', function (e) {
  var t = e.target, b;
  if (!t.closest) return;
  if ((b = t.closest('[data-rc-colfold]'))) { e.stopPropagation(); rfSet(RC_FOLD, !rfIsClosed(RC_FOLD)); renderLibrary(); var f = document.querySelector('#' + (S.view === 'server' ? 'srv' : 'lib') + '-rail [data-rc-colfold]'); if (f) f.focus(); return; }
  if ((b = t.closest('[data-rp-fold]'))) { e.stopPropagation(); rfSet(RP_FOLD, !rfIsClosed(RP_FOLD)); renderAll(); var pf = document.querySelector('#' + (S.view === 'server' ? 'srv' : 'lib') + '-rail [data-rp-fold]'); if (pf) pf.focus(); return; }
  if (t.closest('.rp-row')) { e.stopPropagation(); if (rfIsClosed(RP_FOLD)) rfSet(RP_FOLD, false); S.view = 'library'; S.libFilter = 'romm:plats'; renderAll(); return; }
  if ((b = t.closest('[data-rp-open]'))) { e.stopPropagation(); rfSet(RP_FOLD, false); S.view = 'server'; S.platform = b.getAttribute('data-rp-open'); renderAll(); return; }
  if (t.closest('[data-rp-systems]')) { e.stopPropagation(); S.view = 'settings'; S.setPane = 'systems'; renderAll(); return; }
  if (t.closest('.rc-colrow')) { e.stopPropagation(); if (rfIsClosed(RC_FOLD) && rcCols().length) rfSet(RC_FOLD, false); S.view = 'library'; S.libFilter = 'romm:cols'; renderAll(); return; }
  if ((b = t.closest('[data-rc-opencol]'))) { e.stopPropagation(); rfSet(RC_FOLD, false); RC.one = ''; S.q.library = ''; var q = document.querySelector('[data-search=library]'); if (q) q.value = ''; S.view = 'library'; S.libFilter = 'romm:col:' + b.getAttribute('data-rc-opencol'); renderAll(); return; }
  if (t.closest('[data-rc-retry]')) {
    e.stopPropagation(); var v = rcView(), all = v && v.all, keep = RC.list === 'public' ? 'public' : '';
    if (all) RC.list = 'loading'; else RC.one = 'loading';
    renderLibrary();
    setTimeout(function () { if (all) RC.list = keep; else RC.one = ''; RC.refreshed = 'just now'; renderLibrary(); }, 1400);
    return;
  }
  if ((b = t.closest('[data-rc-sys]'))) { e.stopPropagation(); var k = b.getAttribute('data-rc-sys'); SY.open[k] = true; S.view = 'settings'; S.setPane = 'systems'; renderAll(); return; }
  if (t.closest('[data-rc-bkall]')) { e.stopPropagation(); var c = rcView().c, ids = c.items.slice(); bkOpen(ids, 'Backup ' + c.t + ' · ' + bkPlural(ids.length, 'game')); return; }
  if (t.closest('[data-rc-openromm]')) { e.stopPropagation(); toast('Opens ' + rmHost() + ' in your browser, on its Collections page'); return; }
}, true);
document.addEventListener('change', function (e) {
  var t = e.target, w = t.getAttribute && t.getAttribute('data-rc-proto'); if (!w) return;
  e.stopImmediatePropagation();
  if (w === 'list') RC.list = t.value; else RC.one = t.value;
  renderLibrary();
}, true);
