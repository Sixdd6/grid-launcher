A proposal: GOG (with GOG offline installers), Epic Games, Amazon Games and Steam in GRID's Library, beside the RomM games. The card is built on Game backups (what main has) and opens on Library › GOG › Installed, with a GOG install running, one queued and a Steam install that Steam runs. Everything not listed here matches Game backups.

**Superseded in part by RommStorefront (2026-11-15, proposed).** The store groups and cards now sort with RomM among them (Amazon, Epic, GOG, RomM, Steam); Settings › Stores is renamed **Game stores**; the Library's PLATFORMS section, the Server view and the top-bar chip are gone. Store behaviour itself is unchanged. See `RommStorefront/README.md`.

**Status: proposed, not built.** The decisions it follows are in `docs/external-stores-plan.md` (2026-11-13). TV mode's version is the **TVStores** card.

## Try it

- **Library rail:** under Backup drives, one group per store in alphabetical order (Amazon Games, Epic Games, GOG, Steam). Click **Installed** or **Available** under a store.
- **States:** every store view has a dashed **Prototype** select in its header (the same select sits in the corner of each store card in Settings › Stores). It switches that store to: loading owned games, nothing installed, everything installed, store tool not installed, store tool install failed, login expired, not connected; Steam adds no Web API key, game details private, key rejected, Steam not installed.
- **Amazon Games** starts with an expired login: its Available row shows "!", its Available view asks to sign in again.
- **Details:** click any store cover. Lanternfall (GOG) has an update and a cloud save conflict; Ashen Tide has DLC; Brightwater came from an offline installer; Iron Orchard and Northern Static (Epic) are Not supported; Quiet Comet (Steam) is installing in Steam.
- **Install dialog:** Available › Install on a GOG game (Marrowind Keep has languages and DLC). Its dashed button shows the not-enough-space state.
- **Login window:** Settings › Stores › Amazon Games › Sign in again…, or Connect… on a store set to Not connected. The dashed buttons finish the sign-in or fail it (first a network error inside the window, then a failed sign-in).
- **Offline installer:** GOG › Install from installer… (store header, or the GOG card in Settings › Stores). The stand-in file chooser lists one file for each case.
- **Settings › Stores**, **Downloads** and the notification cards show every store event; the Steam card's dashed button picks what the next Test returns.
- **GOG backups (2026-11-13):** GOG › Installed › **Select** (or **Backup all 3…**, or Details › Backup to drive…), pick Ashen Tide (installed copy) and Brightwater (installer files), then Backup to drive…. The dialog's dashed button moves Brightwater's installer away. Library › Couch kit shows two GOG games after its RomM games (Marrowind Keep as installer files, Paper Lanterns as an installed copy); Install restores them. Lanternfall while playing and Copper Saints while installing show the refusals.
- **RomM games with a GOG installer in their archive (2026-11-13):** Server › Windows: Install **Grey Meridian** (runs silently), **Foxglove** (falls back to its setup window), **Ashgrove** (DLC for the installed Harbor Lights), **Iron Lullaby** (unrecognised installer) and **Low Tide Radio** (DLC for Pale Summit, which isn't installed); Server › Linux: **Paper Orbit** (.sh). Follow them in Downloads.
- **Collections: Steam and GOG (2026-11-30):** open the **ItchStore** card (it holds every store; this card has no folding rail). Library › Steam › **Collections** and Library › GOG › **Collections**, and the rows nested under them. The dashed **Prototype** select in a Collections overview's header switches its states; on Hidden games it adds "no hidden games". Details are in the Collections section below.

## Library

- **Rail group per store.** Like Backup drives: the store's name is the group heading (with its mark), then two rows, **Installed** and **Available**, each with a count. A store shows when it is connected, when its login expired, or when it still has games installed here after a Disconnect (GOG also after an offline install with no login).
  - The heading carries a small badge when the store needs attention: **!** (login expired, store tool missing or failed, Steam without a key or client) or **off** (not connected, installed games only).
  - Available's count is a spinner while the owned list loads, and **!** while it can't load.
- **Header:** "GOG · Installed" (or Available), then "3 games · 67.0 GB" (Installed) or "5 games you own and haven't installed · updated 5 min ago" (Available). Chips: "Signed in as sam_plays" (opens Settings › Stores), "Cloud saves: on" (GOG, Epic), "Login expired · Sign in again", "gogdl not installed". Actions on the right: **Install from installer…** (GOG only) and **Refresh** (Available). Search filters by title. **Select** (beside Size) and **Backup all N…** are offered in GOG › Installed only (see GOG games on backup drives); other store views have no Select.
- **All games, Recent and Updates** include installed store games, each with its store's tag (mark and name) in the corner. Platform rows don't: store games live in their store group. Updates counts store updates.
- **Store covers:** the installed dot; tags **UPDATE**, **SAVE CONFLICT** (red), **NOT SUPPORTED**; while installing a percentage tag ("38%", "QUEUED") and a progress bar along the cover's bottom edge (teal for a Steam install). Hover action: **Play**, **Install** (opens the install dialog), **Install in Steam**, **Installing… / Queued / Updating… / Verifying…** (opens Details), **Installing in Steam** (disabled, "Managed by Steam"), **Details** (Not supported, or a store that isn't signed in). The cloud button (GOG, Epic, installed) opens Details on Cloud saves.
- **States in place of the grid** (a panel with the store's mark, a title, one line and its action):
  - Loading: "Loading your Epic Games games…" over skeleton covers.
  - Nothing installed: "No GOG games installed yet" · Open Available / Install from installer… (GOG). Steam: "Games you install in Steam itself show here too."
  - Everything installed: "Every GOG game you own is installed" · Refresh.
  - Login expired (Available): "Your Amazon Games login expired" · Sign in again…. Installed keeps working.
  - Not connected (Available): "GOG isn't connected" · Connect GOG….
  - Store tool missing: "Epic Games needs legendary … It's 14 MB." · Install legendary (14 MB); installing: the button reads "Installing legendary…" (disabled); failed: "Couldn't install legendary: the download didn't match its checksum, so GRID deleted it." · Try again.
  - Steam, no key: "Steam needs your Web API key to list the games you haven't installed" · Add your key in Settings…; key rejected (403); game details private (with the Steam privacy path) · Refresh / Open Settings › Stores; Steam not installed (Installed): "Steam isn't installed" · Check again.

## Install dialog (GOG, Epic, Amazon)

- Header: cover, "Install Marrowind Keep", store mark · "22.0 GB download".
- **Version** (GOG, when both exist): Linux "Runs natively on this computer" (Recommended, default) or Windows "Runs through GE-Proton10-17". Epic and Amazon are Windows only and skip this.
- **Options:** Compatibility tool (Windows version; the Settings › Systems default; GRID makes a Wine prefix for the game), Language (when the store offers several), Install folder with Change… (the store's default from Settings › Stores).
- **DLC you own:** a checkbox per DLC with its size, ticked by default.
- Space line: "34.0 GB on disk · 412 GB free on /home", or in red "Needs 34.0 GB · 18.4 GB free on /home", which turns the button into **Not enough space** (disabled). Footer: "24.7 GB to download", Cancel, **Install**.
- Install queues the game ("Marrowind Keep added to download queue" · Open Downloads). Signed out or missing its tool, Install doesn't open the dialog; an error card says why with Sign in again / Install gogdl.

## Details for a store game

- No RomM sections: no server saves list, no "not linked to a server game", no Achievements, no Related row. An installed GOG game has **Backup to drive…** and "On Couch kit" when a connected drive holds it; an Epic, Amazon or Steam game says why it can't be backed up ("Epic Games games can't be backed up: legendary installs only from Epic's servers." / "…nile installs only from Amazon's servers." / "Steam games can't be backed up here. Steam has its own Backup and restore.").
- **Left column buttons:** Play (Stop while it runs) · Install… / Install in Steam · Cancel install · 45% (Cancel update / Cancel verify) · Not supported (disabled) · **Update to 2.2** · **Game Settings** (not Steam) · **Verify and repair** (Verify in Steam) · **Uninstall** (two clicks: "Confirm uninstall"; Steam: "Uninstall in Steam…", one click, which opens the game's page in Steam's Library; see below).
- **Lines under them:** last played; "Runs natively · Linux version" / "Runs through GE-Proton10-17 · Windows version" / "Launches through Steam"; cloud state ("Cloud saves synced 2 hours ago", "Cloud save conflict · Resolve", "Cloud saves off for this game", "This game has no cloud saves"); "Installed from an offline installer"; "Installed in Steam, outside GRID"; for a store that isn't signed in "Your GOG login expired. Sign in again"; for Not supported "Needs the EA app. GRID can't install games that start through another company's launcher; install it from the Epic Games Launcher instead."
- **Steam install in progress:** a box "Installing in Steam · 52%" with its bar and "Managed by Steam. Pause or cancel it in Steam.", and a disabled Cancel.
- **Steam uninstall (2026-11-15).** Steam draws its `steam://uninstall` dialog cut off on Linux (no buttons), so GRID doesn't use it.
  - **Uninstall in Steam…** (secondary, not destructive: GRID deletes nothing) has no GRID confirm; Steam asks. It opens `steam://nav/games/details/<appid>` (the game's page in Steam's Library).
  - Card: "**<Title> is open in Steam's Library. To uninstall it, select the gear icon, then Manage › Uninstall.**" (Steam's own menu words.)
  - While GRID watches (up to 10 minutes): in place of the button, a box "**Uninstall it in Steam**" / "Steam opened <Title> in its Library. Select the gear icon, then Manage › Uninstall. GRID removes it here when Steam is done.", and a secondary **Show in Steam** button that opens the page again (and shows the card again; the watch is not restarted). Play, Verify in Steam and the cover stay as they are: the game is still installed.
  - Steam removes it: the game leaves Installed with the card "<Title> uninstalled". No removal after 10 minutes: the box goes silently and **Uninstall in Steam…** returns.
  - Prototype: Moonlit Ferry (or any installed Steam game); Steam "removes" it 8 s after the click.
- **Waiting for Steam** (Steam's install window is open, no manifest yet; see Downloads): a box "**Waiting for Steam to start the download**" / "Steam's install window is open. If you cancelled it there, stop waiting." with no bar, and a secondary **Stop waiting** button. The cover's tag reads **WAITING** with an empty bar, and its hover button "Waiting for Steam" is disabled.
- **Header:** title; "GOG · 2023 · Developer · Genre"; chips: store (mark + name), Playing, v2.1, Linux/Windows version, Offline installer, Not supported.
- **Tabs:** Overview (the store's description; DLC you own with Install / Remove per DLC; facts: Store, Developer, Released, Genres, Size, Version "v2.1 · GOG v2.2", Folder), Media (the store's screenshots), **Cloud saves** (GOG and Epic, installed only).
- **Cloud saves tab:** status ("Synced 2 hours ago · GRID syncs with GOG before the game starts and after it closes" · Sync now / Syncing…); the conflict: "These saves changed in two places" with two sides, This computer (newer, "Changed today, 21:40 · 3 files · 2.1 MB", **Keep this computer's save**, "Uploads it to GOG") and GOG cloud ("Changed today, 19:12 on another computer", **Use the cloud save**, "Replaces the save on this computer"); off and none states; Save locations (the path the store reports; a Windows game's is inside its prefix); "RomM cloud saves are off for store games."
- **Launch:** with cloud saves on, "Syncing cloud saves for Ashen Tide…" then "Launching Ashen Tide…"; when the game closes, "Cloud saves uploaded to GOG for Ashen Tide". A conflict opens **"Which save should Lanternfall use?"** before the game starts, with the two sides and **Don't launch**. Steam: "Starting Moonlit Ferry through Steam…"; the Playing chip shows while Steam runs it, and Stop reads "Running in Steam" (Steam games are quit from the game).
- **Game Settings** (a dialog): Install folder (read-only), Executable ("Set by GOG. Picking another one makes it your choice; GOG updates won't change it."), Launch parameters, Compatibility tool and Wine prefix (read-only) for a Windows version, or "Linux games run directly.", and "Sync this game's cloud saves with GOG". Save / Cancel.

## Settings › Stores

A pane in the alphabetical rail (… RetroAchievements, **Stores**, Systems, Updates). A lede, then one card per store in the rail's order.

- **GOG, Epic Games, Amazon Games card:** mark, name, "Signed in as sam_plays", a status pill (Connected / Login expired / Not connected).
  - Connected: Account; Games you own ("8 · 3 installed · updated 5 min ago", a spinner while loading); Store tool ("gogdl 1.1.2 · installed", "Installing gogdl…" with a bar, "Not installed · 12 MB" · Install, or the checksum error · Try again); License ("heroic-gogdl · GPL-3.0 · github.com/…" link); Install folder · Change…; Cloud saves (GOG, Epic) "Sync before a game starts and after it closes". Actions: Show in Library, Install from installer… (GOG), Refresh games, **Disconnect…**.
  - Login expired: a warning line, and **Sign in again…** in place of Show in Library.
  - Not connected: what connecting does and which tool it downloads (name, licence, size), **Connect GOG…**, Install from installer… (GOG works without a login), the tool row ("Installs when you connect · 12 MB") and the licence. A failed sign-in leaves its error under the lede.
  - **Disconnect** asks inline: "Disconnect GOG? GRID deletes your GOG login and gogdl from this computer. The 3 installed games stay and still play; they can't install, update or sync cloud saves until you connect again." · Disconnect / Cancel.
- **Steam card:** "SteamID64 76561198000000001 · SamPlays", pill Connected / Installed games only / Not connected.
  - Lede: installed games show as soon as Steam is set up; Available needs the SteamID64 and the user's own Web API key.
  - Steam client: "Steam client found · /usr/bin/steam", or "Steam isn't installed…" · Check again.
  - **Account:** radios for the accounts found in Steam's files ("SamPlays 7656… signed in to Steam on this computer", "couchguest … has signed in on this computer before"), and **Enter a SteamID64** with a field.
  - **Web API key:** saved, a masked field ending in its last four characters with Change… / Remove; not saved, a password field. Help: where to make one (any domain works), kept in the OS keyring, sent only to Steam.
  - **Test** and **Save** (Connect Steam when not connected). Results under the key: "The key works · 7 games owned"; "Steam rejected the key (403 Forbidden)…"; "The key works, but this profile's game details are private…" with "In Steam: your profile › Edit Profile › Privacy Settings › set Game details to Public."; "That isn't a SteamID64. It has 17 digits and starts with 7656."; "Couldn't reach api.steampowered.com…"; "Asking Steam…" while it waits.
  - Disconnect asks inline: GRID forgets the SteamID64 and deletes the key from the keyring; Steam games leave the Library and stay installed in Steam.

## Login window

- A separate window GRID opens (not a dialog in the main window): title bar "Sign in to GOG — GRID" with the store mark and ✕; a read-only address line with a lock ("https://login.gog.com/auth"); the store's own page inside (the card shows a hatched placeholder, never an imitation of the store's page); a footer "GRID never sees your password. This window closes on its own when you've signed in." and Cancel.
- Loading: "Loading login.gog.com…". Success: "Signed in. Closing…", the window closes, then "Connected to GOG as sam_plays" (or "Signed in to Amazon Games as …" after an expired login). If the store's tool isn't installed it installs next ("Installing gogdl (12 MB) for GOG…", a Downloads row, "gogdl installed"), then the owned list loads ("GOG: 8 games found · 5 to install").
- Network error: a warning strip inside the window ("Couldn't reach login.gog.com. Check your connection; the page reloads when you try again."). A failed sign-in closes the window, leaves the error on the store's card and shows an error card with **Try again**. Cancel, ✕ or Esc closes it silently; nothing changes.

## Offline GOG installer

- **Entry points:** Install from installer… in the GOG store header (Installed and Available), in the empty Installed state and on the GOG card in Settings › Stores (connected or not).
- **File chooser:** the system's own (the card shows a stand-in listing ~/Downloads). Then "Reading the installer… Looking for the game's goggame info in …".
- **Recognised:** the game's cover and name, "Linux version · v1.1.0 · 1.1 GB" or "Windows version", "From a GOG offline installer · <file>", and how it installs: Linux "GRID unpacks the game files from it. The installer script isn't run."; Windows "GRID runs the installer silently under GE-Proton10-17. If it can't run silently, GRID tries once more with gentler settings, then opens its own setup window: finish it there and GRID adds the game when it closes." (with the compatibility tool picker). Install folder, "It joins your GOG games. Updates and cloud saves come from GOG while you're signed in." (or, signed out, "Sign in to GOG later…"), space, **Install**.
- **A newer installer of an installed game:** "Ashen Tide is installed already (v1.0.4). Installing this replaces its files with v1.0.5. Saves and settings stay." · **Update**.
- **DLC installer:** "Install DLC for Ashen Tide", "Digital Artbook · DLC for Ashen Tide · 118 MB", "Adds to the installed Ashen Tide (the Linux version)…" · **Install DLC**.
- **Refusals** ("Can't install this file", with Choose another file… and OK): macOS .pkg; not a GOG installer (no goggame info); DLC whose base game isn't installed ("This is DLC for Tidewater Tales, which isn't installed. Install Tidewater Tales first, from GOG or from its own installer."); a missing .bin part ("This installer comes in 6 parts. …-1.bin isn't in the same folder."); the other OS's installer of a game installed here ("Ashen Tide is installed here as the Linux version. … uninstall Ashen Tide first, then open this installer again.").
- **Progress:** a Downloads row (kind **Installer**): "Unpacking the game files 45%" (Linux), "Running the installer silently · 30%" (Windows), and on fallback "Waiting for the installer's setup window · finish it there" with the card "The Quarry Nine installer couldn't run silently, so its setup window opened. Finish it there; GRID adds the game when it closes." Done: "Quarry Nine installed from its installer"; Details then says "Installed from an offline installer" and shows the Offline installer chip.

## Downloads and notifications

- **Store rows** share Downloads with RomM rows: the title, a store badge (mark and name), the kind badge (none for a game; Update, Repair, Content for DLC, Store tool, Installer), the status line, bar, sparkline and Cancel. Lines: "Downloading 45% · 41.2 MB/s", "Installing 90%", "Verifying files 45%", "Downloading 40% · checking its SHA-256" (a store tool), the installer lines above, "Waiting for a slot". Steam rows: "Installing in Steam 52% · Managed by Steam" with a disabled Cancel. Completed: "Installed · 26.0 GB", "Updated to 2.2", "Verified · 2 files repaired", "Installed by Steam", "Installed from its installer", "Cancelled", and failed rows in red with Retry and Dismiss ("Failed · legendary stopped: Epic's download server didn't answer"). The strip names the store: "Copper Saints · GOG · Downloading 63% · 41.2 MB/s".
- **Steam: waiting for Steam to start (2026-11-14).** After Install in Steam, the row waits until Steam writes the game's manifest. Steam writes nothing when the user cancels its install window, so GRID can't tell a cancelled window from a slow one.
  - **Waiting:** status line "Waiting for Steam to start the download". No bar, no sparkline, no "Managed by Steam". The row's action is a small button **Stop waiting** (the app's small button: 6px corners, 10px sides), title "Cancelled it in Steam? GRID stops watching for this install." The strip, when it shows this row, reads "Signal Lost · Steam · Waiting for Steam to start the download".
  - **Stop waiting** ends the row at once and GRID stops watching. Card: "Stopped waiting for Steam. If Steam installs Signal Lost later, GRID adds it." Completed row: "**Not installed · you stopped waiting for Steam**" with **Dismiss**.
  - **Timeout:** with no manifest after **5 minutes**, the row ends by itself: "**Not installed · Steam didn't start the download in 5 minutes**" with **Dismiss**. No card.
  - Neither end is an error (muted, not red) and neither has Retry: Install in Steam on the game is the way to try again.
  - **Steam installs it later anyway:** the background scan adopts the game as today (an "Installing in Steam N%" row, then "Installed by Steam").
  - **Under way** (a manifest exists): unchanged, "Installing in Steam N% · Managed by Steam" with Cancel disabled. Stop waiting never shows once Steam has started.
  - Prototype: Signal Lost waits forever (a cancelled window); Rime Assembly shows the timeout row in Completed; a new Install in Steam waits about 10 s, then runs.
- **Store installs share the one download slot** with RomM installs (one at a time, first in, first out). A store tool download starts at once. Steam installs run beside the queue (Steam runs them).
- **Notification cards:** connected / signed in; "GOG: 8 games found · 5 to install"; tool installing / installed; added to download queue (· Open Downloads); installed (· Play); updated; verify result; update available ("Lanternfall: update 2.2 is available on GOG" · Show, which opens Library › Updates); syncing / uploaded / synced cloud saves; kept or restored a conflicting save; uninstalled ("Its cloud saves stay in your GOG account."); disconnected; error cards for a failed sign-in (· Try again), signed-out install (· Sign in again), missing tool (· Install gogdl), Steam not installed, Steam private profile on Refresh.

## RomM games with a GOG installer in their archive (2026-11-13)

The user can zip a GOG offline installer (`setup_*.exe` with its `.bin` parts, or a Linux `.sh`) and upload it to RomM as a Windows or Linux game. GRID never uploads. When GRID downloads such a game it finds the installer in the archive and runs the offline-installer flow. **The game stays a RomM game**: a normal Windows/Linux platform row with RomM cloud saves, play activity, update checks and drive backups. Nothing about it is a GOG store game.

- **Details before install:** a line under the buttons, "Its archive holds a GOG Windows installer. GRID runs it after the download, under GE-Proton10-17." (Linux: "…a GOG Linux installer. GRID runs it after the download."; DLC: "…a GOG DLC installer for Harbor Lights."). After install: "Installed by running its GOG installer" ("Added to Harbor Lights by its GOG installer").
- **Covers and Details while it runs:** "Installing…" / "Queued", the percentage tag and the bottom bar (as on store covers).
- **Downloads row** (no new kind badge; it is a game install): "Windows · Downloading 45% · 38.2 MB/s", then a second phase, "Windows · Running the GOG installer silently under GE-Proton10-17 · 40%" (Linux: "Unpacking the GOG installer 40%": the .sh is read as a zip and its `data/noarch/` copied; the script never runs). On a Windows host the .exe runs natively and the line drops "under …".
- **Wizard fallback:** after the silent run and a milder silent run both fail (2026-11-14), "Waiting for the installer's setup window · finish it there" on the row and the strip, and the card "Foxglove's installer couldn't run silently, so its setup window opened. Finish it there; GRID adds the game when it closes." Desktop only: TV mode runs Windows installers silently only and never opens the setup window (user decision 2026-11-13; when both silent runs fail there, the row and the card give the reason with Retry and Delete installer, see the TVStores card).
- **Done:** "Windows · Installed · ran its GOG installer" ("Added to Harbor Lights · ran its GOG installer" for DLC); card "Grey Meridian installed" · Play.
- **Failures** (the row goes to Completed in red with Retry and Dismiss; the download is removed):
  - Unrecognised installer: "Failed · Its archive holds an installer GRID doesn't recognise (setup.exe has no GOG game info). The download was removed." Card "Couldn't install Iron Lullaby: its archive holds an installer GRID doesn't recognise" · Open Downloads.
  - DLC whose base game isn't installed: "Failed · Its archive holds a DLC installer for Pale Summit, which isn't installed. Install Pale Summit first; the download was removed." Card "Couldn't install Low Tide Radio: it's DLC for Pale Summit, which isn't installed" · **Install Pale Summit**.
  - An installer that exits with an error (not a separate prototype game): "Failed · The installer stopped with an error (exit code 1). The download was removed.", with the same card.

## GOG games on backup drives (2026-11-13)

This replaces "store games are not backed up" for GOG. GOG games that are not from RomM (installed with gogdl or from an offline installer) can go on a backup drive. Epic, Amazon and Steam games still can't, and their Details say why.

- **Starting a backup:** Details › **Backup to drive…**; **Select** in GOG › Installed (covers pick with the check and ring; the bar reads "2 selected · 24.5 GB to write", Select all N, Clear, **Backup to drive…**; Esc or Done leaves); **Backup all N…** in the GOG › Installed header.
- **The dialog** is Game backups' dialog: title, lede ("GRID writes each GOG game to the drive's gridpack folder: its installer files when GRID has them, else a copy of the installed game. Saves always go with it. Nothing downloads, and no GOG login is needed."), **Drive** (radio rows with space and the hatched share; "Needs … · … free" in red), and **What goes on the drive**, a row per game with its tag:
  - **Installer files**: "brightwater_1_3_58810.sh · 2.9 GB, and its saves" (a game GRID installed from an installer that is still where it was).
  - **Installed copy**: "Installed with gogdl, which keeps no installer, so the installed files are copied · 21.6 GB, and its saves", or "Its installer isn't at ~/Downloads/… any more, so the installed files are copied". A Windows game adds "Windows games are copied without their Wine prefix. The save folders GOG reports are copied from it."
  - The note "Covers and the store's details go too. GRID adds no emulator or Proton for GOG games; the computer that installs a Windows game uses its own compatibility tool."
  - Notes: already on the drive (skipped); refusals in the warning colour: "Copper Saints is being installed or updated. Wait for it to finish.", "Lanternfall is running right now; close it to copy it."
  - Footer: "24.5 GB to write · nothing to download", Cancel, **Backup N games** / Not enough space / Nothing to backup.
- **Downloads:** each game is a **Backup** row, "GOG · Installer files and saves · Reading its GOG details", then "Copying from this computer to SAMSUNG T7 45%"; done "… · Copied from this computer · Written to Couch kit". One card per backup: "2 games added to the backup queue for Couch kit", then "2 games backed up to Couch kit".
- **Library › a drive:** its GOG games follow its RomM games, each with a **GOG** tag; the header counts both ("9 games · 51.4 GB · on SAMSUNG T7"), a chip reads "GOG: 2 games", and the rail count includes them. Hover action: Install (Play when installed here).
- **Details from a drive:** "From Couch kit" leads the header line; **Install from drive** and **Remove from drive…** (two clicks); a line says how it restores: "On the drive as its installer files · v1.2 and saves. Installing runs the installer again." or "On the drive as a copy of an installed game · v1.1.0, with its saves. Installing copies it back."
- **Restoring:** from installer files, "Copying the installer from SAMSUNG T7 60%", then "Running the installer · 40%", done "Installed from SAMSUNG T7 · ran its installer · saves restored". From an installed copy, "Copying from SAMSUNG T7 45%", done "Copied from SAMSUNG T7 · saves restored". No network or GOG login is needed. The game then appears in GOG › Installed (an installer restore also says "Installed from an offline installer"); signed in to GOG, it gets updates and cloud saves as usual.


## Collections: Steam and GOG (2026-11-30)

Designed from the user's decisions of 2026-11-30: the same structure as itch.io's Collections (`ItchStore/README.md`) and RomM's (`RommStorefront/README.md`), so every store feels the same. The prototype lives in the **ItchStore** card, the newest card, which has every store and the folding rail; source `docs/design/prototype/store_col.js` and `store_col.css`. TV mode: `TVStores/README.md`.

**Where the collections come from**
- **Steam:** the Steam client's own collections file on this computer, for the Steam account GRID uses. A collection has a name and a list of games; no cover, no description. Kinds: your own collections (Steam ROM Manager's too), **Favorites** (Steam's star), **Hidden** and **dynamic** collections (Steam fills them from filters). GRID shows a dynamic collection only when it can fill it from what it knows (installed and played state, app type, store data such as genres and features); one it can't fill is left out, with no note. The file changes when Steam syncs; it is local, so there is no network failure.
- **GOG:** the tags you set on GOG.com (up to 50; the defaults are FAVORITE, BACKLOG, NEXT TO PLAY, COMPLETED, and you can rename them), and the games you hid on GOG.com. GOG Galaxy 2.0's own tags live in the Galaxy app and can't be read; GRID says so in one line.
- **Members** are only games GRID already lists for that store (games you own). They install and play exactly as in the store's Installed and Available views. There is no "games you don't own" switch.

**Rail**
- The Steam and GOG groups read **Installed**, **Available**, **Collections**. The Collections row has its own small chevron at its left; the chevron folds the rows nested under it, the row's name opens the overview (and opens the list if it was folded). Folded or open is remembered with the groups' folds (`grid.railClosed`, ids `steam:collections` and `gog:collections`, shared with TV mode); never seen, it is open.
- Nested rows (indented one step further than Installed, each with its game count):
  - Steam: **Favorites** (small star), then your collections and the dynamic ones A-Z (a dynamic one wears a small funnel after its name), then a hairline, then **Hidden games** (small eye-off mark).
  - GOG: the tags A-Z, spelled exactly as GOG.com has them (BACKLOG, co-op, COMPLETED, FAVORITE, NEXT TO PLAY), then a hairline, then **Hidden games**.
- **Hidden games** shows only while at least one game is hidden. A refresh that empties it while you're on it leaves the row until you go elsewhere.
- Counts: Collections counts collections (not Hidden games); each nested row counts the games its grid shows.
- Folded while a collection is open, the Collections row wears the selected fill and its tooltip says "Showing Collections › Cozy evenings" (the closed-group "holds" pattern).
- The Collections row shows while the store can list your games: connected, with Available not blocked by a key or store-tool problem. While Available loads its owned games, or while the collections load: a spinner in place of the count, no chevron, no nested rows. Can't load, Steam not installed, or Steam never signed in here: "!" in place of the count.

**Overview (Library › Steam › Collections, Library › GOG › Collections)**
- Header "Steam · Collections" / "GOG · Collections". Count: "7 collections · 2 hidden games" (Steam); "5 collections · 1 hidden game · updated 5 min ago" (GOG: a network read, so it says when). **Refresh**. No Sort, no Select. Search filters the tiles by name.
- One tile per collection, on the panel floor (`var(--panel)`, readable over background art, light and dark): a strip of the first four games' covers (an empty collection shows the store's mark), the name (Favorites with its star), and "3 games · 2 installed" ("No games" when empty), plus "· 2 not shown" when some members aren't listed. A dynamic tile starts its line with the funnel and **Dynamic** and adds "Steam fills it from its filters." A tile opens its collection.
- **Hidden games** is the last tile, set apart by a hairline above it, with "Hidden in Steam. Shown only here." / "Hidden on GOG.com. Shown only here." Its strip is a little desaturated.
- GOG adds one muted line under the tiles, on a panel: "GRID shows the tags you set on GOG.com. GOG Galaxy's tags stay in the Galaxy app."
- **Loading:** Steam "Reading your Steam collections…", GOG "Loading your GOG.com tags…", three blank tiles; count "Your collections · reading" / "Your collections · loading".
- **No collections yet** (and no hidden games): Steam: "Collections are lists of games you make in Steam's Library. Make one there, or mark a game as a favorite, and it shows here after a refresh." · **Refresh**, **Open Steam** (opens Steam's Library). GOG: "GRID shows the tags you set on GOG.com as collections. Tag a game in your GOG.com library and it shows here after a refresh. GOG Galaxy's tags stay in the Galaxy app." · **Refresh**, **Open GOG.com** (opens your GOG.com library in the browser). Count "No collections" (GOG: "No collections · updated 5 min ago").
- **No collections, some games hidden:** a muted panel line "No collections yet. Make one in Steam's Library and it shows here after a refresh." (GOG: "No collections yet. Tag a game in your GOG.com library and it shows here after a refresh."), then the Hidden games tile. Count "No collections · 2 hidden games".
- **Steam isn't installed** (neutral): "GRID reads your collections from the Steam client on this computer. Install Steam and sign in once, then check again." · **Check again**. Count "Your collections in Steam".
- **Sign in to Steam on this computer** (neutral; the account GRID uses has never signed in to Steam here, so there is no collections file for it): "GRID reads your collections from Steam's files on this computer, and SamPlays hasn't signed in to Steam here yet. Sign in to Steam as SamPlays, then check again." · **Check again**, **Open Steam**.
- **Couldn't read your Steam collections** (red edge): "GRID couldn't read Steam's collections file on this computer. Steam may be saving it right now. Try again in a moment." · **Retry**.
- **Couldn't load your collections** (GOG, red edge): "GRID couldn't reach GOG.com. Check your connection and try again." · **Retry**.
- Search: "No collections match "zzz"".

**A collection**
- Header "Cozy evenings · Steam collection" / "BACKLOG · GOG tag"; Favorites shows its star after the name. Count "3 games · 1 installed" (GOG adds "· updated 5 min ago"). Chips: **Dynamic** (funnel; tooltip "Steam fills this collection from its filters. Change them in Steam."), **2 not shown** (not a link; tooltip "Non-Steam shortcuts (like the ones Steam ROM Manager adds), apps that aren't games you own and hidden games don't show. GRID lists only Steam games you own here."), **Refresh**. No Sort, no Select, no Backup all.
- A dynamic collection adds a description line under the count: "Steam fills this collection from its filters. Change them in Steam."
- Cards: exactly the store's Installed and Available cards, mixed in the collection's order: an installed game is **Play**, a game not installed **Install** (GOG, the install dialog) or **Install in Steam**; progress, UPDATE, SAVE CONFLICT and Details as everywhere. No store tag (the view is one store's).
- Empty: Steam "Weekend list is empty" · "Add games to it in Steam's Library. They show here after a refresh." · Refresh. GOG "co-op is empty" · "Tag games with it in your GOG.com library. They show here after a refresh." · Refresh.
- Dynamic with no matches: "Unplayed puzzles has no games right now" · "Steam fills it from its filters. Games show here when they match." · Refresh.
- Only members GRID doesn't list (a Steam ROM Manager collection of non-Steam shortcuts): "No games in Nintendo Switch" · "It holds 24 items GRID doesn't list here, like non-Steam shortcuts that Steam ROM Manager adds. GRID shows only Steam games you own."
- Search: "No games in Cozy evenings match "zzz"".
- One read covers every collection, so a collection has no loading or failure of its own; while the overview's read runs or fails, the rail falls back to Collections.

**Hidden games**
- A game hidden in Steam or on GOG.com shows **only** in Hidden games: never in All games, Recent, Updates, the store's Installed or Available, another collection (it counts in that collection's "N not shown"), or any search outside Hidden games. Rail counts leave it out too.
- Header "Hidden games · Steam" / "Hidden games · GOG"; count "2 games · 1 installed"; description line "Hidden in Steam. They don't show anywhere else in GRID. To unhide one, use Manage › Unhide this game in Steam." / "Hidden on GOG.com. They don't show anywhere else in GRID. To unhide one, use Unhide on the game in your GOG.com library." Buttons **Open Steam** / **Open GOG.com** and **Refresh**. GRID only reads: there is no Unhide button in GRID.
- Cards as in any collection: hidden games still install and play.
- Search: "No hidden games match "zzz"".
- Empty (after a refresh while you're on it): **No hidden games** · "Games you hide in Steam show here, and nowhere else in GRID." (GOG: "…hide on GOG.com…") · Refresh.
- **The "N hidden" chip:** while a store has hidden games, its Installed and Available headers carry a quiet outline chip with the eye-off mark, "1 hidden", counting that list's hidden games (installed ones in Installed, the rest in Available), after the account chip. Tooltip "Games you hid in Steam don't show here. Open Hidden games to see them." Clicking it opens Hidden games. No chip when the count is 0.
- **Details of a hidden game** adds a first line: "Hidden in Steam · shows only in Collections › Hidden games" (GOG: "Hidden on GOG.com · …").

## Inventory checklist

Screens
- [ ] Library rail: four store groups, heading with mark, Installed / Available with counts
- [ ] Rail badges: ! (attention), off (not connected), spinner count, ! count
- [ ] Store view header: title, counts line (Installed / Available), chips, Install from installer…, Refresh
- [ ] Store covers in a store view, and with store tags in All games / Recent / Updates
- [ ] Install dialog (GOG with versions, languages, DLC; Epic / Amazon Windows only)
- [ ] Details for an installed, available, updating, Not supported, offline-installed, Steam, Steam-installing game
- [ ] Details › Cloud saves tab (synced, syncing, conflict, off, none)
- [ ] Conflict prompt before launch
- [ ] Game Settings dialog (Linux version, Windows version)
- [ ] Settings › Stores pane: GOG/Epic/Amazon card (connected, expired, not connected, disconnect confirm) and Steam card
- [ ] Login window (loading, page, network error, closing)
- [ ] Offline installer: file chooser, reading, recognised (Linux, Windows, update, DLC), five refusals
- [ ] Downloads rows for every store job kind, active, queued and completed
- [ ] Strip line for a store job

States
- [ ] Owned list loading (rail spinner, skeleton grid, card spinner)
- [ ] Nothing installed / everything installed
- [ ] Login expired (rail !, chip, Available panel, Settings card, Details line, Install disabled)
- [ ] Not connected with installed games left (rail off, Available panel, Settings card)
- [ ] Store tool missing / installing / failed (Available panel, chip, Settings row)
- [ ] Steam: no key, key rejected, game details private, client not installed, connected with private profile
- [ ] Install queued, installing (cover tag and bar), update, verify, DLC install
- [ ] Steam install managed by Steam (cover, Details box, Downloads row, disabled Cancel)
- [ ] Not supported (cover tag, faded art, disabled Install with reason)
- [ ] Not enough space (dialog)
- [ ] Playing a store game; Steam "Running in Steam"

Prompts
- [ ] Uninstall (two clicks); Steam uninstall opens the game in Steam's Library, the "Uninstall it in Steam" box and Show in Steam while GRID watches
- [ ] Disconnect store (inline confirm); Disconnect Steam
- [ ] Cloud conflict (Details and before launch)
- [ ] Installer refusals with Choose another file…

Notifications
- [ ] Every card listed under Downloads and notifications, with its action button where it has one

RomM installer archives (2026-11-13)
- [ ] Details line before and after install (Windows, Linux, DLC)
- [ ] Cover and Details progress while it runs
- [ ] Downloads row: download phase, installer phase (.exe silent, .sh unpack), wizard wait, done, DLC done
- [ ] Wizard-fallback card
- [ ] Failures: unrecognised installer, DLC without its base (Install <base> action), installer error exit
- [ ] The installed game is a plain RomM game (cloud saves, play activity, updates, Backup to drive)

GOG backups (2026-11-13)
- [ ] Select mode in GOG › Installed (button, picks, bar, Esc/Done)
- [ ] Backup all N… in the GOG › Installed header; Details › Backup to drive…
- [ ] Backup dialog: drives, Installer files / Installed copy rows, installer moved, Windows prefix note, skipped, refusals (installing, running), not enough space, no drive
- [ ] Downloads Backup rows and the two cards
- [ ] Drive grid: GOG covers with GOG tag, header count, GOG chip, rail count
- [ ] Details from a drive: header, Install from drive, Remove from drive… (two clicks), restore line
- [ ] Restore: installer re-run rows, copy rows, done card; game lands in GOG › Installed
- [ ] Epic, Amazon, Steam Details: why they can't be backed up

Edge cases
- [ ] Steam games installed outside GRID show in Installed ("Installed in Steam, outside GRID"); Proton and Steam runtimes never show
- [ ] Offline GOG install with no GOG login: GOG group shows, Available asks to connect
- [ ] Windows installer: silent, then a milder silent run, then its own wizard (desktop only; in TV mode it fails with the reason from its log, Retry and Delete installer, and keeps the installer)
- [ ] Multi-part installer with a part missing
- [ ] DLC installer for a base game that isn't installed
- [ ] Installer for the other OS version of an installed game
- [ ] A store tool download fails its SHA-256 check
- [ ] Sign-in cancelled (silent), network error (in window), sign-in failed (card + error on Settings)

Collections: Steam and GOG (2026-11-30)
- [ ] Rail: Collections row under Available (Steam, GOG), its chevron and fold remembered (`steam:collections`, `gog:collections`), nested rows with counts
- [ ] Rail: Steam Favorites first (star), A-Z, dynamic funnel; GOG tags A-Z as spelled; hairline and Hidden games (eye-off) last, only while games are hidden
- [ ] Rail: holds (folded with a collection open), spinner (loading), ! (can't read / load, Steam not installed, not signed in here), hidden when Available is blocked
- [ ] Overview: header, count (collections · hidden games · updated), Refresh, tiles on the panel floor (strip or mark, name, games · installed · not shown, Dynamic line), Hidden games tile after a hairline, GOG Galaxy line
- [ ] Overview states: loading / reading, no collections (Open Steam / Open GOG.com), no collections with hidden games, Steam not installed, not signed in to Steam here, couldn't read (Steam), couldn't load (GOG), no search match
- [ ] Collection: header (kind, star), count, Dynamic chip + description line, N not shown chip, Refresh; store cards Play / Install / Install in Steam mixed
- [ ] Collection states: empty (Steam, GOG wording), dynamic with no matches, only members GRID doesn't list, no search match
- [ ] Hidden games: header and description line with how to unhide, Open Steam / Open GOG.com, cards, search, empty
- [ ] Hidden games never in All games, Recent, Updates, Installed, Available, other collections, search; rail counts leave them out
- [ ] "N hidden" chip in Installed and Available headers, opens Hidden games; Details line for a hidden game

## Decisions made by the designer — confirm with the user

1. **Two new cards**, GameStores (desktop, built on Game backups) and TVStores (built on TV mode), so Game backups and TV mode keep showing main.
2. **Rail order** of store groups is alphabetical by store name (Amazon Games, Epic Games, GOG, Steam), like platforms and Settings, and the groups sit under Backup drives.
3. **Store marks** are neutral monogram tiles in a store colour, not the stores' logos (their brand rules would need checking).
4. **Installed store games also appear in All games, Recent and Updates** (with a store tag), but not under the platform rows.
5. **A store stays in the rail after Disconnect while it has games installed here** (badge "off"; Available asks to connect). With nothing installed it leaves the rail. Steam is the exception: disconnecting removes its group, because Steam owns those installs.
6. **Install from installer…** lives in the GOG group header (Installed and Available), the empty GOG Installed state and the GOG card in Settings › Stores; it works without a GOG login.
7. **An installer for the other OS version** of a game installed here is refused (uninstall first) rather than replacing the install. A Linux game takes Linux DLC installers only.
8. **Progress on a store cover** is a percentage tag plus a bar along the cover's bottom edge (teal for Steam). RomM covers don't have the bar today; the same bar could go on them.
9. **Store installs share the single download slot** with RomM installs; store tool downloads skip the queue; Steam installs run beside it.
10. **The GOG install dialog defaults to the Linux version** when there is one ("Recommended").
11. **Steam Uninstall and Verify** hand off to Steam; GRID shows no confirm of its own. **CHANGED 2026-11-15 (user decision):** Uninstall opens the game's page in Steam's Library, not `steam://uninstall` (Steam draws that dialog cut off on Linux), and says where Steam's Uninstall is.
12. **Steam account picker** lists every account found in Steam's files, with the one signed in to Steam ticked, plus manual entry.
13. **Login window** shows a read-only address line with a lock so the user can check the store's domain; Cancel is silent, a network error stays inside the window, a failed sign-in closes it with an error card.
14. **Cloud conflict** is decided per game with two choices (keep this computer's, use the cloud's) and a third, Decide later / Don't launch; a launch never proceeds over a conflict without a choice.
15. **Per-game cloud saves switch** in Game Settings, plus a per-store switch in Settings › Stores.
16. **CHANGED 2026-11-13 (user decision):** was "Select mode is hidden in store views (store games can't be backed up)". Now GOG games can be backed up, so Select and Backup all N… are in GOG › Installed; Epic, Amazon and Steam views still have no Select.

### New with the 2026-11-13 decisions

17. **A RomM installer archive needs no new kind badge** in Downloads: it is a game install with a second phase, "Running the GOG installer…" / "Unpacking the GOG installer…", after the download.
18. **A failed installer removes the download** and offers Retry; a DLC whose base isn't installed offers **Install <base>** on its error card.
19. **GOG backups are automatic per game:** installer files when GRID still finds the installer it installed from, else the installed copy; there is no per-game choice in the dialog. Saves go with both.
20. **GRID keeps the installer's path** for games installed from an offline installer (it doesn't copy the installer into the library), so a moved or deleted installer means an installed-copy backup.
21. **Restoring a GOG backup needs no GOG login**; the game joins GOG › Installed and gets updates and cloud saves once signed in.
22. **GOG games on a drive** follow its RomM games in the drive's grid with a GOG tag, and count in the rail and header. In this prototype they install one at a time; in the app, select mode's Install N games includes them.
23. **GOG backup refusals:** a game being installed or updated, and a game that is running. A Windows game's Wine prefix is not copied, only the save folders GOG reports.
24. **CHANGED 2026-11-13 (user decision), TV only:** the earlier TV notice that a setup window opens over TV mode is gone; TV mode is silent-only (TVStores #3, #7). The desktop keeps silent-first with the wizard fallback.

### Collections: Steam and GOG (2026-11-30; beyond the user's decisions)

25. **The prototype lives in the ItchStore card** (and TVItchStore), not here: Collections need the folding rail and itch.io's look, which only the newest cards have. This README and TVStores' hold the spec.
26. **The Collections row shows only while the store can list your games** (connected, Available not blocked), like itch.io's (connected only) and RomM's: members are owned games, so with no owned list there is nothing to show. Available loading shows a spinner on Collections too.
27. **Rail count = collections, not counting Hidden games**; the overview's count names hidden games separately ("7 collections · 2 hidden games").
28. **Hidden games shows only while something is hidden.** Most people never hide a game; an always-there empty row would be noise. The "N hidden" chip and the Details line explain where a missing game went.
29. **A hidden game is left out of other collections too**, and counts in their "N not shown". Steam's own Library does the same.
30. **The "N hidden" chip** sits in the store's Installed and Available headers only (not All games, Recent or Updates, which mix every store), and counts that list's hidden games.
31. **GOG tag names are shown exactly as GOG.com stores them**, ALL CAPS included: GRID can't know the intended case, and changing it would break names like "JRPG". Sorting ignores case.
32. **GOG's FAVORITE tag is not pinned first and has no star.** It is an ordinary, renamable tag on GOG.com; matching it by name would make a renamed tag jump around. Tags stay plain A-Z. Steam's Favorites is a fixed Steam collection, so it goes first with the star.
33. **"Favorites" is Steam's own name** for its starred collection and is shown as Steam writes it (RomM's is "Favourites", RomM's own name).
34. **Dynamic collections say "Dynamic"** (Steam's word), with the funnel; their filter rules are not spelled out (GRID reads Steam's filter format only to fill the collection). The header line says Steam fills it and where to change it.
35. **No per-collection loading or failure**: one read (Steam's file, or GOG's library call) covers every collection, so only the overview has those states.
36. **Steam counts have no "updated" time** (the file is local and GRID re-reads it); GOG's say when they were loaded, like itch.io's.
37. **Members GRID doesn't list** (non-Steam shortcuts that Steam ROM Manager adds, apps that aren't games you own, hidden games) are counted as "N not shown", like itch.io's, and a collection holding only those says so instead of "is empty".
38. **No Select or Backup all in a store collection** (itch.io's have none); GOG backups stay in GOG › Installed.
39. **Open Steam / Open GOG.com** sit on the No collections panel and on Hidden games, so the place to make or unhide is one click away. GRID never unhides or edits collections itself.
