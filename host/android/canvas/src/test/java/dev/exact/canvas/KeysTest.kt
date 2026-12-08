package dev.exact.canvas

import android.app.Activity
import android.content.Context
import android.hardware.input.InputManager
import android.os.Looper
import android.view.InputDevice
import android.view.KeyCharacterMap
import android.view.KeyEvent
import android.widget.EditText
import android.widget.FrameLayout
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.shadows.ShadowInputDevice
import org.robolectric.util.ReflectionHelpers
import org.robolectric.util.ReflectionHelpers.ClassParameter

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31], manifest = Config.NONE)
class KeysTest {
    private fun key(code: Int, meta: Int = 0) = KeyEvent(0, 0, KeyEvent.ACTION_DOWN, code, 0, meta)

    /** AOSP's German layout gives Q `ralt: '@'`: AltGr+Q types '@', as an `EditText` does. */
    @Test fun altGrTypesTheLayoutsThirdCharacter() {
        assertEquals('@'.code, Keys.typed('@'.code, 'q'.code, chord = false, alt = true))
        assertEquals('€'.code, Keys.typed('€'.code, 'e'.code, chord = false, alt = true))
    }

    /** A key the layout gives nothing with Alt is no character: Android's map answers 0, or the same character. */
    @Test fun altWithNoCharacterOfItsOwnTypesNothing() {
        assertEquals(0, Keys.typed(0, 'q'.code, chord = false, alt = true))
        assertEquals(0, Keys.typed('q'.code, 'q'.code, chord = false, alt = true))
    }

    @Test fun chordsAndDeadKeysTypeNothing() {
        assertEquals(0, Keys.typed('@'.code, 'q'.code, chord = true, alt = true))
        assertEquals(0, Keys.typed('c'.code, 'c'.code, chord = true, alt = false))
        assertEquals(0, Keys.typed('´'.code or KeyCharacterMap.COMBINING_ACCENT, 0, chord = false, alt = false))
    }

    @Test fun anEventTypesItsCharacterUnlessCtrlOrMetaIsHeld() {
        assertEquals('q'.code, Keys.typed(key(KeyEvent.KEYCODE_Q)))
        assertEquals('Q'.code, Keys.typed(key(KeyEvent.KEYCODE_Q, KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_LEFT_ON)))
        assertEquals(0, Keys.typed(key(KeyEvent.KEYCODE_Q, KeyEvent.META_CTRL_ON or KeyEvent.META_CTRL_LEFT_ON)))
        assertEquals(0, Keys.typed(key(KeyEvent.KEYCODE_Q, KeyEvent.META_META_ON or KeyEvent.META_META_LEFT_ON)))
    }

    /** Tab goes by name, not as U+0009, on a phone as on a TV, with or without Shift; a chord with it is Android's. */
    @Test fun tabIsNamedUnlessAChordHoldsIt() {
        val shift = KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_LEFT_ON
        for (tv in listOf(false, true)) {
            assertEquals("Tab" to "Tab", Keys.named(key(KeyEvent.KEYCODE_TAB), tv))
            assertEquals("Tab" to "Tab", Keys.named(key(KeyEvent.KEYCODE_TAB, shift), tv))
        }
        for (chord in listOf(KeyEvent.META_CTRL_ON, KeyEvent.META_ALT_ON, KeyEvent.META_META_ON)) {
            assertNull(Keys.named(key(KeyEvent.KEYCODE_TAB, chord), false))
        }
    }

    /** Arrows go by name on phones unless Ctrl, Alt or Meta is held; TVs keep their full remote mapping. */
    @Test fun arrowsAreNamedOnPhonesUnlessAChordHoldsThemAndTvKeepsItsRemoteMapping() {
        val shift = KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_LEFT_ON
        val chords = listOf(KeyEvent.META_CTRL_ON, KeyEvent.META_ALT_ON, KeyEvent.META_META_ON)
        val arrows = listOf(
            KeyEvent.KEYCODE_DPAD_UP to "ArrowUp",
            KeyEvent.KEYCODE_DPAD_DOWN to "ArrowDown",
            KeyEvent.KEYCODE_DPAD_LEFT to "ArrowLeft",
            KeyEvent.KEYCODE_DPAD_RIGHT to "ArrowRight",
        )
        for ((code, name) in arrows) {
            // Phone / tablet: unmodified and Shift are named; Ctrl, Alt and Meta stay Android's.
            assertEquals(name to name, Keys.named(key(code), false))
            assertEquals(name to name, Keys.named(key(code, shift), false))
            for (chord in chords) assertNull(Keys.named(key(code, chord), false))
            // TV: every arrow stays named as before, regardless of modifiers.
            assertEquals(name to name, Keys.named(key(code), true))
            assertEquals(name to name, Keys.named(key(code, shift), true))
            for (chord in chords) assertEquals(name to name, Keys.named(key(code, chord), true))
        }
        assertNull(Keys.named(key(KeyEvent.KEYCODE_Q), false))
        assertNull(Keys.named(key(KeyEvent.KEYCODE_Q), true))
        for (select in listOf(KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_BUTTON_SELECT)) {
            assertEquals("Select" to "Enter", Keys.named(key(select), true))
            assertNull(Keys.named(key(select), false))
            assertNull(Keys.focusDirection(key(select), true))
        }
        assertEquals(android.view.View.FOCUS_FORWARD, Keys.focusDirection(key(KeyEvent.KEYCODE_TAB), false))
        assertEquals(android.view.View.FOCUS_BACKWARD, Keys.focusDirection(key(KeyEvent.KEYCODE_TAB, shift), false))
        assertNull(Keys.focusDirection(key(KeyEvent.KEYCODE_TAB, KeyEvent.META_CTRL_ON), false))
        assertEquals(android.view.View.FOCUS_LEFT, Keys.focusDirection(key(KeyEvent.KEYCODE_DPAD_LEFT), false))
        assertNull(Keys.focusDirection(key(KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.META_ALT_ON), false))
        assertEquals(android.view.View.FOCUS_LEFT, Keys.focusDirection(key(KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.META_ALT_ON), true))
    }

    @Implements(Native::class, isInAndroidSdk = false)
    class NamedHost {
        companion object {
            val sent = ArrayList<String>()
            var onNamedKey: ((String, Boolean) -> Unit)? = null
            var onFieldAction: ((Int) -> Unit)? = null
            @JvmStatic @Implementation fun __staticInitializer__() {}
            @JvmStatic @Implementation fun fds() = intArrayOf()
            @JvmStatic @Implementation fun requests(): IntArray? = null
            @JvmStatic @Implementation fun nextDue() = -1.0
            @JvmStatic @Implementation fun fieldInput(id: Int, generation: Int, kind: Int) {}
            @JvmStatic @Implementation fun fieldFocused(id: Int, generation: Int, focused: Boolean) {}
            @JvmStatic @Implementation fun fieldSelected(id: Int, generation: Int, start: Int, end: Int) {}
            @JvmStatic @Implementation fun fieldEdited(id: Int, generation: Int, seq: Int, value: String, start: Int, end: Int, composing: Boolean) {}
            @JvmStatic @Implementation fun fieldComposing(id: Int, generation: Int, composing: Boolean, value: String) {}
            @JvmStatic @Implementation fun fieldAction(id: Int, generation: Int, action: Int) {
                sent += "fieldAction:$action"
                onFieldAction?.invoke(action)
            }
            @JvmStatic @Implementation fun namedKey(code: String, key: String, down: Boolean, repeat: Boolean, shift: Boolean) {
                sent += "$code:$key:$down:$repeat:$shift"
                onNamedKey?.invoke(code, down)
            }
        }
    }

    /** On a phone, an arrow reaches `ExactView` as `Native.namedKey`, while a focused `EditText` keeps its own arrows. */
    @Test @Config(shadows = [NamedHost::class])
    fun exactViewForwardsPhoneArrowsWhileFocusedEditTextKeepsThem() {
        NamedHost.sent.clear()
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val view = ExactView(activity, false) {}.also { it.keys = Keys(it) }
        val edit = EditText(activity).apply {
            setText("abc")
            setSelection(2)
        }
        activity.setContentView(FrameLayout(activity).apply {
            addView(view, 400, 400)
            addView(edit, 400, 100)
        })
        shadowOf(Looper.getMainLooper()).idle()
        assertTrue(edit.requestFocus())
        edit.setSelection(2)
        assertEquals(2, edit.selectionStart)
        val leftDown = KeyEvent(0, 0, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DPAD_LEFT, 0, 0)
        val leftUp = KeyEvent(0, 0, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_DPAD_LEFT, 0, 0)
        assertTrue(activity.window.decorView.dispatchKeyEvent(leftDown))
        activity.window.decorView.dispatchKeyEvent(leftUp)
        assertTrue(edit.selectionStart < 2)
        assertEquals(emptyList<String>(), NamedHost.sent)

        assertTrue(view.requestFocus())
        val rightDown = KeyEvent(0, 0, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DPAD_RIGHT, 0, 0)
        val rightUp = KeyEvent(0, 0, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_DPAD_RIGHT, 0, 0)
        assertTrue(activity.window.decorView.dispatchKeyEvent(rightDown))
        assertTrue(activity.window.decorView.dispatchKeyEvent(rightUp))
        assertEquals(
            listOf("ArrowRight:ArrowRight:true:false:false", "ArrowRight:ArrowRight:false:false:false"),
            NamedHost.sent,
        )
        NamedHost.sent.clear()
        val ctrlDown = KeyEvent(0, 0, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DPAD_RIGHT, 0, KeyEvent.META_CTRL_ON)
        activity.window.decorView.dispatchKeyEvent(ctrlDown)
        assertEquals(emptyList<String>(), NamedHost.sent)
        shadowOf(Looper.getMainLooper()).idle()
    }

    /** A release follows whether Exact accepted the press, even if Ctrl is pressed or released in between. */
    @Test @Config(shadows = [NamedHost::class])
    fun namedKeyReleaseFollowsTheAcceptedPressWhenModifiersChange() {
        NamedHost.sent.clear()
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val view = ExactView(activity, false) {}.also { it.keys = Keys(it) }
        activity.setContentView(FrameLayout(activity).apply { addView(view, 400, 400) })
        shadowOf(Looper.getMainLooper()).idle()
        assertTrue(view.requestFocus())

        for ((code, name) in listOf(KeyEvent.KEYCODE_DPAD_RIGHT to "ArrowRight", KeyEvent.KEYCODE_TAB to "Tab")) {
            // Press unmodified, hold Ctrl (including a repeat while held), then release: keyup still fires.
            NamedHost.sent.clear()
            assertTrue(view.onKeyDown(code, KeyEvent(0, 0, KeyEvent.ACTION_DOWN, code, 0, 0)))
            assertFalse(view.onKeyDown(code, KeyEvent(0, 0, KeyEvent.ACTION_DOWN, code, 1, KeyEvent.META_CTRL_ON)))
            assertTrue(view.onKeyUp(code, KeyEvent(0, 0, KeyEvent.ACTION_UP, code, 0, KeyEvent.META_CTRL_ON)))
            assertEquals(
                listOf("$name:$name:true:false:false", "$name:$name:false:false:false"),
                NamedHost.sent,
            )

            // Hold Ctrl, press key (declined), release Ctrl, then release key: no stray keyup.
            NamedHost.sent.clear()
            assertFalse(view.onKeyDown(code, KeyEvent(0, 0, KeyEvent.ACTION_DOWN, code, 0, KeyEvent.META_CTRL_ON)))
            assertFalse(view.onKeyUp(code, KeyEvent(0, 0, KeyEvent.ACTION_UP, code, 0, 0)))
            assertEquals(emptyList<String>(), NamedHost.sent)
        }
    }

    private fun deviceKey(deviceId: Int, action: Int, code: Int, meta: Int = 0) =
        KeyEvent(0, 0, action, code, 0, meta, deviceId, 0, 0, InputDevice.SOURCE_KEYBOARD)

    /** Two keyboards holding the same key each get their own keyup, and disconnecting one clears only its presses. */
    @Test @Config(shadows = [NamedHost::class])
    fun pressesAreTrackedPerDeviceAndClearedOnDisconnect() {
        NamedHost.sent.clear()
        NamedHost.onNamedKey = null
        NamedHost.onFieldAction = null
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val manager = activity.applicationContext.getSystemService(Context.INPUT_SERVICE) as InputManager
        @Suppress("DEPRECATION")
        fun addKeyboard(id: Int) {
            val device = ShadowInputDevice.makeInputDeviceNamed("Keyboard-$id")
            ReflectionHelpers.setField(device, "mId", id)
            ReflectionHelpers.setField(device, "mDescriptor", "kbd-$id")
            ReflectionHelpers.setField(device, "mSources", InputDevice.SOURCE_KEYBOARD)
            shadowOf(manager).addInputDevice(device)
        }
        addKeyboard(-1)
        addKeyboard(10)
        addKeyboard(11)
        val container = FrameLayout(activity)
        val view = ExactView(activity, false) {}.also { it.keys = Keys(it) }
        container.addView(view, 400, 400)
        activity.setContentView(container)
        shadowOf(Looper.getMainLooper()).idle()
        try {
            assertTrue(view.requestFocus())
            assertTrue(view.onKeyDown(KeyEvent.KEYCODE_DPAD_RIGHT, deviceKey(10, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DPAD_RIGHT)))
            assertTrue(view.onKeyDown(KeyEvent.KEYCODE_DPAD_RIGHT, deviceKey(11, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DPAD_RIGHT)))
            assertTrue(view.onKeyUp(KeyEvent.KEYCODE_DPAD_RIGHT, deviceKey(10, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_DPAD_RIGHT)))
            assertTrue(view.onKeyUp(KeyEvent.KEYCODE_DPAD_RIGHT, deviceKey(11, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_DPAD_RIGHT)))
            assertEquals(
                listOf(
                    "ArrowRight:ArrowRight:true:false:false",
                    "ArrowRight:ArrowRight:true:false:false",
                    "ArrowRight:ArrowRight:false:false:false",
                    "ArrowRight:ArrowRight:false:false:false",
                ),
                NamedHost.sent,
            )

            // Disconnecting keyboard 10 clears its held press while leaving keyboard 11's press intact.
            NamedHost.sent.clear()
            assertTrue(view.onKeyDown(KeyEvent.KEYCODE_DPAD_RIGHT, deviceKey(10, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DPAD_RIGHT)))
            assertTrue(view.onKeyDown(KeyEvent.KEYCODE_DPAD_RIGHT, deviceKey(11, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DPAD_RIGHT)))
            ReflectionHelpers.callInstanceMethod<Unit>(manager, "onInputDevicesChanged", ClassParameter.from(IntArray::class.java, intArrayOf(-1, 0, 11, 0)))
            shadowOf(Looper.getMainLooper()).idle()
            assertFalse(view.onKeyUp(KeyEvent.KEYCODE_DPAD_RIGHT, deviceKey(10, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_DPAD_RIGHT)))
            assertTrue(view.onKeyUp(KeyEvent.KEYCODE_DPAD_RIGHT, deviceKey(11, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_DPAD_RIGHT)))
            assertEquals(
                listOf(
                    "ArrowRight:ArrowRight:true:false:false",
                    "ArrowRight:ArrowRight:true:false:false",
                    "ArrowRight:ArrowRight:false:false:false",
                ),
                NamedHost.sent,
            )

            // Detaching the view clears held presses and unregisters the input-device listener.
            NamedHost.sent.clear()
            assertTrue(view.onKeyDown(KeyEvent.KEYCODE_DPAD_RIGHT, deviceKey(11, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DPAD_RIGHT)))
            container.removeView(view)
            assertFalse(view.onKeyUp(KeyEvent.KEYCODE_DPAD_RIGHT, deviceKey(11, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_DPAD_RIGHT)))
        } finally {
            shadowOf(manager).removeInputDevice(-1)
            shadowOf(manager).removeInputDevice(10)
            shadowOf(manager).removeInputDevice(11)
        }
    }

    /** Tab pressed in a hosted EditText delivers keyup after focus moves to ExactView, while arrows stay in the field. */
    @Test @Config(shadows = [NamedHost::class])
    fun tabFromHostedFieldDeliversKeyUpAfterFocusMovesToReader() {
        NamedHost.sent.clear()
        NamedHost.onNamedKey = null
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val view = ExactView(activity, false) {}.also { it.keys = Keys(it) }
        val fields = Fields(activity).also { it.view = view }
        view.fields = fields
        activity.setContentView(FrameLayout(activity).apply {
            addView(fields, 400, 400)
            addView(view, 400, 400)
        })
        fields.told(FieldsTest.statement(listOf(FieldsTest.Companion.Told(1, 0f, 0f, 200f, 48f, 1, value = "abc"))))
        val text = fields.text(1)!!
        shadowOf(Looper.getMainLooper()).idle()
        try {
            assertTrue(text.requestFocus())
            text.setSelection(2)
            // Arrows inside the hosted field stay in the field and do not reach Exact.
            assertTrue(activity.window.decorView.dispatchKeyEvent(deviceKey(10, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DPAD_LEFT)))
            activity.window.decorView.dispatchKeyEvent(deviceKey(10, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_DPAD_LEFT))
            assertTrue(text.selectionStart < 2)
            assertEquals(emptyList<String>(), NamedHost.sent)

            // Tab moves focus from the hosted field to ExactView (simulating a painted button taking focus).
            NamedHost.onFieldAction = { fields.blur(true) }
            assertTrue(activity.window.decorView.dispatchKeyEvent(deviceKey(10, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_TAB)))
            assertTrue("ExactView took focus after Tab left the field", view.isFocused)
            assertTrue(activity.window.decorView.dispatchKeyEvent(deviceKey(10, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_TAB, KeyEvent.META_CTRL_ON)))
            assertEquals(listOf("fieldAction:16", "Tab:Tab:false:false:false"), NamedHost.sent)

            // Tab whose focus stays in the hosted field also releases cleanly without leaking a press.
            NamedHost.sent.clear()
            NamedHost.onFieldAction = null
            assertTrue(text.requestFocus())
            assertTrue(activity.window.decorView.dispatchKeyEvent(deviceKey(10, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_TAB)))
            assertTrue(text.isFocused)
            assertTrue(activity.window.decorView.dispatchKeyEvent(deviceKey(10, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_TAB)))
            assertEquals(listOf("fieldAction:16", "Tab:Tab:false:false:false"), NamedHost.sent)

            // Declined Ctrl+Tab inside the hosted field emits no keyup even if Ctrl releases first.
            NamedHost.sent.clear()
            activity.window.decorView.dispatchKeyEvent(deviceKey(10, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_TAB, KeyEvent.META_CTRL_ON))
            activity.window.decorView.dispatchKeyEvent(deviceKey(10, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_TAB))
            assertEquals(emptyList<String>(), NamedHost.sent)
            shadowOf(Looper.getMainLooper()).idle()
        } finally {
            NamedHost.onFieldAction = null
            NamedHost.onNamedKey = null
        }
    }
}
