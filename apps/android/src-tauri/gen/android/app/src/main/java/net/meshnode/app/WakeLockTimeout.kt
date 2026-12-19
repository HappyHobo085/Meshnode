package net.meshnode.app

object WakeLockTimeout {
  fun toMillis(maxMs: ULong): Long? = when {
    maxMs == ULong.MAX_VALUE -> null
    maxMs > Long.MAX_VALUE.toULong() -> Long.MAX_VALUE
    else -> maxMs.toLong()
  }
}
