package com.geopolit.game

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Shader
import android.view.MotionEvent
import android.view.View

// The map of the player's country for a pledge: every own region tinted by what it can raise (deep blue for
// little, gold for a lot), regions already pledged dull red, the picked one bright with a white edge, region
// borders as thin dark lines and the country's outline light. `ids` is the region grid from Native.natregs
// (w x h, a region, -2 foreign land, -1 water); a tap on an own region picks it.
class PledgeMapView(
    ctx: Context,
    private val ids: IntArray, private val gw: Int, private val gh: Int,
    private val value: Map<Int, Double>, private val busy: Set<Int>,
    private val selected: Int,
    private val onPick: (Int) -> Unit,
) : View(ctx) {
    private val d = ctx.resources.displayMetrics.density
    private val bmp: Bitmap = Bitmap.createBitmap(gw, gh, Bitmap.Config.ARGB_8888)
    private val paint = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
    private val bg = Paint(Paint.ANTI_ALIAS_FLAG)
    private val dst = RectF()

    private fun mix(a: Int, b: Int, t: Double): Int {
        val k = t.coerceIn(0.0, 1.0)
        return Color.rgb((Color.red(a) + (Color.red(b) - Color.red(a)) * k).toInt(), (Color.green(a) + (Color.green(b) - Color.green(a)) * k).toInt(),
            (Color.blue(a) + (Color.blue(b) - Color.blue(a)) * k).toInt())
    }
    // little → a lot: deep blue, teal, green, gold
    private fun ramp(t: Double): Int {
        val s = intArrayOf(Color.rgb(36, 64, 120), Color.rgb(36, 132, 150), Color.rgb(70, 178, 110), Color.rgb(242, 193, 78))
        val x = Math.sqrt(t.coerceIn(0.0, 1.0)) * (s.size - 1)
        val i = x.toInt().coerceAtMost(s.size - 2)
        return mix(s[i], s[i + 1], x - i)
    }

    init {
        val px = IntArray(gw * gh)
        for (j in 0 until gh) for (i in 0 until gw) {
            val k = j * gw + i
            val id = ids[k]
            if (id == -1) { px[k] = Color.TRANSPARENT; continue }
            if (id < 0) { px[k] = Color.rgb(44, 52, 70); continue }
            fun at(x: Int, y: Int) = if (x < 0 || y < 0 || x >= gw || y >= gh) -1 else ids[y * gw + x]
            val nb = intArrayOf(at(i + 1, j), at(i - 1, j), at(i, j + 1), at(i, j - 1))
            val outer = nb.any { it < 0 }
            val inner = nb.any { it >= 0 && it != id }
            var c = when {
                id == selected -> Color.rgb(255, 236, 170)
                id in busy -> Color.rgb(120, 58, 62)
                else -> ramp(value[id] ?: 0.0)
            }
            // a soft shade towards the bottom right gives the land a little relief
            c = mix(c, Color.BLACK, 0.12 * (i + j).toDouble() / (gw + gh))
            px[k] = when {
                outer -> Color.rgb(226, 236, 255)
                inner && (id == selected || nb.any { it == selected }) -> Color.WHITE
                inner -> mix(c, Color.rgb(8, 12, 24), 0.55)
                else -> c
            }
        }
        bmp.setPixels(px, 0, gw, 0, 0, gw, gh)
    }

    override fun onDraw(c: Canvas) {
        bg.shader = LinearGradient(0f, 0f, 0f, height.toFloat(), Color.rgb(14, 34, 66), Color.rgb(8, 18, 38), Shader.TileMode.CLAMP)
        c.drawRoundRect(0f, 0f, width.toFloat(), height.toFloat(), 16 * d, 16 * d, bg)
        val s = minOf(width.toFloat() / gw, height.toFloat() / gh)
        val w = gw * s; val h = gh * s
        dst.set((width - w) / 2f, (height - h) / 2f, (width + w) / 2f, (height + h) / 2f)
        c.drawBitmap(bmp, null, dst, paint)
    }

    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (e.actionMasked == MotionEvent.ACTION_DOWN) { parent?.requestDisallowInterceptTouchEvent(true); return true }
        if (e.actionMasked != MotionEvent.ACTION_UP || dst.width() <= 0f) return true
        val i = ((e.x - dst.left) / dst.width() * gw).toInt(); val j = ((e.y - dst.top) / dst.height() * gh).toInt()
        // a tap near a small region still finds it: the nearest own pixel within a few pixels
        var best = -1; var bd = Int.MAX_VALUE
        for (dy in -4..4) for (dx in -4..4) {
            val x = i + dx; val y = j + dy
            if (x < 0 || y < 0 || x >= gw || y >= gh) continue
            val id = ids[y * gw + x]
            if (id >= 0 && dx * dx + dy * dy < bd) { bd = dx * dx + dy * dy; best = id }
        }
        if (best >= 0) onPick(best)
        return true
    }
}
