A proposal: itch.io joins Amazon Games, Epic Games, GOG, RomM and Steam as a game store. The card is built on RomM storefront (what main has) and opens on **Library › itch.io › Available**, with a Paper Fox Run install queued behind the running GOG install. Everything not listed here matches RomM storefront and Game stores.

**Status: proposed, not built (Phase 4 of `docs/stores-itch-plan.md`).** The decisions it follows are in that plan (2026-11-28). TV mode's version is the **TVItchStore** card. Source: `docs/design/prototype/itch.js` and `itch.css`, built by `applayout.py` on top of the RommStorefront card.

## Try it

- **Library rail:** the **itch.io** group sits between GOG and RomM (alphabetical by name), with Installed and Available like the other tool stores. It folds and is remembered like them (`grid.railClosed`, id `itch`).
- **States:** the dashed **Prototype** select in the itch.io store view's header (and in the corner of the itch.io card) switches to: loading owned games, nothing installed, everything installed, butler not installed, butler install failed, login expired, not connected.
- **Sign-in:** Settings › Game stores › itch.io, set the card to **Not connected**. The dashed **Prototype: next sign-in** select picks what the next **Sign in with itch.io** does: works, port 41275 busy, denied in the browser, times out, can't reach itch.io, butler download fails. While the card waits, **Prototype: finish in the browser** ends the browser step with that result.
- **API key:** **Use an API key instead** on the card. The dashed **Prototype: next key** select picks accepted, not accepted, or can't reach itch.io.
- **Install dialog:** Available › Install on **Paper Fox Run** (three builds), **Hollow Bell** (a Linux build and a Windows setup program), **Glasswing** (one Windows build), **Saltmarsh Radio** (a Windows setup program with no silent mode: its setup window "opens" and the row waits, then finishes).
- **Details:** **Tin Moon Diner** (Windows build, installed with its setup program), **Moss Lantern** (Linux build), **Kiln & Kettle** (update 1.1), any Available game (its build line).
- **Welcome:** Settings › Game stores › Prototype: open the welcome; the itch.io row's **Set up…** opens the itch.io card's sign-in in place.

## Library

- **Group:** heading with the itch.io mark (monogram "i", `hsl(0 75% 52%)`) and "itch.io"; rows **Installed** and **Available** with counts; the same flags as the other tool stores (! for login expired or butler missing/failed, off when not connected with games installed here).
- **Header:** "itch.io · Installed" / "itch.io · Available"; counts as the other stores. Chips: "Signed in as sam-plays", and on Available a **4 not shown** chip (title: "Browser games (HTML5, Flash), macOS-only games and pages that aren't games don't show. Settings › Game stores lists them.") that opens Settings › Game stores. No "Cloud saves: on" chip, no Select, no Backup all, no Install from installer…. **Refresh** on Available.
- **What never shows:** HTML5, Flash and other browser-only games; games with no build this computer can run (here: macOS-only); entries that aren't games or tools (soundtracks, books, assets).
- **Covers, panels and All games / Recent / Updates:** exactly the other tool stores' (same tags, progress bar, hover actions, empty / everything-installed / loading / not connected / login expired / butler missing, installing and failed panels, with "butler" as the tool name: "itch.io needs butler … It's 11 MB." · Install butler (11 MB)).

## Settings › Game stores › itch.io card

The lede gains one sentence: "itch.io games install with butler, itch.io's own open-source tool, which keeps its login the same way." (after the Heroic tools sentence, before Steam).

- **Header:** mark, **itch.io**, "Signed in as sam-plays" / "Not signed in" / "Not signed in · 3 games installed here"; pill **Connected** / **Login expired** / **Not connected** / **Signing in…** (spinner, while the browser step runs).
- **Not connected:** lede "Sign in to itch.io to see the games you own in the Library and install them. GRID installs with butler (itch.io's own tool, MIT, 11 MB), which it downloads when you connect. Browser games (HTML5, Flash) and pages that aren't games don't show." Buttons **Sign in with itch.io** (primary) and **Use an API key instead** (secondary). Rows: Store tool "Installs when you connect · 11 MB" (or "Installing butler…"), License "butler · MIT · github.com/itchio/butler".
- **Waiting for your browser** (after Sign in with itch.io; the lede hides): a grey box (the Steam waiting box's style) with a spinner, **Waiting for your browser**, "GRID opened itch.io in your browser. Sign in there and allow GRID; this card updates on its own." When butler isn't installed yet it downloads at the same time: "Installing butler (11 MB) meanwhile · 40%" with a bar, then "butler 15.32.0 · installed". Buttons **Cancel** and **Use an API key instead**. There is no "copy the link" or paste-a-code path. Card notice on open: "Opening itch.io in your browser…".
- **Errors** (red line above the buttons; the primary button reads **Try again** except for port busy, where it stays **Sign in with itch.io**):
  - Port busy (shown at once, nothing opens): "itch.io sign-in needs port 41275, but another app is using it. Close that app and try again, or sign in with an API key."
  - Denied in the browser: "You didn't allow GRID on itch.io, so nothing changed. Try again, or sign in with an API key." Error card "itch.io sign-in was denied" · Try again.
  - Timed out (5 minutes with no answer from the browser): "GRID stopped waiting after 5 minutes without hearing from your browser. Try again, or sign in with an API key." Error card "Stopped waiting for itch.io sign-in" · Try again.
  - Network (the code exchange can't reach itch.io): "Couldn't finish signing in: GRID couldn't reach itch.io. Check your connection and try again." Error card "Couldn't sign in to itch.io" · Try again.
  - butler download failed: "Couldn't install butler, which itch.io sign-in needs: the download didn't match its checksum, so GRID deleted it. Try again." Error card "Couldn't install butler" · Try again.
- **API key form** (Use an API key instead): heading **itch.io API key**; "Make one on itch.io: Settings › API keys › Generate new API key. Copy it, then paste it here."; a password field "Paste your API key"; "butler keeps it in its own files in GRID's data folder. Disconnect deletes them."; **Connect** (disabled while empty; Enter in the field connects) and **Sign in with itch.io instead**. While checking: field and buttons disabled, "Checking the key with itch.io…", button "Connecting…". Errors: "itch.io didn't accept that key. Check that you copied all of it, or make a new one." / "Couldn't reach itch.io. Check your connection and try again." If butler isn't installed, Connect downloads it first (a Store tool row in Downloads).
- **Connected:** rows Account; **Signed in with** "itch.io in your browser" or "An API key", "· butler keeps the login in GRID's data folder"; Games you own "7 · 3 installed · updated 5 min ago"; **Not shown** "2 browser games (HTML5 or Flash), 1 macOS-only game, 1 page that isn't a game (a soundtrack). GRID lists only games it can install."; Store tool "butler 15.32.0 · installed" (or the install / failed lines); License; Install folder · Change…. No Cloud saves row. Buttons **Show in Library**, **Refresh games**, **Disconnect…**.
- **Success:** "Connected to itch.io as sam-plays" (after an expired login: "Signed in to itch.io as sam-plays"), then "itch.io: 7 games found · 4 to install".
- **Login expired:** warning "Your itch.io login expired. Sign in again to see new games, install and update. Installed games still play." then the same sign-in part (two buttons, waiting, key form, errors), then the connected rows without Show in Library.
- **Disconnect** asks inline: "Disconnect itch.io? GRID signs butler out of itch.io and deletes butler and its files, your itch.io login with them, from this computer. The 3 installed games stay and still play; they can't install or update until you connect again." · Disconnect / Cancel. Card: "itch.io disconnected. Its login and butler were deleted; installed games stay."
- **Every other way in** (Connect itch.io… in the Available panel, Login expired · Sign in again chip, the "Sign in to itch.io again to install …" error card, Details' Sign in again) opens Settings › Game stores with the itch.io card scrolled into view and outlined for a moment. Nothing opens the browser until **Sign in with itch.io** is pressed.

## Install dialog

- Header: cover, "Install Paper Fox Run", itch.io mark · "180 MB download" (the chosen build's size).
- **Build** (several builds): one radio per build GRID can run, the default ticked and marked **Recommended**. Each: **Linux build · runs natively** (or the build's own name, e.g. "Linux build (32-bit) · runs natively") or **Windows build · runs with Proton**, then the file name, version, size and "· setup program" when it is one. Under them: "Soundtracks, art books and other files that aren't the game aren't listed." Default: the first build that runs natively here; else the first Windows build. On Windows the Windows build reads "Windows build · runs natively" and Linux builds aren't offered.
- **Build** (one build): the same words in a single box, no radio.
- **Setup program** (the chosen build is a .exe / .msi setup): a grey note "This build is a setup program. GRID downloads it, then runs it silently under GE-Proton10-17 and adds the game when it finishes. If it can't run silently, its setup window opens: finish it there and GRID adds the game when it closes."
- **Options:** Compatibility tool (Windows builds), Install folder · Change… ("The default folder for itch.io games is set in Settings › Game stores."). No Language, no DLC.
- Space line and **Not enough space** exactly as the other stores; footer "180 MB to download", Cancel, **Install** → "Paper Fox Run added to download queue" · Open Downloads.

## Downloads

- Rows as the other stores with the itch.io badge: "Downloading 45% · 41.2 MB/s", "Installing 90%"; a setup-program build adds **"Running the setup program silently · 30%"** after the download, and if it can't run silently "Waiting for the installer's setup window · finish it there" with the card "The Saltmarsh Radio setup program couldn't run silently, so its setup window opened. Finish it there; GRID adds the game when it closes." Done: "Installed · 1.4 GB", or **"Installed · ran its setup program"**; updates "Updated to 1.1"; the butler download "Downloading 40% · checking its SHA-256" (kind Store tool).

## Details for an itch.io game

- Left column: Play / Install… / Cancel install / Update to 1.1 / Game Settings / Uninstall (two clicks), as the other tool stores. **No Verify and repair** and **no Backup to drive…**.
- Lines: last played; **"Runs natively · Linux build"** or **"Windows build · runs with Proton"** (installed); for a game not installed, the default build's words, plus "· 3 builds to choose from" when there are several; **"Installed with its setup program"**; **"itch.io games can't be backed up yet."** No cloud line, no DLC.
- Header chips: itch.io, v1.4.2, **Linux build** / **Windows build**. Tabs: Overview and Media only (no Cloud saves tab). Overview facts add **Build** (the file name, e.g. `TinMoonDiner-Setup-0.9.exe`). No "DLC you own".
- Game Settings: as the other stores; the Executable help reads "Picked by butler from the game's files. …" or, after a setup program, "Found by GRID after the setup program ran. Picking another one makes it your choice; updates won't change it." No cloud switch.

## Inventory checklist

Library
- [ ] itch.io rail group between GOG and RomM: mark, name, Installed / Available counts, folding, flags (!, off), spinner and ! counts
- [ ] Store view header: title, count line, Signed in as chip, **4 not shown** chip (Available), Refresh, Login expired chip, butler not installed chip
- [ ] Covers in the itch.io view and with the itch.io tag in All games / Recent / Updates
- [ ] Panels: loading, nothing installed, everything installed, not connected, login expired, butler missing / installing / failed

Settings › Game stores › itch.io card
- [ ] Lede sentence about butler
- [ ] Not connected: lede, Sign in with itch.io, Use an API key instead, tool and license rows
- [ ] Signing in… pill
- [ ] Waiting for your browser box: spinner, text, Cancel, Use an API key instead
- [ ] Waiting box with butler downloading meanwhile (percentage and bar), then installed
- [ ] Error: port 41275 busy (no browser opens)
- [ ] Error: denied in the browser (+ error card with Try again)
- [ ] Error: timed out after 5 minutes (+ error card)
- [ ] Error: can't reach itch.io (+ error card)
- [ ] Error: butler download failed (+ error card)
- [ ] API key form: help text with Settings › API keys path, password field, keeper note, Connect disabled when empty
- [ ] API key checking: disabled field, "Checking the key with itch.io…", Connecting…
- [ ] API key errors: not accepted; can't reach itch.io
- [ ] Connected: Account, Signed in with (browser / API key), Games you own, Not shown, Store tool, License, Install folder, Show in Library, Refresh games, Disconnect…
- [ ] Login expired: warning, sign-in part, rows without Show in Library
- [ ] Disconnect inline confirm, and the disconnected card
- [ ] Other entry points jump to the card (scroll + outline), no browser opens on its own
- [ ] Notification cards: Opening itch.io in your browser…, Connected to itch.io as …, Signed in to itch.io as …, itch.io: N games found · N to install, the four error cards

Install
- [ ] Build choice with Recommended default (3 builds: Paper Fox Run)
- [ ] Linux build / Linux build (32-bit) / Windows build · runs with Proton labels, file name, version, size
- [ ] "Soundtracks, art books …" note
- [ ] Single build box (Glasswing)
- [ ] Setup-program note (Hollow Bell › Windows build; Saltmarsh Radio)
- [ ] Compatibility tool only for a Windows build
- [ ] Not enough space

Downloads
- [ ] itch.io install row, setup-program silent phase, setup window wait + card, done lines (Installed · …, Installed · ran its setup program, Updated to …), butler Store tool row

Details
- [ ] Installed Linux build, installed Windows build (+ Installed with its setup program), not installed with N builds, update available
- [ ] No Verify, no Backup to drive, "itch.io games can't be backed up yet.", no cloud line or tab, no DLC
- [ ] Build fact in Overview; Linux build / Windows build chip
- [ ] Game Settings executable help for itch.io

Welcome
- [ ] itch.io row: "Sign in on itch.io in your browser, or use an API key." · Set up… opens the card's sign-in in place

## Decisions made by the designer — confirm with the user

1. **Its own card**, ItchStore, built on RommStorefront, so RomM storefront keeps showing main (as each store feature did before). TV is **TVItchStore**.
2. **The itch.io sign-in lives only on the itch.io card** (and in the welcome's row). Every other "Connect itch.io…" / "Sign in again…" opens Settings › Game stores at that card instead of opening the browser at once, so the person always sees the browser-or-key choice and the waiting box. A sign-in dialog usable from anywhere was the alternative.
3. **butler downloads while the browser step runs** (it is needed to finish the sign-in), shown inside the waiting box, so signing in isn't two waits in a row.
4. **The browser wait times out after 5 minutes** (the Steam wait's number). itch.io doesn't set one.
5. **Denied, timed out, network and butler failures say so on the card and in an error card** (the person is probably in the browser when they happen); port busy shows only on the card, at once, because nothing opened.
6. **"Login expired" wording is kept for itch.io** although itch.io tokens don't expire: it shows when butler's saved login stops working (a revoked API key or authorization).
7. **No cloud saves, DLC or backups are shown by absence**, like Amazon: no Cloud saves row, chip, tab or line, no DLC section; only Details' backup line says "itch.io games can't be backed up yet." (the app's existing `noBackupReason`).
8. **No Verify and repair** for itch.io games in v1 (the plan has no butler verify step).
9. **Hidden entries are counted** ("4 not shown" chip on Available, "Not shown" row on the card) so a missing game isn't a mystery; macOS-only games count as hidden rather than showing as Not supported.
10. **"Build" is the word for an itch.io upload** in the UI; builds that aren't the game (soundtracks, books) are never listed; builds the computer can't run (macOS on Linux) aren't listed either.
11. **The default build** is the first native build itch.io lists, else the first Windows build (with Proton).
12. **A setup program with no silent mode opens its setup window on the desktop** (like GOG offline installers); TV mode fails it with its reason instead (TVItchStore).
