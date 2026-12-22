# Zeleno Implementation Plan

**Goal:** Ship a Linux DayZ launcher (Tauri 2 + Rust + React) for the public DZSA
server list and user-added private servers.

**Status:** done, including the DZSA-style one-click mod subscription through
Steamworks, the light redesign, private servers, bundled AppImage/deb and a real
end-to-end run that launched DayZ into a real server's password prompt. Commits are
not created by the project; the folder is a plain source tree.

## Phase 1 — Core launcher

- [x] **Task 1: Scaffold** — Vite + React + TypeScript, Tauri 2 config, CSP, icons.
- [x] **Task 2: Models, validation, launch args** (`model.rs`, `validate.rs`).
- [x] **Task 3: DZSA client + cache** (`dzsa.rs`) with normalization and stale
  fallback.
- [x] **Task 4: Steam discovery + mod symlinks** (`steam.rs`).
- [x] **Task 5: A2S live query** (`a2s.rs`) with challenge handling.
- [x] **Task 6: Tauri commands** (`commands.rs`, `lib.rs`).
- [x] **Task 7: Frontend data layer** (`types.ts`, `lib/*`, Vitest).
- [x] **Task 8: Interface** (React components + CSS).
- [x] **Task 9: Browser QA + native smoke test**.
- [x] **Task 10: README + verification**.

## Phase 2 — Private servers and redesign

- [x] **Task 11: Private-server model + validation** — `CustomServer` in `model.rs`,
  `Settings.customServers` (serde default), `validate_custom_servers` wired into
  `validate_settings`, Rust tests for normalization, deduplication, bounds and old
  settings compatibility.
- [x] **Task 12: Frontend helpers** — `lib/custom.ts` (address parsing incl. IPv6,
  mod ID/link parsing, build/normalize, default query port, stable id), filter
  pinning and map-option exclusion, Vitest coverage.
- [x] **Task 13: Light redesign** — new token set, Inter, top bar with pill tabs and
  status, white cards, search/filter toolbar, list rows as buttons with star, sticky
  detail card with internal scroll, native `<dialog>` add/edit form, restyled Mods,
  Settings, Toasts, states and responsive rules; new favicon and app icons.
- [x] **Task 14: App wiring** — single sequential settings persistence queue for
  favorites and private servers, favorite id migration on address change, favorite
  count limited to existing servers, `useLiveServers` cache keyed by address +
  query port so edits re-probe.
- [x] **Task 15: QA** — rewritten Playwright suite: 166 checks, 0 console issues,
  0 network issues; screenshots at 1440, 1100 and 375 px.
- [x] **Task 16: Docs** — README and design notes updated for private servers, the
  light interface, verification numbers and limitations.

## Review focus

- Server-supplied strings (names, mod names, map names) must never be interpreted as
  HTML or shell text; rendered as React text only, truncated in Rust.
- Private-server input from the dialog passes the same Rust host/port/mod validation
  as public data before anything is stored or used in launch arguments.
- Stale live data must not survive editing a private server's address or query port.
- A failed settings save must not leave the UI claiming state that is not on disk.
- Long mod lists must stay reachable in the sticky detail card on short viewports.
