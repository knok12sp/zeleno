# Zeleno

A native Linux launcher for DayZ. Zeleno browses the public DZSA server list, shows
which Steam Workshop mods each server needs, prepares the symlinks Proton relies on,
and starts DayZ through Steam straight into the server you picked.

It is an unofficial, community-built alternative to DZSA Launcher, which only ships
for Windows. Built with Tauri 2 (Rust backend, React + TypeScript UI).

## Install

Prebuilt packages are attached to the [latest release](https://github.com/knok12sp/zeleno/releases/latest).
Nothing is installed system-wide unless you use the `.deb`.

### AppImage — any x86-64 Linux distro (recommended)

```bash
# download Zeleno_0.1.0_amd64.AppImage from Releases, then:
chmod +x Zeleno_0.1.0_amd64.AppImage
./Zeleno_0.1.0_amd64.AppImage
```

Optional: move it to `~/.local/bin` (or `~/Applications`) and make a desktop
shortcut for it. The AppImage needs FUSE (on Debian/Ubuntu: `libfuse2` or
`libfuse2t64`). Without FUSE, run it with
`./Zeleno_0.1.0_amd64.AppImage --appimage-extract-and-run`, or use the `.deb`.

### Debian / Ubuntu — `.deb`

```bash
sudo apt install ./Zeleno_0.1.0_amd64.deb
zeleno
```

The package depends on `libwebkit2gtk-4.1-0` and `libgtk-3-0` and installs
`/usr/bin/zeleno`, the desktop entry, the icon and `/usr/lib/zeleno/libsteam_api.so`.
On Arch-based distros (CachyOS, Arch, EndeavourOS, …) use the AppImage.

### What you need

- x86-64 Linux with GTK 3 and WebKitGTK 4.1 (`webkit2gtk-4.1`), plus `xdg-utils` for
  the **Open folder** and per-mod **Open in Steam** buttons.
- **Steam running and logged in** to the account that owns DayZ, with **DayZ
  installed** (Steam app 221100). **Get missing mods** subscribes and downloads
  through that running Steam client.
- No installer, no background service, no telemetry. Settings live in
  `~/.config/zeleno/settings.json`, cache in `~/.cache/zeleno/servers.json`.

Release assets are built from the tagged source. Checksums ship as `SHA256SUMS`;
verify with `sha256sum -c SHA256SUMS` in the download folder.

## Features

- **Server browser** over the live DZSA list (~10,000 servers): search by name, IP,
  map or mod; filter by vanilla/modded, 1PP/3PP, password, free slots and favorites;
  filter by map; sort by players, mod count or name; 50 servers per page. Press `/`
  to jump to search.
- **Private servers**: add any server that is not listed on DayZSA Launcher by
  address (`host:port`, IPv6 in brackets), with an optional name, query port and
  Workshop mods. They are stored in your settings, pinned at the top of the list,
  show live status when the server answers A2S, and can be edited or removed.
- **Live server status** for the servers on screen (Source A2S query): real player
  count, map and ping, with a manual refresh.
- **Honest mod state**: compares a server's required mods with the Workshop content
  installed on your machine. Missing mods are listed one by one with an
  **Open in Steam** fallback button, and a **Get N missing mods** button subscribes
  to all of them through the running Steam client (Steamworks UGC, the same way
  DZSA Launcher does it). Steam downloads them; Zeleno shows per-mod
  Downloading/Queued/Installed state and progress, re-scans automatically, and
  unlocks Join when everything is ready. Join stays disabled while anything is
  missing.
- **One-click join**: creates the compact `@<base64-id>` symlinks DayZ needs inside
  the DayZ folder and calls `steam -applaunch 221100 -connect=... -mod=...`.
- **Native, Flatpak and Snap Steam** discovery, custom Steam library paths, and a
  diagnostics panel showing what was found and where.
- **Stays fresh without waiting**: the server list is cached for 15 minutes, shown
  instantly, and silently checked against DZSA once per launch so newly listed
  servers appear without pressing Refresh. If the API is unreachable, the last
  cached list stays with a clear warning.
- **Favorites**, profile name, launch flags (`-nosplash`, `-noPause`) and extra
  arguments, all stored locally.
- **Quiet light interface**: a narrow top bar, a segmented tab control, white cards
  on a soft grey background, and one accent colour for focus and selection. Fully
  keyboard accessible and usable down to phone width.

## Requirements

- Linux with Steam running and logged in, and **DayZ installed** (Steam app
  `221100`). Tested with native Steam; Flatpak and Snap installs are detected too.
- Modded servers: **Get N missing mods** subscribes through your running Steam
  client, so Steam needs to be open and logged into the account that owns DayZ. If
  that is unavailable, the per-mod **Open in Steam** buttons still work; subscribing
  by hand is always possible in Steam.
- To run from source: Node.js 22+ (tested on 26), Rust stable (tested on 1.100), and
  the Tauri 2 Linux prerequisites:
  - Arch: `webkit2gtk-4.1`, `gtk3`, `librsvg`, `base-devel`
  - Debian/Ubuntu: `libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev`

## Build and run

```bash
npm install
npm run tauri dev            # development window with hot reload
npm run tauri build          # release build + AppImage and .deb bundles
npm run tauri build -- --no-bundle   # bare release binary only
```

- Bare binary: `src-tauri/target/release/zeleno` (needs `libsteam_api.so` beside it)
- Bundles: `src-tauri/target/release/bundle/`
  - `appimage/Zeleno_0.1.0_amd64.AppImage` — run it directly
    (`chmod +x Zeleno_0.1.0_amd64.AppImage && ./Zeleno_0.1.0_amd64.AppImage`)
  - `deb/Zeleno_0.1.0_amd64.deb` — `sudo apt install ./Zeleno_0.1.0_amd64.deb` on
    Debian/Ubuntu
  - Both bundles carry `libsteam_api.so` in `/usr/lib/zeleno` (the AppImage also
    has it in `/usr/lib`), so mod subscription works without extra install steps.

When building release bundles for distribution, remap build-machine paths so the
binaries do not contain your home directory:

```bash
RUSTFLAGS="--remap-path-prefix=$HOME=/home/builder" npm run tauri build
```

If Steam is installed somewhere non-standard, set the Steam folder override in
Settings. The path must be an existing directory that contains `steamapps`.

## How to use it

1. Start Zeleno. The status pill in the top-right corner shows whether Steam,
   DayZ and the launcher were found. If something is missing, open **Settings**
   and check the diagnostics.
2. Pick a server in **Servers**. The detail card on the right shows its live status,
   tags, facts and mods.
3. For a modded server, click **Get N missing mods**. Zeleno asks your running Steam
   client to subscribe to each missing mod and to start the downloads. The rows show
   **Downloading** / **Queued**, a progress bar tracks how many are ready, and
   Zeleno re-scans on its own once Steam finishes. If Steam cannot be reached, use
   **Open in Steam** on each missing mod and subscribe there, then press **Re-scan**.
4. When every mod is installed, press **Join server**. Zeleno writes the symlinks,
   starts DayZ through Steam, and shows the exact launch arguments it used.
5. Use the star on any row or in the detail card to keep favorites, and the
   **Favorites** tab to see only those servers.
6. For a server that is not in the public list, press **Add private server**:
   - **Server address**: `203.0.113.10:2302`, or `[2001:db8::1]:2302` for IPv6.
   - **Name**: optional; the live server name is shown while the name is left blank.
   - **Query port**: optional. Leave it empty to try game port + 1, the usual DayZ
     query port. Set it when live status shows "No reply" but the server is up.
   - **Mods**: Workshop IDs or full Steam Workshop links, separated by commas.

   Private servers appear pinned at the top of every list, with a **Private** tag.
   Select one to edit or remove it. They are joined exactly like public servers.

Profile name, launch flags and extra arguments live in **Settings**. **Mods** lists
everything installed under DayZ's Workshop folder.

## How it works

- **Server list**: `GET https://dayzsalauncher.com/api/v2/launcher/servers/dayz` (the
  same public endpoint DZSA Launcher uses). Responses are capped at 64 MB and
  normalized before reaching the UI. Cached for 15 minutes in
  `~/.cache/zeleno/servers.json`. If the cache is still fresh at launch, the app
  shows it immediately and revalidates once in the background, so servers added
  since the last fetch appear without a manual Refresh.
- **Private servers**: stored in `~/.config/zeleno/settings.json` as
  `customServers` entries (`name`, `ip`, `gamePort`, optional `queryPort`, `mods`).
  They never leave your machine except for the usual A2S UDP query and the join
  command. Rust validation enforces the same host rules as public servers, non-zero
  ports, at most 200 private servers, one entry per address, at most 256 mods per
  server, and length-capped names. Duplicate addresses are collapsed on save.
- **Mod subscription**: the same mechanism DZSA Launcher uses, in Rust. Zeleno links
  Valve's redistributable `libsteam_api.so` (from the `steamworks` crate) and keeps
  one Steamworks client alive on a background thread for app ID `221100`.
  `subscribe_mods` calls `ISteamUGC::SubscribeItem` for each validated Workshop ID and
  `DownloadItem` to start the download; `mod_statuses` reads `GetItemState` and
  `GetItemDownloadInfo` so the UI can show progress. Steam does the actual
  authentication and downloading; Zeleno never sees Steam credentials. If Steam is
  not running or refuses, the command fails with a clear message and the per-mod
  `open_mod_page` / `open_mod_pages` fallback opens the Workshop pages via
  `steam://url/CommunityFilePage/<id>`.
- **Live status**: a Source Engine `A2S_INFO` UDP query with challenge handling, 1.5 s
  timeout, only for the selected server and the servers visible on the current page.
  For private servers without an explicit query port, port `gamePort + 1` is used.
- **Mod links**: DayZ on Linux/Proton needs each Workshop mod linked into the DayZ
  folder as `@` + URL-safe base64 of the Workshop ID's four little-endian bytes (for
  example `1559212036` becomes `@BLDvXA`). Zeleno points these at
  `<workshop>/content/221100/<id>`. Existing links are re-pointed; existing real
  files or folders with the same name are never overwritten. Links are left in place
  after launch, like other Linux DayZ launchers do.
- **Launch**: native `steam` (or `flatpak run com.valvesoftware.Steam`) with
  `-applaunch 221100 -connect=<ip>:<port> -nolauncher -world=empty`, plus optional
  `-name=<profile>`, `-mod=@a;@b`, `-nosplash`, `-noPause` and your extra arguments.
- **Steam discovery**: XDG data dir, `~/.steam/steam`, `~/.steam/root`, the Flatpak
  Steam data directories, the Snap path, and any override from Settings. Libraries
  come from `steamapps/libraryfolders.vdf`; DayZ's folder comes from
  `appmanifest_221100.acf` when present.

## Data and privacy

| What | Where |
| --- | --- |
| Settings, favorites and private servers | `~/.config/zeleno/settings.json` (or `$XDG_CONFIG_HOME/zeleno`) |
| Cached server list | `~/.cache/zeleno/servers.json` (or `$XDG_CACHE_HOME/zeleno`) |

Zeleno sends no telemetry and talks only to `dayzsalauncher.com` (server list) and the
DayZ servers you see in the list (UDP pings). Nothing else leaves your machine.

## Security notes

- The webview has no Tauri fs/shell/http plugins; the capability file grants only
  `core:default`. Everything privileged goes through a small set of Rust commands.
- No shell is ever involved. Steam, `flatpak` and `xdg-open` are spawned with literal
  argument arrays.
- Every command validates its input in Rust, even though the UI is bundled with the
  app: hosts, ports, Workshop IDs, profile names, launch arguments, symlink targets,
  saved settings and private servers. The add/edit dialog mirrors the same rules
  inline before calling the backend.
- Mod subscription goes through the Steam client's own API with app ID `221100`;
  Workshop IDs are validated (non-zero, deduplicated, at most 256) before reaching
  it. Zeleno never reads or stores Steam credentials and offers no unsubscribe
  action. `libsteam_api.so` (Valve's Steamworks redistributable, from the
  `steamworks` crate) is loaded from the app folder.
- `open_mod_page` only accepts a numeric Workshop ID and builds a fixed
  `steam://url/CommunityFilePage/<id>` URL itself. `open_folder` only accepts one of
  four enum values; no paths or URLs come from the frontend.
- Symlink names are derived from numbers, targets must resolve inside the Workshop
  folder, and non-symlink entries are never replaced.
- Strict CSP (`script-src 'self'`), bundled fonts, no remote content, server-supplied
  text rendered only as React text.
- Settings are written atomically; no secrets are stored.

## Limitations

- **Mod subscription needs Steam running.** If Steam is closed, not logged in, or
  offline, **Get missing mods** shows an error and you can still open each Workshop
  page in Steam. Subscription state is Steam's; Zeleno never unsubscribes anything.
  `libsteam_api.so` is Valve's Steamworks redistributable, bundled unmodified from
  the `steamworks-sys` crate.
- **Private servers are local only.** Zeleno cannot make a hidden server appear on
  DayZSA Launcher or change who else can see it; it only remembers the address for
  you. Passwords are still asked by DayZ after joining.
- Private servers guess the query port as game port + 1 until you set one; if the
  server uses another port, live status shows "No reply" until you edit the server.
- Private server mods are entered as Workshop IDs or Workshop links; Zeleno does not
  look names up for them and does not verify them until you try to join.
- Mods must be subscribed and downloaded before joining a modded server. Zeleno will
  not launch while any required mod is missing.
- Only Linux is supported (Tauri on WebKitGTK). There are no Windows or macOS builds.
- The DayZ folder must be writable by your user for the `@…` symlinks.
- The DZSA list is a third-party API and is occasionally unavailable; Zeleno then
  shows the last cached list, marked as stale.
- Verified (whitelisted) servers are flagged, but Zeleno does not bypass or change
  any server-side checks.

## Testing and verification

```bash
npm test                                                   # frontend unit tests (Vitest)
npm run build                                              # tsc --noEmit && vite build
cargo test --manifest-path src-tauri/Cargo.toml            # Rust unit tests
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml -- --ignored  # live tests, see below
```

The `--ignored` tests talk to the real DZSA API, ping a real server, create and then
remove two temporary mod symlinks in your DayZ folder, and (with `ZELENO_TEST_MOD_IDS`)
ask the running Steam client to subscribe to the listed Workshop IDs. Plain
`cargo test -- --ignored` does not subscribe to anything because the subscription
test needs `ZELENO_TEST_MOD_IDS` set.

What has been verified (22 Dec 2026):

- 46 Rust unit tests (plus 5 `--ignored` live tests; 3 run without extra setup and
  2 exercise real Steamworks status/subscription) and clippy with warnings denied.
- 47 frontend unit tests, strict TypeScript and the Vite production build.
- **Full real-app run** (WebDriver + `tauri-driver` driving the release binary, real
  backend): real DZSA list, real A2S pings, a password-protected community server
  found and opened, its mods recognised as installed, the native add-server dialog
  validated a typed server name, Mods and Settings showed real data. 21 of 22
  assertions passed; the one miss was a test typo (it expected the DZSA display name
  where private-server mods are labelled `Workshop #<id>`), not an app fault.
- **Real one-click mod subscription from the UI**: with a temporary private server
  needing one unsubscribed mod, **Get 1 missing mod** subscribed through Steamworks,
  showed progress, Steam downloaded the mod, the automatic re-scan flipped it to
  Installed and enabled Join; the test server was removed and the test mod
  unsubscribed again.
- **Real bulk subscription**: `live_subscribe_env_mod_ids` subscribed 12 missing
  Workshop mods (about 6 GB) for a heavily modded server through the app's own
  backend code; Steam downloaded them and the app reported all 19 required mods
  installed.
- **Real launch**: pressing **Join server** created the 19 `@…` symlinks in the DayZ
  folder and started
  `steam -applaunch 221100 -connect=<server-ip>:<port> -nolauncher -world=empty -mod=@… -nosplash`.
  DayZ started through Proton, loaded the mods and reached the server's password
  dialog. Entering the password and spawning in is the player's step.
- **Bundles**: `npm run tauri build` produced
  `Zeleno_0.1.0_amd64.AppImage` (110.5 MiB) and `Zeleno_0.1.0_amd64.deb`
  (2.8 MiB), both containing `libsteam_api.so`. The AppImage was launched on a real
  desktop: window opened, live servers listed, real pings, favourites loaded from
  settings.
- The mocked-bridge browser QA suite (172 checks) covers search, filters, sorting,
  paging, favourites, joins, private servers, Get-mods happy path + Steam failure +
  progress + auto-rescan, settings, mods, stale/error/loading/empty states, startup
  cache revalidation, keyboard use, native dialog handling, reduced motion and
  1440/1100/375 px layouts, with no console errors or network failures.

What has **not** been verified:

- Typing a server password and spawning into a password-protected server (DayZ
  reached the password prompt and was closed).
- Launching through Flatpak Steam.
- Any non-Linux platform, or installing the `.deb` (the archive contents and
  `libsteam_api.so` path were checked, but it was not installed system-wide).

## Legal

Zeleno is an unofficial fan project. It is not affiliated with, endorsed by, or
connected to Bohemia Interactive, DayZ, or DayZSA Launcher. DayZ is a trademark of
Bohemia Interactive a.s. Server data comes from the publicly reachable DZSA API; this
project does not redistribute DZSA Launcher's client or assets.
