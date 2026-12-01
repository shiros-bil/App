package com.geopolit.game

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.opengl.GLSurfaceView
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import java.nio.ByteBuffer
import javax.microedition.khronos.egl.EGL10
import javax.microedition.khronos.egl.EGLConfig
import javax.microedition.khronos.opengles.GL10
import kotlin.math.hypot

// GL surface: every frame is rendered by the Rust core; touches are turned into pan/zoom/tap/draw calls.
@SuppressLint("ViewConstructor")
class MapView(ctx: Context, private val host: MainActivity) : GLSurfaceView(ctx) {
    @Volatile var ready = false
    private var lastUi = -1L
    // called (on the GL thread) once the first frames after start() have been drawn
    @Volatile var onFirstFrames: (() -> Unit)? = null
    private var framesDrawn = 0
    var drawMode = false
    // a front is selected: a touch on one of its ends drags that end
    var frontSel = false
    var pcMode = false
    var pcPan = false

    init {
        setEGLContextClientVersion(3)
        // MSAA from the graphics settings (read at start): 2 -> 2x, 3 -> 4x, 4 -> 8x; falls back to none
        val aa = ctx.getSharedPreferences("settings", Context.MODE_PRIVATE).getInt("aa", 0)
        val samples = when (aa) { 2 -> 2; 3 -> 4; 4 -> 8; else -> 0 }
        setEGLConfigChooser { egl, display ->
            fun pick(n: Int): EGLConfig? {
                val attrs = intArrayOf(EGL10.EGL_RED_SIZE, 8, EGL10.EGL_GREEN_SIZE, 8, EGL10.EGL_BLUE_SIZE, 8, EGL10.EGL_ALPHA_SIZE, 8,
                    EGL10.EGL_STENCIL_SIZE, 8, EGL10.EGL_RENDERABLE_TYPE, 0x40,
                    EGL10.EGL_SAMPLE_BUFFERS, if (n > 0) 1 else 0, EGL10.EGL_SAMPLES, n, EGL10.EGL_NONE)
                val num = IntArray(1)
                val cfg = arrayOfNulls<EGLConfig>(1)
                return if (egl.eglChooseConfig(display, attrs, cfg, 1, num) && num[0] > 0) cfg[0] else null
            }
            var c: EGLConfig? = null
            var n = samples
            while (c == null && n > 0) { c = pick(n); n /= 2 }
            c ?: pick(0) ?: throw IllegalStateException("no EGL config")
        }
        preserveEGLContextOnPause = true
        setRenderer(object : Renderer {
            override fun onSurfaceCreated(gl: GL10?, config: EGLConfig?) {
                if (!ready) return
                val err = Native.surfaceCreated()
                if (err.isNotEmpty()) host.runOnUiThread { host.fatal("Ошибка графики: $err") }
                uploadImages()
                lastUi = -1
            }
            override fun onSurfaceChanged(gl: GL10?, w: Int, h: Int) {
                if (!ready) return
                Native.resize(w.toFloat(), h.toFloat(), resources.displayMetrics.density)
            }
            override fun onDrawFrame(gl: GL10?) {
                if (!ready) return
                val v = Native.frame(System.nanoTime() / 1e6)
                if (v != lastUi) { lastUi = v; host.requestRefresh() }
                // the second frame: the first one is on screen by now
                if (++framesDrawn == 2) onFirstFrames?.let { onFirstFrames = null; it() }
            }
        })
        renderMode = RENDERMODE_CONTINUOUSLY
    }

    // a decoded image ready for upload
    class Img(val w: Int, val h: Int, val px: ByteArray)

    // called once the core has loaded: create GL resources on the GL thread. The world background (bg.jpg,
    // all the menu globe needs) comes already decoded while the core was loading; the close-zoom tiles are
    // decoded in the background afterwards and uploaded one by one, so the first frame is not held back.
    fun start(bg: Img?) {
        ready = true
        framesDrawn = 0
        queueEvent {
            val err = Native.surfaceCreated()
            if (err.isNotEmpty()) host.runOnUiThread { host.fatal("Ошибка графики: $err") }
            Native.resize(width.toFloat(), height.toFloat(), resources.displayMetrics.density)
            val b = bg ?: decode(context, "bg.jpg")
            if (b != null) Native.image(-1, b.w, b.h, b.px)
        }
        Thread {
            // at most two decoded tiles wait for the GL thread at a time (16 MB each)
            val gate = java.util.concurrent.Semaphore(2)
            for (ty in 0..1) for (tx in 0..3) {
                val img = decode(context, "bg/${tx}_${ty}.jpg") ?: continue
                gate.acquireUninterruptibly()
                queueEvent { try { Native.image(ty * 4 + tx, img.w, img.h, img.px) } finally { gate.release() } }
            }
        }.apply { priority = Thread.MIN_PRIORITY }.start()
    }

    // GL context lost and recreated: everything again, on the GL thread
    private fun uploadImages() {
        decode(context, "bg.jpg")?.let { Native.image(-1, it.w, it.h, it.px) }
        for (ty in 0..1) for (tx in 0..3) decode(context, "bg/${tx}_${ty}.jpg")?.let { Native.image(ty * 4 + tx, it.w, it.h, it.px) }
    }

    companion object {
        fun decode(ctx: Context, name: String): Img? = try {
            val o = BitmapFactory.Options().apply { inPreferredConfig = Bitmap.Config.ARGB_8888 }
            val b = ctx.assets.open(name).use { BitmapFactory.decodeStream(it, null, o) }
            if (b == null) null else {
                val buf = ByteBuffer.allocate(b.byteCount)
                b.copyPixelsToBuffer(buf)
                val img = Img(b.width, b.height, buf.array())
                b.recycle()
                img
            }
        } catch (_: Throwable) { null }
    }

    // ---------- touch ----------
    private var lx = 0f
    private var ly = 0f
    private var downX = 0f
    private var downY = 0f
    private var downT = 0L
    private var moved = false
    private var multi = false
    private var drawing = false
    // long press, then drag: a selection box for the player's divisions
    private var boxing = false
    private val longPress = Runnable {
        if (!moved && !multi && !drawing && !pcMode && !drawMode) {
            boxing = true
            performHapticFeedback(android.view.HapticFeedbackConstants.LONG_PRESS)
            host.selBox(downX, downY, downX, downY)
        }
    }
    private val scaler = ScaleGestureDetector(ctx, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
        override fun onScale(d: ScaleGestureDetector): Boolean {
            val f = d.scaleFactor
            val x = d.focusX
            val y = d.focusY
            queueEvent { Native.zoom(f, x, y) }
            return true
        }
    })

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (!ready) return true
        scaler.onTouchEvent(e)
        val x = e.x
        val y = e.y
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                lx = x; ly = y; downX = x; downY = y; downT = System.currentTimeMillis(); moved = false; multi = false; drawing = false; boxing = false
                removeCallbacks(longPress)
                if (pcMode && !pcPan) { drawing = true; queueEvent { Native.pcTouch(0, x, y) } }
                else if (drawMode) { drawing = true; queueEvent { Native.drawTouch(0, x, y) } }
                else if (frontSel && Native.drawTouch(0, x, y)) { drawing = true }
                if (!drawing && !pcMode && !drawMode) postDelayed(longPress, 350)
            }
            MotionEvent.ACTION_POINTER_DOWN -> {
                multi = true
                removeCallbacks(longPress)
                if (boxing) { boxing = false; host.selBox(0f, 0f, 0f, 0f, false) }
                if (drawing) { drawing = false; queueEvent { if (pcMode) Native.pcTouch(2, x, y) else Native.drawTouch(2, x, y) } }
                lx = focusX(e); ly = focusY(e)
            }
            MotionEvent.ACTION_MOVE -> {
                if (boxing) { host.selBox(downX, downY, x, y); return true }
                if (hypot(x - downX, y - downY) > 12 * resources.displayMetrics.density) { moved = true; removeCallbacks(longPress) }
                if (drawing && pcMode) {
                    // every touch sample since the last event (not only the latest), so the stroke follows the finger
                    val n = e.historySize
                    val pts = FloatArray(n * 2 + 2)
                    for (i in 0 until n) { pts[i * 2] = e.getHistoricalX(i); pts[i * 2 + 1] = e.getHistoricalY(i) }
                    pts[n * 2] = x; pts[n * 2 + 1] = y
                    queueEvent { var i = 0; while (i < pts.size) { Native.pcTouch(1, pts[i], pts[i + 1]); i += 2 } }
                } else if (drawing) {
                    queueEvent { Native.drawTouch(1, x, y) }
                } else {
                    val fx = focusX(e); val fy = focusY(e)
                    val dx = fx - lx; val dy = fy - ly
                    lx = fx; ly = fy
                    if (moved || multi) queueEvent { Native.pan(dx, dy) }
                }
            }
            MotionEvent.ACTION_POINTER_UP -> {
                // re-anchor on the remaining finger(s)
                val idx = e.actionIndex
                var sx = 0f; var sy = 0f; var n = 0
                for (i in 0 until e.pointerCount) if (i != idx) { sx += e.getX(i); sy += e.getY(i); n++ }
                if (n > 0) { lx = sx / n; ly = sy / n }
            }
            MotionEvent.ACTION_UP -> {
                removeCallbacks(longPress)
                if (boxing) {
                    boxing = false
                    host.selBox(0f, 0f, 0f, 0f, false)
                    // held but not dragged: nothing to select
                    if (hypot(x - downX, y - downY) < 12 * resources.displayMetrics.density) return true
                    val s = "$downX,$downY,$x,$y"
                    queueEvent { Native.cmd("selbox", 0, 0, s); host.runOnUiThread { host.refreshUi() } }
                    return true
                }
                if (drawing) {
                    drawing = false
                    queueEvent { if (pcMode) Native.pcTouch(2, x, y) else Native.drawTouch(2, x, y); host.runOnUiThread { host.refreshUi() } }
                } else if (!moved && !multi && System.currentTimeMillis() - downT < 450) {
                    queueEvent {
                        val r = Native.tap(x, y)
                        host.runOnUiThread { host.onTap(r) }
                    }
                }
            }
            MotionEvent.ACTION_CANCEL -> {
                removeCallbacks(longPress)
                if (boxing) { boxing = false; host.selBox(0f, 0f, 0f, 0f, false) }
                if (drawing) { drawing = false; queueEvent { if (pcMode) Native.pcTouch(2, x, y) else Native.drawTouch(2, x, y) } }
            }
        }
        return true
    }
    private fun focusX(e: MotionEvent): Float { var s = 0f; for (i in 0 until e.pointerCount) s += e.getX(i); return s / e.pointerCount }
    private fun focusY(e: MotionEvent): Float { var s = 0f; for (i in 0 until e.pointerCount) s += e.getY(i); return s / e.pointerCount }
}
