package net.meshnode.app

import android.content.Context

object MeshNative {
  init {
    System.loadLibrary("meshnode_app")
  }

  @JvmStatic external fun initAndroid(context: Context)
}
