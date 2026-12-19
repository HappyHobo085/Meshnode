package net.meshnode.app

object RestartPolicy {
  enum class Trigger { BOOT, PACKAGE_REPLACED, TASK_REMOVED_ALARM, WATCHDOG, APP_OPEN, USER_START }

  fun shouldStart(
    trigger: Trigger,
    userStopped: Boolean,
    refusedIncompatible: Boolean,
    running: Boolean,
  ): Boolean {
    if (running) return false
    if (trigger == Trigger.USER_START) return true
    if (userStopped) return false
    return !refusedIncompatible || trigger == Trigger.APP_OPEN
  }

  fun clearsUserStopped(trigger: Trigger): Boolean = trigger == Trigger.USER_START

  fun clearsRefusedIncompatible(trigger: Trigger): Boolean =
    trigger == Trigger.APP_OPEN || trigger == Trigger.USER_START
}
