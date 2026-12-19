package net.meshnode.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

class RestartReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    MeshService.startIfAllowed(context, RestartPolicy.Trigger.TASK_REMOVED_ALARM)
  }
}
