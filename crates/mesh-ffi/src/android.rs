use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use jni::JNIEnv;
use jni::objects::{JClass, JObject};
use mesh_host::logging::ExtraLayer;

const LOG_TAG: &str = "meshnode";

static INITIALISED: AtomicBool = AtomicBool::new(false);
static INIT: Mutex<()> = Mutex::new(());

pub(crate) fn initialised() -> bool {
    INITIALISED.load(Ordering::SeqCst)
}

pub(crate) fn log_layer() -> Option<ExtraLayer> {
    tracing_android::layer(LOG_TAG)
        .ok()
        .map(|l| Box::new(l) as ExtraLayer)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_net_meshnode_app_MeshNative_initAndroid(
    mut env: JNIEnv,
    _class: JClass,
    context: JObject,
) {
    let r = catch_unwind(AssertUnwindSafe(|| {
        let _one = INIT.lock().unwrap_or_else(|e| e.into_inner());
        if initialised() {
            return Ok(());
        }
        let r = init(&mut env, &context);
        if r.is_err() && env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        r
    }));
    let err = match r {
        Ok(Ok(())) => return,
        Ok(Err(e)) => format!("initAndroid failed: {e}"),
        Err(_) => "initAndroid panicked".to_owned(),
    };
    let _ = catch_unwind(|| crate::host::record_error(err));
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

pub(crate) fn jni_symbols() -> [usize; 1] {
    [Java_net_meshnode_app_MeshNative_initAndroid as *const () as usize]
}

const _: fn() -> Option<ndk_context::AndroidContext> = ndk_context::try_android_context;
