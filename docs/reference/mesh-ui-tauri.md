# mesh-ui-tauri: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `crates/mesh-ui-tauri/Cargo.toml`

**`[dependencies]`** (note)

Not a member of the root workspace (its `exclude` lists this crate): the root build stays
free of Tauri and webview packages. The app workspaces depend on it by path; its own
checks run with `--manifest-path crates/mesh-ui-tauri/Cargo.toml`.

## `crates/mesh-ui-tauri/src/commands.rs`

**Module**

The commands. They live in a module, not at the crate root: `#[tauri::command]` both
exports and re-exports each public command's macro, which clash at the root.

**`pub async fn deploy_static_dir(`**

Deploys the folder at `path` as a static site; `progress` gets the cumulative bytes
read. Desktop only (Android deploys from a document tree).

**`pub fn logs_follow<R: Runtime>(`**

Follows the daemon log on `on_event`; returns the stream id for `cancel_stream`.

**`pub fn probe<R: Runtime>(`**

Probes a member on `on_event`; returns the stream id for `cancel_stream`.

**`pub fn cancel_stream(streams: State<'_, StreamRegistry>, stream_id: u32)`**

Ends a live view; an unknown or finished one is fine.

## `crates/mesh-ui-tauri/src/commands_list.rs`

**`pub const COMMANDS: &[&str] = &[`**

The shared Tauri commands, by name. `deploy_static_dir` is not among them: only the
desktop app registers it (Android deploys from a document tree instead).

## `crates/mesh-ui-tauri/src/lib.rs`

**Module**

The `#[tauri::command]` wrappers over [`mesh_ui::Ui`], shared by the desktop and Android
apps: one command per `Ui` method, the live views over Tauri channels, and
`cancel_stream`. Each app manages a [`Ui`] and a [`StreamRegistry`] as state and lists
these commands (by path, e.g. `mesh_ui_tauri::commands::status`) in its
`generate_handler!`.

**`pub struct StreamRegistry`**

The live views (log follow, probe) by stream id, so `cancel_stream` can end one.

`impl StreamRegistry` › **`pub fn register(&self) -> (u32, oneshot::Receiver<()>)`**

A new stream id and the receiver its task watches for cancellation.

`impl StreamRegistry` › **`pub fn cancel(&self, id: u32)`**

Ends stream `id`; an unknown or finished one is fine.

`impl StreamRegistry` › **`pub fn cancel_all(&self)`**

Ends every stream (the page was reloaded: its channels are gone).

`impl StreamRegistry` › **`pub fn finished(&self, id: u32)`**

Forgets a stream that has ended.

`impl StreamRegistry` › **`pub fn len(&self) -> usize`**

How many streams are live.

**`pub fn spawn_stream<R, T, F, Fut>(`**

Runs a live view on its own task and returns its stream id. `run` gets the sender its
items go to; each item is sent on `channel` as `Item`, then `End` or `Error`. The view
ends when `run` returns, when `cancel_stream(id)` is called, or when sending on
`channel` fails (the page is gone); ending drops the admin connection.

**`pub fn stream_task<T, F, Fut>(`**

The part of [`spawn_stream`] that needs no app: registers the stream and returns its id
and the task to run.

`mod tests` › **`fn wrapper_names() -> Vec<String>`**

The names of the `#[tauri::command]` functions defined in commands.rs.

`mod tests` › **`struct EndlessLog;`**

A daemon whose log follow sends lines until its receiver is dropped.

`mod tests` › **`async fn failed_send_ends_the_stream()`**

A failed send (the page is gone) ends the stream: its slot, its registry entry and
its connection are freed, so more than 4 such views never make later ones `Busy`.
