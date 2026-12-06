package com.geopolit.game

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.DashPathEffect
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Shader
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.text.TextUtils
import android.view.GestureDetector
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import android.widget.OverScroller
import org.json.JSONArray

// A research tree in the manner of grand strategy games: the directions of a branch are columns, technologies go
// down them in the order they came, each joined to the one before it and to what it needs in other columns.
// Cards show their state (had before the game, researched, being researched — glowing gold with its progress —
// open, waiting, locked, a prospect). The canvas pans and flings with a finger, zooms with two fingers or the
// buttons (zoomBy, fitAll); a tap picks a card.
class TechTreeView(
    ctx: Context,
    private val subs: JSONArray,
    startX: Float, startY: Float, startScale: Float,
    private val selected: Pair<Int, Int>?,
    private val onMove: (Float, Float, Float) -> Unit,
    private val onTap: (Int, Int) -> Unit,
) : View(ctx) {
    private val d = ctx.resources.displayMetrics.density
    private fun dp(v: Float) = v * d
    private val colW = dp(176f); private val nodeW = dp(152f); private val nodeH = dp(64f); private val rowH = dp(88f)
    private val headH = dp(52f); private val pad = dp(16f)

    private class Node(val s: Int, val i: Int, val row: Int, val name: String, val done: Boolean, val start: Boolean,
                       val future: Boolean, val next: Boolean, val target: Boolean, val blocked: Boolean, val reqOk: Boolean,
                       val prog: Double, val disc: Int, val rb: Int, val links: List<Triple<Int, Int, Boolean>>)
    private val nodes = ArrayList<Node>()
    private var rows = 0
    private var ox = startX; private var oy = startY; private var sc = if (startScale > 0f) startScale else 1f
    private val scroller = OverScroller(ctx)

    init {
        // rows: technologies in the order they came across the whole branch (a direction with two in one year
        // pushes the second one row down)
        val all = sortedSetOf<Int>()
        for (s in 0 until subs.length()) { val t = subs.getJSONObject(s).getJSONArray("techs"); for (i in 0 until t.length()) all.add(t.getJSONObject(i).optInt("year")) }
        val rank = HashMap<Int, Int>(); all.forEachIndexed { k, y -> rank[y] = k }
        for (s in 0 until subs.length()) {
            val sb = subs.getJSONObject(s)
            val t = sb.getJSONArray("techs")
            val lvl = sb.optInt("lvl")
            var prev = -1
            for (i in 0 until t.length()) {
                val o = t.getJSONObject(i)
                val row = maxOf(rank[o.optInt("year")] ?: 0, prev + 1); prev = row
                rows = maxOf(rows, row + 1)
                nodes.add(Node(s, i, row, o.optString("name"), o.optBoolean("done"), o.optBoolean("start"), o.optBoolean("future"),
                    i == lvl, i == lvl && sb.optBoolean("target"), i == lvl && sb.optBoolean("blocked"), o.optBoolean("reqok", true),
                    if (i == lvl) sb.optDouble("prog", 0.0) else 0.0, if (i == lvl) sb.optInt("disc", 0) else 0, o.optInt("rb", -1),
                    o.optJSONArray("links")?.let { a -> (0 until a.length()).map { j -> val x = a.getJSONArray(j); Triple(x.optInt(0), x.optInt(1), x.optBoolean(2)) } } ?: emptyList()))
            }
        }
    }
    private val contentW get() = pad * 2 + subs.length() * colW - (colW - nodeW)
    private val contentH get() = headH + pad + rows * rowH + pad
    // zoomed out the branch fills the width and scrolls down (fitting all of its height made it a thin strip)
    private val minSc get() = minOf(1f, width / contentW).coerceAtLeast(0.3f)
    private fun clamp() {
        sc = sc.coerceIn(minSc, 1.8f)
        val w = contentW * sc; val h = contentH * sc
        ox = if (w <= width) (width - w) / 2f else ox.coerceIn(width - w, 0f)
        oy = if (h <= height) 0f else oy.coerceIn(height - h, 0f)
    }
    private fun nodeRect(n: Node): RectF { val x = pad + n.s * colW; val y = headH + pad + n.row * rowH; return RectF(x, y, x + nodeW, y + nodeH) }

    // the first look: the earliest technology still to take, a third of the way down
    fun focusFrontier() {
        val r = nodes.filter { it.target }.minOfOrNull { it.row } ?: nodes.filter { it.next }.minOfOrNull { it.row } ?: 0
        oy = -((headH + pad + r * rowH) * sc - height / 3f)
        clamp()
    }
    // zoomed all the way out: the branch across the whole width
    fun fitAll() { sc = minSc; clamp(); onMove(ox, oy, sc); invalidate() }
    // zoom around the middle of the view
    fun zoomBy(f: Float) {
        val nsc = (sc * f).coerceIn(minSc, 1.8f)
        val cx = width / 2f; val cy = height / 2f
        ox = cx - (cx - ox) * nsc / sc; oy = cy - (cy - oy) * nsc / sc; sc = nsc
        clamp(); onMove(ox, oy, sc); invalidate()
    }
    override fun onSizeChanged(w: Int, h: Int, ow: Int, oh: Int) {
        if (ox == 0f && oy == 0f) focusFrontier() else clamp()
    }

    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { strokeWidth = dp(3f); strokeCap = Paint.Cap.ROUND }
    private val link = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeCap = Paint.Cap.ROUND }
    private val dash = DashPathEffect(floatArrayOf(dp(6f), dp(5f)), 0f)
    private val path = Path()
    private val ABBR = listOf("ПРОМ", "ЧИПЫ", "ИИ", "ЭНЕРГ", "ЯО", "ОРУЖ")
    private val tp = TextPaint(Paint.ANTI_ALIAS_FLAG).apply { textSize = dp(12.5f) }
    private val head = TextPaint(Paint.ANTI_ALIAS_FLAG).apply { textSize = dp(13f); isFakeBoldText = true }
    private val small = TextPaint(Paint.ANTI_ALIAS_FLAG).apply { textSize = dp(10f); isFakeBoldText = true }
    private val layouts = HashMap<String, StaticLayout>()
    private fun layout(text: String, w: Int, paint: TextPaint, lines: Int, key: String): StaticLayout =
        layouts.getOrPut(key) {
            StaticLayout.Builder.obtain(text, 0, text.length, paint, w).setMaxLines(lines).setEllipsize(TextUtils.TruncateAt.END)
                .setAlignment(Layout.Alignment.ALIGN_NORMAL).setIncludePad(false).build()
        }

    private val GOLD = Color.rgb(242, 193, 78); private val GOOD = Color.rgb(63, 208, 122); private val ACC = Color.rgb(76, 141, 255)
    private val MUT = Color.rgb(147, 163, 196); private val TXT = Color.rgb(238, 243, 255)

    override fun onDraw(c: Canvas) {
        c.drawColor(Color.rgb(9, 13, 25))
        val t = (System.currentTimeMillis() % 1600L) / 1600f
        val pulse = (0.5f + 0.5f * Math.sin(t * 2 * Math.PI).toFloat())
        c.save(); c.translate(ox, oy); c.scale(sc, sc)
        // a dotted grid
        fill.color = Color.argb(22, 140, 170, 220)
        val step = dp(22f)
        val x0 = maxOf(0f, -ox / sc); val x1 = minOf(contentW, (width - ox) / sc); val y0 = maxOf(headH, -oy / sc); val y1 = minOf(contentH, (height - oy) / sc)
        if (sc > 0.35f) {
            var gy = Math.ceil((y0 / step).toDouble()).toFloat() * step
            while (gy < y1) { var gx = Math.ceil((x0 / step).toDouble()).toFloat() * step; while (gx < x1) { c.drawCircle(gx, gy, dp(1.2f), fill); gx += step }; gy += step }
        }
        // the columns as faint lanes
        for (s in 0 until subs.length()) {
            fill.color = Color.argb(if (s % 2 == 0) 12 else 6, 140, 170, 220)
            c.drawRoundRect(RectF(pad + s * colW - dp(8f), headH + dp(4f), pad + s * colW + nodeW + dp(8f), contentH - dp(4f)), dp(14f), dp(14f), fill)
        }
        // each technology joined to the one before it in its direction
        val byCol = nodes.groupBy { it.s }
        for ((_, col) in byCol) for (k in 1 until col.size) {
            val a = nodeRect(col[k - 1]); val b = nodeRect(col[k])
            line.color = if (col[k].done) (if (col[k].start) Color.argb(200, 76, 141, 255) else GOOD) else if (col[k].target) GOLD else Color.argb(70, 140, 170, 220)
            c.drawLine(a.centerX(), a.bottom, b.centerX(), b.top, line)
        }
        // links across the directions: a curve from what is needed to what it opens, an arrow at its end
        val at = HashMap<Long, Node>(); for (n in nodes) at[n.s * 1000L + n.i] = n
        for (n in nodes) for ((s2, i2, ok) in n.links) {
            val f = at[s2 * 1000L + i2] ?: continue
            val a = nodeRect(f); val b = nodeRect(n)
            val sel = selected != null && ((selected.first == n.s && selected.second == n.i) || (selected.first == f.s && selected.second == f.i))
            link.color = when { sel -> GOLD; n.done -> Color.argb(140, 63, 208, 122); ok -> Color.argb(170, 120, 170, 255); else -> Color.argb(190, 240, 150, 80) }
            link.strokeWidth = dp(if (sel) 3.5f else 2.2f)
            link.pathEffect = if (ok || n.done) null else dash
            path.reset()
            val ex = b.centerX(); val ey = b.top
            if (b.top - a.bottom > dp(6f)) {
                val sx = a.centerX(); val sy = a.bottom; val dy = (ey - sy) * 0.55f
                path.moveTo(sx, sy); path.cubicTo(sx, sy + dy, ex, ey - dy, ex, ey)
            } else {
                val sx = if (a.centerX() < b.centerX()) a.right else a.left; val sy = a.centerY()
                path.moveTo(sx, sy); path.cubicTo(ex, sy, ex, ey - dp(30f), ex, ey)
            }
            c.drawPath(path, link)
            fill.color = link.color
            path.reset(); path.moveTo(ex, ey); path.lineTo(ex - dp(5f), ey - dp(8f)); path.lineTo(ex + dp(5f), ey - dp(8f)); path.close()
            c.drawPath(path, fill)
        }
        // cards
        var glowing = false
        for (n in nodes) {
            val r = nodeRect(n)
            if ((r.right * sc + ox) < 0 || (r.left * sc + ox) > width || (r.bottom * sc + oy) < 0 || (r.top * sc + oy) > height) continue
            val (top, bot, acc) = when {
                n.target -> Triple(Color.rgb(112, 84, 22), Color.rgb(62, 46, 12), GOLD)
                n.start -> Triple(Color.rgb(30, 56, 104), Color.rgb(18, 34, 66), ACC)
                n.done -> Triple(Color.rgb(24, 78, 50), Color.rgb(14, 46, 30), GOOD)
                n.next && (n.blocked || !n.reqOk) -> Triple(Color.rgb(64, 34, 38), Color.rgb(38, 22, 26), Color.rgb(230, 110, 100))
                n.next -> Triple(Color.rgb(34, 50, 86), Color.rgb(22, 32, 58), Color.rgb(120, 175, 255))
                else -> Triple(Color.rgb(24, 31, 50), Color.rgb(17, 22, 37), Color.argb(70, 140, 170, 220))
            }
            // the ones being researched glow and breathe
            if (n.target) {
                glowing = true
                for (k in 1..3) {
                    stroke.color = Color.argb(((70 - k * 18) * (0.6f + 0.4f * pulse)).toInt().coerceAtLeast(0), 242, 193, 78)
                    stroke.strokeWidth = dp(3f)
                    val g = dp(2.5f * k)
                    c.drawRoundRect(RectF(r.left - g, r.top - g, r.right + g, r.bottom + g), dp(12f) + g, dp(12f) + g, stroke)
                }
            }
            fill.shader = LinearGradient(0f, r.top, 0f, r.bottom, top, bot, Shader.TileMode.CLAMP)
            c.drawRoundRect(r, dp(12f), dp(12f), fill)
            fill.shader = null
            // the state as a stripe on the left
            fill.color = acc
            c.drawRoundRect(RectF(r.left, r.top + dp(8f), r.left + dp(4f), r.bottom - dp(8f)), dp(2f), dp(2f), fill)
            stroke.color = if (n.target) GOLD else if (n.next) Color.argb(200, Color.red(acc), Color.green(acc), Color.blue(acc)) else Color.argb(60, 140, 170, 220)
            stroke.strokeWidth = dp(if (n.next || n.target) 1.8f else 1f)
            c.drawRoundRect(r, dp(12f), dp(12f), stroke)
            if (selected != null && selected.first == n.s && selected.second == n.i) {
                stroke.color = Color.WHITE; stroke.strokeWidth = dp(2.5f)
                c.drawRoundRect(RectF(r.left - dp(4f), r.top - dp(4f), r.right + dp(4f), r.bottom + dp(4f)), dp(15f), dp(15f), stroke)
            }
            // the top line: what another branch must give first, a discount, the state mark
            var tx = r.left + dp(12f); val ty = r.top + dp(15f)
            if (n.rb >= 0 && !n.done) {
                small.color = if (n.reqOk) MUT else Color.rgb(255, 120, 110)
                val tag = ABBR.getOrElse(n.rb) { "" }
                c.drawText(tag, tx, ty, small); tx += small.measureText(tag) + dp(7f)
            }
            if (n.future) { small.color = GOLD; c.drawText("★", tx, ty, small); tx += small.measureText("★") + dp(7f) }
            if (n.disc > 0) { small.color = GOOD; c.drawText("−${n.disc}%", tx, ty, small) }
            val mark = when { n.done -> "✓"; n.target -> "⏳"; n.next && (n.blocked || !n.reqOk) -> "🔒"; else -> "" }
            if (mark.isNotEmpty()) { small.color = acc; c.drawText(mark, r.right - dp(20f), ty, small) }
            tp.color = if (n.done || n.next) TXT else MUT
            tp.isFakeBoldText = n.next || n.target
            val l = layout(n.name, (nodeW - dp(22f)).toInt(), tp, 2, "${n.s}_${n.i}_${n.next}")
            c.save(); c.translate(r.left + dp(12f), r.top + dp(21f)); l.draw(c); c.restore()
            if (n.target) {
                fill.color = Color.argb(70, 0, 0, 0); c.drawRoundRect(RectF(r.left + dp(12f), r.bottom - dp(9f), r.right - dp(10f), r.bottom - dp(5f)), dp(2f), dp(2f), fill)
                fill.color = GOLD; c.drawRoundRect(RectF(r.left + dp(12f), r.bottom - dp(9f), r.left + dp(12f) + (nodeW - dp(22f)) * n.prog.toFloat().coerceIn(0.02f, 1f), r.bottom - dp(5f)), dp(2f), dp(2f), fill)
            }
        }
        c.restore()
        // the column headers stay on top while the canvas scrolls down
        c.save(); c.translate(ox, 0f); c.scale(sc, sc)
        fill.shader = LinearGradient(0f, 0f, 0f, headH, Color.rgb(22, 32, 58), Color.rgb(14, 20, 38), Shader.TileMode.CLAMP)
        c.drawRect(-ox / sc, 0f, (width - ox) / sc, headH, fill)
        fill.shader = null
        for (s in 0 until subs.length()) {
            val sb = subs.getJSONObject(s)
            val x = pad + s * colW
            head.color = TXT
            val l = layout(sb.optString("name"), (nodeW - dp(36f)).toInt(), head, 2, "h$s")
            c.save(); c.translate(x, (headH - l.height) / 2f); l.draw(c); c.restore()
            small.color = GOLD
            val cnt = "${sb.optInt("lvl")}/${sb.optInt("max")}"
            c.drawText(cnt, x + nodeW - small.measureText(cnt), headH / 2f + dp(4f), small)
        }
        c.restore()
        stroke.color = Color.argb(70, 140, 170, 220); stroke.strokeWidth = dp(1f)
        c.drawLine(0f, headH * sc, width.toFloat(), headH * sc, stroke)
        if (glowing) postInvalidateDelayed(60)
    }

    private val sgd = ScaleGestureDetector(ctx, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
        override fun onScale(g: ScaleGestureDetector): Boolean {
            val nsc = (sc * g.scaleFactor).coerceIn(minSc, 1.8f)
            ox = g.focusX - (g.focusX - ox) * nsc / sc; oy = g.focusY - (g.focusY - oy) * nsc / sc; sc = nsc
            clamp(); onMove(ox, oy, sc); invalidate(); return true
        }
    })
    private val gd = GestureDetector(ctx, object : GestureDetector.SimpleOnGestureListener() {
        override fun onDown(e: MotionEvent): Boolean { scroller.forceFinished(true); return true }
        override fun onScroll(e1: MotionEvent?, e2: MotionEvent, dx: Float, dy: Float): Boolean {
            if (sgd.isInProgress) return true
            ox -= dx; oy -= dy; clamp(); onMove(ox, oy, sc); invalidate(); return true
        }
        override fun onFling(e1: MotionEvent?, e2: MotionEvent, vx: Float, vy: Float): Boolean {
            val w = contentW * sc; val h = contentH * sc
            scroller.fling(ox.toInt(), oy.toInt(), vx.toInt(), vy.toInt(), minOf(0f, width - w).toInt(), maxOf(0f, (width - w) / 2f).toInt(), minOf(0f, height - h).toInt(), 0)
            postInvalidateOnAnimation(); return true
        }
        override fun onSingleTapConfirmed(e: MotionEvent): Boolean {
            val x = (e.x - ox) / sc; val y = (e.y - oy) / sc
            if (e.y < headH * sc) return false
            nodes.firstOrNull { nodeRect(it).contains(x, y) }?.let { onTap(it.s, it.i) }
            return true
        }
        override fun onDoubleTap(e: MotionEvent): Boolean {
            // a double tap zooms in (or back out to the whole branch)
            if (sc < 0.9f) { val nsc = 1f; ox = e.x - (e.x - ox) * nsc / sc; oy = e.y - (e.y - oy) * nsc / sc; sc = nsc; clamp(); onMove(ox, oy, sc); invalidate() } else fitAll()
            return true
        }
    })
    override fun computeScroll() {
        if (scroller.computeScrollOffset()) { ox = scroller.currX.toFloat(); oy = scroller.currY.toFloat(); clamp(); onMove(ox, oy, sc); postInvalidateOnAnimation() }
    }
    override fun onTouchEvent(e: MotionEvent): Boolean {
        // the screen around scrolls too: keep the finger for the tree
        if (e.actionMasked == MotionEvent.ACTION_DOWN) parent?.requestDisallowInterceptTouchEvent(true)
        sgd.onTouchEvent(e)
        return gd.onTouchEvent(e) || super.onTouchEvent(e)
    }
}
