"""Writes the TV mode prototype card: python3 -I docs/design/prototype/tvmode.py docs/design/system/components"""
import os, sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import gen  # noqa: E402  (writes the small previews too; reuse its icon helper)

CSS = open(os.path.join(HERE, 'tvmode.css')).read()
JS = open(os.path.join(HERE, 'tvmode.js')).read()
# Button glyphs (Kenney Input Prompts, CC0): each prompt set's glyph per button,
# inlined as data URIs so the card is self-contained.
import base64, json
GDIR = os.path.join(HERE, 'glyphs')
GMAP = json.load(open(os.path.join(GDIR, 'map.json')))
def _uri(f):
    return 'data:image/svg+xml;base64,' + base64.b64encode(open(os.path.join(GDIR, f), 'rb').read()).decode()
# A role may take several glyphs side by side (the keyboard's Page Up + Page Down).
GLYPHS = {sc: {role: ([_uri(x) for x in f] if isinstance(f, list) else _uri(f)) for role, f in m.items()} for sc, m in GMAP.items()}
GLYPH_JS = '<script>window.TV_GLYPHS = ' + json.dumps(GLYPHS) + ';</script>'
HTML = f"""<!-- @dsCard group="Prototype" height=800 width=1280 subtitle="TV mode: the fullscreen, controller-first GRID. Arrows, Enter = A, Esc = B, X, Y, Q/E = LB/RB, Z = LT, M = Menu, V = View; a real controller works too" -->
<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>TV mode</title>
<style>
{CSS}
</style></head>
<body>
<div class="tv">
  <div class="tv-art" id="art"></div>
  <header class="top" id="top"></header>
  <main class="stage" id="stage"></main>
  <footer class="hints" id="hints"></footer>
  <div id="layers"></div>
  <div class="toasts" id="toasts" aria-live="polite"></div>
  <div class="desk" id="desk" hidden></div>
</div>
{gen.ICON_JS}
{GLYPH_JS}
<script>
{JS}
</script>
</body>
</html>
"""
d = os.path.join(gen.OUT, 'TVMode')
os.makedirs(d, exist_ok=True)
open(os.path.join(d, 'preview.html'), 'w').write(HTML)

# Game stores in TV mode: the TV mode card plus tvstores.js / tvstores.css, its own
# card so TV mode keeps showing what is on main. It opens on Library › GOG › Installed.
def sub(t, a, b):
    assert t.count(a) == 1, a[:70]
    return t.replace(a, b)
ST_CSS = open(os.path.join(HERE, 'tvstores.css')).read()
ST_JS = open(os.path.join(HERE, 'tvstores.js')).read() + '\n' + open(os.path.join(HERE, 'tvstores_bk.js')).read()
TVS = HTML
TVS = sub(TVS, 'subtitle="TV mode: the fullscreen, controller-first GRID.', 'subtitle="TV mode with game stores: GOG, Epic Games, Amazon Games and Steam in the Library and Settings › Stores.')
TVS = sub(TVS, '<title>TV mode</title>', '<title>TV mode: game stores</title>')
TVS = sub(TVS, '\n</style></head>', '\n' + ST_CSS + '\n</style></head>')
TVS = sub(TVS, '/* ------------------------------------------------------------------ start */', ST_JS + '\n/* ------------------------------------------------------------------ start */')
TVS = sub(TVS, 'openStart();\nhero(byId(1));', 'sBoot(); render(); hero(sG(\'g1\'));')
d = os.path.join(gen.OUT, 'TVStores')
os.makedirs(d, exist_ok=True)
open(os.path.join(d, 'preview.html'), 'w').write(TVS)

# RomM as an optional storefront in TV mode (docs/romm-storefront-plan.md, Step D2): the
# TV Game stores card plus tvromm.js / tvromm.css. No Server tab; the welcome replaces
# Connect; RomM is a Library group and a Settings › Game stores row; Systems works
# without RomM. It opens on Library › RomM › Discover.
RM_CSS = open(os.path.join(HERE, 'tvromm.css')).read() + '\n' + open(os.path.join(HERE, 'tvromm_emu.css')).read()
RM_CSS += '\n' + open(os.path.join(HERE, 'tvrailfold.css')).read()
RM_CSS += '\n' + open(os.path.join(HERE, 'tvromm_col.css')).read()
RM_JS = open(os.path.join(HERE, 'tvromm.js')).read() + '\n' + open(os.path.join(HERE, 'tvromm_emu.js')).read()
# 2026-11-16: the rail's folders sit in their own panels and are remembered, shared with desktop.
RM_JS += '\n' + open(os.path.join(HERE, 'tvrailfold.js')).read()
# 2026-11-30: RomM Platforms and Collections rows (own collections first, then public).
RM_JS += '\n' + open(os.path.join(HERE, 'tvromm_col.js')).read()
TVR = HTML
TVR = sub(TVR, 'subtitle="TV mode: the fullscreen, controller-first GRID.', 'subtitle="TV mode with RomM as an optional storefront: the welcome, the RomM group in the Library, RomM in Settings › Game stores, and Systems without RomM.')
TVR = sub(TVR, '<title>TV mode</title>', '<title>TV mode: RomM storefront</title>')
TVR = sub(TVR, '\n</style></head>', '\n' + ST_CSS + '\n' + RM_CSS + '\n</style></head>')
TVR = sub(TVR, '/* ------------------------------------------------------------------ start */', ST_JS + '\n' + RM_JS + '\n/* ------------------------------------------------------------------ start */')
TVR = sub(TVR, 'openStart();\nhero(byId(1));', 'sBoot(); rBoot(); hero(byId(1));')
d = os.path.join(gen.OUT, 'TVRommStorefront')
os.makedirs(d, exist_ok=True)
open(os.path.join(d, 'preview.html'), 'w').write(TVR)

# itch.io in TV mode (docs/stores-itch-plan.md, Phase 4): the TV RomM storefront card plus
# tvitch.js / tvitch.css. An itch.io group in the Library, Settings › Game stores ›
# itch.io (browser sign-in with the waiting screen, the API key with the on-screen
# keyboard), the Build choice and the game page. Opens on Library › itch.io › Available.
IT_CSS = open(os.path.join(HERE, 'tvitch.css')).read()
IT_JS = open(os.path.join(HERE, 'tvitch.js')).read()
# 2026-11-30: Steam and GOG Collections (Favorites, collections, GOG.com tags, Hidden games).
IT_CSS += '\n' + open(os.path.join(HERE, 'tvstore_col.css')).read()
IT_JS += '\n' + open(os.path.join(HERE, 'tvstore_col.js')).read()
TVI = TVR
TVI = sub(TVI, 'subtitle="TV mode with RomM as an optional storefront: the welcome, the RomM group in the Library, RomM in Settings › Game stores, and Systems without RomM.', 'subtitle="TV mode with itch.io: the itch.io group in the Library, signing in through the browser or with an API key in Settings › Game stores › itch.io, and the Build choice.')
TVI = sub(TVI, '<title>TV mode: RomM storefront</title>', '<title>TV mode: itch.io</title>')
TVI = sub(TVI, '\n</style></head>', '\n' + IT_CSS + '\n</style></head>')
TVI = sub(TVI, '/* ------------------------------------------------------------------ start */', IT_JS + '\n/* ------------------------------------------------------------------ start */')
TVI = sub(TVI, 'sBoot(); rBoot(); hero(byId(1));', 'sBoot(); titBoot(); hero(byId(1));')
d = os.path.join(gen.OUT, 'TVItchStore')
os.makedirs(d, exist_ok=True)
open(os.path.join(d, 'preview.html'), 'w').write(TVI)
