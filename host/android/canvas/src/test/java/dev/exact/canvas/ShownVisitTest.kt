package dev.exact.canvas

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Handler
import android.os.Looper
import android.widget.FrameLayout
import java.io.File
import java.nio.IntBuffer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.util.ReflectionHelpers
import org.robolectric.util.ReflectionHelpers.callInstanceMethod

/** A push that arrives in front is compared with the visit in the frame on screen (LLP 1133.004 §9 P5): the visit of a
 * stream counts once the frame that draws it is handed to the compositor, not when the reader takes it or draws it.
 * Robolectric draws no frames, so [frame] runs a window's frame as `ViewRootImpl` does: pre-draw, the frame's commit
 * callbacks taken, the window's draw, and the commit. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], manifest = Config.NONE, shadows = [
    NativesWindowFrameRateTest.Host::class, NativesWindowFrameRateTest.Wrapped::class,
    NativesReloadTest.Texture::class, NativesReloadTest.Copy::class,
])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ShownVisitTest {
    private val canvas = Canvas(Bitmap.createBitmap(8, 8, Bitmap.Config.ARGB_8888))

    @Test fun aStreamHeldForItsPlatformViewsDoesNotShowItsVisit() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val owner = Owner(false, false, 0) { "0" }
        val reader = attached(activity, owner)
        val natives = Natives(activity, { File(".") }, emptyMap())
        // A canvas presented as a SurfaceView, with no snapshot copied yet: a paint that may cover it waits for one
        // ([Natives.prepare]).
        natives.ensure(7, 3, 8, 8, "{}", 0, fullWindow = true)
        val element = ReflectionHelpers.getField<Map<Int, Any>>(natives, "elements")[7]!!
        ReflectionHelpers.setField(element, "last", Bitmap.createBitmap(8, 8, Bitmap.Config.ARGB_8888))
        natives.ensure(7, 3, 8, 8, "{}", 0, fullWindow = true)
        natives.unrowed(setOf(7))
        reader.natives = natives
        try {
            owner.queue.add(Owner.Pub(1, null, false, 0, 0, 1f, null, null, null, null, visit = "/c1"))
            assertTrue(reader.publish())
            assertEquals("taken, not yet drawn", "", reader.shownVisit)
            frame(reader, draws = true)()
            assertEquals("/c1", reader.shownVisit)

            // The paint of /c2 waits for the canvas's snapshot: the screen still shows /c1's frame.
            val paint = IntBuffer.wrap(intArrayOf(28, 7, 3) + IntArray(13))
            owner.queue.add(Owner.Pub(2, paint, false, 0, 0, 1f, null, null, null, null, visit = "/c2"))
            assertFalse(reader.publish())
            frame(reader, draws = true)()
            assertEquals(1, owner.queue.size)
            assertEquals("/c1", reader.shownVisit)
        } finally {
            Setup.quietPush = false
            natives.destroyAll()
            end(owner)
        }
    }

    /** A publication that changes only the reader's retained scroll groups is drawn through the ticker, and the
     * reader's own [ExactView.onDraw] does not run: the frame's commit shows its visit all the same. Until the commit,
     * RenderThread has not handed the frame over and the screen shows the last one; a drawing into a bitmap shows
     * nothing. */
    @Test fun aVisitShowsWhenItsFrameIsHandedToTheCompositor() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val owner = Owner(false, false, 0) { "0" }
        val reader = attached(activity, owner)
        try {
            // The first paint records the reader's root, which the reader draws.
            owner.queue.add(Owner.Pub(1, IntBuffer.allocate(0), false, 0, 0, 1f, null, null, null, null, visit = "/c1"))
            assertTrue(reader.publish())
            val first = frame(reader, draws = true)
            assertEquals("drawn, not yet handed over", "", reader.shownVisit)
            first()
            assertEquals("/c1", reader.shownVisit)

            // The next keeps that root.
            shadowOf(reader).clearWasInvalidated()
            owner.queue.add(Owner.Pub(2, IntBuffer.allocate(0), false, 0, 0, 1f, null, null, null, null, visit = "/c2"))
            assertTrue(reader.publish())
            assertFalse("the root is retained: only the ticker draws", shadowOf(reader).wasInvalidated())
            val ticked = frame(reader, draws = false)
            assertEquals("drawn, not yet handed over", "/c1", reader.shownVisit)
            ticked()
            assertEquals("/c2", reader.shownVisit)

            // Drawn into a bitmap, /c3 is on no screen; the reader asks for a frame, which shows it.
            owner.queue.add(Owner.Pub(3, IntBuffer.allocate(0), false, 0, 0, 1f, null, null, null, null, visit = "/c3"))
            assertTrue(reader.publish())
            shadowOf(reader).clearWasInvalidated()
            reader.draw(canvas)
            assertEquals("/c2", reader.shownVisit)
            assertTrue(shadowOf(reader).wasInvalidated())
            frame(reader, draws = false)()
            assertEquals("/c3", reader.shownVisit)

            // A view out of its window shows no visit, and a frame it had in flight does not bring one back.
            owner.queue.add(Owner.Pub(4, IntBuffer.allocate(0), false, 0, 0, 1f, null, null, null, null, visit = "/c4"))
            assertTrue(reader.publish())
            val late = frame(reader, draws = false)
            (reader.parent as FrameLayout).removeView(reader)
            assertEquals("", reader.shownVisit)
            late()
            assertEquals("", reader.shownVisit)
        } finally {
            Setup.quietPush = false
            end(owner)
        }
    }

    /** A reader that learns each stream's visit, in [activity]'s window. */
    private fun attached(activity: Activity, owner: Owner): ExactView {
        Setup.quietPush = true
        val reader = ExactView(activity, false) {}.also { it.started = true; it.owner = owner }
        activity.setContentView(FrameLayout(activity).also { it.addView(reader, FrameLayout.LayoutParams(8, 8)) })
        shadowOf(Looper.getMainLooper()).idle()
        return reader
    }

    /** One frame of [reader]'s window up to its commit, which the returned function runs: pre-draw, the frame's commit
     * callbacks taken as `ViewRootImpl.performDraw` takes them, and the window's draw, which with [draws] draws the
     * reader too. */
    private fun frame(reader: ExactView, draws: Boolean): () -> Unit {
        val observer = reader.viewTreeObserver
        callInstanceMethod<Boolean>(observer, "dispatchOnPreDraw")
        val commits = callInstanceMethod<java.util.ArrayList<Runnable>?>(observer, "captureFrameCommitCallbacks")
        callInstanceMethod<Unit>(observer, "dispatchOnDraw")
        if (draws) reader.draw(canvas)
        return { commits?.forEach(Runnable::run) }
    }

    private fun end(owner: Owner) {
        val handler = ReflectionHelpers.getField<Handler>(owner, "handler")
        val thread = ReflectionHelpers.getField<LooperThread>(owner, "thread")
        handler.removeCallbacksAndMessages(null)
        thread.quitSafely()
        thread.join(5000)
    }
}
