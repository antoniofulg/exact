package dev.exact.canvas

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import kotlin.math.abs
import kotlin.math.max

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31], manifest = Config.NONE)
class TouchCrossingTest {
    @Test fun crossingMatchesThePaintedFixture() {
        val rows = requireNotNull(javaClass.getResourceAsStream("/touch-crossings.tsv"))
            .bufferedReader().use { it.readLines().drop(1) }
        assertEquals(128, rows.size)
        for (row in rows) {
            val fields = row.split('\t')
            val (name, origin, slop, samples) = fields
            val (originX, originY) = point(origin)
            val points = samples.split(' ').map(::point)
            val crossing = Crossing.of(
                originX, originY, slop.toFloat(), points.size,
                { points[it].first }, { points[it].second },
            )
            val actual = crossing?.let {
                listOf(it.sampleIndex.toString(), if (it.sideways) "X" else "Y",
                    if (it.tie) "1" else "0", it.dxSign.toString(), it.dySign.toString())
            } ?: List(5) { "-" }
            assertEquals(name, fields.drop(4), actual)
        }
    }

    @Test fun crossingMatchesContactsPredicateAcrossFiniteAndNonFiniteInputs() {
        val slops = listOf(0, 1, 8, 16, 21)
        val origins = listOf(
            0f to 0f,
            100f to 400f,
            -113.5f to 47.25f,
            88f to 0f,
            52f to 52.000004f,
            Float.NaN to 400f,
            100f to Float.NaN,
            Float.NaN to Float.NaN,
        )
        val deltas = listOf(
            -30f, -21f, -16f, -8.5f, -8f, -1f, -0.0f, 0f, 1f, 8f, 8.5f, 16f, 21f, 30f,
            Float.NaN, Float.NEGATIVE_INFINITY, Float.POSITIVE_INFINITY,
        )

        for (slop in slops) {
            for ((ox, oy) in origins) {
                for (dx0 in deltas) {
                    for (dy0 in deltas) {
                        val x = if (dx0.isFinite()) ox + dx0 else dx0
                        val y = if (dy0.isFinite()) oy + dy0 else dy0
                        val c = Crossing.of(ox, oy, x, y, slop.toFloat())
                        val dx = x - ox; val dy = y - oy
                        val ax = abs(dx); val ay = abs(dy)
                        // Differential against origin/main Contacts.crossingSample and Contacts.claimed.
                        val baseCrossed = ax > slop || ay > slop
                        assertEquals("contacts crossed ($ox,$oy)->($x,$y) slop=$slop", baseCrossed, c != null)
                        if (ox.isFinite() && oy.isFinite() && x.isFinite() && y.isFinite()) {
                            assertEquals("finite decide crossed", !(max(ax, ay) <= slop), c != null)
                        }
                        if (c != null) {
                            assertEquals("sideways ($ox,$oy)->($x,$y)", ax > ay, c.sideways)
                            assertEquals("tie ($ox,$oy)->($x,$y)", ax == ay, c.tie)
                            assertEquals("dySign<0 ($ox,$oy)->($x,$y)", dy < 0f, c.dySign < 0)
                            assertEquals(if (dx > 0f) 1 else if (dx < 0f) -1 else 0, c.dxSign)
                            assertEquals(if (dy > 0f) 1 else if (dy < 0f) -1 else 0, c.dySign)
                        }
                    }
                }
            }
        }

        // Differential against origin/main Contacts.crossingSample over batched history, including NaN/Inf.
        val batches = listOf(
            listOf(100f to 100f, 108f to 100f, 109f to 100f, 90f to 100f),
            listOf(100f to 100f, 105f to 105f, 108f to 108f),
            listOf(100f to 100f, 120f to 120f, 100f to 100f),
            listOf(100f to 100f, 100f to 80f, 140f to 100f),
            listOf(100f to Float.NaN, 100f to 340f),
            listOf(Float.NaN to 100f, 140f to Float.NaN),
            listOf(Float.NaN to Float.NaN, Float.POSITIVE_INFINITY to 100f),
        )
        for (slop in listOf(0, 8, 16)) {
            for (batch in batches) {
                val baseIdx = batch.indexOfFirst { (x, y) -> abs(x - 100f) > slop || abs(y - 100f) > slop }
                val c = Crossing.of(100f, 100f, slop.toFloat(), batch.size, { batch[it].first }, { batch[it].second })
                assertEquals(baseIdx, c?.sampleIndex ?: -1)
                if (c != null) {
                    val (bx, by) = batch[baseIdx]
                    val dx = bx - 100f; val dy = by - 100f
                    assertEquals(abs(dx) > abs(dy), c.sideways)
                    assertEquals(dy < 0f, c.dySign < 0)
                }
            }
        }

        // Unordered deltas keep ax > ay = false (never award sideways when Y is NaN).
        val partialY = Crossing.of(100f, 100f, 140f, Float.NaN, 16f)
        assertNotNull(partialY)
        assertFalse(partialY!!.sideways)
        assertFalse(partialY.tie)
        assertEquals(1, partialY.dxSign)
        assertEquals(0, partialY.dySign)

        // One-axis NaN with a sub-slop finite axis does not cross slop in Crossing.of or Scrolling.decide.
        assertNull(Crossing.of(Float.NaN, 400f, 220f, 399f, 16f))
        assertNull(Crossing.of(100f, 100f, Float.NaN, 100f, 16f))
    }

    @Test fun crossingDirectionMasksAndTouchPolicyWireLayout() {
        // Wire bit positions match `host/painted/src/presenter/scrollers.rs`.
        assertEquals(1, TouchPolicy.LEFT)
        assertEquals(2, TouchPolicy.RIGHT)
        assertEquals(4, TouchPolicy.UP)
        assertEquals(8, TouchPolicy.DOWN)
        assertEquals(3, TouchPolicy.X)
        assertEquals(12, TouchPolicy.Y)
        assertEquals(15, TouchPolicy.ALL)
        assertEquals(4, TouchPolicy.YIELD_SHIFT)
        assertEquals(256, TouchPolicy.SHEET)
        assertEquals(512, TouchPolicy.SHEET_UP)
        assertEquals(1024, TouchPolicy.SHEET_DOWN)
        assertEquals(2048, TouchPolicy.NESTED_SHEET)
        assertEquals(4096, TouchPolicy.ARRANGE)
        assertEquals(8192, TouchPolicy.PINCHES)

        // Pointer Events physical scroll directions: finger right (+dx) = pan-left, left (-dx) = pan-right,
        // down (+dy) = pan-up, up (-dy) = pan-down; diagonal ties resolve vertically.
        assertEquals(TouchPolicy.LEFT, Crossing.of(100f, 100f, 140f, 100f, 16f)!!.directionMask())
        assertEquals(TouchPolicy.RIGHT, Crossing.of(100f, 100f, 60f, 100f, 16f)!!.directionMask())
        assertEquals(TouchPolicy.UP, Crossing.of(100f, 100f, 100f, 140f, 16f)!!.directionMask())
        assertEquals(TouchPolicy.DOWN, Crossing.of(100f, 100f, 100f, 60f, 16f)!!.directionMask())
        val tie = Crossing.of(100f, 100f, 140f, 60f, 16f)!!
        assertEquals(TouchPolicy.DOWN, tie.directionMask())
        assertEquals(TouchPolicy.LEFT, tie.onAxes(TouchPolicy.X, 16f)!!.directionMask())
        val partialY = Crossing.of(100f, 100f, 140f, Float.NaN, 16f)!!
        assertEquals(0, partialY.directionMask())
        assertNull(partialY.onAxes(TouchPolicy.X, 16f))

        val policy = TouchPolicy.decode(
            TouchPolicy.LEFT or TouchPolicy.yieldsOf(TouchPolicy.LEFT) or TouchPolicy.SHEET_DOWN or
                TouchPolicy.NESTED_SHEET or TouchPolicy.ARRANGE or TouchPolicy.PINCHES,
        )
        assertEquals(TouchPolicy.LEFT, policy.claims)
        assertEquals(TouchPolicy.LEFT, policy.yields)
        assertFalse(policy.sheet)
        assertFalse(policy.sheetUp)
        assertTrue(policy.sheetDown)
        assertTrue(policy.hasNestedSheet)
        assertTrue(policy.arrange)
        assertTrue(policy.pinches)
        assertTrue(policy.anyClaim)
        val cleared = policy.withoutClaims()
        assertFalse(cleared.anyClaim)
        assertTrue(cleared.hasNestedSheet)
        assertTrue(cleared.arrange)
        assertTrue(cleared.pinches)
    }

    @Test fun touchPolicyDecidesDirectionalClaimsRulePAndHostedYields() {
        val right = Crossing.of(100f, 100f, 140f, 100f, 16f)!! // finger right -> pan-left
        val left = Crossing.of(100f, 100f, 60f, 100f, 16f)!!   // finger left -> pan-right
        val down = Crossing.of(100f, 100f, 100f, 140f, 16f)!!  // finger down -> pan-up
        val up = Crossing.of(100f, 100f, 100f, 60f, 16f)!!     // finger up -> pan-down

        // `touch-action: pan-right pan-y` claims LEFT (finger right) and allows RIGHT, UP, DOWN.
        val panRightPanY = TouchPolicy.decode(TouchPolicy.LEFT or TouchPolicy.yieldsOf(TouchPolicy.LEFT))
        assertEquals(TouchPolicy.DECIDE_THEIRS, panRightPanY.decideScroll(right, true, true, false))
        assertEquals(TouchPolicy.DECIDE_HORIZONTAL, panRightPanY.decideScroll(left, true, true, false))
        assertEquals(TouchPolicy.DECIDE_VERTICAL, panRightPanY.decideScroll(down, true, true, false))
        assertEquals(TouchPolicy.DECIDE_VERTICAL, panRightPanY.decideScroll(up, true, true, false))

        // Rule P: permitted direction with no scroller on that axis stays WATCHING; perpendicular
        // past slop begins that axis's scroll when permitted and latches Exact when blocked.
        assertEquals(TouchPolicy.DECIDE_WATCH, panRightPanY.decideScroll(left, false, true, false))
        val diagUpLeft = Crossing.of(100f, 100f, 60f, 70f, 16f)!! // ax=40 > ay=30 > 16; primary RIGHT, other DOWN
        assertEquals(TouchPolicy.DECIDE_VERTICAL, panRightPanY.decideScroll(diagUpLeft.onAxes(TouchPolicy.Y, 16f)!!, false, true, false))
        val panRightPanUp = TouchPolicy.decode(TouchPolicy.LEFT or TouchPolicy.DOWN)
        assertEquals(TouchPolicy.DECIDE_THEIRS, panRightPanUp.decideScroll(diagUpLeft.onAxes(TouchPolicy.Y, 16f)!!, false, true, false))

        // Shared nested sheet yields sheet-only vertical claims while Exact directional vertical claims still block.
        val sheetPlusExactDown = TouchPolicy.decode(TouchPolicy.DOWN or TouchPolicy.SHEET_DOWN or TouchPolicy.NESTED_SHEET)
        assertEquals(TouchPolicy.DECIDE_THEIRS, sheetPlusExactDown.decideScroll(up, false, true, true))
        assertEquals(TouchPolicy.DECIDE_VERTICAL, sheetPlusExactDown.decideScroll(down, false, true, true))
        assertEquals(TouchPolicy.DECIDE_THEIRS, sheetPlusExactDown.decideScroll(down, false, true, false))

        // Mixed hard + yieldable claims on X: hard RIGHT beats DRAG_HORIZONTAL, soft LEFT yields to it.
        val mixedX = TouchPolicy.decode(TouchPolicy.X or TouchPolicy.yieldsOf(TouchPolicy.LEFT))
        assertFalse(mixedX.claimsHosted(right, true, NativeModule.DRAG_HORIZONTAL))
        assertTrue(mixedX.claimsHosted(left, true, NativeModule.DRAG_HORIZONTAL))
        assertTrue(mixedX.claimsHosted(right, false, 0))

        // Non-finite Y crossing never starts a vertical scroll and preserves vertical claims.
        val nanY = Crossing.of(100f, 100f, 140f, Float.NaN, 16f)!!
        assertEquals(TouchPolicy.DECIDE_WATCH, TouchPolicy.NONE.decideScroll(nanY, false, true, false))
        assertEquals(TouchPolicy.DECIDE_THEIRS, TouchPolicy.decode(TouchPolicy.Y).decideScroll(nanY, true, true, false))
    }

    private fun point(field: String): Pair<Float, Float> {
        val (x, y) = field.split(',')
        return x.toFloat() to y.toFloat()
    }
}
