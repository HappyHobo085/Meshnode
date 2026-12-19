use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use jni::JNIEnv;
use jni::objects::{JClass, JObject};

static INITIALISED: AtomicBool = AtomicBool::new(false);
static INIT: Mutex<Option<String>> = Mutex::new(None);

pub(crate) fn check_initialised() -> Result<(), String> {
    if INITIALISED.load(Ordering::SeqCst) {
        return Ok(());
    }
    let failed = INIT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    Err(match failed {
        Some(why) => format!("MeshClientAndroid.init failed: {why}"),
        None => "call MeshClientAndroid.init(context) first".to_owned(),
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_net_meshnode_client_MeshClientAndroid_initAndroid(
    mut env: JNIEnv,
    _class: JClass,
    context: JObject,
) {
    let r = catch_unwind(AssertUnwindSafe(|| {
        let mut failed = INIT.lock().unwrap_or_else(|e| e.into_inner());
        if INITIALISED.load(Ordering::SeqCst) {
            return;
        }
        let r = init(&mut env, &context);
        if r.is_err() && env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        *failed = r.err();
    }));
    if r.is_err() {
        let mut failed = INIT.lock().unwrap_or_else(|e| e.into_inner());
        *failed = Some("initAndroid panicked".to_owned());
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
    }
}

fn init(env: &mut JNIEnv, context: &JObject) -> Result<(), String> {
    if ndk_context::try_android_context().is_none() {
        let vm = env.get_java_vm().map_err(|e| e.to_string())?;
        let app = env
            .call_method(
                context,
                "getApplicationContext",
                "()Landroid/content/Context;",
                &[],
            )
            .and_then(|v| v.l())
            .map_err(|e| format!("getApplicationContext: {e}"))?;
        if app.is_null() {
            return Err("getApplicationContext returned null".to_owned());
        }
        let global = env.new_global_ref(&app).map_err(|e| e.to_string())?;
        let ctx = global.as_obj().as_raw();
        std::mem::forget(global);
        unsafe {
            ndk_context::initialize_android_context(vm.get_java_vm_pointer().cast(), ctx.cast());
        }
    }
    INITIALISED.store(true, Ordering::SeqCst);
    Ok(())
}

const _: fn() -> Option<ndk_context::AndroidContext> = ndk_context::try_android_context;
