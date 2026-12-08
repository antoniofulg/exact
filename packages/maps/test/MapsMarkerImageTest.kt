package dev.exact.canvas

import com.google.android.gms.maps.model.LatLng
import com.google.android.gms.maps.model.Marker
import com.google.android.gms.maps.model.MarkerOptions
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadow.api.Shadow
import org.robolectric.shadows.ShadowLog
import java.io.File

/** Android Robolectric tests for `MapMarker.image` decoding, caching, anchors, zIndex, and boundaries (#3305). */
@RunWith(RobolectricTestRunner::class)
@Config(
    sdk = [31],
    manifest = Config.NONE,
    shadows = [
        MapsLifecycleTest.Engine::class,
        MapsLifecycleTest.MapSdk::class,
        MapsLifecycleTest.MarkerShadow::class,
        MapsLifecycleTest.MapSurface::class,
        MapsLifecycleTest.Updates::class,
        MapsLifecycleTest.Icons::class,
        MapsLifecycleTest.OptionsShadow::class,
    ],
    instrumentedPackages = ["com.google.android.gms.maps", "dev.exact.canvas.Native"],
)
class MapsMarkerImageTest {
    @Before fun resetState() = MapsLifecycleTest.resetSharedState()
    @After fun restoreState() = MapsLifecycleTest.resetSharedState()

    private fun writePng(file: File, width: Int, height: Int, argb: Int): File {
        file.parentFile!!.mkdirs()
        val bmp = android.graphics.Bitmap.createBitmap(width, height, android.graphics.Bitmap.Config.ARGB_8888)
        bmp.eraseColor(argb)
        file.outputStream().use { bmp.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
        bmp.recycle()
        return file
    }

    private fun writeSolidPng(file: File, width: Int, height: Int): File {
        file.parentFile!!.mkdirs()
        val out = java.io.ByteArrayOutputStream()
        fun writeBe32(dst: java.io.OutputStream, v: Int) {
            dst.write((v ushr 24) and 0xFF); dst.write((v ushr 16) and 0xFF)
            dst.write((v ushr 8) and 0xFF); dst.write(v and 0xFF)
        }
        fun writeChunk(type: String, data: ByteArray) {
            writeBe32(out, data.size)
            val t = type.toByteArray(Charsets.US_ASCII)
            out.write(t); out.write(data)
            val crc = java.util.zip.CRC32().apply { update(t); update(data) }
            writeBe32(out, crc.value.toInt())
        }
        out.write(byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A))
        val ihdr = java.io.ByteArrayOutputStream().apply {
            writeBe32(this, width); writeBe32(this, height)
            write(8); write(0); write(0); write(0); write(0)
        }.toByteArray()
        writeChunk("IHDR", ihdr)
        val idat = java.io.ByteArrayOutputStream()
        val row = ByteArray(width + 1)
        java.util.zip.DeflaterOutputStream(idat, java.util.zip.Deflater(java.util.zip.Deflater.BEST_SPEED)).use { z ->
            repeat(height) { z.write(row) }
        }
        writeChunk("IDAT", idat.toByteArray())
        writeChunk("IEND", ByteArray(0))
        file.writeBytes(out.toByteArray())
        return file
    }

    private fun writeQuadrantJpeg(file: File, width: Int, height: Int, orientation: Int): File {
        file.parentFile!!.mkdirs()
        val bmp = android.graphics.Bitmap.createBitmap(width, height, android.graphics.Bitmap.Config.ARGB_8888)
        val canvas = android.graphics.Canvas(bmp)
        val paint = android.graphics.Paint()
        val colors = listOf(android.graphics.Color.RED, android.graphics.Color.GREEN, android.graphics.Color.YELLOW, android.graphics.Color.BLUE)
        for ((idx, c) in colors.withIndex()) {
            val x = (idx % 2) * (width / 2f)
            val y = (idx / 2) * (height / 2f)
            paint.color = c
            canvas.drawRect(x, y, x + width / 2f, y + height / 2f, paint)
        }
        file.outputStream().use { bmp.compress(android.graphics.Bitmap.CompressFormat.JPEG, 100, it) }
        bmp.recycle()
        android.media.ExifInterface(file.path).apply {
            setAttribute(android.media.ExifInterface.TAG_ORIENTATION, orientation.toString())
            saveAttributes()
        }
        return file
    }

    private fun assertColorNear(label: String, expected: Int, actual: Int) {
        for (ch in listOf(android.graphics.Color::red, android.graphics.Color::green, android.graphics.Color::blue)) {
            assertTrue(
                "$label: expected ${Integer.toHexString(expected)}, got ${Integer.toHexString(actual)}",
                kotlin.math.abs(ch(expected) - ch(actual)) <= 12,
            )
        }
    }

    @GraphicsMode(GraphicsMode.Mode.NATIVE)
    @Test fun markerImagesResolveAssetsScaleAnchorCacheRecoverAndFallback() {
        // Pure parser checks: bounds 1..128, non-numeric rejection, anchor defaults and bounds.
        val warnings = mutableListOf<String>()
        val warn: (String, String) -> Unit = { _, m -> warnings.add(m) }
        val (noneAuth, noneSpec) = exact.maps.MarkerImageStyle.parse(null, warn)
        assertFalse(noneAuth)
        assertNull(noneSpec)
        val (pinAuth, pinSpec) = exact.maps.MarkerImageStyle.parse(
            JSONObject().put("src", "assets/pin.png").put("width", 32).put("height", 40), warn,
        )
        assertTrue(pinAuth)
        assertEquals(exact.maps.MarkerAnchorSpec(0.5f, 1.0f), pinSpec!!.anchor)
        assertNull(pinSpec.selected)
        for (bad in listOf(
            JSONObject().put("src", "").put("width", 32).put("height", 40),
            JSONObject().put("src", "assets/pin.png").put("width", 0).put("height", 40),
            JSONObject().put("src", "assets/pin.png").put("width", 32).put("height", 129),
            JSONObject().put("src", "assets/pin.png").put("width", "32").put("height", 40),
            JSONObject().put("src", "assets/pin.png").put("width", true).put("height", 40),
        )) {
            val (auth, parsed) = exact.maps.MarkerImageStyle.parse(bad, warn)
            assertTrue(auth)
            assertNull("expected invalid image spec for $bad", parsed)
        }
        val (_, badAnchorSpec) = exact.maps.MarkerImageStyle.parse(
            JSONObject().put("src", "assets/pin.png").put("width", 32).put("height", 40)
                .put("anchor", JSONObject().put("x", 1.5).put("y", -0.2)),
            warn,
        )
        assertEquals(exact.maps.MarkerAnchorSpec(0.5f, 1.0f), badAnchorSpec!!.anchor)

        val f = MapsLifecycleTest.Fixture()
        f.activity.resources.displayMetrics.density = 2f
        val spool = File(f.activity.cacheDir, "maps-img-test").apply { Files.removeTree(this); mkdirs() }
        try {
            val pinFile = writePng(File(spool, "pin.png"), 64, 80, 0xFFFF2222.toInt())
            val areaFile = writePng(File(spool, "area.png"), 96, 96, 0xFF2244FF.toInt())
            val areaSelFile = writePng(File(spool, "area-sel.png"), 96, 96, 0xFF22CC44.toInt())
            val corruptFile = File(spool, "corrupt.png").apply { writeText("not-a-png") }
            val files = linkedMapOf(
                "assets/pin.png" to pinFile,
                "assets/area.png" to areaFile,
                "assets/area-sel.png" to areaSelFile,
                "assets/corrupt.png" to corruptFile,
            )
            MapsLifecycleTest.Engine.otaRoot = spool.absolutePath
            MapsLifecycleTest.Engine.packageAssetProvider = { path ->
                val target = files[path]
                if (target != null && !target.exists() && path == "assets/pin.png") {
                    // Simulate cache-eviction recovery: ExtensionContext.asset() re-copies into cacheDir.
                    writePng(target, 64, 80, 0xFFFF2222.toInt())
                }
                target?.takeIf { it.isFile }?.path
            }

            val markersJson = JSONArray()
                .put(JSONObject().put("id", "pin").put("latitude", 37.7955).put("longitude", -122.3937).put("title", "Cafe").put("zIndex", 10)
                    .put("image", JSONObject().put("src", "assets/pin.png").put("width", 32).put("height", 40)))
                .put(JSONObject().put("id", "area").put("latitude", 37.8024).put("longitude", -122.4058).put("title", "North Beach").put("zIndex", 20)
                    .put("badge", JSONObject().put("label", "$24"))
                    .put("image", JSONObject().put("src", "assets/area.png").put("width", 96).put("height", 96)
                        .put("anchor", JSONObject().put("x", 0.5).put("y", 0.5))
                        .put("selected", "assets/area-sel.png")))
                .put(JSONObject().put("id", "corner").put("latitude", 37.79).put("longitude", -122.40).put("title", "Corner")
                    .put("image", JSONObject().put("src", "assets/pin.png").put("width", 40).put("height", 20)
                        .put("anchor", JSONObject().put("x", 0.0).put("y", 0.0))))
                .put(JSONObject().put("id", "missing-sel").put("latitude", 37.791).put("longitude", -122.401).put("title", "No Sel")
                    .put("image", JSONObject().put("src", "assets/pin.png").put("width", 32).put("height", 40).put("selected", "assets/nope-sel.png")))
                .put(JSONObject().put("id", "missing-src").put("latitude", 37.792).put("longitude", -122.402).put("title", "Missing")
                    .put("badge", JSONObject().put("label", "$99"))
                    .put("image", JSONObject().put("src", "assets/nope.png").put("width", 32).put("height", 40)))
                .put(JSONObject().put("id", "scheme").put("latitude", 37.793).put("longitude", -122.403).put("title", "Scheme")
                    .put("image", JSONObject().put("src", "https://example.com/pin.png").put("width", 32).put("height", 40)))
                .put(JSONObject().put("id", "corrupt").put("latitude", 37.794).put("longitude", -122.404).put("title", "Corrupt")
                    .put("image", JSONObject().put("src", "assets/corrupt.png").put("width", 32).put("height", 40)))
                .toString()

            val host = f.host()
            f.show(host, zoom = 15, extra = mapOf("markers" to markersJson))
            val sdk = f.current!!.sdk
            fun marker(id: String): MapsLifecycleTest.MarkerShadow =
                Shadow.extract(sdk.markers.last { !Shadow.extract<MapsLifecycleTest.MarkerShadow>(it).removed && it.tag == id })

            // Pin (32x40 dp @ 2x = 64x80 px) padded to 48dp (96x96 px), bottom-center anchor at (48, 88)/96.
            val pinM = marker("pin")
            val pinBmp = MapsLifecycleTest.Icons.bitmaps[pinM.iconVal]!!
            assertEquals(96, pinBmp.width)
            assertEquals(96, pinBmp.height)
            assertEquals(0.5f, pinM.anchorU, 1e-4f)
            assertEquals(88f / 96f, pinM.anchorV, 1e-4f)
            assertEquals(0xFFFF2222.toInt(), pinBmp.getPixel(48, 48))
            assertEquals("Cafe", pinM.contentDescVal)

            // Area (96x96 dp @ 2x = 192x192 px): image wins over badge, omits badge label from contentDescription, center anchor.
            val areaM = marker("area")
            val areaBmp = MapsLifecycleTest.Icons.bitmaps[areaM.iconVal]!!
            assertEquals(192, areaBmp.width)
            assertEquals(192, areaBmp.height)
            assertEquals(0.5f, areaM.anchorU, 1e-4f)
            assertEquals(0.5f, areaM.anchorV, 1e-4f)
            assertEquals(0xFF2244FF.toInt(), areaBmp.getPixel(96, 96))
            assertEquals("North Beach", areaM.contentDescVal)

            // Corner (40x20 dp @ 2x = 80x40 px) padded to 96x96 px -> top-left of image at (8, 28)/96.
            val cornerM = marker("corner")
            assertEquals(8f / 96f, cornerM.anchorU, 1e-4f)
            assertEquals(28f / 96f, cornerM.anchorV, 1e-4f)

            // Missing, scheme-rejected, and corrupt image markers fall back to default pin (no custom bitmap, never blank).
            for (fallbackId in listOf("missing-src", "scheme", "corrupt")) {
                val fm = marker(fallbackId)
                assertNull("$fallbackId should use default marker", MapsLifecycleTest.Icons.bitmaps[fm.iconVal])
                assertEquals(0.5f, fm.anchorU, 1e-4f)
                assertEquals(1.0f, fm.anchorV, 1e-4f)
            }
            assertEquals("Missing", marker("missing-src").contentDescVal)

            // Cache eviction recovery: delete pin.png from cacheDir before selecting pin (which triggers 1.06x scaled render).
            assertTrue(pinFile.delete())
            f.show(host, zoom = 15, extra = mapOf("markers" to markersJson, "selected" to "pin"))
            val pinSelBmp = MapsLifecycleTest.Icons.bitmaps[marker("pin").iconVal]!!
            assertEquals(96, pinSelBmp.width)
            assertEquals(96, pinSelBmp.height)
            // Scaled height = round(40 * 2 * 1.06) = 85 -> top = (96 - 85) / 2 = 5.5 -> bottom = 90.5 -> anchorV = 90.5 / 96.
            assertEquals(90.5f / 96f, marker("pin").anchorV, 1e-4f)
            assertTrue(marker("pin").zIndexVal > marker("area").zIndexVal)

            // Selecting area swaps to green selected image at 192x192 (no 1.06x scale) and elevates zIndex.
            f.show(host, zoom = 15, extra = mapOf("markers" to markersJson, "selected" to "area"))
            val areaSelBmp = MapsLifecycleTest.Icons.bitmaps[marker("area").iconVal]!!
            assertEquals(192, areaSelBmp.width)
            assertEquals(192, areaSelBmp.height)
            assertEquals(0xFF22CC44.toInt(), areaSelBmp.getPixel(96, 96))
            assertTrue(marker("area").zIndexVal > marker("pin").zIndexVal)

            // Selecting marker with missing selected image falls back to base src scaled 1.06x.
            f.show(host, zoom = 15, extra = mapOf("markers" to markersJson, "selected" to "missing-sel"))
            val msBmp = MapsLifecycleTest.Icons.bitmaps[marker("missing-sel").iconVal]!!
            assertEquals(0xFFFF2222.toInt(), msBmp.getPixel(48, 48))
            assertEquals(90.5f / 96f, marker("missing-sel").anchorV, 1e-4f)

            // 100 markers sharing pin.png with 100 distinct anchors reuse one cached BitmapDescriptor
            // (0 new decodes for already-cached 32x40, and 1 decode for a fresh 36x44 size across 100 anchors).
            val hundredSame = JSONArray()
            for (i in 0 until 100) {
                hundredSame.put(JSONObject().put("id", "h$i").put("latitude", 37.79).put("longitude", -122.40)
                    .put("image", JSONObject().put("src", "assets/pin.png").put("width", 32).put("height", 40)
                        .put("anchor", JSONObject().put("x", i / 99.0).put("y", 1.0 - i / 99.0))))
            }
            val fromBmpBeforeSame = MapsLifecycleTest.Icons.fromBitmapCalls
            val reqsBefore = MapsLifecycleTest.Engine.assetRequests.size
            f.show(host, zoom = 15, extra = mapOf("markers" to hundredSame.toString()))
            assertEquals("100 markers with distinct anchors should hit cached BitmapDescriptor", fromBmpBeforeSame, MapsLifecycleTest.Icons.fromBitmapCalls)
            assertEquals("100 markers should do 1 asset lookup", reqsBefore + 1, MapsLifecycleTest.Engine.assetRequests.size)
            assertSame(marker("h0").iconVal, marker("h99").iconVal)
            // Anchor for h0 (0, 1) inside 64x80 drawn centered in 96x96 -> left=16, top=8 -> (16/96, 88/96).
            assertEquals(16f / 96f, marker("h0").anchorU, 1e-4f)
            assertEquals(88f / 96f, marker("h0").anchorV, 1e-4f)
            // Anchor for h99 (1, 0) inside 64x80 drawn centered in 96x96 -> (80/96, 8/96).
            assertEquals(80f / 96f, marker("h99").anchorU, 1e-4f)
            assertEquals(8f / 96f, marker("h99").anchorV, 1e-4f)

            // Fresh size (36x44) with 100 distinct anchors creates exactly one BitmapDescriptor without churning the 64-entry cache.
            val hundredFresh = JSONArray()
            for (i in 0 until 100) {
                hundredFresh.put(JSONObject().put("id", "a$i").put("latitude", 37.79).put("longitude", -122.40)
                    .put("image", JSONObject().put("src", "assets/pin.png").put("width", 36).put("height", 44)
                        .put("anchor", JSONObject().put("x", i / 99.0).put("y", i / 99.0))))
            }
            val fromBmpBeforeFresh = MapsLifecycleTest.Icons.fromBitmapCalls
            f.show(host, zoom = 15, extra = mapOf("markers" to hundredFresh.toString()))
            assertEquals("100 distinct anchors for one image/size must create 1 BitmapDescriptor", fromBmpBeforeFresh + 1, MapsLifecycleTest.Icons.fromBitmapCalls)
            assertSame(marker("a0").iconVal, marker("a99").iconVal)
            // 36x44 dp @ 2x = 72x88 px centered in 96x96 -> left=12, top=4.
            assertEquals(12f / 96f, marker("a0").anchorU, 1e-4f)
            assertEquals(4f / 96f, marker("a0").anchorV, 1e-4f)
            assertEquals(84f / 96f, marker("a99").anchorU, 1e-4f)
            assertEquals(92f / 96f, marker("a99").anchorV, 1e-4f)

            // Swapping a marker image -> pin (in-place update) resets icon to defaultMarker() and anchor to (0.5, 1.0).
            val pinOnlyJson = JSONArray()
                .put(JSONObject().put("id", "a0").put("latitude", 37.79).put("longitude", -122.40)).toString()
            f.show(host, zoom = 15, extra = mapOf("markers" to pinOnlyJson))
            assertSame(MapsLifecycleTest.Icons.defaultIcon, marker("a0").iconVal)
            assertEquals(0.5f, marker("a0").anchorU, 1e-4f)
            assertEquals(1.0f, marker("a0").anchorV, 1e-4f)

            // Swapping pin -> badge -> pin recreates marker with updated contentDescription, icon, and anchor.
            val badgeJson = JSONArray()
                .put(JSONObject().put("id", "a0").put("latitude", 37.79).put("longitude", -122.40)
                    .put("badge", JSONObject().put("label", "$15"))).toString()
            f.show(host, zoom = 15, extra = mapOf("markers" to badgeJson))
            assertEquals("$15", marker("a0").contentDescVal)
            assertEquals(0.5f, marker("a0").anchorU, 1e-4f)
            assertEquals(0.5f, marker("a0").anchorV, 1e-4f)
            f.show(host, zoom = 15, extra = mapOf("markers" to pinOnlyJson))
            assertEquals("a0", marker("a0").contentDescVal)
            assertNull(MapsLifecycleTest.Icons.bitmaps[marker("a0").iconVal])
            assertEquals(0.5f, marker("a0").anchorU, 1e-4f)
            assertEquals(1.0f, marker("a0").anchorV, 1e-4f)

            // Corrupt selected image with valid src falls back to src scaled 1.06x when selected.
            val corruptSelJson = JSONArray()
                .put(JSONObject().put("id", "cs").put("latitude", 37.79).put("longitude", -122.40)
                    .put("image", JSONObject().put("src", "assets/pin.png").put("width", 32).put("height", 40)
                        .put("selected", "assets/corrupt.png"))).toString()
            f.show(host, zoom = 15, extra = mapOf("markers" to corruptSelJson, "selected" to "cs"))
            val csBmp = MapsLifecycleTest.Icons.bitmaps[marker("cs").iconVal]!!
            assertEquals(0xFFFF2222.toInt(), csBmp.getPixel(48, 48))
            assertEquals(90.5f / 96f, marker("cs").anchorV, 1e-4f)

            f.finish(host)
        } finally {
            Files.removeTree(spool)
        }
    }

    @GraphicsMode(GraphicsMode.Mode.NATIVE)
    @Test fun markerImagesVerifyBaseBeforeSelectedRankZOrderApplyExifBoundPixelsRetryEvictionAndRedactLogs() {
        val f = MapsLifecycleTest.Fixture()
        f.activity.resources.displayMetrics.density = 2f
        val spool = File(f.activity.cacheDir, "maps-img-r2").apply { Files.removeTree(this); mkdirs() }
        try {
            val pinFile = writePng(File(spool, "pin.png"), 64, 80, 0xFFFF2222.toInt())
            val selFile = writePng(File(spool, "sel.png"), 96, 96, 0xFF22CC44.toInt())
            val corruptFile = File(spool, "corrupt.png").apply { writeText("not-an-image") }
            val rotatedFile = writeQuadrantJpeg(File(spool, "rot6.jpg"), 512, 256, android.media.ExifInterface.ORIENTATION_ROTATE_90)
            val hugeStripFile = writeSolidPng(File(spool, "strip.png"), 65536, 512)
            val overBudgetFile = writeSolidPng(File(spool, "over.png"), 8192, 700)
            val maxOkFile = writeSolidPng(File(spool, "max-16384x2.png"), 16384, 2)
            val maxOverWFile = writeSolidPng(File(spool, "over-16385x2.png"), 16385, 2)
            val maxOverHFile = writeSolidPng(File(spool, "over-2x16385.png"), 2, 16385)
            val files = linkedMapOf(
                "assets/pin.png" to pinFile,
                "assets/sel.png" to selFile,
                "assets/corrupt.png" to corruptFile,
                "assets/rot6.jpg" to rotatedFile,
                "assets/strip.png" to hugeStripFile,
                "assets/over.png" to overBudgetFile,
                "assets/max-16384x2.png" to maxOkFile,
                "assets/over-16385x2.png" to maxOverWFile,
                "assets/over-2x16385.png" to maxOverHFile,
            )
            MapsLifecycleTest.Engine.otaRoot = spool.absolutePath
            MapsLifecycleTest.Engine.packageAssetProvider = { path ->
                val target = files[path]
                if (target != null && !target.exists() && path == "assets/pin.png") {
                    writePng(target, 64, 80, 0xFFFF2222.toInt())
                }
                target?.takeIf { it.isFile }?.path
            }

            val host = f.host()
            fun liveMarker(id: String): Marker =
                f.current!!.sdk.markers.last { !Shadow.extract<MapsLifecycleTest.MarkerShadow>(it).removed && it.tag == id }
            fun shadowOf(id: String): MapsLifecycleTest.MarkerShadow = Shadow.extract(liveMarker(id))

            // 1. Corrupt or missing src with valid selected stays on default pin on initial selected mount, prop select, and user tap.
            val corruptSelectedJson = JSONArray()
                .put(JSONObject().put("id", "corrupt-sel").put("latitude", 37.79).put("longitude", -122.40)
                    .put("image", JSONObject().put("src", "assets/corrupt.png").put("width", 96).put("height", 96).put("selected", "assets/sel.png")))
                .put(JSONObject().put("id", "missing-sel").put("latitude", 37.791).put("longitude", -122.401)
                    .put("image", JSONObject().put("src", "assets/nope.png").put("width", 96).put("height", 96).put("selected", "assets/sel.png")))
                .put(JSONObject().put("id", "signed-src").put("latitude", 37.792).put("longitude", -122.402)
                    .put("image", JSONObject().put("src", "https://cdn.example.com/pin.png?X-Amz-Signature=secret-token-src").put("width", 32).put("height", 40)))
                .put(JSONObject().put("id", "signed-sel").put("latitude", 37.793).put("longitude", -122.403)
                    .put("image", JSONObject().put("src", "assets/pin.png").put("width", 32).put("height", 40)
                        .put("selected", "https://cdn.example.com/sel.png?X-Amz-Signature=secret-token-sel")))
                .toString()
            f.show(host, zoom = 15, extra = mapOf("markers" to corruptSelectedJson, "selected" to "corrupt-sel"))
            assertNull("corrupt src mounted selected must use default pin", MapsLifecycleTest.Icons.bitmaps[shadowOf("corrupt-sel").iconVal])
            f.show(host, zoom = 15, extra = mapOf("markers" to corruptSelectedJson, "selected" to "missing-sel"))
            assertNull("missing src selected via prop must use default pin", MapsLifecycleTest.Icons.bitmaps[shadowOf("missing-sel").iconVal])
            f.current!!.sdk.markerClickListener!!.onMarkerClick(liveMarker("corrupt-sel"))
            assertNull("corrupt src selected via tap must use default pin", MapsLifecycleTest.Icons.bitmaps[shadowOf("corrupt-sel").iconVal])

            // 2. Signed URLs and raw paths never leak into logs, while failing field diagnostics are recorded.
            f.show(host, zoom = 15, extra = mapOf("markers" to corruptSelectedJson, "selected" to "signed-sel"))
            val logs = ShadowLog.getLogsForTag("exact").map { it.msg }
            assertTrue("expected image.src warning in $logs", logs.any { "image.src" in it })
            assertTrue("expected image.selected warning in $logs", logs.any { "image.selected" in it })
            for (line in logs) {
                for (secret in listOf("secret-token-src", "secret-token-sel", "cdn.example.com", "assets/nope.png", "assets/corrupt.png")) {
                    assertFalse("diagnostic leaked $secret: $line", secret in line)
                }
            }

            // 3. Unselected markers preserve representable authored SDK zIndex above hatch markers; selection reserves top priority.
            val minUnselected = -Float.MAX_VALUE
            val nextAboveMin = Math.nextUp(minUnselected)
            assertEquals(minUnselected, exact.maps.MarkerImageStyle.effectiveZIndex(minUnselected.toDouble(), false), 0f)
            assertEquals(nextAboveMin, exact.maps.MarkerImageStyle.effectiveZIndex(nextAboveMin.toDouble(), false), 0f)
            assertTrue("min unselected -Float.MAX_VALUE must stay strictly below nextUp",
                exact.maps.MarkerImageStyle.effectiveZIndex(minUnselected.toDouble(), false) <
                    exact.maps.MarkerImageStyle.effectiveZIndex(nextAboveMin.toDouble(), false))
            val hatchMarker = f.current!!.map.addMarker(MarkerOptions().position(LatLng(37.79, -122.40)).zIndex(50f))!!
            val zJson = JSONArray()
                .put(JSONObject().put("id", "z-low").put("latitude", 37.79).put("longitude", -122.40).put("zIndex", 0)
                    .put("image", JSONObject().put("src", "assets/pin.png").put("width", 32).put("height", 40)))
                .put(JSONObject().put("id", "z-hatch").put("latitude", 37.79).put("longitude", -122.40).put("zIndex", 100)
                    .put("image", JSONObject().put("src", "assets/pin.png").put("width", 32).put("height", 40)))
                .put(JSONObject().put("id", "z-high").put("latitude", 37.79).put("longitude", -122.40).put("zIndex", 2_000_000)
                    .put("image", JSONObject().put("src", "assets/sel.png").put("width", 32).put("height", 40)))
                .put(JSONObject().put("id", "z-max").put("latitude", 37.79).put("longitude", -122.40).put("zIndex", Double.MAX_VALUE)
                    .put("image", JSONObject().put("src", "assets/sel.png").put("width", 32).put("height", 40)))
                .toString()
            f.show(host, zoom = 15, extra = mapOf("markers" to zJson, "selected" to "z-low"))
            assertEquals("unselected zIndex=100 preserves SDK priority above hatch (50f)", 100f, shadowOf("z-hatch").zIndexVal, 0f)
            assertTrue("unselected zIndex=100 draws above hatch marker at 50f", shadowOf("z-hatch").zIndexVal > Shadow.extract<MapsLifecycleTest.MarkerShadow>(hatchMarker).zIndexVal)
            assertEquals("unselected zIndex=2_000_000 preserves SDK priority", 2_000_000f, shadowOf("z-high").zIndexVal, 0f)
            assertTrue("unselected Double.MAX_VALUE clamps finite below selected", shadowOf("z-max").zIndexVal.isFinite() && shadowOf("z-low").zIndexVal > shadowOf("z-max").zIndexVal)
            assertTrue("selected z-low should rank above z-high on creation", shadowOf("z-low").zIndexVal > shadowOf("z-high").zIndexVal)
            f.show(host, zoom = 15, extra = mapOf("markers" to zJson, "selected" to ""))
            assertEquals(0f, shadowOf("z-low").zIndexVal, 0f)
            assertTrue("unselected z-high should rank above z-low", shadowOf("z-high").zIndexVal > shadowOf("z-low").zIndexVal)
            f.current!!.sdk.markerClickListener!!.onMarkerClick(liveMarker("z-low"))
            assertTrue("tapped z-low should rank above z-high", shadowOf("z-low").zIndexVal > shadowOf("z-high").zIndexVal)
            assertTrue("tapped z-low should rank above z-max", shadowOf("z-low").zIndexVal > shadowOf("z-max").zIndexVal)
            hatchMarker.remove()

            // 4. EXIF orientation 6 (90 deg CW) renders upright under ImageDecoder.setTargetSize downscaling:
            //    stored 512x256 (R,G / Y,B) -> oriented 256x512 (Y,R / B,G), scaled to both 40x80 and 128x128.
            val exifJson = JSONArray()
                .put(JSONObject().put("id", "rot").put("latitude", 37.79).put("longitude", -122.40)
                    .put("image", JSONObject().put("src", "assets/rot6.jpg").put("width", 20).put("height", 40)))
                .put(JSONObject().put("id", "rot-sq").put("latitude", 37.791).put("longitude", -122.401)
                    .put("image", JSONObject().put("src", "assets/rot6.jpg").put("width", 64).put("height", 64)))
                .toString()
            f.show(host, zoom = 15, extra = mapOf("markers" to exifJson, "selected" to ""))
            val rotBmp = MapsLifecycleTest.Icons.bitmaps[shadowOf("rot").iconVal]!!
            // 20x40 dp @ 2x = 40x80 px centered in 96x96 px -> image spans x=[28, 68), y=[8, 88).
            assertEquals(96, rotBmp.width)
            assertEquals(96, rotBmp.height)
            assertColorNear("EXIF-6 top-left", android.graphics.Color.YELLOW, rotBmp.getPixel(36, 16))
            assertColorNear("EXIF-6 top-right", android.graphics.Color.RED, rotBmp.getPixel(60, 16))
            assertColorNear("EXIF-6 bottom-right", android.graphics.Color.GREEN, rotBmp.getPixel(60, 78))
            assertColorNear("EXIF-6 bottom-left", android.graphics.Color.BLUE, rotBmp.getPixel(36, 78))
            val rotSqBmp = MapsLifecycleTest.Icons.bitmaps[shadowOf("rot-sq").iconVal]!!
            assertEquals(128, rotSqBmp.width)
            assertEquals(128, rotSqBmp.height)
            assertColorNear("EXIF-6 sq top-left", android.graphics.Color.YELLOW, rotSqBmp.getPixel(32, 32))
            assertColorNear("EXIF-6 sq top-right", android.graphics.Color.RED, rotSqBmp.getPixel(96, 32))
            assertColorNear("EXIF-6 sq bottom-right", android.graphics.Color.GREEN, rotSqBmp.getPixel(96, 96))
            assertColorNear("EXIF-6 sq bottom-left", android.graphics.Color.BLUE, rotSqBmp.getPixel(32, 96))

            // 5. Source-size boundary (16,384 px side cap) and bounded ImageDecoder target size:
            //    16,384x2 is accepted; 16,385x2, 2x16,385, and 65,536x512 fall back to default pin;
            //    16,385x2 selected falls back to base scaled 1.06x; 8,192x700 decodes cleanly at 128x128 @ 3x.
            val boundaryJson = JSONArray()
                .put(JSONObject().put("id", "bound-ok").put("latitude", 37.79).put("longitude", -122.40)
                    .put("image", JSONObject().put("src", "assets/max-16384x2.png").put("width", 32).put("height", 40)))
                .put(JSONObject().put("id", "bound-over-w").put("latitude", 37.791).put("longitude", -122.401)
                    .put("image", JSONObject().put("src", "assets/over-16385x2.png").put("width", 32).put("height", 40)))
                .put(JSONObject().put("id", "bound-over-h").put("latitude", 37.792).put("longitude", -122.402)
                    .put("image", JSONObject().put("src", "assets/over-2x16385.png").put("width", 32).put("height", 40)))
                .put(JSONObject().put("id", "bound-over-sel").put("latitude", 37.793).put("longitude", -122.403)
                    .put("image", JSONObject().put("src", "assets/pin.png").put("width", 32).put("height", 40)
                        .put("selected", "assets/over-16385x2.png")))
                .toString()
            f.show(host, zoom = 15, extra = mapOf("markers" to boundaryJson, "selected" to "bound-over-sel"))
            assertNotNull("16384x2 should decode and draw as image", MapsLifecycleTest.Icons.bitmaps[shadowOf("bound-ok").iconVal])
            assertNull("16385x2 should exceed 16,384 px side cap and fall back to pin", MapsLifecycleTest.Icons.bitmaps[shadowOf("bound-over-w").iconVal])
            assertNull("2x16385 should exceed 16,384 px side cap and fall back to pin", MapsLifecycleTest.Icons.bitmaps[shadowOf("bound-over-h").iconVal])
            val overSelBmp = MapsLifecycleTest.Icons.bitmaps[shadowOf("bound-over-sel").iconVal]!!
            assertEquals(0xFFFF2222.toInt(), overSelBmp.getPixel(48, 48))
            assertEquals(90.5f / 96f, shadowOf("bound-over-sel").anchorV, 1e-4f)

            f.activity.resources.displayMetrics.density = 3f
            val budgetJson = JSONArray()
                .put(JSONObject().put("id", "strip").put("latitude", 37.79).put("longitude", -122.40)
                    .put("image", JSONObject().put("src", "assets/strip.png").put("width", 128).put("height", 128)))
                .put(JSONObject().put("id", "over").put("latitude", 37.791).put("longitude", -122.401)
                    .put("image", JSONObject().put("src", "assets/over.png").put("width", 128).put("height", 128)))
                .put(JSONObject().put("id", "wide-valid").put("latitude", 37.792).put("longitude", -122.402)
                    .put("image", JSONObject().put("src", "assets/over.png").put("width", 128).put("height", 116)))
                .toString()
            f.show(host, zoom = 15, extra = mapOf("markers" to budgetJson, "selected" to ""))
            assertNull("65536x512 strip should exceed max side and fall back to pin", MapsLifecycleTest.Icons.bitmaps[shadowOf("strip").iconVal])
            val overBaseBmp = MapsLifecycleTest.Icons.bitmaps[shadowOf("over").iconVal]
            assertNotNull("8192x700 at 128x128 @ 3x should decode via bounded target size", overBaseBmp)
            assertEquals(384, overBaseBmp!!.width)
            assertEquals(384, overBaseBmp.height)
            f.show(host, zoom = 15, extra = mapOf("markers" to budgetJson, "selected" to "over"))
            val overSelBudgetBmp = MapsLifecycleTest.Icons.bitmaps[shadowOf("over").iconVal]
            assertNotNull("selecting 8192x700 at 128x128 @ 3x must stay an image at 1.06x", overSelBudgetBmp)
            assertEquals(407, overSelBudgetBmp!!.width)
            assertEquals(407, overSelBudgetBmp.height)
            assertEquals(0.5f, shadowOf("over").anchorU, 1e-4f)
            assertEquals(1.0f, shadowOf("over").anchorV, 1e-4f)
            val wideBaseBmp = MapsLifecycleTest.Icons.bitmaps[shadowOf("wide-valid").iconVal]
            assertNotNull("8192x700 at 128x116 @ 3x should decode", wideBaseBmp)
            assertEquals(384, wideBaseBmp!!.width)
            assertEquals(348, wideBaseBmp.height)
            f.show(host, zoom = 15, extra = mapOf("markers" to budgetJson, "selected" to "wide-valid"))
            val wideSelBmp = MapsLifecycleTest.Icons.bitmaps[shadowOf("wide-valid").iconVal]
            assertNotNull("selecting valid 8192x700 marker must stay an image at 1.06x, not turn into default pin", wideSelBmp)
            assertEquals(407, wideSelBmp!!.width)
            assertEquals(369, wideSelBmp.height)
            assertEquals(0.5f, shadowOf("wide-valid").anchorU, 1e-4f)
            assertEquals(1.0f, shadowOf("wide-valid").anchorV, 1e-4f)

            // 6. True cache-eviction retry: delete pinFile after assetMemo is populated within one set() pass.
            f.activity.resources.displayMetrics.density = 2f
            val evictJson = JSONArray()
                .put(JSONObject().put("id", "evict-a").put("latitude", 37.79).put("longitude", -122.40)
                    .put("image", JSONObject().put("src", "assets/pin.png").put("width", 30).put("height", 30)))
                .put(JSONObject().put("id", "evict-b").put("latitude", 37.791).put("longitude", -122.401)
                    .put("image", JSONObject().put("src", "assets/pin.png").put("width", 42).put("height", 42)))
                .toString()
            var evicted = false
            MapsLifecycleTest.Icons.onFromBitmap = {
                if (!evicted) {
                    evicted = true
                    assertTrue("evict pinFile mid-pass", pinFile.delete())
                }
            }
            val reqsBefore = MapsLifecycleTest.Engine.assetRequests.size
            f.show(host, zoom = 15, extra = mapOf("markers" to evictJson, "selected" to ""))
            MapsLifecycleTest.Icons.onFromBitmap = null
            assertTrue(evicted)
            assertNotNull("evict-a should render", MapsLifecycleTest.Icons.bitmaps[shadowOf("evict-a").iconVal])
            assertNotNull("evict-b should recover via retry loop", MapsLifecycleTest.Icons.bitmaps[shadowOf("evict-b").iconVal])
            assertEquals(0xFFFF2222.toInt(), MapsLifecycleTest.Icons.bitmaps[shadowOf("evict-b").iconVal]!!.getPixel(48, 48))
            assertEquals(
                "expected 2 asset lookups (initial + retry after mid-pass eviction)",
                2,
                MapsLifecycleTest.Engine.assetRequests.drop(reqsBefore).count { it == "assets/pin.png" },
            )

            f.finish(host)
        } finally {
            MapsLifecycleTest.Icons.onFromBitmap = null
            Files.removeTree(spool)
        }
    }
}
