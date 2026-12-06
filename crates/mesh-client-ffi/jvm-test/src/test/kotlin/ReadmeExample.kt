@file:Suppress("unused", "UNUSED_VARIABLE")

import net.meshnode.client.*

suspend fun run(dir: String, ticket: String?) {
    val opts = MeshClientOptions(name = "my-app")
    val client = if (ticket != null) MeshClient.join(dir, ticket, opts) else MeshClient.open(dir, opts)
    try {
        client.setListener(object : MeshClientListener {
            override fun onEvent(event: MeshEvent) {
            }
        })
        val resp = client.request(
            "blog",
            MeshRequest(method = "GET", path = "/", headers = listOf(), body = byteArrayOf()),
        )
        println("${resp.status} ${resp.body.decodeToString()}")
        println(client.status())
        println(client.members())
        println(client.services())
        val invite = client.invite(MeshRole.CLIENT, 600uL)
    } catch (e: MeshClientException.NoHost) {
    } finally {
        client.shutdown()
    }
}
