# spikes: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `spikes/android/app/src/main/AndroidManifest.xml`

**`<manifest xmlns:android="http://schemas.android.com/apk/res/android">`** (note)

THROWAWAY SPIKE

## `spikes/android/app/src/main/java/com/meshnode/spike/BootReceiver.java`

**`import android.content.BroadcastReceiver;`** (note)

THROWAWAY SPIKE

## `spikes/android/app/src/main/java/com/meshnode/spike/Config.java`

**`import android.content.Context;`** (note)

THROWAWAY SPIKE: peer id + interval come from files/config.txt ("<peerId> <secs>"), written via adb run-as.

## `spikes/android/app/src/main/java/com/meshnode/spike/MainActivity.java`

**`import android.app.Activity;`** (note)

THROWAWAY SPIKE: asks for notification permission + battery-optimisation exemption, then starts the service.

## `spikes/android/app/src/main/java/com/meshnode/spike/MeshService.java`

**`import android.app.Notification;`** (note)

THROWAWAY SPIKE: specialUse foreground service hosting the Rust node in-process. Deliberately NO wake lock,

## `spikes/android/app/src/main/java/com/meshnode/spike/Native.java`

**`import android.content.Context;`** (note)

THROWAWAY SPIKE

## `spikes/android/guest/src/lib.rs`

**`use wstd::http::{Body, Request, Response, StatusCode};`** (note)

THROWAWAY SPIKE GUEST: a wasi:http component that echoes a counter-ish payload.

## `spikes/android/settings.gradle`

**`pluginManagement { repositories { google(); mavenCentral(); gradlePluginPortal() } }`** (note)

THROWAWAY SPIKE APK

## `spikes/android/spike/src/bin.rs`

**`async fn main() -> anyhow::Result<()>`** (note)

THROWAWAY SPIKE CLI — see lib.rs.

## `spikes/android/spike/src/lib.rs`

**Module**

THROWAWAY SPIKE — not production code. Answers Meshnode spec §14 step 0.
Library used by the CLI (`src/bin.rs`, run via `adb shell`) and by the spike APK (JNI, `android` module).

**`pub struct State`** (note)

---------------------------------------------------------------- wasm

**`pub async fn wasm_prepare(bytes: &[u8], mode: &str) -> Result<ProxyPre<State>>`**

Compile → serialize → in-memory deserialize → n requests. Returns the ProxyPre for reuse.

**`fn load_key(path: Option<String>) -> Result<SecretKey>`** (note)

---------------------------------------------------------------- iroh

**`pub async fn dial(id: &str, interval: u64, count: Option<u64>, wasm: Option<Arc<ProxyPre<State>>>) -> Resul...`**

Ping on one long-lived connection; reconnect on failure. If `wasm` is given, also serve one
wasm request per tick to prove the JIT keeps working in the background.

`mod android` › **`pub extern "system" fn Java_com_meshnode_spike_Native_start<'l>(`**

com.meshnode.spike.Native.start(Context ctx, String filesDir, String peerId, int intervalSecs)

`mod android` › **`pub extern "system" fn Java_com_meshnode_spike_Native_mark<'l>(mut env: JNIEnv<'l>, _class: JClass<'l>, msg...`**

Lets Java write markers (screen on/off, doze changes) into the same log.
