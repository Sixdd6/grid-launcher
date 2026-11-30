TV mode with game stores: the Game stores card (GOG with its offline installers, Epic Games, Amazon Games, Steam) for a controller. It is the TV mode card plus the stores, and opens on Library › GOG › Installed with a GOG install running, one queued and a Steam install that Steam runs. The words, rules, states and notifications are the **GameStores** card's; only the controls change. Everything not listed here matches TV mode.

**Status: proposed, not built.** Decisions: `docs/external-stores-plan.md`.

## Try it

Click inside the card, then use the keyboard as a controller (TV mode's README has the full map: arrows, Enter = A, Esc = B, X, Y, Q / E = LB / RB, Z = LT, M = Menu).

- **Library:** the rail's store folders are at the bottom (Amazon Games, Epic Games, GOG, Steam). Moving onto Installed or Available shows that list.
- **Menu › Prototype only** adds: **Show: a store state…** (GOG login expired or not connected, Epic loading or legendary missing or failed, Amazon connected, Steam without a key, private, key rejected, client missing, and back to the start), **Show: Settings › Stores**, **Show: GOG offline installer**, **Show: sign in to Amazon Games**.
- **GOG backups (2026-11-13):** in GOG › Installed, RT turns on Select; A picks covers, X selects all, Y opens the Backup page (Start backs up). **Backup all 3…** sits in the header and **Backup to drive…** on an installed GOG game's page. Library › Couch kit lists Marrowind Keep and Paper Lanterns after its RomM games, with a GOG tag; X on them is Install from drive.
- **RomM installer archives (2026-11-13):** Server › Windows: X on Grey Meridian (silent), Foxglove (both silent runs fail, so it fails in TV mode with the reason from its log, Retry and Delete installer), Iron Lullaby (unrecognised) and Low Tide Radio (DLC without Pale Summit); Server › Linux: Wren Hollow (.sh). Follow them in Downloads. Foxglove waits behind the other queued installs, so give it a minute. The local-file case is Quarry Nine's installer through Menu › Show: GOG offline installer.
- **Store pages:** Settings › Stores, then a store. Steam's Test cycles through its results (the row says which comes next).
- **Collections: Steam and GOG (2026-11-30):** open the **TVItchStore** card (it holds every store and the panelled folders). Down from Steam › Available (or GOG › Available) to **Collections**: the overview shows on focus, A opens and closes the collections under it, Right goes into the tiles. **Menu › Prototype only** adds **Show: Library › Steam › Collections**, **Show: Library › GOG › Collections**, **Show: a Steam collections state…** (normal, reading collections, no collections, no collections with some games hidden, Steam not installed, not signed in to Steam on this PC, couldn't read, no hidden games) and **Show: a GOG collections state…** (the same without the two Steam-only ones; loading tags, couldn't load).

## Library

- **A folder per store** in the rail, like Backup drives: the store's mark and name (A opens and closes it), with **Installed** and **Available** under it and their counts. The folder shows **!** when the store needs attention and **off** when it isn't connected but still has games installed. Available's count is a spinner while the owned list loads and **!** while it can't load.
- **Header (two rows, like Server's):** "GOG · Installed" and the count line; then the chips ("Signed in as sam_plays", "Cloud saves: on", or a focusable **Login expired · Sign in again**), **Install from installer…** (GOG), **Refresh** (Available) and the Y Search chip. Up from the grid reaches them.
- **Covers:** the installed dot; one top-left tag (NOT SUPPORTED, SAVE CONFLICT or UPDATE, in that order); while installing, the percentage tag and a bar along the bottom edge (teal for Steam). In All games, Recent and Updates the store games carry a store tag at the bottom left.
- **A** opens the game's page. **X** is the quick action: Play, Install… (opens the install page) or Install in Steam; none while a job runs or for a Not supported game. RT (Select) isn't offered in store views.
- **States in place of the grid** are panels with the store mark, a title, one line and focusable buttons: loading (spinner and skeleton covers), nothing installed (Open Available, Install from installer…), everything installed (Refresh), login expired (Sign in again…), not connected (Connect…), store tool missing / installing / failed (Install legendary (14 MB), Installing…, Try again), Steam without a key / rejected key (Open Settings › Stores), private game details (Refresh, Open Settings › Stores), Steam not installed (Check again).

## The game page

- **Buttons:** Play · Install… · Install in Steam · Cancel install · 45% · Stop waiting for Steam (while Steam hasn't started the download) · Installing in Steam · 52% (disabled; A on it says "Managed by Steam. Pause or cancel it in Steam.") · Not supported (disabled; A says why) · Update to 2.2 · Game settings · Verify and repair (Verify in Steam) · Uninstall (confirmed; Steam: Uninstall in Steam…, not confirmed, which opens the game's page in Steam's Library; then Show in Steam while GRID watches).
- **Left column:** last played, how it runs, the cloud state ("Cloud save conflict. See Cloud saves."), "Installed from an offline installer", "Installed in Steam, outside GRID", for Epic, Amazon and Steam games why they can't be backed up (the desktop's words), for a GOG game "On Couch kit" when a connected drive holds it, and for a Steam install the Managed by Steam box with its bar.
- **Steam uninstall (2026-11-15).** The desktop's flow (GameStores README): Steam's `steam://uninstall` dialog draws cut off on Linux, so A on **Uninstall in Steam…** (no confirm, not red) opens `steam://nav/games/details/<appid>`. Steam's window opens over TV mode, as it does for store logins; GRID never says to finish in desktop mode.
  - Card: "**<Title> is open in Steam**" / "Select the gear icon, then Manage › Uninstall."
  - While GRID watches (up to 10 minutes): the button reads **Show in Steam** (same place, focus stays on it; A opens the page again) and the left column box reads "**Uninstall it in Steam.** Steam opened <Title> in its Library. Select the gear icon, then Manage › Uninstall. GRID removes it here when Steam is done."
  - Steam removes it: "<Title> uninstalled", the game leaves Installed and its page shows Install in Steam (focus on Show in Steam moves to it). After 10 minutes with no removal the box goes and Uninstall in Steam… returns.
  - Prototype: Steam "removes" the game 8 s after A.
- **Tabs (LB / RB):** Overview (description, **DLC you own** rows: A installs or, confirmed, removes; facts), Media, **Cloud saves** (GOG and Epic, installed): a Synced row whose A is Sync now; on a conflict, two rows, **Keep this computer's save** and **Use the cloud save**, each confirmed; off ("Turn them on in Game settings"); the save location; "RomM cloud saves are off for store games."
- **Play:** "Launching Ashen Tide…" with "Synced cloud saves with GOG", then the Playing page ("GOG · Native"); Stop game syncs after ("Cloud saves uploaded to GOG for Ashen Tide"). A conflict opens a list first: Keep this computer's save, Use the cloud save, Don't launch. Steam: "Starting Moonlit Ferry through Steam…", and the Playing page has no Stop ("Steam runs this game. Quit it from the game; GRID notices when it closes.").
- **Install page** (the desktop's install dialog as a page): Version (Linux recommended / Windows) as radio rows, Compatibility tool and Language (lists), Install folder (the folder browser), **DLC you own** switches, the footer "22.0 GB to download · 412 GB free on /home" and **Install**, which Start presses from anywhere.
- **Game settings page:** Install folder, Launch file ("Set by GOG" / "Your choice"), Launch parameters (keyboard), Compatibility tool and Wine prefix (Windows version) or "Linux games run directly.", Cloud saves switch, Save (Start).

## Settings › Stores

- A pane between RetroAchievements and Systems: one row per store with its mark, "Signed in as …" (or "Not signed in", "SteamID64 …") and a status (Connected, Login expired, Not connected, Installed games only).
- **A store's page:** Games you own, Store tool (or a warning row: Install / Try again), License (the source link opens in desktop mode), Install folder (folder browser), Cloud saves switch, Show in Library, Install from installer… (GOG), Refresh games, **Disconnect…** (confirmed with the desktop's words). Login expired adds the warning note and **Sign in again…** as the main button (Start). Not connected shows what connecting does and **Connect GOG…** (Start); GOG keeps Install from installer….
- **Steam's page:** Steam client (found, or not installed), **Account** (a list of the accounts found in Steam's files plus **Enter a SteamID64…**, which opens the keyboard), **Web API key** (the keyboard, masked; the row shows the last four characters), **Test**, Show in Library, Disconnect…, and **Save** / **Connect Steam** (Start). Results come as notification cards with the desktop's words (works · N games owned; rejected (403); game details private, with the privacy path; not a SteamID64; no network).

## Signing in

- The store's login window opens over TV mode: GRID's title bar "Sign in to GOG — GRID", the read-only address with a lock, the store's own page inside (the card shows a placeholder with stand-ins for its fields and button), and the footer with Cancel. Focus lands on the page's first field.
- The d-pad moves between the page's fields and buttons; **Y opens the on-screen keyboard** for the focused field (A on a field does too), and Done types into the page. A physical keyboard types straight in. The hint bar reads A Select · Y Keyboard · B Cancel sign-in.
- Success closes the window, then the same cards as the desktop (connected, tool installing, games found). A network error shows inside the window; a failed sign-in closes it with an error card and **Try again** (View). B cancels silently.

## Offline GOG installer

- From the GOG header, the empty GOG Installed state, the GOG page in Settings, or the Menu. It opens TV mode's folder browser in ~/Downloads, files only; A on a file chooses it ("Reading the installer…").
- A recognised installer opens a page with the desktop's words: what it is, how it installs (unpacked, or run silently: "GRID runs the installer silently under GE-Proton9-20. If that fails, GRID tries once more with gentler settings. If it still can't install, GRID keeps the installer and tells you why, so you can retry or delete it."), Compatibility tool, Install folder, and **Install** / **Install DLC** (Start).
- A refusal opens a dialog with the desktop's words and **OK** / **Choose another file…**.

## Downloads and notifications

- Store rows sit in Active, Queued and Completed with a store badge and kind badge, and the desktop's lines ("Installing in Steam 67% · Managed by Steam", "Failed · legendary stopped: …"). A on a row opens a list: Cancel (not for Steam rows: the list's subtitle says Steam manages them), Retry, Dismiss, Open <game>. Y clears completed rows, store rows too.
- **Steam: waiting for Steam to start (2026-11-14).** The desktop's states and words (GameStores README).
  - **Waiting:** the row reads "Waiting for Steam to start the download", with no bar and no sparkline. Focused, the hint bar's A reads **Stop waiting**. A opens the row's list: title the game, subtitle "Steam · Waiting for Steam to start the download. If you cancelled it in Steam, stop waiting. If Steam installs it later, GRID still adds it.", items **Stop waiting** and **Open <game>**.
  - **Stop waiting** ends the row; focus stays on it, now in Completed ("**Not installed · you stopped waiting for Steam**", A: Dismiss). Card: "Stopped waiting for Steam" / "If Steam installs Harbor of Bells later, GRID adds it."
  - **Timeout (5 minutes):** "**Not installed · Steam didn't start the download in 5 minutes**", A: Dismiss. Ended Steam rows have no Retry and no "Managed by Steam" subtitle.
  - **Game page while waiting:** the primary button is **Stop waiting for Steam** (it does the same; focus then lands on Install in Steam). The left column box reads "**Waiting for Steam to start the download.** Steam's install window is open. If you cancelled it there, stop waiting." The cover tag reads **Waiting**.
  - Once Steam has started, the row is "Installing in Steam N% · Managed by Steam" as before (A: Open).
  - Prototype: Harbor of Bells waits forever; Rime Assembly shows the timeout row.
- Notification cards are the desktop's; those with an action (Play, Open Downloads, Try again) take it with View.

## RomM games with a GOG installer in their archive (2026-11-13)

The desktop's design with a controller (GameStores README). The game stays a RomM game.

- **Game page:** the left column adds "Its archive holds a **GOG Windows installer**. GRID runs it after the download." (after install: "Installed by running its **GOG installer**").
- **Downloads:** the row reads "Windows · Downloading · 45% · 38.2 MB/s", then "Windows · Running the GOG installer silently under GE-Proton9-20 · 40%" (Linux: "Unpacking the GOG installer 40%"), and "Windows · Installed · ran its GOG installer" when done. The cover shows the percentage while it runs.
- **Silent only (user decisions 2026-11-13, 2026-11-14):** TV mode never opens a Windows installer's setup window, whether the installer comes from a RomM archive, a local file or a drive restore, and no TV text sends the user to desktop mode (a TV user can't switch). GRID runs the installer silently, then once more with milder silent flags (still no input). When both fail, the row fails as "Windows · Failed · Couldn't run the installer silently: there isn't enough disk space. The installer was kept.", and the error card reads "Couldn't install Foxglove silently" / "There isn't enough disk space." with **Retry** (View). The reason is read from the installer's log and worded by GRID: not enough disk space; a file it needed was in use or access was denied; the installer's files are missing or damaged; the installer cancelled itself; else "The installer stopped without saying why." Retry runs both silent attempts again with the kept installer, without downloading again. A on the failed row offers **Retry**, **Delete installer** (asked first: "Delete Foxglove's installer?" / "The downloaded installer is deleted from this computer. This can't be undone.", or "The installer file and its parts…" for a local file) and **Dismiss**. A drive restore's row has no Delete installer: its installer stays on the drive.
- **Failures:** the row fails with the desktop's words; the card is an error with **Install Pale Summit** (DLC without its base) or **Open Downloads** (unrecognised installer), taken with View. A on the failed row offers Retry and Dismiss.

## GOG games on backup drives (2026-11-13)

The desktop's design with a controller (GameStores README). Epic, Amazon and Steam games still can't be backed up.

- **Select mode (RT) in GOG › Installed:** A picks a cover (check and ring), X selects all or clears, Y opens the Backup page, RT or B leaves. The bar under the grid reads "2 selected · 21.4 GB to write". The header has **Backup all N…** and the RT Select chip. An installed GOG game's page has **Backup to drive…**.
- **Backup page:** the lede, **Drive** (radio rows with the free space), **What goes on the drive** (a row per game: "GOG · brightwater_1_3_58810.sh · 2.9 GB, and its saves" with the **Installer files** tag, or "Installed with gogdl, which keeps no installer…" with **Installed copy**), the Windows prefix note, skipped and refused games as notes, and the main button (Start): Backup N games, or, disabled, Not enough space / Nothing to backup. A dashed prototype row moves Brightwater's installer away.
- **Downloads:** Backup rows ("Copying from this computer to SAMSUNG T7 45%", then "Copied from this computer · Written to Couch kit") and the two cards.
- **A drive's grid:** its GOG games after its RomM games, with a GOG tag; the header count and the rail count include them, and a chip reads "GOG: 2 games". X is **Install from drive** (Play when installed here); A opens the game's page with "From Couch kit" in the header line, **Install from drive**, **Remove from drive…** (confirmed) and how it restores.
- **Restoring:** a store row "Copying the installer from SAMSUNG T7 30%" then "Running the installer · 60%", or "Copying from SAMSUNG T7 45%"; done "Installed from SAMSUNG T7 · ran its installer · saves restored" / "Copied from SAMSUNG T7 · saves restored", and the card "<game> installed from Couch kit" with Play.

## Collections: Steam and GOG (2026-11-30)

The GameStores card's Collections for a controller, built like itch.io's (`TVItchStore/README.md`) and RomM's (`TVRommStorefront/README.md`) TV Collections. Words, order, counts and states are GameStores' unless listed here. The prototype is in the **TVItchStore** card; source `docs/design/prototype/tvstore_col.js` and `tvstore_col.css`.

**Rail**
- In the Steam and GOG folders: **Installed**, **Available**, **Collections**, then the rows nested under Collections (indented one more step, each with its count): Steam **Favorites** (star), then A-Z (dynamic ones with the funnel); GOG's tags A-Z as GOG.com spells them; then a hairline and **Hidden games** (eye-off mark) while any game is hidden.
- Focus on Collections shows the overview. **A** opens or closes the nested list (hint "Close" / "Open"); **Right** goes into the tiles. Open / closed is remembered with the folders (`grid.railClosed`, ids `steam:collections`, `gog:collections`, shared with the desktop).
- Closed while a collection is open: the row wears the selected fill and reads "Collections · Cozy evenings"; B / Left into the rail lands on it and keeps the collection on screen.
- Spinner in place of the count while reading / loading; "!" when it can't read or load, when Steam isn't installed, or when Steam never signed in on this PC (A then goes into the panel, like Right). The row is absent while Available is blocked (no key, store tool missing, login expired, not connected).

**Overview**
- Header (mark) "Steam · Collections", "7 collections · 2 hidden games" (GOG: "5 collections · 1 hidden game · updated 5 min ago"); **Refresh** (a header button).
- Tiles (A opens): cover strip or the store's mark, name, "3 games · 2 installed · 2 not shown", the Dynamic line and "Steam fills it from its filters."; the Hidden games tile last, after a hairline, "Hidden in Steam. Shown only here." Opening a tile opens the nested list and puts focus in that collection's grid. GOG adds "GRID shows the tags you set on GOG.com. GOG Galaxy's tags stay in the Galaxy app." under the tiles.
- States, as panels with buttons:
  - **No collections yet** · Steam: "Collections are lists of games you make in Steam's Library, on any device. Make one there, or mark a game as a favorite, and it shows here after a refresh." GOG: "GRID shows the tags you set on GOG.com as collections. Tag a game in your GOG.com library, on any device, and it shows here after a refresh. GOG Galaxy's tags stay in the Galaxy app." · **Refresh**. (No Open Steam / Open GOG.com here: making a collection is done on another device or in Steam itself.)
  - No collections but hidden games: "No collections yet. Make one in Steam's Library, on any device, and it shows here after a refresh." then the Hidden games tile.
  - **Steam isn't installed** · "GRID reads your collections from the Steam client on this PC. Install Steam and sign in once, then press Check again." · **Check again**.
  - **Sign in to Steam on this PC** · "GRID reads your collections from Steam's files on this PC, and SamPlays hasn't signed in to Steam here yet. Sign in to Steam as SamPlays, then press Check again." · **Check again**, **Open Steam** (card "Opening Steam… · It opens over TV mode.").
  - **Couldn't read your Steam collections** · "GRID couldn't read Steam's collections file on this PC. Steam may be saving it right now. Try again in a moment." · **Retry**. GOG: **Couldn't load your collections** · "GRID couldn't reach GOG.com. Check the connection and try again." · **Retry**.
  - Loading: "Reading your Steam collections…" / "Loading your GOG.com tags…" with blank tiles.

**A collection**
- Header "Cozy evenings · Steam collection" / "BACKLOG · GOG tag", the count line ("3 games · 1 installed"; while searching "1 of 3 games match"); a dynamic one adds the line "Steam fills this collection from its filters. Change them in Steam."; chips **Dynamic** (funnel), **2 not shown**, Search (while searching); **Refresh**; the **Y Search** chip.
- Covers: the store's own covers (A Details, X Play / Install… / Install in Steam). Hints: A, X, Y Search, Menu. No RT Select, no LT.
- States: "Weekend list is empty" · "Add games to it in Steam's Library, on any device. They show here after a refresh." (GOG: "Tag games with it in your GOG.com library, on any device. …") · Refresh; "Unplayed puzzles has no games right now" · "Steam fills it from its filters. Games show here when they match." · Refresh; "No games in Nintendo Switch" · "It holds 24 items GRID doesn't list here, like non-Steam shortcuts that Steam ROM Manager adds. GRID shows only Steam games you own."; search "No games in Cozy evenings match "x"" · Press Y to change the search. Y does nothing (and isn't hinted) on the overview or an empty collection.

**Hidden games**
- Never in All games, Recent, Updates, Installed, Available, another collection or a search outside Hidden games.
- Header "Hidden games · Steam", "2 games · 1 installed", the line "Hidden in Steam. They don't show anywhere else in GRID. To unhide one, use Manage › Unhide this game in Steam." (GOG: "Hidden on GOG.com. … To unhide one, use Unhide on the game in your GOG.com library."); **Open Steam** / **Open GOG.com** (card "Opening Steam…" / "Opening your GOG.com library in the browser…" · "It opens over TV mode."), **Refresh**.
- Empty: **No hidden games** · "Games you hide in Steam show here, and nowhere else in GRID." · Refresh.
- Installed and Available headers: a focusable chip (eye-off) "1 hidden" after the account chip, A opens Hidden games. The game page of a hidden game starts its lines with "Hidden in Steam · shows only in **Collections › Hidden games**".
- Nothing says to finish anything in desktop mode: unhiding and making collections happen in Steam or on GOG.com, on any device.

## Inventory checklist

- [ ] Rail folders with ! / off flags, spinner and ! counts
- [ ] Two-row store header, focusable chip and buttons
- [ ] Store covers: tags, progress tag and bar, store tag in All games
- [ ] X quick action labels per state
- [ ] Every grid-area state panel (loading, empty ×2, expired, not connected, tool ×3, Steam ×4)
- [ ] Game page for installed, available, installing, Steam-installing, Not supported, offline-installed
- [ ] Cloud saves tab: synced, syncing, conflict (two confirmed rows), off, none
- [ ] Conflict list before launch; Playing page for a store game and for Steam
- [ ] Install page, Game settings page
- [ ] Settings › Stores pane; store page connected / expired / not connected; Steam page; Disconnect confirms
- [ ] Login window: loading, page, keyboard over it, network error, closing; failed sign-in card
- [ ] Folder browser for installers; recognised page (Linux, Windows, DLC); refusal dialogs
- [ ] Downloads store rows and their A list
- [ ] Prototype-only Menu entries reach every state
- [ ] RomM installer archives: game-page line, download and installer phases, the silent-only failure (row, card, Retry, download kept), done, both failures with their card actions
- [ ] GOG select mode (RT, A, X, Y, bar, header chip), Backup all N…, Backup to drive… on the game page
- [ ] Backup page: drives, Installer files / Installed copy rows, installer moved, refusals, skipped, disabled main button
- [ ] Drive grid GOG covers, counts and chip; drive game page; restore rows and card
- [ ] Collections (Steam, GOG): rail row and nested rows (Favorites, A-Z, funnel, hairline, Hidden games), fold remembered, holds, spinner and !
- [ ] Collections overview: tiles, Hidden games tile, GOG Galaxy line, Refresh; states (loading / reading, none, none with hidden, Steam not installed, not signed in here, couldn't read / load)
- [ ] A collection: header, Dynamic line and chip, not shown chip, covers with A / X, Y Search; empty, dynamic empty, only unlisted items, no match
- [ ] Hidden games: header line with how to unhide, Open Steam / Open GOG.com, empty; never elsewhere; the "N hidden" chip; the game-page line

## Decisions made by the designer — confirm with the user

The GameStores card's list applies here too. TV-only:

1. **Store folders** use the rail's existing folder rows (A opens and closes), one per store, opened by default.
2. **Y opens the on-screen keyboard** in the login window (B cancels the sign-in), because the store's page, not GRID, owns its fields.
3. **CHANGED 2026-11-13 (user decision):** was "A Windows installer's own setup window appears over TV mode and needs a mouse or keyboard". Now TV mode runs Windows installers silently only. **CHANGED 2026-11-14 (user rule: never defer a TV flow to desktop mode):** was "fails with 'This installer needs its setup window. Install it in desktop mode.'". Now a milder silent run follows a failed one, and when both fail the row and the card give the reason from the installer's log, with Retry and Delete installer; the installer is kept.
4. **Steam Install** opens Steam's window over TV mode (Steam asks for the library folder); GRID only shows the progress.
5. **The Steam API key** is typed with the on-screen keyboard (masked) in TV mode; pasting is the desktop's job.
6. **CHANGED 2026-11-13 (user decision):** was "RT (Select) isn't offered in store views". Now RT is Select in GOG › Installed (for backups), matching the desktop; other store views still have none.
7. **CHANGED 2026-11-13 (user decision):** was "a Windows installer's setup window (from a RomM archive or a drive restore) opens over TV mode and needs a mouse or keyboard". Replaced by #3's silent-only rule for RomM archives, local files and drive restores.

Collections: Steam and GOG (2026-11-30; beyond the user's decisions):

8. **The TV No collections panel has only Refresh** (the desktop adds Open Steam / Open GOG.com): making a collection is easiest on a phone or in Steam; the copy says "on any device". Hidden games and "not signed in" keep **Open Steam** / **Open GOG.com**, which open over TV mode.
9. **"this PC"** in TV copy where the desktop says "this computer", as TV mode does elsewhere.
10. **Everything else is GameStores' Collections decisions 25-39.**
