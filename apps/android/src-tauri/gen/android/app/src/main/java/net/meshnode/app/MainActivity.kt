package net.meshnode.app

import android.content.Intent
import android.os.Bundle
import android.util.Log
import androidx.activity.enableEdgeToEdge
import net.meshnode.ffi.setServiceControl

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    MeshNative.initAndroid(applicationContext)
    try {
      setServiceControl(ServiceControl(this))
    } catch (t: Throwable) {
      Log.e("Meshnode", "setServiceControl failed", t)
    }
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    MeshService.startIfAllowed(this, RestartPolicy.Trigger.APP_OPEN)
    if (savedInstanceState == null && !Prefs(this).onboarded) {
      startActivity(Intent(this, OnboardingActivity::class.java))
    }
  }
}
