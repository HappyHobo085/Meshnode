package net.meshnode.client

object MeshClientAndroid {
    init {
        System.loadLibrary("mesh_client_ffi")
    }

    fun init(context: Any) {
        initAndroid(context)
    }

    @JvmStatic
    private external fun initAndroid(context: Any)
}
