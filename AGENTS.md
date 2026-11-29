# Agents follow these rules

## Where to look

- `SPEC.md` — product behavior and UX intent. Read it when implementing a feature,
  changing UI/UX behavior, or resolving an ambiguous product question. Do not read it for
  bug fixes, test-only changes, or edits inside already-implemented logic.
- `ARCHITECTURE.md` — module ownership. Read it when you need to decide which module owns
  a behavior or which file a non-trivial change belongs in. The dependency direction is
  one-way: `app/src` → Tauri commands (`app/src-tauri/src`) → `crates/grid-core`.
  grid-core must never depend on Tauri.
- `openapi.json` — read it before writing or changing any code that constructs, sends, or
  parses a RomM server request (`crates/grid-core/src/romm/`).
- `BUILD.md` — prerequisites, the development loop, the gate commands, the end-to-end
  runner, and the release process.

## Tests

- Rust: `#[cfg(test)]` modules beside the code, plus integration tests in
  `crates/grid-core/tests/`. Test the pure function, not the wrapper.
- TypeScript: vitest, in a `.test.ts` beside the module. Put logic in a pure `.ts` module
  so it can be tested without mounting a component.
- Flows: the WebdriverIO suite in `e2e/` (`scripts/e2e.sh`). Use it for behavior that only
  exists end to end — a real binary, a real keyring, a mock RomM server.

## Hard rules

- **Secrets.** Tokens and passwords live only in the OS keyring and in redacting in-memory
  types (`SecretString` / `Credential`). They must never appear in a config file, a log
  line at any level, an error message, an IPC payload, a test fixture, or console output.
  `scripts/check_secret_hygiene.sh` is part of the gate.
  One narrow exception, for the external game stores: the tokens that legendary (Epic),
  heroic-gogdl (GOG), nile (Amazon) and butler (itch.io) own live only in those tools'
  own files under `<data_dir>/stores/{legendary,gogdl,nile,butler}/`. GRID creates that
  folder 0700 and its files 0600, and deletes them on Disconnect. Those tools' stdout and
  stderr are never logged at any level and never forwarded (no IPC payload, no error
  message, no console output); an Epic exchange code in a launch argv is redacted
  (`NativeLaunch::redact`). For itch.io, butler keeps the credential (the OAuth login or
  a pasted API key) only in its own `butler.db` in that folder, and Disconnect deletes
  the whole butler folder. GRID never stores the OAuth token itself: the OAuth code, the
  PKCE verifier and a pasted API key are `SecretString`s that go straight to butler.
  butlerd's JSON-RPC traffic is never logged or forwarded either, and its RPC secret is a
  `SecretString`.
  Everything else is unchanged: GRID's own secrets, the Steam Web API key included, stay
  in the keyring, and fixtures use the fake markers `FAKE-STORE-TOKEN-not-real` and
  `FAKE-STEAM-KEY-not-real` only. The itch fixtures' `FAKE-ITCH-CODE-not-real` is a fake
  OAuth code for the mock sign-in, not a token.
- **Never destroy work.** Do not run `git checkout`, `git restore`, `git reset`, or
  `git stash` on tracked files. Ever.
- **Commit verified work.** After a change passes the gate, commit it with
  `git commit --only <paths>` so a shared working tree is never swept up in someone
  else's commit.
