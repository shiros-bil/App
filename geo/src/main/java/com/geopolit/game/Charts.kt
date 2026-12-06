package com.geopolit.game

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.view.View

// colours for the parts of a ring (taxes, spending lines...)
val RING = intArrayOf(
    Color.rgb(76, 141, 255), Color.rgb(63, 208, 122), Color.rgb(242, 193, 78), Color.rgb(255, 120, 100),
    Color.rgb(176, 104, 206), Color.rgb(64, 200, 210), Color.rgb(255, 160, 60), Color.rgb(150, 160, 180),
)

// a ring (donut) of shares with the total in the middle
class DonutView(ctx: Context, private val values: List<Double>, private val center: String, private val sub: String, private val colors: List<Int>? = null) : View(ctx) {
    private val d = ctx.resources.displayMetrics.density
    private val arc = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = 16f * d; strokeCap = Paint.Cap.BUTT }
    private val txt = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.rgb(238, 243, 255); textAlign = Paint.Align.CENTER; isFakeBoldText = true; textSize = 15f * d }
    private val small = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.rgb(147, 163, 196); textAlign = Paint.Align.CENTER; textSize = 11f * d }

    override fun onDraw(c: Canvas) {
        val s = minOf(width, height).toFloat()
        val r = RectF((width - s) / 2 + arc.strokeWidth / 2, (height - s) / 2 + arc.strokeWidth / 2, (width + s) / 2 - arc.strokeWidth / 2, (height + s) / 2 - arc.strokeWidth / 2)
        val tot = values.sum().takeIf { it > 0 } ?: 1.0
        var a = -90f
        for ((i, v) in values.withIndex()) {
            val sw = (v / tot * 360.0).toFloat()
            if (sw <= 0f) continue
            arc.color = colors?.getOrNull(i) ?: RING[i % RING.size]
            c.drawArc(r, a, maxOf(sw - 1.2f, 0.5f), false, arc)
            a += sw
        }
        // the total shrinks to fit inside a small ring
        txt.textSize = 15f * d
        val room = s - arc.strokeWidth * 2 - 14 * d
        if (txt.measureText(center) > room) txt.textSize *= room / txt.measureText(center)
        c.drawText(center, width / 2f, height / 2f + 2 * d, txt)
        c.drawText(sub, width / 2f, height / 2f + 16 * d, small)
    }
}

// a small line chart of a monthly series with its last value
class LineChart(ctx: Context, private val values: List<Double>, private val color: Int, private val title: String, private val last: String) : View(ctx) {
    private val d = ctx.resources.displayMetrics.density
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = 2.2f * d; this.color = color; strokeJoin = Paint.Join.ROUND }
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL; this.color = Color.argb(40, Color.red(color), Color.green(color), Color.blue(color)) }
    private val grid = Paint().apply { this.color = Color.argb(30, 140, 170, 220); strokeWidth = 1f * d }
    private val head = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = Color.rgb(147, 163, 196); textSize = 11.5f * d }
    private val big = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = Color.rgb(238, 243, 255); textSize = 15f * d; isFakeBoldText = true; textAlign = Paint.Align.RIGHT }
    private val empty = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = Color.rgb(147, 163, 196); textSize = 11f * d; textAlign = Paint.Align.CENTER }

    override fun onDraw(c: Canvas) {
        c.save(); c.translate(paddingLeft.toFloat(), paddingTop.toFloat())
        val w = (width - paddingLeft - paddingRight).toFloat(); val h = (height - paddingTop - paddingBottom).toFloat()
        drawIn(c, w, h)
        c.restore()
    }
    private fun drawIn(c: Canvas, w: Float, h: Float) {
        c.drawText(title, 0f, 13 * d, head)
        c.drawText(last, w, 15 * d, big)
        val top = 24 * d; val bot = h - 4 * d
        for (k in 0..2) { val y = top + (bot - top) * k / 2f; c.drawLine(0f, y, w, y, grid) }
        if (values.size < 2) {
            c.drawText("история появится через месяц игры", w / 2, (top + bot) / 2 + 4 * d, empty)
            return
        }
        var lo = values.minOrNull() ?: 0.0; var hi = values.maxOrNull() ?: 1.0
        if (hi - lo < 1e-9) { hi += 1.0; lo -= 1.0 }
        val pad = (hi - lo) * 0.1; lo -= pad; hi += pad
        val p = Path(); val f = Path()
        for ((i, v) in values.withIndex()) {
            val x = w * i / (values.size - 1)
            val y = (bot - (v - lo) / (hi - lo) * (bot - top)).toFloat()
            if (i == 0) { p.moveTo(x, y); f.moveTo(x, bot); f.lineTo(x, y) } else { p.lineTo(x, y); f.lineTo(x, y) }
        }
        f.lineTo(w, bot); f.close()
        c.drawPath(f, fill)
        c.drawPath(p, line)
    }
}

// a horizontal bar: a rounded track with the filled share (0..1), or, diverging, a fill from the middle to
// the left (negative) or right (positive) for -1..1
class BarView(ctx: Context, private val v: Double, private val color: Int, private val diverging: Boolean = false) : View(ctx) {
    private val d = ctx.resources.displayMetrics.density
    private val track = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = Color.argb(34, 140, 170, 220) }
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = color }
    private val mid = Paint().apply { this.color = Color.argb(90, 238, 243, 255); strokeWidth = 1.2f * d }

    override fun onDraw(c: Canvas) {
        val w = width.toFloat(); val h = height.toFloat(); val r = h / 2
        c.drawRoundRect(RectF(0f, 0f, w, h), r, r, track)
        if (!diverging) {
            val f = v.coerceIn(0.0, 1.0).toFloat()
            if (f > 0f) c.drawRoundRect(RectF(0f, 0f, maxOf(w * f, h), h), r, r, fill)
        } else {
            val f = v.coerceIn(-1.0, 1.0).toFloat()
            val cx = w / 2
            if (f > 0f) c.drawRoundRect(RectF(cx, 0f, cx + maxOf(cx * f, 2f), h), r, r, fill)
            if (f < 0f) c.drawRoundRect(RectF(cx + minOf(cx * f, -2f), 0f, cx, h), r, r, fill)
            c.drawLine(cx, -2f, cx, h + 2f, mid)
        }
    }
}

// one bar split into parts (shares of a whole), each in its colour
class StackBar(ctx: Context, private val values: List<Double>, private val colors: IntArray) : View(ctx) {
    private val d = ctx.resources.displayMetrics.density
    private val p = Paint(Paint.ANTI_ALIAS_FLAG)
    private val clip = Path()

    override fun onDraw(c: Canvas) {
        val w = width.toFloat(); val h = height.toFloat()
        clip.reset(); clip.addRoundRect(RectF(0f, 0f, w, h), h / 2, h / 2, Path.Direction.CW)
        c.save(); c.clipPath(clip)
        val tot = values.sum().takeIf { it > 0 } ?: 1.0
        var x = 0f
        for ((i, v) in values.withIndex()) {
            val sw = (v / tot * w).toFloat()
            p.color = colors[i % colors.size]
            c.drawRect(x, 0f, x + sw, h, p)
            x += sw
        }
        c.restore()
    }
}

// red (bad) through yellow to green (good) for a goodness of 0..1
fun goodColor(g: Double): Int {
    val t = g.coerceIn(0.0, 1.0)
    val (a, b, f) = if (t < 0.5) Triple(intArrayOf(255, 90, 90), intArrayOf(242, 193, 78), t * 2) else Triple(intArrayOf(242, 193, 78), intArrayOf(63, 208, 122), t * 2 - 1)
    return Color.rgb((a[0] + (b[0] - a[0]) * f).toInt(), (a[1] + (b[1] - a[1]) * f).toInt(), (a[2] + (b[2] - a[2]) * f).toInt())
}

// a slider: a track filled to the value in the colour of how good the value is, a mark at the usual level, a
// thumb to drag; the value is reported when the finger lifts (and shown while dragging)
class SliderView(
    ctx: Context, private val min: Double, private val max: Double, private var value: Double, private val step: Double,
    private val norm: Double, private val good: (Double) -> Double, private val onMove: (Double) -> Unit, private val onSet: (Double) -> Unit,
) : View(ctx) {
    private val d = ctx.resources.displayMetrics.density
    private val track = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.argb(40, 140, 170, 220) }
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val thumb = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE }
    private val ring = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = 3f * d }
    private val mark = Paint().apply { color = Color.argb(170, 238, 243, 255); strokeWidth = 2f * d }

    // moved from outside (a typed number): the thumb jumps there, nothing is reported
    fun set(v: Double) { value = v.coerceIn(min, max); invalidate() }
    private fun xOf(v: Double): Float {
        val pad = 12 * d
        return (pad + (width - 2 * pad) * ((v - min) / (max - min)).coerceIn(0.0, 1.0)).toFloat()
    }
    override fun onDraw(c: Canvas) {
        val cy = height / 2f; val h = 7 * d; val pad = 12 * d
        c.drawRoundRect(RectF(pad, cy - h / 2, width - pad, cy + h / 2), h / 2, h / 2, track)
        val col = goodColor(good(value))
        fill.color = col
        c.drawRoundRect(RectF(pad, cy - h / 2, maxOf(xOf(value), pad + h), cy + h / 2), h / 2, h / 2, fill)
        if (norm > min && norm < max) c.drawLine(xOf(norm), cy - 9 * d, xOf(norm), cy + 9 * d, mark)
        ring.color = col
        c.drawCircle(xOf(value), cy, 10 * d, thumb)
        c.drawCircle(xOf(value), cy, 10 * d, ring)
    }
    override fun onTouchEvent(e: android.view.MotionEvent): Boolean {
        val pad = 12 * d
        val f = ((e.x - pad) / (width - 2 * pad)).coerceIn(0f, 1f)
        val v = (Math.round((min + (max - min) * f) / step) * step).coerceIn(min, max)
        when (e.actionMasked) {
            android.view.MotionEvent.ACTION_DOWN -> { parent?.requestDisallowInterceptTouchEvent(true); value = v; onMove(v); invalidate() }
            android.view.MotionEvent.ACTION_MOVE -> { if (v != value) { value = v; onMove(v); invalidate() } }
            android.view.MotionEvent.ACTION_UP -> { value = v; invalidate(); onSet(v) }
            android.view.MotionEvent.ACTION_CANCEL -> invalidate()
        }
        return true
    }
}
