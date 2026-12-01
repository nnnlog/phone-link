# `engine/` — the protocol core

A Cargo workspace: the `phonelink-engine` package in this directory and the crates beneath it under
`crates/` (*Crate map*, below). `phonelink-engine` builds the library both apps use — `gui/mac/` links it
through `uniffi` as one static library, with every crate beneath it, and `gui/linux/` depends on it and
its crates as Rust crates — and the headless `phonelink` CLI. It holds the
protocol layers and the features — notifications, media controls, clipboard, device status (with ring my
phone), remote control, messaging, call history, contacts, photos, wallpaper, new-photo notifications (remote
snipping), instant hotspot, file transfer, phone files — and the `uniffi` surface the apps drive
them through (`api`; the Linux app calls the same objects from Rust). Toolchain: stable Rust; no `protoc`.

## Build and test

Every command is a recipe in [`justfile`](../justfile) (`just` in the repository root lists them): `just
engine-build`, `just engine-test`, `just engine-lint` (clippy with `-D warnings` over the tests and over the
app build, the layering check `scripts/layers.py`, `cargo fmt --check`), `just engine-fmt`,
`just engine-audit` (counts of the lints left off), `just engine-bindings`, which generates the Swift
bindings from the debug static library into `target/uniffi/`, and `just engine-bindings-diff`, which
compares them with a saved baseline (`just engine-bindings-baseline`).

`crates/proto/build.rs` compiles every schema under `crates/proto/proto/` with `protox` + `prost-build`
(no `protoc`). Each crate that exports `uniffi` items has its own Swift bindings (`<crate>.swift`,
`<crate>FFI.h`, `<crate>FFI.modulemap`); the generated Swift (`target/uniffi/`) is build output, and it
typechecks with the Command Line Tools' `swiftc -typecheck $(for m in *FFI.modulemap; do echo -Xcc
-fmodule-map-file=$m; done) -I . *.swift`. The macOS app's build generates its own copy
(`gui/mac/scripts/build-engine.sh`, which joins the modulemaps into one and lists the crates the Xcode
project compiles), building the library in `target/app/`. The `phonelink-engine` package lists only
the `lib` crate type, so `cargo build` and `cargo test` link no
static library; the app's build and `just engine-bindings` ask for one with `cargo rustc -p
phonelink-engine --crate-type staticlib`. The bindgen binary builds in `target/bindgen/`: it builds the library again with the
`bindgen-cli` feature, and cargo names a static library without a hash, so a static library built with
other features in the same target directory would replace the one there. `.cargo/config.toml` sets
`MACOSX_DEPLOYMENT_TARGET` to the macOS app's minimum (14.0), so the C dependencies (ring, SQLite) link into
that app without "built for newer macOS" warnings.

Every test is offline: servers are in-process fakes bound to `127.0.0.1`. The integration tests are one
test binary: `tests/main.rs` declares one folder per layer (`codec`, `auth`, `relay`, `dcg`, `platform`,
`nano`, `app`, `features/<feature>`, `engine`, `api`, `e2e`), each with a `mod.rs` listing its files, and
`tests/support/`, the worlds and fakes they share, once, so the crate and its dependencies link once rather
than once per file. They build the library with the `test-support` feature, which makes the inner layers
public to them at the paths `phonelink-engine` re-exports them by (`phonelink_engine::features::audio`
is the `phonelink-audio` crate). Run one file's tests with `cargo test --test engine <layer>::<file>::`
(for example `features::notifications::queue::`). Unit tests live in a `tests.rs` beside the module they
test, and each crate's are one test binary: `cargo test -p phonelink-clipboard` runs the clipboard's.

## The CLI

```bash
cargo run --bin phonelink -- decode envelope <hex | @file>
cargo run --bin phonelink -- status
cargo run --bin phonelink -- session --tap <dir>
```

`decode` (layers `frames`, `hub`, `packet`, `envelope`, `valueset`) and `status` are offline. `sign-in`,
`enroll` and `session` contact Microsoft's production services and wake the phone. State lives in
`--state-dir` (`PHONELINK_STATE_DIR`), default `.local/port/` at the repository root (gitignored), one
`0600` file per key. The features' stores (notifications, messages, contacts, photos, wallpapers — phone content)
live in `--data-dir` (`PHONELINK_DATA_DIR`), default `.local/port-data/` (gitignored). The CLI's stand-ins for the
features' OS edges print system notifications to stderr and have no pasteboard, image codec, PC power or
network source, attachment imaging, desktop picture or Bluetooth, and refuse every remote-control action (lock, sleep, shut down,
restart). `session --tap <dir>` writes every decode-seam event as JSON lines,
unredacted except bearer tokens — give it a directory outside version control.

Either app writes the same tap when it is launched with `PHONELINK_TAP_DIR=<dir>` in its environment
(`tap-<unix seconds>.jsonl`, one file per engine core); unset, it writes none.

Started with `PHONELINK_NANO_PROBE` set, an app (or the CLI) runs `nano::probe` once after the selected phone's
Cross Device session connects: CloudRelay, a candidate gathering with its servers, the device connection
and an InternalMessaging platform channel, each step logged with target `nano_probe`; it contacts
Microsoft's relay and wakes the phone. `PHONELINK_NANO_PROBE=relay` opens the device connection with
one attempt that offers and pairs only relayed candidates (Phone Link on Windows has no such mode) and holds it 50 s.

## Crate map

Each crate is one layer, or one feature, and names only the crates beneath it. Editing a feature rebuilds
that feature's crate and the ones above it, not the layers below.

| Crate (`crates/`) | Holds |
|---|---|
| `phonelink-proto` (`proto`) | the prost code generated from `proto/` |
| `phonelink-core` (`core`) | `types`, `time`, `sync`, `constants`, `net`, `tap`, `logging`, `config`, `codec`, `edge`, `identification`, `seams` |
| `phonelink-transport` (`transport`) | `auth`, `dcg`, `relay`, `platform` |
| `phonelink-app` (`app`), `phonelink-nano` (`nano`) | the App message layer; the Nano path |
| `phonelink-features` (`features`) | what the features share: `FeatureEnv`, `FeatureError`, the traits one feature implements for another, `shared/` |
| `phonelink-<feature>` (`<feature>`, with `-` for `_`) | one feature each; audio, Bluetooth, hotspot and screen mirroring also name the feature they compose (notifications, device status, Bluetooth, notifications) |
| `phonelink-engine` (this directory) | `engine`, `api`, `features::installed` (the installed set and the install order), the CLI, the golden checks and every integration test; it re-exports each crate beneath it at the module path the code and the tests use |

## Local choices the protocol does not dictate

Design choices the protocol leaves open. They change no bytes on the wire, except in a failure such as
a store error; they are recorded so a later reader does not mistake them for protocol rules.

| Choice | Where |
|---|---|
| A `PartnerDisconnected` event that arrives after the partner is already back in the hub's partner set is ignored (no session end, no `SessionEvent`) | `platform::session` |
| A failure to obtain the MSA or services token before a due `SetDeviceInfo` (the periodic client-info refresh) records nothing (no `LastAttemptUpdateTime`), so the next start or options change tries again | `auth::identity` |
| A 2xx `EnrollDevice` whose body is empty or not JSON is a failure (`InvalidResponse`); a `{}` body is handled normally | `auth::identity` |
| A `GetAccountCert` failure fails the trust synchronization after the peer part was committed, so `EngineCore::start` stops with it | `auth::sync`, `engine` |
| Each key and its certificate are one `SecureStore` entry (`auth/<env>/identity-pair`, `auth/<env>/identity-pair-pending`, `auth/<env>/trust-pair`: JSON with the base64 PKCS#8 key and DER certificate), so they can never be stored half written. An entry that does not decode, whose key does not match its certificate, or whose CN is not the `dcgClientId` is treated as missing: the identity is kept and created anew at the next services-token refresh, or the trust certificate is sent again. A failing store read is an error, not "missing" | `auth::store`, `auth::identity` |
| Identity key rotation keeps the incoming pair as pending before `RotateKeys`: success promotes it, an answered failure drops it, a request without a reply keeps it. A `SignIn` answered `InvalidCertificate` while a pending pair exists is retried with that pair, which is promoted on success; a successful `SignIn` with the current key drops a pending pair | `auth::identity` |
| The strong-auth (`SAPI`) token of the `EnrollDevice` retry comes from a silent exchange for the `SAPI` scope; when the service refuses it the web sign-in runs once more, and a sign-in or consent page that signs in another account forgets the session and fails as needing the user | `auth::live::broker`, `auth::identity` |
| The hub's server timeout counts bytes read from the socket, beneath TLS, not completed messages, so a long inbound message keeps the connection alive; reading and writing run independently | `relay::connection` |
| A token failure while reachability reports offline opens as `InternetError`, whatever the token error | `relay::connection` |
| An open whose caller stops waiting is abandoned only while its start is in flight (the connection reports `Disconnected`); a start that finished meanwhile is kept. A close whose caller stops waiting runs to its end | `relay::connection`, `relay::manager` |
| The WebSocket client sets no message or frame size limit, so a fragment of up to the default 512 MiB fragment size is received whole | `relay::connection` |
| A wake cancelled because the hub connection reconnects has used its pending `NewSession` and ignore-device-disabled counts | `platform::session` |
| Attempts that resume or restart on their own carry reason `AutomaticReconnect` and a new root trace context; a retry after a back-off keeps the trace of the most recent request | `platform::session` |
| Every hub open runs in its own task, so a timeout or a stopped attempt never abandons an open midway | `platform::session`, `dcg` |
| Each feature keeps its state in its own SQLite database: `<data dir>/phones/<dcgClientId>.<Environment>/<feature>.sqlite3` per phone and `<data dir>/<feature>.sqlite3` for settings that belong to no phone; directories the engine creates are `0700` (an existing data directory keeps its mode), files `0600`; a database newer than the build's schema fails to open | `features::db` |
| A store failure while a feature handles inbound App content refuses the message like malformed content (`{result: 1}`, its transaction dropped, nothing applied; photos items and notification batches add `message`); one while a connect is built sends that provider's keys without the stored values (no sequence numbers or anchors) rather than invented ones — messaging computes its configuration as for a phone that has reported no capabilities when its stored capabilities cannot be read | the features with an App-content store: notifications, messaging, contacts, photos |
| A `DevicePermissions` flag no writer has reported reads its feature's default (`PhoneRecord::permission_or`); a report that leaves the bit unchanged but makes it known emits `PermissionsChanged` | `app::phone_record`, `app` |
| The features are installed once per `EngineCore`, before the App layer starts (`Drm` has no unregister, so the clipboard and device-status receivers stay registered). An install that fails part-way leaves the core needing a rebuild (`EngineCore::needs_rebuild`); the `uniffi` `Engine` then builds a new core on its next `start` | `engine`, `features::installed` |
| A panic while the App layer processes one inbound message is isolated to it: logged, its transaction discarded, an answerable `/legacy/phonecontent` request refused `{ result: 1 }`; the worker goes on. A store lock poisoned by a panic is recovered (the open transaction was rolled back), and so are the App layer's own locks; a phone-record update is applied to a copy, so a panicking update leaves the record unchanged | `app::inbound`, `app`, `features::db` |
| `EngineCore::stop` cancels in-flight connects (as the disconnect trigger does) before it ends the session, and a later `start` sends the background connect of an app start; synchronous entry points the foreign side calls on its own threads (`notification_response`, `refresh`, `set_foreground`) run inside the engine's runtime | `engine` |
| The app's foreground state comes from `Engine::set_foreground` (macOS: the application became or resigned active; Linux: Qt's application state became or left active). Reported before or while a core starts, it is recorded and the App layer's start sends the app-start connect, then `AppActivated` when the app is in the foreground; reported later, coming to the foreground sends `AppActivated` at once; reporting the same state again sends nothing | `engine`, `app` |
| An account deprovisioned while the features run: in-flight connects are cancelled, the clipboard shuts down, the capability bridge stops, and the core needs a rebuild (`EngineCore::start` refuses); the `uniffi` `Engine`'s next `start` stops that core and builds a new one | `engine` |
| The account gate's "token cannot be refreshed" is set by any MSA token request or sign-in that needs the user or that the user declined, for the DCG and the strong-auth (`SAPI`) scope alike, and by a sign-out; the next one that succeeds clears it | `auth::msa` |
| The CLI answers the phone's `/remotedevicestatus` `UNKNOWN_ERROR` (it cannot read the host's power and network state) rather than inventing values; its other feature edges are the in-memory stand-ins; the PC's region is the region of the POSIX locale (`LC_ALL`, else `LANG`: `ko_KR.UTF-8` → `KR`) | `bin/phonelink` |
| The Phone Link device-status model lives in the phone record (`StatusKeys`, persisted with it; `Some` marks a key the phone delivered); its change counters are not persisted | `app::phone_record`, `features::device_status` |
| Notifications: clear-all removes its rows right after the operation-4 outcome, then sends the silent check; a phone's action-queue sender sends only while its phone is selected; `press_action` and `reply` refuse a key that is not stored (`UnknownNotification`) or an action index its item does not offer (`UnknownAction`), `set_pinned` a key that is not stored, and `request_sensitive_access` while the prompt is not offered (`NotAvailable`); `dismiss` sends operation 2 for any key | `features::notifications` |
| Clipboard: the first change-count read is the baseline; overlapping announcements read, hash and dedupe one at a time; a change of the global switch re-subscribes tag 9 (forgetting the last delivered `message_id`); after `shutdown()` the receiver stays registered and answers nothing; a store failure answers nothing on `/clipboard` (the phone's request times out), drops an inbound announcement, and sends no announcement, no content pull and no feature state (`clipboardFeatureStatusUpToDate` is left) | `features::clipboard` |
| Ring my phone: a failed stop brings the ringing state back only while the control still shows off (a ring started meanwhile, or a phone that went away, is left as it is); a ring of a phone that is no longer selected is not shown and ends with its countdown | `features::device_status` |
| Device status: `/remotedevicestatus`'s battery percent is current × 100 ⁄ max rounded down, capped at 100, and a battery whose maximum is ≤ 0 counts as none; a peer removed from the device list drops its CDEH model | `features::device_status` |
| Messaging: a pending send keeps its text, recipients, SIM and fitted parts so a retry of a failed send works after a restart; the parts of an MMS that a metadata delta or an item's `Delete` row deletes are deleted too; a failed image fit sends the original; a send over the carrier's text or recipient limit is refused, and `can_reply` is false for a conversation over the recipient limit; a pending send still marked sending when the phone's store is first opened in a run is marked failed (`Unknown`), offering the retry; a second download of a part in flight is refused, and `download_part` returns the request's outcome; the mark-read triggers that need the window focused read the focus the UI reports (`window_focused`); views leave part bytes in the store (`part_bytes` reads one); attachment imaging runs on the blocking pool; a message notification's user info carries `thread` (the conversation to open, absent for a send without one) and, with the reply action, `replyThread` and `replyRcs` — a reply without `replyThread` is dropped with an error; an RCS notification reply's pending send has its own origin (code 3), which lists it under its RCS conversation's fallback id | `features::messaging` |
| Contacts: the lookup index is cached per phone and country and dropped after each committed change; a lookup reads only the candidates' names and whether a thumbnail is stored, and names the contact whose photo to show (the first with one); the list is ordered by display name (ASCII case-insensitive, SQLite `NOCASE`), then id; clearing the records keeps PC consent, "set up once" and the last-updated time; a store failure outside inbound content and the connect build is logged and goes no further — a lookup finds no contact, a connect response's expected sequence numbers are not stored (its `permissions.contacts` still applies), and a success or accepted outcome grants the contacts permission without storing "contacts set up once" | `features::contacts` |
| Wallpaper: a connect's gate is remembered from its build to its reply by `correlationVector` (the last 16 connects); without one the reply is gated on the record after DeviceInfo applied it; the Cross Device pulls of one phone may overlap; the edge's bytes must start like a JPEG, else the answer is the unreadable one; an edge read that fails is answered as no picture | `features::wallpaper` |
| Photos: display-order ties are broken by id, descending; requests for a phone that is no longer selected are not sent and its queues are cleared; hidden-after-delete ids, delete states and the last pop-up time live in memory; a delete reply handled while the store cannot be read still ends the delete (nothing leaves the gallery, the item is no longer "deleting", `DeleteFinished` is sent) | `features::photos` |
| The `uniffi` objects act on the phone the start selected (the UI shows one phone); each call resolves the engine's current core, so an object taken before a start, or before a rebuild, reaches the core that runs; a feature error maps to `FeatureApiError` (`NotStarted` also for an App layer that is gone) and an `AppOutcome` to `RequestOutcome` with a failed connection's or send's cause kept as text, except *LTW disabled* (→ `AllFeaturesDisabled`) and a session ended `METERED_SYNC_DISABLED` (→ `MeteredSyncDisabled`) | `api` |
| The features' events reach the UI through the event sink as `EngineEvent`s of their feature; a lagged event stream sends `Resync` for that feature instead of the lost events. Session events are `PhoneSession`, the removal of the selected phone `PhoneUnlinked` (once; App requests then fail at the account gate until a start selects a phone again), the account's removal `AccountRemoved`, a changed phone record or permission set `PhoneChanged` | `engine`, `api` |
| The conversation list previews each conversation's latest inbox or sent message — the one its `latest_ms` comes from, mass-text copies and RCS group events left out, ties to the higher id — as the conversation view shows it (an MMS's text parts as its body, any other part as an attachment) | `features::messaging` |
| Contact suggestions for a recipient: the numbers of contacts whose name contains the query (case-insensitively) or whose number contains its digits, in the contact list's order; offered only while contacts access is granted, from one read of the stored numbers (no thumbnails) | `api::contacts` |
| Remote control: the Cross Device receiver serves the selected phone only, as the other Cross Device features; a store failure reading the toggle or the phone's switch answers `FAILED` (and refuses `remoteControl` content like malformed content); a phone the device-list refresh brings in is checked against the refreshed list at once | `features::remote_control` |
| Remote snipping: the per-phone state is one row of the phone's `remote_snipping` store, with the phone's last capability answer (none, capable, not capable); the rate limit, the set of phones whose new-photo publication was handled, and the thumbnails of shown notifications live in memory; a store or switch failure counts the phone as covered (no photos notification) and drops a publication; the trace state of each request carries its scenario and trigger names | `features::remote_snipping` |
| `Environment` is not exported: no exported call uses it, and its Swift name would shadow SwiftUI's `Environment` | `types` |
| The phone's TURN `credential` from CloudRelay is redacted in tap events like a bearer token | `auth::dcg_rest` |
| Nano device connection: one device connection per phone is kept while something holds it | `nano::device` |
