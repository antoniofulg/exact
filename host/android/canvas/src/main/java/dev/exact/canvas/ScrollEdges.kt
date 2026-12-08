package dev.exact.canvas

import android.graphics.RenderNode
import android.view.Choreographer
import android.widget.EdgeEffect
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.roundToInt

/**
 * The ends: the platform's stretch. Android 12's: before it a scroller's end does not move.
 * Each frame while an edge is stretched, [record] records the scroller's rows into a holder node so [EdgeEffect.draw]
 * stretches them without accumulating across frames.
 */
internal class ScrollEdges(
    private val view: ExactView,
    private val frames: Choreographer,
    private val scrollers: HashMap<Int, Scrolling.Scroller>,
) {
    private var edging = false

    private val edger = Choreographer.FrameCallback {
        edging = false
        var more = false
        for (s in scrollers.values) if (s.holder != null) more = record(s, drop = true) || more
        view.tick()
        if (more) stretching()
    }

    /** How much of [d] a stretched edge of [s] takes back as the finger returns toward it. */
    fun relax(s: Scrolling.Scroller, sideways: Boolean, d: Float, x: Float, y: Float): Float {
        if (!Scrolling.STRETCH) return 0f
        val size = length(s, sideways)
        val start = s.edges[toward(sideways, false)]; val end = s.edges[toward(sideways, true)]
        val took = when {
            d < 0f && end != null && end.distance != 0f -> size * end.onPullDistance(d / size, across(s, sideways, toward(sideways, true), x, y))
            d > 0f && start != null && start.distance != 0f -> -size * start.onPullDistance(-d / size, across(s, sideways, toward(sideways, false), x, y))
            else -> 0f
        }
        if (took != 0f) stretching()
        return took
    }

    /** [rest] px the finger moved with every scroller at its end: [s]'s edge that way stretches. */
    fun pull(s: Scrolling.Scroller, sideways: Boolean, rest: Float, x: Float, y: Float) {
        if (!Scrolling.STRETCH) return
        val which = toward(sideways, rest > 0f)
        edge(s, which).onPullDistance(abs(rest) / length(s, sideways), across(s, sideways, which, x, y))
        s.edges[toward(sideways, rest < 0f)]?.takeIf { !it.isFinished }?.onRelease()
        stretching()
    }

    /** A fling reached the end of [s] at [velocity] px/s: its edge absorbs it. */
    fun absorb(s: Scrolling.Scroller, sideways: Boolean, end: Boolean, velocity: Int) {
        if (!Scrolling.STRETCH) return
        edge(s, toward(sideways, end)).onAbsorb(velocity)
        stretching()
    }

    /** Release [s]'s stretched edges at lift; whether any edge had non-zero stretch. */
    fun release(s: Scrolling.Scroller?): Boolean {
        if (s == null) return false
        val stretched = Scrolling.STRETCH && s.edges.any { it != null && it.distance != 0f }
        for (e in s.edges) e?.onRelease()
        if (stretched) stretching()
        return stretched
    }

    /** Stop any edge stretch animation and finish every scroller's edges. */
    fun stop() {
        frames.removeFrameCallback(edger)
        edging = false
        var released = false
        for (s in scrollers.values) {
            for (edge in s.edges) edge?.finish()
            if (s.holder != null) { s.holder = null; released = true }
        }
        if (released) view.again()
    }

    /** What the view draws for scroller [id]'s rows in place of their node, while an edge of it is stretched. */
    fun holder(id: Int): RenderNode? {
        val s = scrollers[id] ?: return null
        val h = s.holder ?: return null
        if (!h.hasDisplayList()) record(s)
        return s.holder
    }

    private fun toward(sideways: Boolean, end: Boolean) =
        if (sideways) (if (end) Scrolling.RIGHT else Scrolling.LEFT) else (if (end) Scrolling.BOTTOM else Scrolling.TOP)

    private fun edge(s: Scrolling.Scroller, which: Int): EdgeEffect =
        s.edges[which] ?: EdgeEffect(view.context).also { s.edges[which] = it }

    /** Where across [s]'s port the finger is, 0 to 1, as the edge at [which] counts it (ScrollView's and
     * HorizontalScrollView's displacement). */
    private fun across(s: Scrolling.Scroller, sideways: Boolean, which: Int, x: Float, y: Float): Float {
        val a = if (sideways) (y - s.port.top) / max(1f, s.port.height()) else (x - s.port.left) / max(1f, s.port.width())
        return (if (which == Scrolling.TOP || which == Scrolling.RIGHT) a else 1f - a).coerceIn(0f, 1f)
    }

    private fun length(s: Scrolling.Scroller, sideways: Boolean) = max(1f, if (sideways) s.port.width() else s.port.height())

    /** An edge moves: each frame until it rests, the scrollers that have one are recorded again. */
    private fun stretching() {
        for (s in scrollers.values) if (s.holder == null && s.node && s.edges.any { it != null && !it.isFinished }) {
            // The view's drawing names the scroller's rows directly until now: it is recorded once more, naming the
            // holder ([holder]).
            s.holder = RenderNode("exact scroller").apply { setClipToBounds(false) }
            view.again()
        }
        if (edging) return
        edging = true
        frames.postFrameCallback(edger)
    }

    /**
     * [s]'s holder, recorded: its rows' node, and while an edge is stretched that node inside one the size of the
     * scroller's port with the edges drawn into it. [EdgeEffect.draw] is the platform's own stretch: it stretches the
     * node it is recorded into, as it does a ScrollView's. It adds to the stretch that node has, and only the view
     * system can clear one, so each frame of a stretch records a new node. Whether an edge was still moving.
     */
    private fun record(s: Scrolling.Scroller, drop: Boolean = false): Boolean {
        val holder = s.holder ?: return false
        val g = view.group(s.id) ?: return false
        val live = s.edges.any { it != null && !it.isFinished }
        holder.setPosition(0, 0, view.width, view.height)
        val c = holder.beginRecording()
        if (!live) {
            c.drawRenderNode(g)
            holder.endRecording()
            // Drop the temporary stretch holder once every edge settles so future frames draw `g` directly
            s.holder = null
            if (drop) view.again()
            return false
        } else {
            val l = (s.port.left - view.groupParentOffsetX(s.id)).roundToInt()
            val t = (s.port.top - view.groupParentOffsetY(s.id)).roundToInt()
            val w = max(1, s.port.width().roundToInt()); val h = max(1, s.port.height().roundToInt())
            val port = RenderNode("exact port")
            port.setPosition(l, t, l + w, t + h)
            val p = port.beginRecording()
            p.translate(-l.toFloat(), -t.toFloat())
            p.drawRenderNode(g)
            p.translate(l.toFloat(), t.toFloat())
            // As ScrollView.draw and HorizontalScrollView.draw place them.
            s.edges[Scrolling.TOP]?.takeIf { !it.isFinished }?.let { it.setSize(w, h); it.draw(p) }
            s.edges[Scrolling.BOTTOM]?.takeIf { !it.isFinished }?.let {
                val n = p.save(); p.translate(-w.toFloat(), h.toFloat()); p.rotate(180f, w.toFloat(), 0f)
                it.setSize(w, h); it.draw(p); p.restoreToCount(n)
            }
            s.edges[Scrolling.LEFT]?.takeIf { !it.isFinished }?.let {
                val n = p.save(); p.rotate(270f); p.translate(-h.toFloat(), 0f)
                it.setSize(h, w); it.draw(p); p.restoreToCount(n)
            }
            s.edges[Scrolling.RIGHT]?.takeIf { !it.isFinished }?.let {
                val n = p.save(); p.rotate(90f); p.translate(0f, -w.toFloat())
                it.setSize(h, w); it.draw(p); p.restoreToCount(n)
            }
            port.endRecording()
            c.drawRenderNode(port)
        }
        holder.endRecording()
        return live
    }
}
