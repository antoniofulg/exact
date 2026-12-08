package dev.exact.canvas

import android.app.Activity
import android.content.Context
import android.graphics.Insets
import android.graphics.Rect
import android.graphics.RenderNode
import android.view.View
import android.view.WindowInsets
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

/** LLP 1123 D15: a hosted view is given the window's insets as it meets them, through its own dispatch. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31], manifest = Config.NONE)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class HostedInsetsTest {
    // A 1080 by 2400 window with a 120-pixel status bar, a 60-pixel navigation bar and an 800-pixel keyboard
    // Lazily, so the Android 10 case, which has no typed insets, never builds it
    private val window by lazy {
        WindowInsets.Builder()
            .setInsets(WindowInsets.Type.statusBars(), Insets.of(0, 120, 0, 0))
            .setInsets(WindowInsets.Type.navigationBars(), Insets.of(0, 0, 0, 60))
            .setInsets(WindowInsets.Type.ime(), Insets.of(0, 0, 0, 800))
            .build()
    }

    @Test fun aViewIsGivenTheBandsItLiesIn() {
        val bars = WindowInsets.Type.systemBars()
        // Across the top: the status bar's whole band, none of the navigation bar's
        val top = HostedInsets.of(window, Rect(0, 0, 1080, 600), 1080, 2400)
        assertEquals(Insets.of(0, 120, 0, 0), top.getInsets(bars))
        // Each bar its own: the navigation bar has no part of the status bar's top
        assertEquals(Insets.of(0, 120, 0, 0), top.getInsets(WindowInsets.Type.statusBars()))
        assertEquals(Insets.NONE, top.getInsets(WindowInsets.Type.navigationBars()))
        // 50 pixels down: 70 of the status bar's 120
        assertEquals(Insets.of(0, 70, 0, 0), HostedInsets.of(window, Rect(0, 50, 1080, 650), 1080, 2400).getInsets(bars))
        // In the middle: none of either bar, and 200 of the keyboard where it reaches 1800 to the window's 1600 from the top
        val middle = HostedInsets.of(window, Rect(0, 1000, 1080, 1800), 1080, 2400)
        assertEquals(Insets.NONE, middle.getInsets(bars))
        assertEquals(Insets.of(0, 0, 0, 200), middle.getInsets(WindowInsets.Type.ime()))
    }

    @Test fun theMaximumInsetsMoveWithThem() {
        // In the middle the status bar is none of the view's, even ignoring its visibility
        val middle = HostedInsets.of(window, Rect(0, 1000, 1080, 1800), 1080, 2400)
        assertEquals(Insets.NONE, middle.getInsetsIgnoringVisibility(WindowInsets.Type.statusBars()))
    }

    @Test @Config(sdk = [29]) fun onAndroid10ItInsetsTheSystemWindow() {
        @Suppress("DEPRECATION")
        val window = WindowInsets.Builder().setSystemWindowInsets(Insets.of(0, 120, 0, 60)).build()
        @Suppress("DEPRECATION")
        val top = HostedInsets.of(window, Rect(0, 50, 1080, 650), 1080, 2400).systemWindowInsets
        assertEquals(Insets.of(0, 70, 0, 0), top)
    }

    @Test fun theViewsOwnListenerSeesThemAndKeepsItsReturn() {
        val view = View(RuntimeEnvironment.getApplication())
        var seen: Insets? = null
        view.setOnApplyWindowInsetsListener { _, insets -> seen = insets.getInsets(WindowInsets.Type.systemBars()); WindowInsets.CONSUMED }
        val returned = HostedInsets.dispatch(view, window, Rect(0, 2000, 1080, 2400), 1080, 2400)
        assertEquals(Insets.of(0, 0, 0, 60), seen)
        assertEquals(WindowInsets.CONSUMED, returned)
    }

    @Test fun nativesDispatchesWindowInsetsPerHostedViewFrameAndUpdatesOnScroll() {
        val controller = Robolectric.buildActivity(Activity::class.java).create()
        val activity = controller.get()
        activity.requestWindowFeature(android.view.Window.FEATURE_NO_TITLE)
        controller.start().resume()
        val received = ArrayList<Pair<Insets, Insets>>()
        lateinit var hostedView: View
        val module = object : NativeModule {
            override fun create(context: Context, props: JSONObject): View = View(context).apply {
                hostedView = this
                setOnApplyWindowInsetsListener { _, insets ->
                    received.add(
                        insets.getInsets(WindowInsets.Type.systemBars()) to
                            insets.getInsets(WindowInsets.Type.ime()),
                    )
                    WindowInsets.CONSUMED
                }
            }
            override fun update(view: View, props: JSONObject) {}
        }
        val layer = Natives(activity, { File(".") }, mapOf("map" to module))
        val graph = PaintedOrigins()
        activity.setContentView(layer)
        layer.origins = graph
        layer.ensure(2, 2, 1080, 600, """{"module":"map","props":"{}"}""", 0)
        val decor = activity.window.decorView
        val exact = View.MeasureSpec.EXACTLY
        decor.measure(View.MeasureSpec.makeMeasureSpec(1080, exact), View.MeasureSpec.makeMeasureSpec(2400, exact))
        decor.layout(0, 0, 1080, 2400)
        val origin = IntArray(2).also(layer::getLocationInWindow)
        assertEquals(0, origin[1])
        val scroller = RenderNode("scroll").apply { setPosition(0, 0, 1080, 2400) }
        graph.record(null, listOf(PaintedOrigins.Placement(scroller, 0f, 0f)))
        graph.record(scroller, listOf(PaintedOrigins.Placement(layer.node(2)!!, 0f, 0f)))

        // Dispatched at window top: receives full status bar and none of the bottom navigation bar or IME.
        layer.dispatchApplyWindowInsets(window)
        assertEquals(listOf(Insets.of(0, 120, 0, 0) to Insets.NONE), received)

        // Equal WindowInsets delivered again does not clear cached state or re-dispatch
        val sameWindow = WindowInsets.Builder(window).build()
        layer.dispatchApplyWindowInsets(sameWindow)
        assertEquals(1, received.size)

        // Idle pre-draw with unchanged frame does not re-dispatch.
        layer.placeFrames()
        assertEquals(1, received.size)

        // Scrolling 50px down moves the view to y=50..650: 70px of status bar remains.
        graph.translate(scroller, 0f, 50f)
        layer.placeFrames()
        assertEquals(Insets.of(0, 70, 0, 0) to Insets.NONE, received.last())
        assertEquals(2, received.size)

        // Moving into the clear middle band dispatches NONE once; further scrolling inside the clear band does not re-dispatch.
        graph.translate(scroller, 0f, 300f)
        layer.placeFrames()
        assertEquals(Insets.NONE to Insets.NONE, received.last())
        assertEquals(3, received.size)
        graph.translate(scroller, 0f, 500f)
        layer.placeFrames()
        graph.translate(scroller, 0f, 700f)
        layer.placeFrames()
        assertEquals(3, received.size)

        // Moving to y=1200..1800 overlaps 200px of the 800px IME.
        graph.translate(scroller, 0f, 1200f)
        layer.placeFrames()
        assertEquals(Insets.NONE to Insets.of(0, 0, 0, 200), received.last())
        assertEquals(4, received.size)
        assertEquals(layer, hostedView.parent)
    }
}
