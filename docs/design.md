# Zeleno — Linux DayZ Launcher Design

## Intent

Give Linux DayZ players the core of DZSA Launcher without Wine, a browser wrapper
or a dark gamer dashboard: a small native app that finds servers, tells the truth
about which mods are installed, and launches DayZ straight into a server through
Steam. It must also let players keep servers that are not on the public DZSA list.

## Goals

- Browse, search, filter and sort the public DZSA server list (~10,000 entries).
- Show live player count, map and ping for visible servers (A2S UDP).
- Add private servers by address (`host:port`, IPv6 in brackets), with optional
  name, query port and Workshop mods; edit and remove them; pin them on top.
- Show exactly which required mods are installed and which are missing; open
  missing mods in Steam; join only when every mod is present.
- Prepare the `@<base64url(u32 LE)>` symlinks DayZ expects and start the game with
  literal arguments through native or Flatpak Steam.
- Keep the interface calm, light and simple: one narrow top bar, a segmented tab
  control, white cards on a soft grey background, Inter, no decorative chrome.

## Non-goals

- Subscribing to or downloading Workshop mods (Steam has no supported CLI for it).
- Making private servers visible to anyone else or bypassing server checks.
- Windows, macOS, anti-cheat, server hosting, plugins, theming.
- Reimplementing DZSA Launcher's social features or its query API.

## Constraints

- Tauri 2, Rust backend, React + TypeScript frontend, plain CSS.
- Webview gets only `core:default`; no fs/shell/http plugins.
- Frontend never passes shell strings or URLs to the backend.
- No telemetry; only DZSA list fetch, A2S UDP queries, Steam and `xdg-open` calls.
- Linux only (WebKitGTK). Bundled fonts, strict CSP, no remote assets.

## Security model

- All privileged operations live in Rust commands exposed through the invoke
  handler: `get_settings`, `save_settings`, `detect_environment`, `fetch_servers`,
  `query_server`, `join_server`, `open_mod_page`, `open_folder`.
- Inputs are validated in Rust even though the UI is bundled: host characters and
  shape, non-zero ports, Workshop IDs (non-zero, at most 256 per server), profile
  names, extra launch arguments, command length (7,000 chars), symlink targets and
  names, absolute existing Steam root, favorites, and private servers (at most 200,
  unique address, bounded names, deduplicated mods).
- Processes are spawned with argument arrays, never a shell. `open_mod_page` builds
  `steam://url/CommunityFilePage/<id>` from a number; `open_folder` takes one of four
  enum values.
- Symlinks must resolve inside the canonical Workshop folder; existing real files
  or folders are never overwritten. Settings and cache files are written atomically.
- Server-supplied text (names, maps, mod names) is rendered only as React text.
- Private servers are stored locally in `settings.json` and sent only in the usual
  A2S query and join command.

## Architecture

```
src-tauri/src/
  model.rs      serde models: Server, ServerList, Settings, CustomServer, ...
  paths.rs      XDG config/cache paths
  validate.rs   host/port/mod/profile/args/settings/private-server validation
  steam.rs      VDF parsing, Steam discovery, mod symlinks, launch specs
  dzsa.rs       DZSA list fetch, normalization, 15-minute cache + stale fallback
  a2s.rs        Source A2S_INFO query with challenge handling
  workshop.rs   Steamworks client thread: subscribe to mods, poll download state
  commands.rs   Tauri commands, settings persistence, join_with_env
  lib.rs        command registration

src/
  App.tsx                  shell, boot, settings persistence queue, view switching
  components/TopBar.tsx    brand, segmented tabs, setup status pill
  components/ServersView.tsx  search, filters, list, pager, add-dialog orchestration
  components/ServerDetail.tsx detail card: live strip, join, facts, mods, edit/remove
  components/AddServerDialog.tsx  native <dialog> for adding/editing private servers
  components/ModsView.tsx  installed Workshop mods
  components/SettingsView.tsx  settings form, environment, diagnostics, about
  components/Toasts.tsx    transient notifications
  lib/custom.ts            address/mod parsing, private server model helpers + tests
  lib/filter.ts            pure filtering/sorting/pinning + tests
  lib/join.ts, pool.ts, format.ts, api.ts
  hooks/useLiveServers.ts  visible-page A2S pool (8 in flight, 60 s cache)
```

Data flow: `App` loads settings, environment and the server list at boot; maps
private servers to pinned `Server` entries; `ServersView` merges them ahead of
public servers, filters and paginates; `useLiveServers` probes the visible page and
the selected server; `ServerDetail` asks `join_server` to prepare links and launch.
Settings writes (favorites, private servers) go through one sequential queue that
always saves the newest snapshot.

## Visual direction

Reference: a quiet, light, single-column page with a segmented pill control and
white rounded cards on `#ededed`.

- Colour: grey canvas `#ededed`, cards `#fafafa`, raised `#ffffff`, ink `#242528`,
  body `#3f4044`, muted `#5d5e66` (AA on canvas and cards), blue `#2f5fe0` for
  focus and the soft selection tint; semantic green/amber/red only on small dots,
  status words and ping numbers.
- Type: Inter (400/500/600) bundled; UI mono for addresses, IDs, paths and command
  arguments. Titles use tight tracking; body text uses `text-wrap: pretty`.
- Layout: top bar with brand, pill tabs and status pill; 26 px page title with a
  muted summary line; one wide column split into a white list card and a 372 px
  sticky detail card; Settings and Mods use a narrower 860 px column. Below 1000 px
  the detail card moves above the list and shows a back link. At 375 px everything
  stacks, optional columns collapse, and rows keep name, meta, players and ping.
- Interactions: dark primary buttons, white outlined ghost buttons, pill chips that
  turn ink when pressed, whole-row soft blue tint for selection, native `<dialog>`
  for adding servers with one-column fields on phones.
- Accessibility: real buttons, labels and landmarks, skip link, `:focus-visible`
  outlines, `aria-pressed` chips/stars, `aria-disabled` + focusable blocked Join
  with a click/Enter guard, `role="status"` / `role="alert"` notices and toasts,
  reduced-motion aware animation, ≥4.5:1 text contrast.

## Private servers

- `CustomServer { name, ip, gamePort, queryPort: Option<u16>, mods: Vec<ModRef> }`
  lives in `Settings.customServers` (serde default, so older settings files load).
- Backend normalization: host rules match public servers, non-zero ports, control
  characters stripped, whitespace collapsed, names capped at 80 chars (fallback
  "Private server"), mod names capped at 120 (fallback "Workshop #id"), one entry per
  address (case-insensitive IP), at most 200 entries.
- Frontend builds the entry from `host:port` or `[ipv6]:port`, optional name, optional
  query port, and mods typed as IDs or Steam Workshop links (the `id=` parameter is
  accepted). Validation errors point at the specific field, which receives
  `aria-invalid` and focus.
- List id: `custom:<lowercased ip>:<gamePort>`, so favorites survive edits unless the
  address itself changes (favorites are migrated in that case).
- Live query port: `queryPort ?? (gamePort < 65535 ? gamePort + 1 : gamePort)`;
  the detail card states which port is used. The live cache key includes the address
  and query port so editing the port re-queries immediately.
- The detail card shows the user's name, or the live server name while the name is
  left as the default "Private server". Join uses the same validated `join_server`
  path as public servers; mods must be installed or Join stays blocked.

## Failure modes and behavior

- DZSA API unreachable with cache: list shown with a warning banner (stale cache).
- No cache and API unreachable: alert state with Try again; detail placeholder only.
- Refresh failure with a list already loaded: inline alert notice with Retry.
- Missing DayZ or Steam: blocked Join with an explicit reason; status pill and
  diagnostics explain what was found.
- Missing mods: each missing row has Open in Steam; summary shows counts; Re-scan
  re-detects after subscribing.
- Private server live query silent: "No reply from the server", row shows — for
  players and ping, with the query-port note still visible for correction.
- Add dialog errors: inline alert, field flagged, focus moved, dialog stays open;
  backend errors (duplicate, steam root) shown the same way.
- Save failure for favorites/private servers: error toast and settings re-synced
  from disk.

## Verification

- Rust unit tests (46 regular + 5 ignored live tests for the DZSA API, A2S, real
  symlink preparation and real Steamworks status/subscription) and
  `clippy --all-targets -- -D warnings`.
- Vitest (47 tests) for parsing/private-server helpers, filtering/sorting/pinning,
  join eligibility, formatting and concurrency pool.
- Playwright/Chromium against the production build with a mocked Tauri bridge:
  functional flows, private-server add/edit/remove/join, dialog accessibility,
  keyboard, reduced motion, loading/error/empty states, 1440/1100/375 px layouts.
- Release build and smoke run of the real binary on the desktop session.
- Not verified: an actual DayZ launch through Steam, Flatpak launch, platform
  bundles, non-Linux platforms.
