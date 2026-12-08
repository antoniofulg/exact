package dev.exact.canvas

import android.graphics.Insets
import android.view.WindowInsets
import android.view.WindowInsetsAnimation
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.util.ReflectionHelpers

/** LLP 1123 D7: the keyboard's inset animation tells its depth each frame while the keyboard moves, and its end. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31], manifest = Config.NONE, shadows = [ScrollTouchTest.Thread::class, ScrollTouchTest.Host::class])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class KeyboardProgressTest {
    @Test fun eachFrameOfTheKeyboardsAnimationIsToldAndItsEnd() {
        val told = mutableListOf<Int>()
        val progress = KeyboardProgress { told += it }
        val keyboard = WindowInsetsAnimation(WindowInsets.Type.ime(), null, 250)
        val bars = WindowInsetsAnimation(WindowInsets.Type.systemBars(), null, 250)
        val at = { depth: Int -> WindowInsets.Builder().setInsets(WindowInsets.Type.ime(), Insets.of(0, 0, 0, depth)).build() }
        // Halfway and then whole, as the frames run; the insets go on to the subtree unchanged
        assertEquals(at(150), progress.onProgress(at(150), mutableListOf(keyboard)))
        progress.onProgress(at(300), mutableListOf(keyboard))
        // An animation of the system bars alone says nothing of the keyboard
        progress.onProgress(at(300), mutableListOf(bars))
        progress.onEnd(bars)
        progress.onEnd(keyboard)
        assertEquals(listOf(150, 300, -1), told)
    }

    @Test fun dismissPaddingDecodesInSaidAndLeadsInteractiveDismissalWithoutJump() {
        // Quarter-point padding (44.25 pt -> 177) survives Scrolling.SAID and decodes cleanly
        val encoded = (Dismissal.INTERACTIVE shl 6) or (177 shl 16)
        assertEquals(encoded, encoded and Scrolling.SAID)
        val scroller = Scrolling.Scroller(1).apply { flags = encoded }
        assertEquals(Dismissal.INTERACTIVE, scroller.dismiss)
        assertEquals(44.25f, scroller.dismissPadding, 0.001f)

        // Dismissal triggers at rootHeight - ime - padding and leads the keyboard top smoothly
        val activity = Robolectric.buildActivity(android.app.Activity::class.java).setup().get()
        activity.intent.putExtra("warm", "0")
        val view = ExactView(activity, false) {}
        val root = android.widget.FrameLayout(activity).also {
            it.addView(view, android.widget.FrameLayout.LayoutParams(400, 1000))
        }
        activity.setContentView(root)
        view.owner = Owner(false, false, 0) { null }
        view.ownerStarted(true)
        view.rootView.layout(0, 0, 400, 1000)
        view.layout(0, 0, 400, 1000)

        val bottoms = mutableListOf<Int>()
        val controller = java.lang.reflect.Proxy.newProxyInstance(
            javaClass.classLoader,
            arrayOf(android.view.WindowInsetsAnimationController::class.java),
        ) { _, m, args ->
            when (m.name) {
                "isReady" -> true
                "getShownStateInsets" -> Insets.of(0, 0, 0, 300)
                "getHiddenStateInsets" -> Insets.NONE
                "getCurrentInsets" -> Insets.NONE
                "setInsetsAndAlpha" -> { bottoms += (args[0] as Insets).bottom; null }
                else -> if (m.returnType == Boolean::class.javaPrimitiveType) false else null
            }
        }
        val dismissal = Dismissal(view)
        val control = ReflectionHelpers.getField<Any>(dismissal, "control")
        val rootHeight = view.rootView.height.toFloat()
        val loc = IntArray(2).also { view.getLocationInWindow(it) }
        val viewY = { windowY: Float -> windowY - loc[1] }
        dismissal.began(Dismissal.INTERACTIVE, 50f)
        ReflectionHelpers.setField(control, "held", controller)
        // Finger 50px above keyboard top (rootHeight - 300): bottom stays 300 with zero jump
        dismissal.moved(viewY(rootHeight - 350f))
        // Finger moves down 100px: keyboard bottom lowers to 200
        dismissal.moved(viewY(rootHeight - 250f))
        // Finger moves down 300px: keyboard bottom reaches 0
        dismissal.moved(viewY(rootHeight - 50f))
        assertEquals(listOf(300, 200, 0), bottoms)
        assertTrue(ReflectionHelpers.getField<Boolean>(dismissal, "following"))
        dismissal.lifted(0f)
        assertFalse(ReflectionHelpers.getField<Boolean>(dismissal, "following"))
    }
}
