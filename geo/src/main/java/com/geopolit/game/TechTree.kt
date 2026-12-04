package com.geopolit.game

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.text.TextUtils
import android.view.GestureDetector
import android.view.MotionEvent
import android.view.View
import android.widget.OverScroller
import org.json.JSONArray

// A research tree in the manner of grand strategy games: the directions of a branch are columns, the years run
// down a time axis on the left, every technology is a card at its year joined to the one before it. Cards show
// their state (had before the game, researched, being researched with its progress, open, waiting for another
// branch, locked, a prospect); the canvas pans and flings with a finger, a tap picks a card.
class TechTreeView(
    ctx: Context,
    private val subs: JSONArray,
    startX: Float, startY: Float,
    private val selected: Pair<Int, Int>?,
    private val onMove: (Float, Float) -> Unit,
    private val onTap: (Int, Int) -> Unit,
) : View(ctx) {
    private val d = ctx.resources.displayMetrics.density
    private fun dp(v: Float) = v * d
    private val colW = dp(156f); private val nodeW = dp(138f); private val nodeH = dp(60f); private val rowH = dp(78f)
    private val axisW = dp(54f); private val headH = dp(46f); private val pad = dp(14f)

    private class Node(val s: Int, val i: Int, val row: Int, val name: String, val year: Int, val done: Boolean, val start: Boolean,
                       val future: Boolean, val next: Boolean, val target: Boolean, val blocked: Boolean, val reqOk: Boolean,
                       val prog: Double, val disc: Int, val rb: Int, val links: List<Triple<Int, Int, Boolean>>)
    private val nodes = ArrayList<Node>()
    private val years = ArrayList<Pair<Int, Int>>()   // (row, year) for the axis labels
    private var rows = 0
    private var ox = startX; private var oy = startY
    private val scroller = OverScroller(ctx)

    init {
        // rows: every distinct year of the branch in order; a direction with two steps in one year pushes the
        // second one row down
        val all = sortedSetOf<Int>()
        for (s in 0 until subs.length()) { val t = subs.getJSONObject(s).getJSONArray("techs"); for (i in 0 until t.length()) all.add(t.getJSONObject(i).optInt("year")) }
        val rank = HashMap<Int, Int>(); all.forEachIndexed { k, y -> rank[y] = k; years.add(Pair(k, y)) }
        for (s in 0 until subs.length()) {
            val sb = subs.getJSONObject(s)
            val t = sb.getJSONArray("techs")
            val lvl = sb.optInt("lvl")
            var prev = -1
            for (i in 0 until t.length()) {
                val o = t.getJSONObject(i)
                val row = maxOf(rank[o.optInt("year")] ?: 0, prev + 1); prev = row
                rows = maxOf(rows, row + 1)
                nodes.add(Node(s, i, row, o.optString("name"), o.optInt("year"), o.optBoolean("done"), o.optBoolean("start"), o.optBoolean("future"),
                    i == lvl, i == lvl && sb.optBoolean("target"), i == lvl && sb.optBoolean("blocked"), o.optBoolean("reqok", true),
                    if (i == lvl) sb.optDouble("prog", 0.0) else 0.0, if (i == lvl) sb.optInt("disc", 0) else 0, o.optInt("rb", -1),
                    o.optJSONArray("links")?.let { a -> (0 until a.length()).map { j -> val x = a.getJSONArray(j); Triple(x.optInt(0), x.optInt(1), x.optBoolean(2)) } } ?: emptyList()))
            }
        }
    }
    private val contentW get() = axisW + pad + subs.length() * colW
    private val contentH get() = headH + pad + rows * rowH + pad
    private fun clamp() {
        ox = ox.coerceIn(minOf(0f, width - contentW), 0f)
        oy = oy.coerceIn(minOf(0f, height - contentH), 0f)
    }
    private fun nodeRect(n: Node) = RectF(axisW + pad + n.s * colW, headH + pad + n.row * rowH, axisW + pad + n.s * colW + nodeW, headH + pad + n.row * rowH + nodeH)

    // first look: the row of the earliest step still to take, a third of the way down
    fun focusFrontier() {
        val r = nodes.filter { it.next }.minOfOrNull { it.row } ?: 0
        oy = -(headH + pad + r * rowH - height / 3f)
        clamp()
    }
    override fun onSizeChanged(w: Int, h: Int, ow: Int, oh: Int) {
        if (ox == 0f && oy == 0f) focusFrontier() else clamp()
    }

    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { strokeWidth = dp(2.5f); strokeCap = Paint.Cap.ROUND }
    private val link = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeCap = Paint.Cap.ROUND }
    private val dash = android.graphics.DashPathEffect(floatArrayOf(dp(6f), dp(5f)), 0f)
    private val path = android.graphics.Path()
    private val ABBR = listOf("ПРОМ", "ЧИПЫ", "ИИ", "ЭНЕРГ", "ЯО", "ОРУЖ")
    private val tp = TextPaint(Paint.ANTI_ALIAS_FLAG).apply { textSize = dp(11.5f) }
    private val small = TextPaint(Paint.ANTI_ALIAS_FLAG).apply { textSize = dp(10f) }
    private val layouts = HashMap<String, StaticLayout>()
    private fun layout(text: String, w: Int, paint: TextPaint, lines: Int, key: String): StaticLayout =
        layouts.getOrPut(key) {
            StaticLayout.Builder.obtain(text, 0, text.length, paint, w).setMaxLines(lines).setEllipsize(TextUtils.TruncateAt.END)
                .setAlignment(Layout.Alignment.ALIGN_NORMAL).setIncludePad(false).build()
        }

    private val GOLD = Color.rgb(242, 193, 78); private val GOOD = Color.rgb(63, 208, 122); private val ACC = Color.rgb(76, 141, 255)
    private val MUT = Color.rgb(147, 163, 196); private val TXT = Color.rgb(238, 243, 255)

    override fun onDraw(c: Canvas) {
        c.drawColor(Color.rgb(10, 15, 28))
        c.save(); c.translate(ox, oy)
        // decade bands across the canvas
        var lastDec = -1; var band = false
        for ((row, y) in years) {
            val dec = y / 10
            if (dec != lastDec) { band = !band; lastDec = dec }
            if (band) { fill.color = Color.argb(14, 140, 170, 220); c.drawRect(axisW, headH + pad + row * rowH - dp(9f), contentW, headH + pad + (row + 1) * rowH - dp(9f), fill) }
        }
        // links: each step to the one before it in its direction
        val byCol = nodes.groupBy { it.s }
        for ((_, col) in byCol) for (k in 1 until col.size) {
            val a = nodeRect(col[k - 1]); val b = nodeRect(col[k])
            line.color = if (col[k].done) (if (col[k].start) Color.argb(200, 76, 141, 255) else GOOD) else Color.argb(70, 140, 170, 220)
            c.drawLine(a.centerX(), a.bottom, b.centerX(), b.top, line)
        }
        // links across the directions: a curve from what is needed to what it opens, an arrow at its end
        val at = HashMap<Long, Node>(); for (n in nodes) at[n.s * 1000L + n.i] = n
        for (n in nodes) for ((s2, i2, ok) in n.links) {
            val f = at[s2 * 1000L + i2] ?: continue
            val a = nodeRect(f); val b = nodeRect(n)
            val sel = selected != null && ((selected.first == n.s && selected.second == n.i) || (selected.first == f.s && selected.second == f.i))
            link.color = when {
                sel -> GOLD
                n.done -> Color.argb(150, 63, 208, 122)
                ok -> Color.argb(170, 120, 170, 255)
                else -> Color.argb(190, 240, 150, 80)
            }
            link.strokeWidth = dp(if (sel) 3f else 2f)
            link.pathEffect = if (ok || n.done) null else dash
            path.reset()
            val ex = b.centerX(); val ey = b.top
            if (b.top - a.bottom > dp(6f)) {
                val sx = a.centerX(); val sy = a.bottom
                val dy = (ey - sy) * 0.55f
                path.moveTo(sx, sy); path.cubicTo(sx, sy + dy, ex, ey - dy, ex, ey)
            } else {
                // the same row: from the side of one card to the top of the other
                val sx = if (a.centerX() < b.centerX()) a.right else a.left; val sy = a.centerY()
                path.moveTo(sx, sy); path.cubicTo(ex, sy, ex, ey - dp(30f), ex, ey)
            }
            c.drawPath(path, link)
            fill.color = link.color
            path.reset(); path.moveTo(ex, ey); path.lineTo(ex - dp(5f), ey - dp(8f)); path.lineTo(ex + dp(5f), ey - dp(8f)); path.close()
            c.drawPath(path, fill)
        }
        // cards
        for (n in nodes) {
            val r = nodeRect(n)
            if (r.right + ox < 0 || r.left + ox > width || r.bottom + oy < 0 || r.top + oy > height) continue
            val (bg, br) = when {
                n.target -> Pair(Color.rgb(74, 58, 18), GOLD)
                n.start -> Pair(Color.rgb(26, 48, 92), Color.argb(200, 76, 141, 255))
                n.done -> Pair(Color.rgb(20, 64, 42), GOOD)
                n.next && n.blocked -> Pair(Color.rgb(56, 30, 34), Color.rgb(230, 110, 100))
                n.next -> Pair(Color.rgb(30, 42, 72), ACC)
                else -> Pair(Color.rgb(20, 27, 44), Color.argb(60, 140, 170, 220))
            }
            fill.color = bg; c.drawRoundRect(r, dp(9f), dp(9f), fill)
            stroke.color = br; stroke.strokeWidth = dp(if (n.next || n.target) 2f else 1.2f); c.drawRoundRect(r, dp(9f), dp(9f), stroke)
            if (selected != null && selected.first == n.s && selected.second == n.i) {
                stroke.color = Color.WHITE; stroke.strokeWidth = dp(2.5f)
                c.drawRoundRect(RectF(r.left - dp(3f), r.top - dp(3f), r.right + dp(3f), r.bottom + dp(3f)), dp(11f), dp(11f), stroke)
            }
            // year (gold for prospects), a mark for the state
            small.color = if (n.future) GOLD else MUT
            c.drawText(n.year.toString(), r.left + dp(8f), r.top + dp(14f), small)
            val mark = when { n.done -> "✓"; n.next && n.blocked -> "🔒"; n.target -> "⏳"; !n.reqOk -> "🔒"; else -> "" }
            // a discount students found: green, next to the year
            var tx = r.left + dp(40f)
            // what another branch must have first: its short name, red while it is missing
            if (n.rb >= 0 && !n.done) {
                small.color = if (n.reqOk) MUT else Color.rgb(255, 120, 110)
                val tag = ABBR.getOrElse(n.rb) { "" }
                c.drawText(tag, tx, r.top + dp(14f), small); tx += small.measureText(tag) + dp(6f)
            }
            if (n.disc > 0) { small.color = GOOD; c.drawText("−${n.disc}%", tx, r.top + dp(14f), small) }
            if (mark.isNotEmpty()) { small.color = if (n.done) (if (n.start) ACC else GOOD) else GOLD; c.drawText(mark, r.right - dp(18f), r.top + dp(14f), small) }
            tp.color = if (n.done || n.next) TXT else MUT
            tp.isFakeBoldText = n.next || n.target
            val l = layout(n.name, (nodeW - dp(16f)).toInt(), tp, 2, "${n.s}_${n.i}_${n.next}")
            c.save(); c.translate(r.left + dp(8f), r.top + dp(19f)); l.draw(c); c.restore()
            if (n.target) {
                fill.color = Color.argb(60, 255, 255, 255); c.drawRoundRect(RectF(r.left + dp(8f), r.bottom - dp(7f), r.right - dp(8f), r.bottom - dp(4f)), dp(2f), dp(2f), fill)
                fill.color = GOLD; c.drawRoundRect(RectF(r.left + dp(8f), r.bottom - dp(7f), r.left + dp(8f) + (nodeW - dp(16f)) * n.prog.toFloat().coerceIn(0f, 1f), r.bottom - dp(4f)), dp(2f), dp(2f), fill)
            }
        }
        c.restore()
        // the column headers stay on top while the canvas scrolls down
        fill.color = Color.rgb(16, 24, 42); c.drawRect(0f, 0f, width.toFloat(), headH, fill)
        c.save(); c.translate(ox, 0f)
        for (s in 0 until subs.length()) {
            val sb = subs.getJSONObject(s)
            val x = axisW + pad + s * colW
            tp.color = TXT; tp.isFakeBoldText = true
            val l = layout(sb.optString("name"), (nodeW - dp(4f)).toInt(), tp, 2, "h$s")
            c.save(); c.translate(x, dp(5f)); l.draw(c); c.restore()
            small.color = MUT; c.drawText("${sb.optInt("lvl")}/${sb.optInt("max")}", x + nodeW - dp(34f), headH - dp(5f), small)
        }
        c.restore()
        // the time axis stays on the left while the canvas scrolls sideways
        fill.color = Color.rgb(16, 24, 42); c.drawRect(0f, headH, axisW, height.toFloat(), fill)
        c.save(); c.translate(0f, oy)
        small.color = MUT; small.isFakeBoldText = true
        for ((row, y) in years) {
            val yy = headH + pad + row * rowH + dp(14f)
            if (yy + oy < headH + dp(8f)) continue
            small.color = if (y > 2026) GOLD else if (y % 10 == 0 || row == 0) TXT else MUT
            c.drawText(y.toString(), dp(8f), yy, small)
        }
        small.isFakeBoldText = false
        c.restore()
        fill.color = Color.rgb(16, 24, 42); c.drawRect(0f, 0f, axisW, headH, fill)
        stroke.color = Color.argb(60, 140, 170, 220); stroke.strokeWidth = dp(1f)
        c.drawLine(0f, headH, width.toFloat(), headH, stroke); c.drawLine(axisW, 0f, axisW, height.toFloat(), stroke)
    }

    private val gd = GestureDetector(ctx, object : GestureDetector.SimpleOnGestureListener() {
        override fun onDown(e: MotionEvent): Boolean { scroller.forceFinished(true); return true }
        override fun onScroll(e1: MotionEvent?, e2: MotionEvent, dx: Float, dy: Float): Boolean {
            ox -= dx; oy -= dy; clamp(); onMove(ox, oy); invalidate(); return true
        }
        override fun onFling(e1: MotionEvent?, e2: MotionEvent, vx: Float, vy: Float): Boolean {
            scroller.fling(ox.toInt(), oy.toInt(), vx.toInt(), vy.toInt(), minOf(0f, width - contentW).toInt(), 0, minOf(0f, height - contentH).toInt(), 0)
            postInvalidateOnAnimation(); return true
        }
        override fun onSingleTapUp(e: MotionEvent): Boolean {
            val x = e.x - ox; val y = e.y - oy
            if (e.x < axisW || e.y < headH) return false
            nodes.firstOrNull { nodeRect(it).contains(x, y) }?.let { onTap(it.s, it.i) }
            return true
        }
    })
    override fun computeScroll() {
        if (scroller.computeScrollOffset()) { ox = scroller.currX.toFloat(); oy = scroller.currY.toFloat(); clamp(); onMove(ox, oy); postInvalidateOnAnimation() }
    }
    override fun onTouchEvent(e: MotionEvent): Boolean {
        // the screen around scrolls too: keep the finger for the tree
        if (e.actionMasked == MotionEvent.ACTION_DOWN) parent?.requestDisallowInterceptTouchEvent(true)
        return gd.onTouchEvent(e) || super.onTouchEvent(e)
    }
}
