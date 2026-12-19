package net.meshnode.app

import android.content.Context
import androidx.core.content.edit

class Prefs(context: Context) {
  private val sp = context.applicationContext.getSharedPreferences(FILE, Context.MODE_PRIVATE)

  var userStopped: Boolean
    get() = sp.getBoolean(KEY_USER_STOPPED, false)
    set(value) = sp.edit { putBoolean(KEY_USER_STOPPED, value) }

  var refusedIncompatible: Boolean
    get() = sp.getBoolean(KEY_REFUSED_INCOMPATIBLE, false)
    set(value) = sp.edit { putBoolean(KEY_REFUSED_INCOMPATIBLE, value) }

  var onboarded: Boolean
    get() = sp.getBoolean(KEY_ONBOARDED, false)
    set(value) = sp.edit { putBoolean(KEY_ONBOARDED, value) }

  var notificationDenials: Int
    get() = sp.getInt(KEY_NOTIFICATION_DENIALS, 0)
    set(value) = sp.edit { putInt(KEY_NOTIFICATION_DENIALS, value) }

  private companion object {
    const val FILE = "meshnode"
    const val KEY_USER_STOPPED = "user_stopped"
    const val KEY_REFUSED_INCOMPATIBLE = "refused_incompatible"
    const val KEY_ONBOARDED = "onboarded"
    const val KEY_NOTIFICATION_DENIALS = "notification_denials"
  }
}
