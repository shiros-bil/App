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
class DonutView(ctx: Context, private val values: List<Double>, private val center: String, private val sub: String) : View(ctx) {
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
            arc.color = RING[i % RING.size]
            c.drawArc(r, a, maxOf(sw - 1.2f, 0.5f), false, arc)
            a += sw
        }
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
