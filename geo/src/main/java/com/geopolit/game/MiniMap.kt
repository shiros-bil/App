package com.geopolit.game

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.view.MotionEvent
import android.view.View
import java.nio.ByteBuffer

// the world in miniature (each land pixel in the colour of the nation that controls it, from Native.minimap)
// with a frame around the part shown on screen; tapping or dragging on it moves the camera there
class MiniMap(ctx: Context, private val onGo: (Float, Float) -> Unit) : View(ctx) {
    private var bmp: Bitmap? = null
    private var vp = floatArrayOf(0f, 0f, 1f, 1f)
    private val bmpPaint = Paint(Paint.FILTER_BITMAP_FLAG)
    private val frame = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; color = Color.WHITE; strokeWidth = 1.5f * ctx.resources.displayMetrics.density }
    private val clip = Path()
    private val r = 8f * ctx.resources.displayMetrics.density

    fun setImage(w: Int, h: Int, rgba: ByteArray) {
        if (rgba.size != w * h * 4) return
        val b = bmp?.takeIf { it.width == w && it.height == h } ?: Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888).also { bmp = it }
        b.copyPixelsFromBuffer(ByteBuffer.wrap(rgba))
        invalidate()
    }
    fun setView(x0: Float, y0: Float, x1: Float, y1: Float) {
        if (vp[0] == x0 && vp[1] == y0 && vp[2] == x1 && vp[3] == y1) return
        vp = floatArrayOf(x0, y0, x1, y1); invalidate()
    }

    override fun onDraw(c: Canvas) {
        val w = width.toFloat(); val h = height.toFloat()
        clip.reset(); clip.addRoundRect(RectF(0f, 0f, w, h), r, r, Path.Direction.CW)
        c.save(); c.clipPath(clip)
        bmp?.let { c.drawBitmap(it, null, RectF(0f, 0f, w, h), bmpPaint) } ?: c.drawColor(Color.rgb(18, 52, 88))
        // the visible part: whole world wide when zoomed out, otherwise a frame (drawn twice across the date line)
        val fw = vp[2] - vp[0]
        if (fw < 0.98f) {
            val x0 = vp[0] - Math.floor(vp[0].toDouble()).toFloat()
            val y0 = vp[1].coerceIn(0f, 1f) * h; val y1 = vp[3].coerceIn(0f, 1f) * h
            c.drawRect(x0 * w, y0, (x0 + fw) * w, y1, frame)
            if (x0 + fw > 1f) c.drawRect((x0 - 1f) * w, y0, (x0 - 1f + fw) * w, y1, frame)
        }
        c.restore()
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (width == 0 || height == 0) return false
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_MOVE -> {
                parent?.requestDisallowInterceptTouchEvent(true)
                onGo((e.x / width).coerceIn(0f, 1f), (e.y / height).coerceIn(0f, 1f))
            }
        }
        return true
    }
}
