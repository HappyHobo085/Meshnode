package net.meshnode.app

import android.annotation.SuppressLint
import android.content.Context
import android.os.PowerManager
import android.util.Log
import java.util.concurrent.ConcurrentHashMap
import net.meshnode.ffi.FfiWakeLockSink

class WakeLocks private constructor(context: Context) : FfiWakeLockSink {
  private val power = context.applicationContext.getSystemService(PowerManager::class.java)
  private val locks = ConcurrentHashMap<String, PowerManager.WakeLock>()

  @SuppressLint("WakelockTimeout")
  override fun acquire(tag: String, maxMs: ULong) {
    try {
      val lock = locks.getOrPut(tag) {
        power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "meshnode:$tag").apply {
          setReferenceCounted(false)
        }
      }
      val timeout = WakeLockTimeout.toMillis(maxMs)
      if (timeout == null) lock.acquire() else lock.acquire(timeout)
    } catch (t: Throwable) {
      Log.w(TAG, "wake lock acquire($tag) failed", t)
    }
  }

  override fun release(tag: String) {
    try {
      val lock = locks[tag] ?: return
      if (lock.isHeld) lock.release()
    } catch (t: Throwable) {
      Log.w(TAG, "wake lock release($tag) failed", t)
    }
  }

  fun releaseAll() {
    for (tag in locks.keys) release(tag)
  }

  companion object {
    private const val TAG = "Meshnode"

    @Volatile private var instance: WakeLocks? = null

    fun get(context: Context): WakeLocks =
      instance ?: synchronized(this) { instance ?: WakeLocks(context).also { instance = it } }
  }
}
