package dev.exact.canvas

import android.content.Context
import android.view.View
import kotlin.math.roundToInt

/**
 * One axis's scroll indicator: a scrollbar-thick strip along its scroller's edge that draws only the theme's
 * scrollbar, so [awakenScrollBars] and fade frames damage only that edge strip rather than the whole viewport.
 */
internal class ScrollIndicator(context: Context) : View(context, null, 0, R.style.ExactScrollbars) {
    var rangeX = 0; var rangeY = 0; var atX = 0; var atY = 0
    var extentX = 0; var extentY = 0
    var vertical = true
    init { importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }
    override fun computeVerticalScrollRange() = rangeY
    override fun computeVerticalScrollOffset() = atY
    override fun computeVerticalScrollExtent() = extentY
    override fun computeHorizontalScrollRange() = rangeX
    override fun computeHorizontalScrollOffset() = atX
    override fun computeHorizontalScrollExtent() = extentX
    internal fun stripThickness(vertical: Boolean): Int =
        maxOf(if (vertical) verticalScrollbarWidth else horizontalScrollbarHeight, scrollBarSize).coerceAtLeast(1)
    fun wake() { awakenScrollBars() }

    /** Size and place this indicator on [s]'s port, [w] by [h], and update its range and offset; whether anything changed. */
    fun fit(view: ExactView, s: Scrolling.Scroller, w: Int, h: Int, vertical: Boolean): Boolean {
        val oldV = this.vertical; val oldW = width; val oldH = height
        val oldTx = translationX; val oldTy = translationY
        val oldRx = rangeX; val oldRy = rangeY; val oldEx = extentX; val oldEy = extentY
        val oldAx = atX; val oldAy = atY
        this.vertical = vertical
        isVerticalScrollBarEnabled = vertical
        isHorizontalScrollBarEnabled = !vertical
        val strip = minOf(if (vertical) w else h, stripThickness(vertical))
        sizeOverlayView(this, if (vertical) strip else w, if (vertical) h else strip)
        place(view, s)
        rangeX = if (!vertical) (s.maxX - s.minX + w).roundToInt() else 0
        rangeY = if (vertical) (s.maxY - s.minY + h).roundToInt() else 0
        extentX = if (!vertical) w else 0
        extentY = if (vertical) h else 0
        atX = (s.at(true) - s.minX).roundToInt(); atY = (s.at(false) - s.minY).roundToInt()
        return oldV != vertical || oldW != width || oldH != height || oldTx != translationX || oldTy != translationY ||
            oldRx != rangeX || oldRy != rangeY || oldEx != extentX || oldEy != extentY || oldAx != atX || oldAy != atY
    }

    fun place(view: ExactView, s: Scrolling.Scroller) {
        val tx = if (vertical && view.layoutDirection != View.LAYOUT_DIRECTION_RTL) {
            view.left + s.port.right - width
        } else {
            view.left + s.port.left
        }
        val ty = if (vertical) view.top + s.port.top else view.top + s.port.bottom - height
        if (translationX != tx) translationX = tx
        if (translationY != ty) translationY = ty
    }
}

internal fun sizeOverlayView(v: View, width: Int, height: Int) {
    if (v.width == width && v.height == height) return
    v.measure(View.MeasureSpec.makeMeasureSpec(width, View.MeasureSpec.EXACTLY),
        View.MeasureSpec.makeMeasureSpec(height, View.MeasureSpec.EXACTLY))
    v.layout(0, 0, width, height)
}
