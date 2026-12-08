package dev.exact.canvas

import android.os.Handler
import android.os.Looper
import android.view.WindowManager
import android.view.inspector.WindowInspector
import java.util.concurrent.CancellationException
import java.util.concurrent.FutureTask
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import org.json.JSONException
import org.json.JSONObject

/** The push tap's location (LLP 1133.004 §9 P5): Expo carries the sender's data as JSON text in FCM's `body`.
 * The top-level key wins, and another sender's body is not read. The lookup reads FCM data or a tap's intent extras. */
object PushLocation {
    fun of(data: (String) -> String?): String? {
        data("navigate")?.let { return it.takeIf { text -> text.isNotBlank() } }
        if (data("experienceId") == null && data("scopeKey") == null) return null
        val body = data("body") ?: return null
        return try {
            (JSONObject(body).opt("navigate") as? String)?.takeIf { it.isNotBlank() }
        } catch (_: JSONException) { null }
    }

    /** Whether a push that arrives in front is not shown (LLP 1133.004 §9 P5): the app opted into
     * `quiet_push_when_shown` ([Setup.quietPush]), and the tap of [navigate] opens, as it is ([Native.pushLocation]),
     * the visit in the frame on screen in the activity in use ([shownVisit]). The location is asked where the host
     * runs, then the visit on the main thread, so a visit or focus that changes while the host answers counts; within
     * [ASK_MS] in all, and a push with no answer in time is shown. */
    fun quietWhenShown(navigate: String): Boolean {
        if (!Setup.quietPush) return false
        val until = System.nanoTime() + ASK_MS * 1_000_000
        val main = Handler(Looper.getMainLooper())
        val opens = { try { Native.pushLocation(navigate) } catch (_: UnsatisfiedLinkError) { "" } }
        // With owner=0 the host runs on the main thread, and both are read there at once.
        val owner = Exact.owner
            ?: return askOn(main, ASK_MS, null, false) { opens().let { it.isNotEmpty() && it == shownVisit() } }
        val location = owner.askWithin(ASK_MS, "", opens)
        val leftMs = (until - System.nanoTime()) / 1_000_000
        return location.isNotEmpty() && leftMs > 0 &&
            askOn(main, leftMs, null, false) { shownVisit() == location }
    }

    /** The location of the visit in the frame on screen ([ExactView.shownVisit]), when the person is using the activity
     * that reads the host; "" otherwise. In use, it is Android's top resumed activity ([ExactActivity.topResumed]),
     * with the focus in one of its windows: its own, or a dialog, picker or menu of its own. Another app's window, a
     * permission prompt or the other side of a split screen takes the top; the notification shade, or a window this
     * process shows apart from the activity (a service's overlay), takes the focus. It must also have drawn the host
     * since it last started or a signed update moved its assets ([ExactActivity.resumedAndDrawn]): until then the
     * screen shows an earlier frame. Main thread. */
    private fun shownVisit(): String {
        check(Looper.myLooper() == Looper.getMainLooper()) { "shownVisit off the main thread" }
        val activity = Exact.reader?.get()?.takeIf { it.topResumed && it.resumedAndDrawn() } ?: return ""
        // Android files an activity's windows under its token: its own window and its dialogs carry it as
        // `LayoutParams.token`, and a popup or menu attached to one of those names that window's token as its
        // `applicationWindowToken`. A window apart from the activity carries neither.
        val token = activity.window.attributes.token ?: return ""
        val windows = WindowInspector.getGlobalWindowViews()
        val owned = windows.filter { (it.layoutParams as? WindowManager.LayoutParams)?.token == token }
            .mapNotNull { it.windowToken }
        val inUse = windows.any { it.hasWindowFocus() && it.applicationWindowToken in owned }
        return if (inUse) activity.view.shownVisit else ""
    }

    private const val ASK_MS = 1_000L
}

/** [f]'s answer from [handler]'s thread, waited for at most [waitMs]: [none] without one in time, or when that thread
 * ends first (its end cancels what [waiters] holds). A question not answered in time is withdrawn, so a stalled thread
 * does not run it once it resumes. On that thread [f] runs at once. */
internal fun <T> askOn(handler: Handler, waitMs: Long, waiters: MutableSet<FutureTask<*>>?, none: T, f: () -> T): T {
    if (Looper.myLooper() == handler.looper) return f()
    val task = FutureTask(f)
    waiters?.add(task)
    try {
        if (!handler.post(task)) return none
        return task.get(waitMs, TimeUnit.MILLISECONDS)
    } catch (_: TimeoutException) {
        return none
    } catch (_: CancellationException) {
        return none
    } catch (_: InterruptedException) {
        Thread.currentThread().interrupt()
        return none
    } finally {
        waiters?.remove(task)
        if (!task.isDone) {
            handler.removeCallbacks(task)
            task.cancel(false)
        }
    }
}
