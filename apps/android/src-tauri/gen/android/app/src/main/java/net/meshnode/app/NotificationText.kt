package net.meshnode.app

enum class NodePhase { STARTING, RUNNING, NOT_SET_UP, FAILED }

object NotificationText {
  fun running(services: Int, peers: Int): String =
    "Meshnode: hosting $services services · $peers peers online"

  fun failed(reason: String): String = "Meshnode couldn't start: $reason — tap to open"

  fun uninitialised(): String = "Meshnode: not set up — tap to open"

  fun restartNeeded(): String = "Meshnode stopped in the background — tap to restart"

  fun batteryExemptionWhy(): String = "Needed for automatic restart after the system stops Meshnode"

  fun starting(): String = "Meshnode: starting…"

  fun forPhase(phase: NodePhase, services: Int, peers: Int, error: String?): String =
    when (phase) {
      NodePhase.STARTING -> starting()
      NodePhase.RUNNING -> running(services, peers)
      NodePhase.NOT_SET_UP -> uninitialised()
      NodePhase.FAILED -> failed(error?.takeIf { it.isNotBlank() } ?: "unknown error")
    }
}
