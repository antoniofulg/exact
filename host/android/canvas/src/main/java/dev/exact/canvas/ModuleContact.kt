package dev.exact.canvas

import android.graphics.Matrix
import android.view.MotionEvent
import android.view.View

/** A hosted view's contact (LLP 1133.008 D8): Android's down result admits delivery until release or interception. */
internal class ModuleContact(private val transform: (View, Matrix) -> Boolean) {
    private var target: View? = null
    private var last: MotionEvent? = null
    private val point = FloatArray(2)
    private val localToReader = Matrix()
    private val readerToLocal = Matrix()
    val active get() = target != null
    var owned = false
        private set

    fun begin(view: View, down: MotionEvent, x: Float, y: Float, place: Boolean = true): Boolean {
        localToReader.setTranslate(x, y)
        readerToLocal.setTranslate(-x, -y)
        if (send(view, down) != true) return false
        if (place) {
            point.fill(0f); localToReader.mapPoints(point)
            view.translationX = point[0]; view.translationY = point[1]
        }
        target = view; owned = true
        remember(down)
        return true
    }

    fun deliver(e: MotionEvent): View? {
        val receiver = target?.takeIf { send(it, e) != null }
        remember(e)
        if (e.actionMasked == MotionEvent.ACTION_UP || e.actionMasked == MotionEvent.ACTION_CANCEL) {
            target = null; last?.recycle(); last = null; owned = false
        }
        return receiver
    }

    /** Split a move at interception without losing pointer identities, axes or times. */
    fun moveSamples(e: MotionEvent, start: Int, end: Int): View? {
        check(start in 0 until end && end <= e.historySize + 1)
        val properties = Array(e.pointerCount) { i -> MotionEvent.PointerProperties().also { e.getPointerProperties(i, it) } }
        val coords = Array(e.pointerCount) { MotionEvent.PointerCoords() }
        fun read(h: Int): Long {
            for (i in coords.indices) {
                if (h == e.historySize) e.getPointerCoords(i, coords[i]) else e.getHistoricalPointerCoords(i, h, coords[i])
            }
            return if (h == e.historySize) e.eventTime else e.getHistoricalEventTime(h)
        }
        val move = MotionEvent.obtain(e.downTime, read(start), MotionEvent.ACTION_MOVE, e.pointerCount,
            properties, coords, e.metaState, e.buttonState, e.xPrecision, e.yPrecision, e.deviceId, e.edgeFlags, e.source, e.flags)
        return try {
            for (h in start + 1 until end) move.addBatch(read(h), coords, e.metaState)
            deliver(move)
        } finally { move.recycle() }
    }

    /** Whether a frame's WebView can scroll in response to a signed finger delta along the crossing axis. */
    fun scrolls(sideways: Boolean, delta: Float): Boolean {
        val v = (target as? android.webkit.WebView) ?: return false
        val direction = if (delta < 0) 1 else -1
        return if (sideways) v.canScrollHorizontally(direction) else v.canScrollVertically(direction)
    }

    /** Retirement consumes the remaining sequence, even if the same View is lent to another element. */
    fun retired(view: View): Boolean {
        if (target !== view) return false
        cancel()
        return true
    }

    fun cancel() {
        val v = target
        val e = last
        if (v != null && e != null) {
            val cancel = MotionEvent.obtain(e)
            cancel.action = MotionEvent.ACTION_CANCEL
            send(v, cancel)
            cancel.recycle()
        }
        target = null
        last?.recycle(); last = null
    }

    fun clear() { cancel(); owned = false }

    private fun remember(e: MotionEvent) { last?.recycle(); last = MotionEvent.obtain(e) }

    private fun send(view: View, e: MotionEvent): Boolean? {
        if (transform(view, localToReader) && !localToReader.invert(readerToLocal)) return null
        val own = MotionEvent.obtain(e)
        own.transform(readerToLocal)
        return try { view.dispatchTouchEvent(own) } finally { own.recycle() }
    }
}
