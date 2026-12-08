package dev.exact.canvas

import android.app.Activity
import android.view.MotionEvent
import android.view.View
import android.widget.FrameLayout
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.annotation.LooperMode
import org.robolectric.shadow.api.Shadow

/** Physical touching state and window-level `isPrimary` tracking across split and queued contacts. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31], manifest = Config.NONE, shadows = [PrimaryTouchTest.Thread::class, PrimaryTouchTest.Host::class])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@LooperMode(LooperMode.Mode.PAUSED)
class PrimaryTouchTest {
    @Implements(Owner::class, isInAndroidSdk = false)
    class Thread {
        val touches = ArrayList<Int>()
        val heard = ArrayList<String>()
        val touchTools = ArrayList<Pair<Int, Int>>()
        val fingerTools = ArrayList<Pair<Int, Int>>()
        val touching = ArrayList<Boolean>()
        val touchingTools = ArrayList<Int>()
        val answers = ArrayDeque<(IntArray) -> Unit>()
        @Implementation fun __constructor__(hwbuf: Boolean, fast: Boolean, priority: Int, intent: (String) -> String?) {}
        @Implementation fun under(x: Float, y: Float, tool: Int, done: (IntArray, Long) -> Unit) { answers.addLast { done(it, 0L) } }
        @Implementation fun touch(action: Int, x: Float, y: Float, tool: Int, waitMs: Long, at: Long, history: MotionEvent?, released: ((IntArray) -> Unit)?, paired: Paired?, crossing: Int, crossingSample: Int): Boolean {
            touches.add(action)
            heard.add("touch $action")
            touchTools.add(action to tool)
            return false
        }
        @Implementation fun finger(action: Int, id: Int, x: Float, y: Float, tool: Int, at: Long, peer: Int, peerX: Float, peerY: Float, waitMs: Long, paired: Paired?): Boolean {
            fingerTools.add(action to tool)
            return false
        }
        @Implementation fun touching(on: Boolean, tool: Int) { touching.add(on); if (on) touchingTools.add(tool) }
        @Implementation fun hover(x: Float, y: Float, pen: Boolean, left: Boolean, at: Long) { heard.add(if (left) "hover left" else "hover ${x.toInt()}") }
        @Implementation fun scrolled(id: Int, dx: Float, dy: Float, rev: Int, seq: Int): Int = seq
        @Implementation fun answer(waitMs: Long, f: () -> Unit): Boolean = false
        @Implementation fun call(f: () -> Unit) = f()
        @Implementation fun input() {}
        @Implementation fun held(on: Boolean) {}
        @Implementation fun running(on: Boolean) {}
        @Implementation fun timerReader(view: Any) {}
        @Implementation fun timerReport(view: Any, scrolling: Boolean, sampling: Boolean, applied: Long, began: Long, ended: Long) {}
    }

    @Implements(Native::class, isInAndroidSdk = false)
    class Host {
        companion object {
            @JvmStatic @Implementation fun __staticInitializer__() {}
            @JvmStatic @Implementation fun scrollDrag(id: Int, ended: Boolean, vx: Float, vy: Float, rest: Boolean, restX: Float, restY: Float, flings: Boolean) {}
            @JvmStatic @Implementation fun flingEnded(id: Int) {}
        }
    }

    private lateinit var activity: Activity
    private lateinit var view: ExactView
    private lateinit var thread: Thread
    private var time = 0L

    @Before fun setUp() {
        activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        activity.intent.putExtra("warm", "0")
        view = ExactView(activity, false) {}
        activity.setContentView(FrameLayout(activity).also { it.addView(view, FrameLayout.LayoutParams(400, 800)) })
        val owner = Owner(false, false, 0) { null }
        thread = Shadow.extract(owner)
        view.owner = owner
        view.ownerStarted(true)
    }

    private fun scroller(id: Int, offset: Float, max: Float = 500f) =
        intArrayOf(id, 2, 0, 0, offset.toBits(), 0, max.toBits(), 0, 0, 400f.toBits(), 800f.toBits())

    private fun reply(vararg scrollers: IntArray) =
        intArrayOf(0, scrollers.size, 0) + scrollers.fold(IntArray(0)) { a, s -> a + s }

    private fun answer(words: IntArray) = thread.answers.removeFirst()(words)

    private fun touch(action: Int, vararg fingers: Pair<Float, Float>, index: Int = 0, ids: IntArray? = null) {
        val props = Array(fingers.size) { k -> MotionEvent.PointerProperties().apply { id = ids?.get(k) ?: k; toolType = MotionEvent.TOOL_TYPE_FINGER } }
        val coords = Array(fingers.size) { k -> MotionEvent.PointerCoords().apply { x = fingers[k].first; y = fingers[k].second } }
        val e = MotionEvent.obtain(0, time, action or (index shl MotionEvent.ACTION_POINTER_INDEX_SHIFT), fingers.size,
            props, coords, 0, 0, 1f, 1f, 0, 0, android.view.InputDevice.SOURCE_TOUCHSCREEN, 0)
        time += 10
        view.dispatchTouchEvent(e)
        e.recycle()
    }

    private fun down(y: Float) = touch(MotionEvent.ACTION_DOWN, 100f to y)
    private fun move(y: Float) = touch(MotionEvent.ACTION_MOVE, 100f to y)
    private fun up(y: Float) = touch(MotionEvent.ACTION_UP, 100f to y)

    /** A scroll takes the touch and exact2 hears its cancel with the finger still down: the reader tells exact2 of
     * the touch itself, before it routes it, until the last lift (LLP 1029.000.002 D9). */
    @Test fun exact2IsToldTheFingerIsDownUntilItLifts() {
        down(400f)
        answer(reply(scroller(1, 0f)))
        move(390f); move(370f); move(350f)
        assertEquals("the scroll took the touch", listOf(0, 2, 3), thread.touches)
        assertEquals("the finger is still down", listOf(true), thread.touching)
        up(350f)
        assertEquals(listOf(true, false), thread.touching)
    }

    @Test fun physicalTouchingSurvivesReplayOfPriorLiftWhenSecondFingerIsDown() {
        down(100f)
        up(100f)
        down(200f)
        assertEquals(listOf(true, false, true), thread.touching)
        answer(reply())
        assertEquals("replaying the first lift must not drop the second finger's replacement hold",
            listOf(true, false, true), thread.touching)
        assertEquals(listOf(0, 1, 0), thread.touches)
        answer(reply())
        up(200f)
        assertEquals(listOf(true, false, true, false), thread.touching)
    }

    @Test fun windowLevelPrimarySurvivesHiddenHeldBarAndSplitDispatch() {
        val primary = MotionEvent.TOOL_TYPE_FINGER or 0x100 or 0x200
        val secondary = MotionEvent.TOOL_TYPE_FINGER or 0x100
        val primaryStylus = MotionEvent.TOOL_TYPE_STYLUS or 0x100 or 0x200
        val root = view.parent as FrameLayout
        val bar = Pane(activity, HashMap(), { _, _, _, _ -> }, null)
        root.addView(bar, FrameLayout.LayoutParams(400, 100))
        root.measure(View.MeasureSpec.makeMeasureSpec(400, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(800, View.MeasureSpec.EXACTLY))
        root.layout(0, 0, 400, 800)
        fun window(action: Int, vararg pts: Triple<Float, Float, Int>, index: Int = 0, ids: IntArray? = null) {
            val props = Array(pts.size) { k -> MotionEvent.PointerProperties().apply { id = ids?.get(k) ?: k; toolType = pts[k].third } }
            val coords = Array(pts.size) { k -> MotionEvent.PointerCoords().apply { x = pts[k].first; y = pts[k].second } }
            val e = MotionEvent.obtain(0, time, action or (index shl MotionEvent.ACTION_POINTER_INDEX_SHIFT), pts.size,
                props, coords, 0, 0, 1f, 1f, 0, 0, android.view.InputDevice.SOURCE_TOUCHSCREEN, 0)
            time += 10
            view.fingers.inWindow(e) { root.dispatchTouchEvent(e) }
            e.recycle()
        }
        val f0 = Triple(100f, 50f, MotionEvent.TOOL_TYPE_FINGER)
        val f1 = Triple(100f, 400f, MotionEvent.TOOL_TYPE_FINGER)
        val s2 = Triple(200f, 400f, MotionEvent.TOOL_TYPE_STYLUS)
        // Finger 0 lands on the top bar, then an app update hides the bar while Finger 0 stays down.
        window(MotionEvent.ACTION_DOWN, f0)
        bar.visibility = View.INVISIBLE
        // Finger 1 lands on the page: Android splits it to ACTION_DOWN for ExactView, but window-level sees Finger 0.
        window(MotionEvent.ACTION_POINTER_DOWN, f0, f1, index = 1)
        assertEquals(listOf(0 to secondary), thread.touchTools)
        answer(reply())
        // Stylus lands while both fingers are held: distinct tool type is still primary.
        window(MotionEvent.ACTION_POINTER_DOWN, f0, f1, s2, index = 2)
        assertEquals(listOf(0 to primaryStylus), thread.fingerTools)
        window(MotionEvent.ACTION_POINTER_UP, f0, f1, s2, index = 2)
        window(MotionEvent.ACTION_POINTER_UP, f0, f1, index = 1)
        window(MotionEvent.ACTION_UP, f0)
        // Once all fingers lift, a fresh finger down on the page is primary.
        thread.touchTools.clear()
        window(MotionEvent.ACTION_DOWN, f1)
        assertEquals(listOf(0 to primary), thread.touchTools)
        answer(reply())
        window(MotionEvent.ACTION_UP, f1)
    }

    @Test fun queuedPageDownsPast64KeepArrivalTimePrimaryStatus() {
        val primary = MotionEvent.TOOL_TYPE_FINGER or 0x100 or 0x200
        val secondary = MotionEvent.TOOL_TYPE_FINGER or 0x100
        // Initial down starts an unanswered hit test (`waiting = true`).
        down(100f); up(100f)
        // First queued down arrives while another finger is held at the window level (split to ACTION_DOWN for ExactView).
        val winProps = Array(2) { k -> MotionEvent.PointerProperties().apply { id = k; toolType = MotionEvent.TOOL_TYPE_FINGER } }
        val winCoords = arrayOf(
            MotionEvent.PointerCoords().apply { x = 100f; y = 50f },
            MotionEvent.PointerCoords().apply { x = 100f; y = 200f },
        )
        val win = MotionEvent.obtain(0, time, MotionEvent.ACTION_POINTER_DOWN or (1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT),
            2, winProps, winCoords, 0, 0, 1f, 1f, 0, 0, android.view.InputDevice.SOURCE_TOUCHSCREEN, 0)
        val splitProps = arrayOf(MotionEvent.PointerProperties().apply { id = 1; toolType = MotionEvent.TOOL_TYPE_FINGER })
        val splitCoords = arrayOf(MotionEvent.PointerCoords().apply { x = 100f; y = 200f })
        val split = MotionEvent.obtain(0, time, MotionEvent.ACTION_DOWN, 1, splitProps, splitCoords,
            0, 0, 1f, 1f, 0, 0, android.view.InputDevice.SOURCE_TOUCHSCREEN, 0)
        time += 10
        view.fingers.inWindow(win) { view.dispatchTouchEvent(split) }
        win.recycle(); split.recycle()
        touch(MotionEvent.ACTION_UP, 100f to 200f, ids = intArrayOf(1))
        // Queue 65 more primary taps (130 more events; total 133 queued, under the 240-event cap).
        repeat(65) { down(250f); up(250f) }
        while (thread.answers.isNotEmpty()) answer(reply())
        val downs = thread.touchTools.filter { it.first == 0 }.map { it.second }
        assertEquals(67, downs.size)
        assertEquals(primary, downs[0])
        assertEquals("65 later queued downs must not evict the first queued down's secondary status", secondary, downs[1])
        assertTrue(downs.drop(2).all { it == primary })
    }

    /** A touchpad names its pointer a finger, from a mouse's source. Its click comes down with a button pressed and is
     * the mouse ([tool]) through its release, which carries none, so the release leaves the hover where it is. A swipe
     * comes down with no button and stays a finger. A drawing tablet's pen, from a mouse's source too, stays a pen. */
    @Test fun aTouchpadsClickIsTheMouseToItsReleaseAndItsSwipeAndATabletsPenStayWhatTheyAre() {
        val tablet = android.view.InputDevice.SOURCE_MOUSE or android.view.InputDevice.SOURCE_STYLUS
        fun tap(buttons: Int, tool: Int = MotionEvent.TOOL_TYPE_FINGER, source: Int = android.view.InputDevice.SOURCE_MOUSE) {
            for (action in listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP)) {
                val props = arrayOf(MotionEvent.PointerProperties().apply { id = 0; toolType = tool })
                val coords = arrayOf(MotionEvent.PointerCoords().apply { x = 100f; y = 400f })
                val pressed = if (action == MotionEvent.ACTION_DOWN) buttons else 0
                val e = MotionEvent.obtain(0, time, action, 1, props, coords, 0, pressed, 1f, 1f, 0, 0, source, 0)
                time += 10
                view.dispatchTouchEvent(e)
                e.recycle()
                if (action == MotionEvent.ACTION_DOWN) answer(reply())
            }
        }
        tap(MotionEvent.BUTTON_PRIMARY)
        tap(0)
        tap(0, MotionEvent.TOOL_TYPE_STYLUS, tablet)
        val (mouse, finger, pen) = Triple(MotionEvent.TOOL_TYPE_MOUSE, MotionEvent.TOOL_TYPE_FINGER, MotionEvent.TOOL_TYPE_STYLUS)
        assertEquals(
            listOf(0 to mouse, 1 to mouse, 0 to finger, 1 to finger, 0 to pen, 1 to pen),
            thread.touchTools.map { (action, tool) -> action to (tool and 0xff) },
        )
        assertEquals("exact2 is told what touched at each down", listOf(mouse, finger, pen), thread.touchingTools)
    }

    /** A mouse clicks and moves on before exact2 answers the click's down: its release, which [Contacts] holds for that
     * answer, is heard before the hover that came after it, so the mouse hovers where it went. */
    @Test fun aHoverAfterAReleaseHeldForTheDownsAnswerIsHeardAfterIt() {
        fun mouse(action: Int, x: Float, buttons: Int = 0) {
            val props = arrayOf(MotionEvent.PointerProperties().apply { id = 0; toolType = MotionEvent.TOOL_TYPE_MOUSE })
            val coords = arrayOf(MotionEvent.PointerCoords().apply { this.x = x; y = 400f })
            val e = MotionEvent.obtain(0, time, action, 1, props, coords, 0, buttons, 1f, 1f, 0, 0,
                android.view.InputDevice.SOURCE_MOUSE, 0)
            time += 10
            if (e.isHover) view.dispatchGenericMotionEvent(e) else view.dispatchTouchEvent(e)
            e.recycle()
        }
        mouse(MotionEvent.ACTION_DOWN, 100f, MotionEvent.BUTTON_PRIMARY)
        mouse(MotionEvent.ACTION_UP, 100f)
        mouse(MotionEvent.ACTION_HOVER_ENTER, 200f)
        mouse(MotionEvent.ACTION_HOVER_MOVE, 250f)
        assertEquals("the release and the hover wait for the answer", listOf("touch 0"), thread.heard)
        answer(reply())
        assertEquals(listOf("touch 0", "touch 1", "hover 200", "hover 250"), thread.heard)
        // Answered, a hover is heard at once.
        mouse(MotionEvent.ACTION_HOVER_EXIT, 250f)
        assertEquals("hover left", thread.heard.last())
    }
}
