package dev.exact.canvas

import android.os.Build
import android.view.MotionEvent

/**
 * The fingers of a touch past its first. The first finger is the touch exact2 hears ([Native.touch]): a press, a scroll,
 * or a GPU canvas's pointer. Each other finger goes to exact2 by its own pointer id ([Native.finger]), and the canvas
 * holding the touch takes it as a pointer of its own where it lands on that canvas, and keeps it after the first finger
 * lifts. A second finger can join a transform binding. A scroll that takes the touch
 * ([Scrolling]) cancels it in exact2, and exact2 then cancels every finger the canvas took.
 */
internal class Fingers(private val view: ExactView, private val scrolling: Scrolling) {
    /** The first finger's pointer id while it is down, else -1. */
    private var first = -1
    /** What the first finger is, as its down named it ([tool]). */
    private var tool = MotionEvent.TOOL_TYPE_FINGER
    /** The other fingers that are down, each at its last pixels (x's and y's bits): a move that moved none of them is
     * not sent. */
    private val down = HashMap<Int, Long>()
    /** The index of the first finger among the pointers of the event [touch] read last. */
    private var index = 0
    /** Window-level down currently being dispatched before ViewGroup splits it across views. */
    private var windowDownId = -1
    private var windowDownPrimary = true
    /** Record window-level primary status before Android splits [e] between views. */
    fun <T> inWindow(e: MotionEvent, run: () -> T): T {
        val m = e.actionMasked
        if (m != MotionEvent.ACTION_DOWN && m != MotionEvent.ACTION_POINTER_DOWN) return run()
        val prevId = windowDownId; val prevPrimary = windowDownPrimary
        windowDownId = e.getPointerId(e.actionIndex)
        windowDownPrimary = eventDownPrimary(e)
        return try { run() } finally { windowDownId = prevId; windowDownPrimary = prevPrimary }
    }
    /** Arrival-time primary status for a down [e], preferring the active window-level event. */
    fun downPrimary(e: MotionEvent): Boolean? {
        val m = e.actionMasked
        if (m != MotionEvent.ACTION_DOWN && m != MotionEvent.ACTION_POINTER_DOWN) return null
        return if (windowDownId == e.getPointerId(e.actionIndex)) windowDownPrimary else eventDownPrimary(e)
    }
    private fun eventDownPrimary(e: MotionEvent): Boolean {
        val idx = e.actionIndex
        val bit = Exact.toolBit(e.tool(idx)) and 3
        return bit == 0 || (0 until e.pointerCount).none { it != idx && (Exact.toolBit(e.tool(it)) and 3) == bit }
    }
    private fun encodeTool(raw: Int, primary: Boolean?): Int =
        if (primary == null) raw else (raw and 0xff) or 0x100 or (if (primary) 0x200 else 0)

    /** A touch began: before anything else (a hosted field, a scroll) can take its events. */
    fun began(e: MotionEvent) { first = e.getPointerId(0); tool = e.tool(0); down.clear() }

    /** What [e] is to the touch exact2 hears: 0 down, 1 up, 2 move or 3 cancel, of the first finger at [index]; -1 when
     * it was only the other fingers'. */
    fun touch(e: MotionEvent, crossing: Crossing? = null, historyStart: Int = 0, primary: Boolean? = null): Int {
        index = 0
        if (e.actionMasked == MotionEvent.ACTION_MOVE && (down.isNotEmpty() || historyStart > 0)) {
            moveHistory(e, historyStart, e.historySize, crossing)
        }
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> return 0
            MotionEvent.ACTION_POINTER_DOWN -> {
                val i = e.actionIndex
                view.hold(null)
                send(0, e, i, primary = primary)
                return -1
            }
            MotionEvent.ACTION_POINTER_UP, MotionEvent.ACTION_UP -> {
                val i = e.actionIndex
                val id = e.getPointerId(i)
                if (id != first) { if (down.containsKey(id)) send(1, e, i); return -1 }
                // The first finger lifts, here or with the touch's last: its release, and the others go on.
                for (other in 0 until e.pointerCount) {
                    if (other != i && down.containsKey(e.getPointerId(other))) send(2, e, other)
                }
                first = -1; index = i
                return 1
            }
            MotionEvent.ACTION_MOVE -> {
                for (i in 0 until e.pointerCount) {
                    val id = e.getPointerId(i)
                    if (id != first && down.containsKey(id)) send(2, e, i)
                }
                index = e.findPointerIndex(first)
                return if (index < 0) -1 else 2
            }
            else -> {
                // exact2 cancels the fingers it took with the touch, and those the cancel does not name where they
                // were last.
                for (i in 0 until e.pointerCount) if (down.containsKey(e.getPointerId(i))) send(3, e, i)
                index = e.findPointerIndex(first).coerceAtLeast(0)
                cancel(notify = true)
                return 3
            }
        }
    }

    /** A prefix before scroll interception, or history that must be sent sample by sample. */
    fun moveHistory(e: MotionEvent, start: Int, end: Int, crossing: Crossing?) {
        check(start in 0..end && end <= e.historySize)
        val primary = e.findPointerIndex(first)
        for (h in start until end) {
            if (down.isNotEmpty()) for (i in 0 until e.pointerCount) {
                if (down.containsKey(e.getPointerId(i))) send(2, e, i, h)
            }
            if (primary >= 0) {
                view.forward(2, e.getHistoricalX(primary, h), e.getHistoricalY(primary, h),
                    tool, 0L, e.historyNanos(h), null, h, crossing?.wordAt(h) ?: 0, h)
            }
        }
    }

    /** The first finger's event [e] to exact2 as [action] ([ExactView.forward]), each at its own time. A move carries
     * the samples Android batched into it since the last ([MotionEvent.getHistoricalX]): a drag's release velocity reads
     * them (LLP 1057.001 §3), and a fast flick between two frames is mostly history. */
    fun forward(
        e: MotionEvent,
        action: Int,
        crossing: Crossing? = null,
        includeHistory: Boolean = true,
        primary: Boolean? = null,
    ) {
        val sentTool = if (action == 0) encodeTool(tool, primary) else tool
        val history = e.takeIf { includeHistory && (action == 1 || action == 2) && it.pointerCount == 1 && it.historySize > 0 }
        val selected = crossing?.takeIf { history != null || it.sampleIndex == e.historySize }
        view.forward(action, e.getX(index), e.getY(index), sentTool, -1L, e.sampleNanos(e.historySize), history,
            crossing = selected?.word ?: 0, crossingSample = selected?.sampleIndex ?: Int.MAX_VALUE)
    }

    /** [e] to exact2 as [touch] splits it: how [Fields] replays a touch it held for a field that was not the one
     * under it. */
    fun relay(e: MotionEvent, primary: Boolean? = null) {
        val action = touch(e, primary = primary)
        if (action >= 0) forward(e, action, primary = primary)
    }

    /** Forget the fingers past the first. With [notify], exact2 is told each is cancelled, where the touch's own cancel
     * does not reach them (the first finger lifted, or the cancel does not name them), so no hold is left on them. */
    fun cancel(notify: Boolean) {
        if (down.isEmpty()) { first = -1; return }
        if (notify && view.started) {
            val o = view.owner
            for ((id, at) in down) {
                val x = Float.fromBits((at ushr 32).toInt())
                val y = Float.fromBits(at.toInt())
                val paired = scrolling.onPaired()
                if (o == null) {
                    Native.finger(3, id, x, y, 0, -1L, -1, Float.NaN, Float.NaN)
                    scrolling.heard(null, paired)
                    if (view.started) view.pump()
                } else {
                    if (o.finger(3, id, x, y, 0, -1L, -1, Float.NaN, Float.NaN, 0L, paired)) view.publish()
                }
            }
        }
        down.clear()
        first = -1
    }

    private fun send(action: Int, e: MotionEvent, index: Int, history: Int = -1, primary: Boolean? = null) {
        val id = e.getPointerId(index)
        fun x(i: Int) = if (history < 0) e.getX(i) else e.getHistoricalX(i, history)
        fun y(i: Int) = if (history < 0) e.getY(i) else e.getHistoricalY(i, history)
        val x = x(index); val y = y(index)
        val tool = if (action == 0) encodeTool(e.getToolType(index), primary) else e.getToolType(index)
        val time = e.sampleNanos(if (history >= 0) history else e.historySize)
        val at = (x.toRawBits().toLong() shl 32) or (y.toRawBits().toLong() and 0xffffffffL)
        when (action) {
            0 -> down[id] = at
            2 -> if (down.put(id, at) == at) return
            else -> down.remove(id)
        }
        if (!view.started) return
        // Another finger down, where it is at this sample: the first, else one of the others once the first lifted, so
        // that exact2 measures two fingers this sample moved as one move of both.
        val primary = e.findPointerIndex(first)
        val other = if (primary >= 0) primary else (0 until e.pointerCount).firstOrNull { it != index && down.containsKey(e.getPointerId(it)) } ?: -1
        val peer = if (other < 0 || other == primary) -1 else e.getPointerId(other)
        val px = if (other >= 0) x(other) else Float.NaN
        val py = if (other >= 0) y(other) else Float.NaN
        val o = view.owner
        val paired = scrolling.onPaired(if (history >= 0) history else Int.MAX_VALUE)
        if (o == null) {
            Native.finger(action, id, x, y, tool, time, peer, px, py)
            scrolling.heard(null, paired)
            if (view.started) view.pump()
            return
        }
        if (action != 2) o.input()
        // A move waits for nothing: several fingers cost the main thread no frame time.
        if (o.finger(action, id, x, y, tool, time, peer, px, py, if (action == 2) 0L else view.releaseWait, paired)) view.publish()
    }
}

internal fun MotionEvent.historyNanos(h: Int) =
    if (Build.VERSION.SDK_INT >= 34) getHistoricalEventTimeNanos(h) else getHistoricalEventTime(h) * 1_000_000L

/** When sample [h] was, as exact2 is told it: [h] below [MotionEvent.getHistorySize] is a batched one, else the
 * event's own. */
internal fun MotionEvent.sampleNanos(h: Int) = when {
    h < historySize -> historyNanos(h)
    Build.VERSION.SDK_INT >= 34 -> eventTimeNanos
    else -> eventTime * 1_000_000L
}

/** Replay a single finger's batch as velocity samples on the thread that owns the presenter, before its current
 * position, [each] after each. */
internal fun MotionEvent.forwardHistory(tool: Int, crossing: Int = 0, crossingSample: Int = Int.MAX_VALUE,
    each: ((Int) -> Unit)? = null) {
    for (h in 0 until historySize) {
        Native.touch(5, getHistoricalX(0, h), getHistoricalY(0, h), tool, historyNanos(h), if (h == crossingSample) crossing else 0)
        each?.invoke(h)
    }
}
