package dev.exact.canvas

import android.graphics.Matrix
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.RenderNode
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import java.util.Collections
import java.util.IdentityHashMap

/**
 * LLP 1123 D15 on Android: the window's insets as a hosted view meets them. A hosted view (a map, a WebView, a native
 * module's view) is drawn where its element is in the page, not where the window's bars and cutout are, so it is given
 * the window's insets inset by how far in from each of the window's edges it lies (`WindowInsets.inset`, from Android
 * 10), as Android gives a view laid out there: every type, its maximum and the display cutout move together, so a view
 * clear of the status bar sees none of it and one under it as much as it covers. Its own listeners and its own
 * consumption stay its own.
 */
internal object HostedInsets {
    /** `insets`, the window's, as a view whose rectangle in the window is `frame`, in a window `width` by `height`
     * pixels, meets them. */
    fun of(insets: WindowInsets, frame: Rect, width: Int, height: Int): WindowInsets = insets.inset(
        frame.left.coerceAtLeast(0), frame.top.coerceAtLeast(0),
        (width - frame.right).coerceAtLeast(0), (height - frame.bottom).coerceAtLeast(0),
    )

    /** Give `view`, whose rectangle in the window is `frame`, the window's `insets` as it meets them, through its own
     * dispatch, so its listener and its children's see them; what it returns is its own. */
    fun dispatch(view: View, insets: WindowInsets, frame: Rect, width: Int, height: Int): WindowInsets =
        view.dispatchApplyWindowInsets(of(insets, frame, width, height))
}

/** Tracks the window's insets and dispatches per-frame insetted [WindowInsets] to each placed hosted view in [host]. */
internal class HostedInsetsDispatcher(private val host: ViewGroup) {
    private data class Sent(
        val window: WindowInsets,
        val local: WindowInsets,
        val w: Int,
        val h: Int,
        val left: Int,
        val top: Int,
        val right: Int,
        val bottom: Int,
        val width: Int,
        val height: Int,
    )

    private var insets: WindowInsets? = null
    private val sent = IdentityHashMap<View, Sent>()
    private val seen = Collections.newSetFromMap(IdentityHashMap<View, Boolean>())
    private val matrix = Matrix()
    private val rectF = RectF()
    private val rect = Rect()
    private val origin = IntArray(2)
    private var syncing = false
    private var resync = false
    private var dirty = true
    private var lastOrigins: PaintedOrigins? = null
    private var lastGraphVersion = -1L
    private var lastInsets: WindowInsets? = null
    private var lastOx = 0
    private var lastOy = 0
    private var lastWidth = 0
    private var lastHeight = 0

    /** Record new window [next] insets from `dispatchApplyWindowInsets` and force fresh delivery when changed. */
    fun apply(next: WindowInsets) {
        if (next == insets) return
        insets = next
        sent.clear()
        dirty = true
    }

    /** Drop cached delivery for a retired, parked, or replaced view so its next placement dispatches fresh insets. */
    fun forget(view: View) { sent.remove(view); dirty = true }

    /** Clear all cached inset state on detach from window. */
    fun clear() { insets = null; sent.clear(); seen.clear(); lastOrigins = null; dirty = true }

    /** Dispatch window insets to each placed hosted view whose insetted [WindowInsets] changed. */
    fun sync(origins: PaintedOrigins?, visit: ((View, RenderNode, Int, Int) -> Unit) -> Unit) {
        if (syncing) {
            resync = true
            return
        }
        syncing = true
        try {
            for (pass in 0 until 4) {
                resync = false
                val pending = collect(origins, visit)
                if (pending != null) {
                    for ((view, local) in pending) {
                        if (sent.containsKey(view) && view.parent === host) {
                            view.dispatchApplyWindowInsets(local)
                        }
                    }
                }
                if (!resync) break
            }
        } finally {
            syncing = false
        }
    }

    private fun collect(
        origins: PaintedOrigins?,
        visit: ((View, RenderNode, Int, Int) -> Unit) -> Unit,
    ): ArrayList<Pair<View, WindowInsets>>? {
        if (host.childCount == 0 && sent.isEmpty()) return null
        val graph = origins?.takeUnless { it.publishing } ?: return null
        val current = insets ?: host.rootWindowInsets ?: return null
        val window = host.rootView ?: return null
        val width = window.width
        val height = window.height
        if (width <= 0 || height <= 0) return null
        host.getLocationInWindow(origin)
        val ox = origin[0]
        val oy = origin[1]
        val graphVersion = graph.changedVersion
        val stable = !dirty && graph === lastOrigins && graphVersion == lastGraphVersion &&
            current == lastInsets && ox == lastOx && oy == lastOy && width == lastWidth && height == lastHeight
        var pending: ArrayList<Pair<View, WindowInsets>>? = null
        seen.clear()
        try {
            visit { view, node, w, h ->
                val prev = sent[view]
                if (stable && prev != null && prev.w == w && prev.h == h) {
                    seen.add(view)
                    return@visit
                }
                if (!graph.transform(node, matrix)) return@visit
                rectF.set(0f, 0f, w.toFloat(), h.toFloat())
                matrix.mapRect(rectF)
                rectF.round(rect)
                rect.offset(ox, oy)
                seen.add(view)
                if (prev != null && prev.window == current && prev.w == w && prev.h == h &&
                    prev.left == rect.left && prev.top == rect.top &&
                    prev.right == rect.right && prev.bottom == rect.bottom && prev.width == width && prev.height == height) {
                    return@visit
                }
                val local = HostedInsets.of(current, rect, width, height)
                val next = Sent(current, local, w, h, rect.left, rect.top, rect.right, rect.bottom, width, height)
                sent[view] = next
                if (prev != null && prev.local == local) return@visit
                (pending ?: ArrayList<Pair<View, WindowInsets>>(2).also { pending = it }).add(view to local)
            }
            if (sent.size > seen.size) sent.keys.retainAll(seen)
            lastOrigins = graph; lastGraphVersion = graphVersion; lastInsets = current
            lastOx = ox; lastOy = oy; lastWidth = width; lastHeight = height; dirty = false
        } finally {
            seen.clear()
        }
        return pending
    }
}
