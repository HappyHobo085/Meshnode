package net.meshnode.app

object SafPaths {
  fun relative(segments: List<String>): String? {
    if (segments.isEmpty() || segments.any { !isSegment(it) }) return null
    return segments.joinToString("/")
  }

  private fun isSegment(name: String): Boolean =
    name.isNotEmpty() && name != "." && name != ".." && name.none { it in "/\\:\u0000" }
}
