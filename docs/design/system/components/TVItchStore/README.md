itch.io in TV mode: the ItchStore card's design for a controller. The card is built on TVRommStorefront (what main has) and opens on **Library › itch.io › Available**, with a Paper Fox Run install queued. Everything not listed here matches TVRommStorefront and TVStores; the words are ItchStore's unless this page says otherwise.

**Status: proposed, not built (Phase 4 of `docs/stores-itch-plan.md`).** TV mode is complete on its own: nothing sends the person to desktop mode. Source: `docs/design/prototype/tvitch.js` and `tvitch.css`, built by `tvmode.py` on top of the TVRommStorefront card.

## Try it

Keyboard stands in for a controller: arrows, Enter = A, Esc = B, M = Menu (Start), Q / E = LB / RB.

- **Library:** the itch.io folder sits between GOG and RomM. Right into the grid; A on a cover opens its page; X is the quick action (Install…, Play).
- **Menu › Prototype only:** **Show: Settings › Game stores › itch.io**, **Show: an itch.io state…** (connected, not connected, login expired, loading, butler not installed, butler install failed), **Show: the next itch.io sign-in…** (works, port busy, denied, times out, can't reach itch.io, butler download fails).
- **Sign in:** set itch.io to Not connected, open its page, press Start (**Sign in with itch.io**). On the waiting screen, **Prototype: finish in the browser** ends it with the chosen result.
- **API key:** on the itch.io page, A on **Use an API key instead**, A on **API key** (the on-screen keyboard; a physical keyboard types straight in, Enter is Done), then Start (**Connect**). The page's **Prototype: next key** row cycles accepted / not accepted / can't reach itch.io.
- **Install:** Paper Fox Run, Hollow Bell (pick the Windows build to see the setup note), Glasswing, Saltmarsh Radio (fails in Downloads: no silent mode).
- **Collections:** Down from itch.io › Available to **Collections** (the overview shows on focus); A opens and closes the collections under it, Right goes into the tiles. The collections are ItchStore's (Cozy picks, Game jam gems, Play later, Sound kits, Wishlist). In a collection, **LT** (Z on a keyboard) shows or hides games you don't own. **Menu › Prototype only** adds **Show: Library › itch.io › Collections** and **Show: an itch.io collections state…** (normal, loading collections, no collections, signed in with the browser, collections can't load, this collection is loading, this collection can't load).
- **Steam and GOG Collections (2026-11-30):** Down from Steam › Available or GOG › Available to **Collections**; **Menu › Prototype only** adds the Steam and GOG Collections views and states. The spec is in `TVStores/README.md` › "Collections: Steam and GOG"; source `tvstore_col.js` and `tvstore_col.css`.

## Collections

The ItchStore card's Collections for a controller (designed 2026-11-29). Words are ItchStore's unless listed here. Source: the "Collections" part of `tvitch.js` and `tvitch.css`.

**Rail**
- In the itch.io folder: **Installed**, **Available**, **Collections**, then the collections nested under Collections (indented one more step, alphabetical, each with its count). Collections shows only while itch.io is connected.
- The Collections row has a chevron. Focus on it shows the overview (as focus on any rail row shows its view). **A** opens or closes the nested list (hint "Close" / "Open"); **Right** goes into the overview. Open / closed is remembered with the folders (`grid.railClosed`, id `itch:collections`, shared with the desktop).
- Closed while a collection is open: the row wears the selected fill and reads "Collections · Wishlist"; B / Left into the rail lands on it and keeps the collection on screen.
- Loading: a spinner in place of the count; can't load: "!"; browser sign-in: no chevron, no count, no nested rows (A then goes into the note, like Right).
- Counts follow the LT switch, as on the desktop.

**Overview**
- Header "itch.io · Collections", "5 collections · updated 5 min ago", **Refresh** (a header button).
- Tiles (A opens): cover strip, title, "4 games · 2 you don't own · 3 not shown". Opening a tile opens the nested list and puts focus in that collection's grid.
- States, as panels with a button: **Collections need an API key** · "You signed in to itch.io in the browser, and itch.io shares collections only with an API key. Switch to an API key to see your collections here; you type it with the on-screen keyboard. Your games and installs stay as they are." · **Use an API key** (opens the itch.io API key page). **No collections yet** · "Collections are lists of games you make on itch.io, on any device. Make one there and it shows here after a refresh." · **Refresh**. **Couldn't load your collections** · "GRID couldn't reach itch.io. Check the connection and try again." · **Retry**. Loading: "Loading your itch.io collections…" with blank tiles.

**A collection**
- Header "Cozy picks · itch.io collection", the count line (switch off: "4 games you can install · updated 5 min ago"; on: "6 games · 2 you don't own · updated 5 min ago"); chips **3 not shown**, Search (while searching); **Refresh**; chip **LT Games you don't own: Hidden** / **Shown**; chip **Y Search**.
- Hints: A (the cover's action), Y Search, **LT Show games you don't own** / **LT Hide games you don't own**, Menu. Pressing LT also shows the card "Showing games you don't own" / "Hiding games you don't own". Off by default; one switch for every collection.
- Covers: installed and owned games as in the itch.io library (A Details, X Play / Install…). Free: **FREE** tag, X Install…. Not owned: **NOT OWNED** tag, desaturated cover, **A Buy on itch.io** (no X): card "Opening Lumen Drift on itch.io in the browser… · It opens over TV mode." No game page for a game you don't own.
- States: "Loading Cozy picks…" with blank covers; **No games here you can install** · "Wishlist has 3 games you don't own. Press LT to show them and buy on itch.io." · **Show games you don't own**; **Play later is empty** · "Add games to it on itch.io, on any device. They show here after a refresh." · Refresh; **No games in Sound kits** · "It holds 5 items that aren't games GRID can install, like assets or books."; **Couldn't load Cozy picks** · Retry. LT and Y do nothing (and aren't hinted) on the overview, an empty collection, or while loading / failed.
- Game page of a free game not installed: adds "Free on itch.io · installs without buying it".

**Switching to an API key**
- **Use an API key** opens the existing **itch.io API key** page (on-screen keyboard, Connect with Start). The itch.io page in Settings › Game stores also gains a **Use an API key** row ("Collections need an API key. Your games and installs stay as they are.") while signed in with the browser.
- Accepted: the key page closes, back where the person was (on Collections, now listing the collections); card "itch.io now uses your API key · Your collections show in the Library." with **Show**. Nothing mentions desktop mode.

## Library

- **Folder:** "itch.io" with its mark, rows Installed and Available, flags and counts as the other stores; closed, it shows the Installed count; remembered with the others (`grid.railClosed`, id `itch`).
- **Header:** "itch.io · Available" and the count line; chips **Signed in as sam-plays** and, on Available, **4 not shown**; Refresh; Y Search. No Cloud saves chip, no Select, no Backup all.
- **Covers and panels:** the other stores' (butler as the tool name).

## Settings › Game stores › itch.io (a page)

- The Game stores list has an **itch.io** row (mark, "Signed in as sam-plays" / "Not signed in", the pill) between GOG and RomM. A opens the itch.io page.
- **Not connected:** the ItchStore lede as a note; row **Use an API key instead** ("Make a key on itch.io on any device, then type it here with the on-screen keyboard"); info rows Store tool ("Installs when you connect · 11 MB" / "Installing butler…") and License ("butler · MIT", github.com/itchio/butler). Footer main button **Sign in with itch.io** (Start), with "Opens itch.io in the web browser" beside it.
- **Errors** show as a warning note under the lede, with ItchStore's words (port busy, denied, timed out, can't reach itch.io, butler failed); the main button reads **Try again** except after port busy. Port busy also shows the card "itch.io sign-in can't start · Port 41275 is in use by another app."; the others show their error cards with **Try again** (View).
- **Connected:** info rows Account; Signed in with ("itch.io in the browser" / "An API key", "butler keeps the login in GRID's data folder"); Games you own; **Not shown** "4" ("2 browser games (HTML5 or Flash), 1 macOS-only game, 1 page that isn't a game. GRID lists only games it can install."); Store tool (or the Install / Try again row when butler is missing or failed); License; then Install folder (the folder browser), Show in Library, Refresh games, **Disconnect…** (confirm box with ItchStore's words).
- **Login expired:** warning note "Your itch.io login expired. …", the sign-in rows, then the connected rows; main button Sign in with itch.io.
- **Connect itch.io…** (Available panel), **Login expired · Sign in again** (header chip), Sign in again on a game page, and the welcome's itch.io row all open this page.

## Finish signing in on this computer's browser (a page)

After Sign in with itch.io (unless the port is busy):
- Card: "Opening itch.io in the browser… · It opens over TV mode."
- A centred box: the itch.io mark; **Finish signing in on this computer's browser**; "GRID opened itch.io in your web browser, over TV mode. Sign in there and allow GRID. This screen moves on by itself when you're done."; muted: "The browser needs a mouse and keyboard. No mouse or keyboard nearby? Use an API key instead: you type it here with the on-screen keyboard."; a spinner line **Waiting for the browser…**; while butler downloads, "Installing butler (11 MB) meanwhile · 40%", then "butler 15.32.0 · installed".
- Buttons **Use an API key instead** and **Cancel** (focused). B also cancels: card "itch.io sign-in cancelled", back to the itch.io page.
- Success: the page closes, card "Connected to itch.io as sam-plays", then "itch.io: 7 games found · 4 to install"; the itch.io page shows Connected.
- No "finish in desktop mode", no copy-the-link, no paste-a-code.

## itch.io API key (a page)

- Title **itch.io API key**; sub "Make one on itch.io, on any device: Settings › API keys › Generate new API key. Then enter it here."
- Row **API key** ("butler keeps it in GRID's data folder. Disconnect deletes it.", value "Not set" or the masked key ending in its last four characters); A opens the on-screen keyboard titled "itch.io API key", masked.
- Main button **Connect** (Start); disabled with "Enter your API key first." while empty. While checking: note "Checking the key with itch.io…", button **Connecting…** (disabled, "GRID is checking the key with itch.io.").
- Accepted: back to the itch.io page, connected ("Connected to itch.io as sam-plays"). Not accepted: warning note "itch.io didn't accept that key. Check that you entered all of it, or make a new one." and the error card "itch.io didn't accept that key". No network: "Couldn't reach itch.io. Check the connection and try again."

## Install page

- "Install Hollow Bell", "itch.io · 310 MB download".
- **Build** heading; one radio row per build ("Linux build · runs natively · recommended", "Windows build · runs with Proton", sub: file name · version · size · "setup program"), then the note "Soundtracks, art books and other files that aren't the game aren't listed." One build: an info row instead.
- A setup-program build adds: "This build is a setup program. GRID downloads it, then runs it silently under GE-Proton9-20 and adds the game when it finishes. If it can't run silently, the install stops and says why; the downloaded setup program is kept."
- **Options:** Compatibility tool (a sheet; Windows builds only), Install folder (folder browser). Main button **Install** (Start) with "310 MB to download · 412 GB free on /home".

## Downloads

- itch.io rows with the mark; the setup phase "Running the setup program silently · 30%"; done "Installed · ran its setup program".
- **No silent mode** (Saltmarsh Radio): the row fails "Failed · This setup program has no silent mode, and TV mode installs silently only. The setup program was kept." with the error card "Couldn't install Saltmarsh Radio silently · Its setup program has no silent mode." A on the row: **Delete setup program** (confirm box), **Dismiss**, **Open Saltmarsh Radio**. No Retry (it would fail the same way).
- A known setup type that fails silently uses TVStores' silent-failure rows (reason from its log, Retry, Delete installer).

## Game page

- Buttons as the other tool stores minus **Verify and repair** and **Backup to drive…**.
- Left lines: "Runs natively · **Linux build**" / "**Windows build** · runs with Proton", "Installed with its setup program"; not installed: "**Linux build** · runs natively" (or the Windows line) and "3 builds to choose from"; "itch.io games can't be backed up yet.". No cloud line, no Cloud saves tab, no DLC.
- Facts add **Build** (the file name).

## Inventory checklist

- [ ] Library folder between GOG and RomM; closed count; flags
- [ ] Store view header with **4 not shown** chip
- [ ] Game stores list row for itch.io (all pills)
- [ ] itch.io page: not connected, connected, login expired, butler missing / failed rows
- [ ] itch.io page error notes: port busy, denied, timed out, can't reach itch.io, butler failed; Try again label
- [ ] Waiting page: box, spinner, mouse-and-keyboard note, butler meanwhile line, Use an API key instead, Cancel, B cancels with card
- [ ] API key page: help, API key row, on-screen keyboard (masked), Connect disabled reason, checking, accepted, not accepted, no network
- [ ] Install page: Build radios with recommended, single-build row, extras note, setup-program note, compatibility tool, folder
- [ ] Downloads: silent setup phase, done line, no-silent-mode failure row and its sheet (Delete setup program, Dismiss, Open)
- [ ] Game page: build lines, no Verify, no Backup, backup line, Build fact
- [ ] Cards: Opening itch.io in the browser…, sign-in cancelled, Connected / Signed in, games found, port busy, error cards with Try again, key not accepted, disconnected
- [ ] Welcome: itch.io row opens the itch.io page
- [ ] Collections rail: row under Available (connected only), chevron, A opens / closes, Right into the overview, nested alphabetical rows with counts, closed holding a collection, loading spinner, can't load !, browser sign-in (no chevron / count / rows)
- [ ] Collections overview: header, Refresh, tiles; loading, no collections, browser sign-in note with Use an API key, can't load with Retry
- [ ] Collection: header chips (N not shown, LT Games you don't own: Hidden / Shown, Y Search), LT hint and card, counts following LT
- [ ] Collection covers: installed, owned, FREE, NOT OWNED with A Buy on itch.io and its card
- [ ] Collection states: loading, only games you don't own, empty, only non-games, can't load, no search match
- [ ] Use an API key: the API key page; the itch.io page's Use an API key row; "itch.io now uses your API key" card; back on Collections

## Decisions made by the designer — confirm with the user

1. **The waiting screen is a page** (B cancels) rather than a layer, so the person can still reach Use an API key instead with the controller.
2. **The browser opens over TV mode** (the RomM page's Open in browser words). TV mode doesn't hide itself; the person closes the browser to come back.
3. **The mouse-and-keyboard note** is said once, plainly, on the waiting screen, with the API key as the controller-only way in.
4. **A setup program with no silent mode fails in TV mode without Retry** (only Delete setup program, Dismiss, Open): retrying can't succeed, and TV never opens a setup window (TVStores decision 24). It doesn't mention desktop mode.
5. **The masked API key shows its last four characters** after typing, like Steam's Web API key.

Collections (2026-11-29; beyond the user's decisions, and ItchStore's decisions 13–22 apply):

6. **LT is the "show games you don't own" switch**, with a header chip that says Hidden / Shown (the "LT Sort: …" chip pattern) and a hint that names the next action. Store views don't use LT for anything else, and LT reaches it from anywhere in the view, so the person never has to move focus to a header control.
7. **The Collections row both shows a view and folds**: focus shows the overview (every rail row shows its view on focus), A folds, Right enters. A closed list holding the open collection doesn't switch the view on focus.
8. **A on a game you don't own opens its itch.io page in the browser over TV mode** (no game page); the hint says "Buy on itch.io".
9. **After an accepted key from the Collections note, focus returns to Collections**, which now lists the collections.
