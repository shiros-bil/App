package com.geopolit.game

import android.content.Context
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import android.graphics.BitmapFactory

// Small view toolkit reproducing the old HTML look (dark glass panels, rounded chips, lucide icons).
object C {
    val PANEL = Color.argb(219, 12, 18, 32)
    val PANEL2 = Color.argb(230, 20, 30, 52)
    val LINE = Color.argb(41, 140, 170, 220)
    val TXT = Color.rgb(238, 243, 255)
    val MUT = Color.rgb(147, 163, 196)
    val ACC = Color.rgb(76, 141, 255)
    val GOOD = Color.rgb(63, 208, 122)
    val BAD = Color.rgb(255, 90, 90)
    val GOLD = Color.rgb(242, 193, 78)
    val RED = Color.rgb(145, 33, 38)
    val GREEN = Color.rgb(27, 107, 61)
    val FTB_GO = Color.rgb(47, 158, 68)
}

// a label that never breaks a word in the middle: if its longest word does not fit the width it gets, the
// text shrinks (down to minSp) instead; words still wrap onto a second line between them
class FitText(ctx: Context, private val maxSp: Float, private val minSp: Float = 9.5f) : TextView(ctx) {
    override fun onMeasure(wSpec: Int, hSpec: Int) {
        val mode = MeasureSpec.getMode(wSpec)
        val avail = MeasureSpec.getSize(wSpec) - paddingLeft - paddingRight
        if (mode != MeasureSpec.UNSPECIFIED && avail > 0) {
            val dm = resources.displayMetrics
            val words = text.toString().split(' ', '\n').filter { it.isNotEmpty() }
            var sp = maxSp
            val p = android.text.TextPaint(paint)
            while (sp > minSp) {
                p.textSize = sp * dm.scaledDensity
                if (words.all { p.measureText(it) <= avail }) break
                sp -= 0.5f
            }
            if (Math.abs(textSize - sp * dm.scaledDensity) > 0.5f) super.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp)
        }
        super.onMeasure(wSpec, hSpec)
    }
}

class Ui(val ctx: Context) {
    val d = ctx.resources.displayMetrics.density
    fun dp(v: Float) = (v * d).toInt()
    fun dp(v: Int) = (v * d).toInt()

    fun bg(color: Int, radius: Float, stroke: Int = C.LINE): GradientDrawable =
        GradientDrawable().apply { setColor(color); cornerRadius = radius * d; setStroke(dp(1), stroke) }

    fun text(s: String, size: Float = 14f, color: Int = C.TXT, bold: Boolean = false): TextView = TextView(ctx).apply {
        text = s; setTextColor(color); setTextSize(TypedValue.COMPLEX_UNIT_SP, size)
        if (bold) typeface = Typeface.DEFAULT_BOLD
        includeFontPadding = false
    }

    fun icon(name: String, color: Int = C.TXT, size: Int = 18): ImageView = ImageView(ctx).apply {
        val id = ctx.resources.getIdentifier("ic_" + name.replace('-', '_'), "drawable", ctx.packageName)
        if (id != 0) setImageResource(id)
        setColorFilter(color)
        layoutParams = LinearLayout.LayoutParams(dp(size), dp(size))
    }

    private val flagCache = HashMap<String, android.graphics.Bitmap?>()
    fun flag(code: String, w: Int = 28, h: Int = 20): View {
        val iv = ImageView(ctx)
        iv.scaleType = ImageView.ScaleType.CENTER_CROP
        val bmp = flagCache.getOrPut(code) {
            try { ctx.assets.open("flagpng/$code.png").use { BitmapFactory.decodeStream(it) } } catch (_: Throwable) { null }
        }
        if (bmp != null) iv.setImageBitmap(bmp) else iv.setBackgroundColor(Color.WHITE)
        iv.clipToOutline = true
        iv.background = bg(Color.WHITE, 4f, Color.argb(38, 255, 255, 255))
        iv.layoutParams = LinearLayout.LayoutParams(dp(w), dp(h))
        return iv
    }

    fun row(vararg v: View, gap: Int = 6): LinearLayout = LinearLayout(ctx).apply {
        orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
        v.forEachIndexed { i, c -> if (i > 0) addView(space(gap, 1)); addView(c) }
    }
    fun col(): LinearLayout = LinearLayout(ctx).apply { orientation = LinearLayout.VERTICAL }
    fun space(w: Int, h: Int): View = View(ctx).apply { layoutParams = LinearLayout.LayoutParams(dp(w), dp(h)) }

    fun chip(vararg v: View): LinearLayout = row(*v, gap = 5).apply {
        background = bg(C.PANEL, 12f); setPadding(dp(7), dp(4), dp(7), dp(4))
    }

    // button with optional icon, label and small sub-label; cls: "", "p" (accent), "r" (red), "g" (green), "on"
    fun button(label: String, icon: String? = null, sub: String? = null, cls: String = "", enabled: Boolean = true, onClick: () -> Unit): LinearLayout {
        val b = col()
        b.gravity = Gravity.CENTER
        val top = LinearLayout(ctx).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER }
        if (icon != null) { top.addView(icon(icon, C.TXT, 18)); top.addView(space(6, 1)) }
        top.addView(FitText(ctx, 14f).apply {
            text = label; setTextColor(C.TXT); typeface = Typeface.DEFAULT_BOLD; includeFontPadding = false
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f); maxLines = 2; gravity = Gravity.CENTER
            if (android.os.Build.VERSION.SDK_INT >= 23) { breakStrategy = android.text.Layout.BREAK_STRATEGY_SIMPLE; hyphenationFrequency = android.text.Layout.HYPHENATION_FREQUENCY_NONE }
        }, LinearLayout.LayoutParams(-2, -2).apply { weight = 0f })
        b.addView(top)
        if (!sub.isNullOrEmpty()) b.addView(text(sub, 11f, Color.argb(190, 238, 243, 255)).apply { gravity = Gravity.CENTER })
        val color = when (cls) { "p", "on" -> C.ACC; "r" -> C.RED; "g" -> C.GREEN; "go" -> C.FTB_GO; else -> C.PANEL2 }
        b.background = bg(color, 12f, if (cls.isEmpty()) C.LINE else Color.TRANSPARENT)
        b.setPadding(dp(12), dp(8), dp(12), dp(8))
        b.isEnabled = enabled
        b.alpha = if (enabled) 1f else 0.38f
        b.setOnClickListener { if (enabled) onClick() }
        return b
    }

    // buttons two per row, every row as tall as its tallest button (no ragged grid)
    fun buttonRows(views: List<View>, cols: Int = 2, gap: Int = 6): LinearLayout {
        val c = col()
        var i = 0
        while (i < views.size) {
            val r = LinearLayout(ctx).apply { orientation = LinearLayout.HORIZONTAL; isBaselineAligned = false }
            for (k in 0 until cols) {
                // every child MATCH_PARENT (a fixed-height spacer would make the row only that tall)
                val v = if (i + k < views.size) views[i + k] else View(ctx)
                r.addView(v, LinearLayout.LayoutParams(0, -1, 1f).apply { if (k > 0) leftMargin = dp(gap) })
            }
            c.addView(r, LinearLayout.LayoutParams(-1, -2).apply { if (i > 0) topMargin = dp(gap) })
            i += cols
        }
        return c
    }

    fun lp(w: Int, h: Int, gravity: Int = Gravity.NO_GRAVITY, l: Int = 0, t: Int = 0, r: Int = 0, b: Int = 0) =
        FrameLayout.LayoutParams(w, h, gravity).apply { setMargins(dp(l), dp(t), dp(r), dp(b)) }
}
