package com.geopolit.game

import android.animation.ValueAnimator
import android.app.Activity
import android.graphics.drawable.GradientDrawable
import android.view.animation.LinearInterpolator
import android.graphics.BitmapFactory
import android.graphics.Color
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.TextWatcher
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.inputmethod.InputMethodManager
import android.widget.*
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

class MainActivity : Activity() {
    private lateinit var u: Ui
    private lateinit var root: FrameLayout
    private lateinit var map: MapView
    // selection box drawn over the map while the player drags after a long press
    private val selRect = android.graphics.RectF()
    private var selOn = false
    private val selView by lazy {
        object : View(this) {
            val fill = android.graphics.Paint().apply { color = Color.argb(46, 88, 166, 255); style = android.graphics.Paint.Style.FILL }
            val edge = android.graphics.Paint().apply { color = Color.argb(230, 120, 185, 255); style = android.graphics.Paint.Style.STROKE; strokeWidth = resources.displayMetrics.density * 1.6f; isAntiAlias = true
                pathEffect = android.graphics.DashPathEffect(floatArrayOf(resources.displayMetrics.density * 6f, resources.displayMetrics.density * 4f), 0f) }
            override fun onDraw(c: android.graphics.Canvas) {
                if (!selOn) return
                val r = resources.displayMetrics.density * 4f
                c.drawRoundRect(selRect, r, r, fill)
                c.drawRoundRect(selRect, r, r, edge)
            }
        }.apply { isClickable = false; isFocusable = false }
    }
    fun selBox(x0: Float, y0: Float, x1: Float, y1: Float, on: Boolean = true) {
        runOnUiThread {
            selOn = on
            selRect.set(minOf(x0, x1), minOf(y0, y1), maxOf(x0, x1), maxOf(y0, y1))
            selView.invalidate()
        }
    }
    private lateinit var hud: LinearLayout
    private lateinit var tbox: LinearLayout
    private lateinit var panel: ScrollView
    private lateinit var panelBox: LinearLayout
    private lateinit var seaCard: LinearLayout
    private lateinit var toastV: TextView
    private lateinit var ftb: LinearLayout
    private lateinit var fctx: LinearLayout
    private var modal: FrameLayout? = null
    private var loading: View? = null
    private var pcView: FrameLayout? = null
    private var loaded = false
    private var started = false
    private val h = Handler(Looper.getMainLooper())
    private var lastPanel = ""
    private var lastFtb = ""
    private var lastHud = ""
    private var lastPc = ""
    private val prefs by lazy { getSharedPreferences("settings", MODE_PRIVATE) }
    private val saves by lazy { Saves(File(filesDir, "saves"), prefs) }
    private val content by lazy { Content(File(filesDir, "content"), prefs) }
    // main menu (globe behind it) is open
    private var inMenu = false
    private var menuView: View? = null
    // autosave period seen last (null: not known yet, the first check only records it)
    private var autoPeriod: Long? = null

    override fun onCreate(s: Bundle?) {
        super.onCreate(s)
        u = Ui(this)
        root = FrameLayout(this)
        root.setBackgroundColor(Color.rgb(10, 42, 74))
        map = MapView(this, this)
        root.addView(map, FrameLayout.LayoutParams(-1, -1))
        root.addView(selView, FrameLayout.LayoutParams(-1, -1))
        buildHud()
        panel = ScrollView(this).apply { visibility = View.GONE; background = u.bg(C.PANEL, 16f); isVerticalScrollBarEnabled = false }
        panelBox = u.col().apply { setPadding(u.dp(14), u.dp(14), u.dp(14), u.dp(14)) }
        panel.addView(panelBox)
        root.addView(panel, u.lp(0, -1, Gravity.END, 0, 58, 8, 8))
        seaCard = u.row(gap = 8).apply { visibility = View.GONE; background = u.bg(C.PANEL, 16f); clipToOutline = true }
        root.addView(seaCard, u.lp(u.dp(240), u.dp(54), Gravity.END or Gravity.BOTTOM, 0, 0, 8, 8))
        ftb = u.row(gap = 6).apply { visibility = View.GONE }
        root.addView(HorizontalScrollView(this).apply { addView(ftb); isHorizontalScrollBarEnabled = false }, u.lp(-2, -2, Gravity.START or Gravity.BOTTOM, 8, 0, 8, 8))
        // selected front: one small line above the toolbar (name, cancel plan, disband, let go)
        fctx = u.row(gap = 6).apply { visibility = View.GONE; background = u.bg(C.PANEL, 14f); setPadding(u.dp(10), u.dp(5), u.dp(5), u.dp(5)) }
        root.addView(fctx, u.lp(-2, -2, Gravity.START or Gravity.BOTTOM, 8, 0, 8, 64))
        toastV = u.text("", 13f).apply {
            visibility = View.GONE; background = u.bg(C.PANEL, 12f); setPadding(u.dp(12), u.dp(6), u.dp(12), u.dp(6)); gravity = Gravity.CENTER
        }
        root.addView(toastV, u.lp(-2, -2, Gravity.CENTER_HORIZONTAL or Gravity.TOP, 16, 62, 16, 0))
        setContentView(root)
        hideBars()
        root.post { sizePanel() }
        root.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> sizePanel() }
        showLoading()
        Thread { loadCore() }.start()
        // the building-pack country list: read from the disk cache now, refreshed from the net in the background
        content.loadLinks { }
        h.postDelayed(object : Runnable { override fun run() { if (started && !inMenu) { refreshHudOnly(); autoTick() }; h.postDelayed(this, 300) } }, 300)
    }

    private fun sizeW(): Int = minOf(u.dp(340), (root.width * 0.46).toInt()).coerceAtLeast(u.dp(200))
    private fun sizePanel() {
        val w = root.width
        if (w <= 0) return
        val pw = minOf(u.dp(340), (w * 0.46).toInt())
        (panel.layoutParams as FrameLayout.LayoutParams).width = pw
        panel.requestLayout()
    }

    private fun readAsset(n: String) = assets.open(n).use { it.readBytes() }
    private fun readAssetOr(n: String) = try { readAsset(n) } catch (_: Throwable) { ByteArray(0) }
    // a big packed asset is read by the core straight from the APK (stored uncompressed): path + byte offset;
    // if that is impossible it is copied once into app storage. Returns (path, offset) or null.
    private fun assetSlice(n: String): Pair<String, Long>? {
        try {
            assets.openFd(n).use { fd -> return applicationInfo.sourceDir to fd.startOffset }
        } catch (_: Throwable) {}
        return try {
            val f = File(filesDir, n)
            val len = assets.open(n).use { it.available().toLong() }
            if (!f.exists() || f.length() == 0L || f.length() < len) assets.open(n).use { i -> f.outputStream().use { i.copyTo(it, 1 shl 16) } }
            f.absolutePath to 0L
        } catch (_: Throwable) { null }
    }
    private fun readFont(vararg names: String): ByteArray {
        for (n in names) { val f = File("/system/fonts/$n"); if (f.exists()) return f.readBytes() }
        return ByteArray(0)
    }

    private fun loadCore() {
        try {
            setLoad("Чтение данных…", 3)
            val nat = readAsset("nations.json"); val lo = readAsset("world_lo.json"); setLoad("Чтение данных…", 8)
            // performance map: the 1:50m borders also serve as the most detailed level (setting, read at start)
            val mid = readAsset("world_mid.json"); val hi = if (prefs.getInt("mapmode", 0) == 1) mid else readAsset("world.json"); setLoad("Чтение данных…", 14)
            val wat = readAsset("water.json"); val mar = readAsset("marine.json"); val cit = readAsset("cities.json")
            val rgrid = readAssetOr("roadgrid.bin")
            val terr = readAssetOr("terrain.bin")
            val flg = readAssetOr("flags.bin")
            // poll the core's current stage while it builds the world
            val stages = listOf("Загрузка стран…" to 18, "Загрузка карты (1/3)…" to 24, "Загрузка карты (2/3)…" to 38, "Загрузка карты (3/3)…" to 55,
                "Загрузка озёр и рек…" to 72, "Загрузка морей…" to 82, "Загрузка городов…" to 90, "Подготовка графики…" to 96)
            val done = java.util.concurrent.atomic.AtomicBoolean(false)
            // the world background for the menu globe is decoded meanwhile, so the globe shows up at once
            var bgImg: MapView.Img? = null
            val bgThread = Thread { bgImg = MapView.decode(this, "bg.jpg") }.apply { start() }
            Thread {
                while (!done.get()) {
                    val st = Native.stage()
                    val p = stages.firstOrNull { it.first == st }?.second
                    if (st.isNotEmpty()) setLoad(st, p)
                    try { Thread.sleep(60) } catch (_: Throwable) {}
                }
            }.start()
            val ok = try { Native.load(nat, lo, mid, hi, wat, mar, cit, rgrid, terr, flg,
                readFont("Roboto-Regular.ttf", "NotoSans-Regular.ttf", "DroidSans.ttf"),
                readFont("NotoSerif-Bold.ttf", "DroidSerif-Bold.ttf", "NotoSerif-Regular.ttf", "Roboto-Bold.ttf", "Roboto-Regular.ttf")) } finally { done.set(true) }
            if (ok) {
                // OSM roads and railways for close zoom (read tile by tile)
                assetSlice("roads.bin")?.let { Native.detail(it.first, it.second) }
                // downloaded extra content that is switched on, smoothing and colour-blind mode
                try { content.apply() } catch (_: Throwable) {}
                Native.cmd("post", if (prefs.getInt("aa", 0) == 1) 1 else 0, prefs.getInt("cb", 0).toLong(), "")
            }
            val autotest = intent?.getBooleanExtra("autotest", false) == true
            if (ok) {
                saves.migrate(File(filesDir, "save.json"))
                // the latest save is loaded here, still under the loading screen: the menu globe shows its world
                // from the very first frame, "Continue" enters it
                if (!autotest) {
                    setLoad("Загрузка сохранения…", 98)
                    loadLatestForMenu()
                    Native.cmd("globe", 1, 0, ""); Native.cmd("pause", 1, 0, "")
                }
            }
            try { bgThread.join() } catch (_: Throwable) {}
            setLoad("Подготовка графики…", 100)
            runOnUiThread {
                if (!ok) { fatal("Не удалось загрузить карту"); return@runOnUiThread }
                loaded = true
                if (autotest) {
                    // the UI test starts straight at the country choice
                    map.start(bgImg); bgImg = null
                    hideLoading()
                    pickScreen()
                    Thread { AutoTest(this, map).run() }.start()
                } else {
                    showMainMenu()
                    // the loading screen stays until the globe is drawn (at most a few seconds)
                    map.onFirstFrames = { runOnUiThread { hideLoading() } }
                    map.start(bgImg); bgImg = null
                    h.postDelayed({ hideLoading() }, 5000)
                }
            }
        } catch (t: Throwable) {
            runOnUiThread { fatal("Ошибка загрузки: ${t.message}") }
        }
    }

    private var loadText: TextView? = null
    private var loadBar: View? = null
    private var loadPct = 0
    private fun setLoad(t: String, pct: Int? = null) = runOnUiThread {
        loadText?.text = t
        if (pct != null && pct > loadPct) {
            loadPct = pct
            loadBar?.let { b -> val lp = b.layoutParams; lp.width = u.dp(220) * pct / 100; b.layoutParams = lp }
        }
    }
    private fun showLoading() {
        val l = u.col().apply {
            gravity = Gravity.CENTER
            background = android.graphics.drawable.GradientDrawable().apply {
                gradientType = android.graphics.drawable.GradientDrawable.RADIAL_GRADIENT
                colors = intArrayOf(Color.rgb(19, 37, 74), Color.rgb(6, 10, 20))
                setGradientCenter(0.5f, 0.4f)
                gradientRadius = resources.displayMetrics.widthPixels * 0.6f
            }
            addView(u.text("GeoPolit", 28f, C.TXT, true).apply { gravity = Gravity.CENTER })
            addView(u.space(1, 18))
            val t = u.text("Загрузка карты мира…", 16f, C.TXT, true).apply { gravity = Gravity.CENTER; minWidth = u.dp(260) }
            loadText = t
            addView(t)
            addView(u.space(1, 12))
            val track = FrameLayout(this@MainActivity).apply {
                background = u.bg(Color.argb(30, 255, 255, 255), 4f, Color.TRANSPARENT)
                layoutParams = LinearLayout.LayoutParams(u.dp(220), u.dp(8))
            }
            val bar = View(this@MainActivity).apply { background = u.bg(C.ACC, 4f, Color.TRANSPARENT) }
            track.addView(bar, FrameLayout.LayoutParams(0, -1))
            loadBar = bar
            addView(track)
        }
        loading = l
        root.addView(l, FrameLayout.LayoutParams(-1, -1))
    }
    private fun hideLoading() {
        val l = loading ?: return
        loading = null; loadText = null; loadBar = null
        l.animate().alpha(0f).setDuration(220).withEndAction { root.removeView(l) }.start()
    }
    fun fatal(msg: String) {
        modal(u.col().apply { addView(u.text(msg, 16f, C.TXT, true)) }, dismissable = false)
    }

    // ---------------- HUD ----------------
    private lateinit var meChip: LinearLayout
    private lateinit var meFlag: FrameLayout
    private lateinit var statsRow: LinearLayout
    private lateinit var moneyT: TextView
    private lateinit var incT: TextView
    private lateinit var popT: TextView
    private lateinit var armyT: TextView
    private lateinit var dateT: TextView
    private lateinit var clockT: TextView
    private lateinit var moneyChip: LinearLayout
    private lateinit var warBtn: FrameLayout
    private lateinit var warN: TextView
    private var fireAnim: ValueAnimator? = null
    private val spdBtns = ArrayList<View>()

    private fun buildHud() {
        meChip = u.chip()
        moneyT = u.text("", 12.5f, C.TXT, true); incT = u.text("", 11f, C.GOOD)
        popT = u.text("", 12.5f, C.TXT, true); armyT = u.text("", 12.5f, C.TXT, true)
        val army = ImageView(this).apply {
            try { setImageBitmap(assets.open("army.png").use { BitmapFactory.decodeStream(it) }) } catch (_: Throwable) {}
            layoutParams = LinearLayout.LayoutParams(u.dp(24), u.dp(17))
        }
        moneyChip = u.row(u.icon("coins", C.GOLD, 16), moneyT, incT, gap = 5).apply { contentDescription = "income"; setOnClickListener { showIncome() } }
        // big framed flag in the corner (as in grand-strategy games), the stats bar beside it; a tap on the
        // flag opens the state screen
        meFlag = FrameLayout(this).apply {
            background = u.bg(Color.rgb(10, 14, 26), 8f, Color.argb(200, 242, 193, 78))
            setPadding(u.dp(3), u.dp(3), u.dp(3), u.dp(3))
            elevation = u.dp(4).toFloat()
            contentDescription = "myflag"
            setOnClickListener { openState() }
        }
        // all stats in one bar, separated by thin dividers (the country's name is not shown: the flag says it)
        fun sep() = View(this).apply { setBackgroundColor(C.LINE); layoutParams = LinearLayout.LayoutParams(u.dp(1), u.dp(16)) }
        statsRow = u.chip(moneyChip, sep(), u.row(u.icon("users", C.GOLD, 16), popT, gap = 5), sep(), u.row(army, armyT, gap = 5)).apply {
            setPadding(u.dp(10), u.dp(6), u.dp(10), u.dp(6))
        }
        hud = u.row(gap = 0).apply { gravity = Gravity.TOP }
        hud.addView(meFlag, LinearLayout.LayoutParams(u.dp(78), u.dp(54)))
        hud.addView(statsRow, LinearLayout.LayoutParams(-2, -2).apply { leftMargin = u.dp(6); topMargin = u.dp(2) })
        hud.visibility = View.GONE
        root.addView(hud, u.lp(-2, -2, Gravity.START or Gravity.TOP, 8, 8, 0, 0))
        buildMiniMap()
        // conflict indicator (under the income): a burning flame with a glow around its edges; opens the
        // conflict window. No text, only the number of conflicts when there are several.
        warN = u.text("", 9.5f, C.TXT, true).apply { visibility = View.GONE }
        val glow = View(this).apply {
            background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                gradientType = GradientDrawable.RADIAL_GRADIENT
                gradientRadius = u.dp(26).toFloat()
                colors = intArrayOf(Color.argb(150, 255, 130, 40), Color.argb(55, 255, 80, 20), Color.argb(0, 255, 60, 0))
            }
        }
        val flame = u.icon("flame", Color.rgb(255, 180, 60), 20)
        val coreBg = GradientDrawable().apply {
            shape = GradientDrawable.OVAL
            gradientType = GradientDrawable.RADIAL_GRADIENT
            gradientRadius = u.dp(22).toFloat()
            setGradientCenter(0.5f, 0.65f)
            colors = intArrayOf(Color.rgb(92, 26, 16), Color.rgb(34, 12, 14))
            setStroke(u.dp(1), Color.argb(170, 255, 150, 60))
        }
        val core = FrameLayout(this).apply {
            background = coreBg
            addView(flame, FrameLayout.LayoutParams(u.dp(20), u.dp(20), Gravity.CENTER))
        }
        warN.apply { setTextColor(Color.WHITE); textSize = 9.5f; gravity = Gravity.CENTER; setPadding(u.dp(4), 0, u.dp(4), 0); background = u.bg(Color.rgb(200, 45, 35), 8f, Color.TRANSPARENT) }
        warBtn = FrameLayout(this).apply {
            clipChildren = false; clipToPadding = false
            addView(glow, FrameLayout.LayoutParams(u.dp(52), u.dp(52), Gravity.CENTER))
            addView(core, FrameLayout.LayoutParams(u.dp(36), u.dp(36), Gravity.CENTER))
            addView(warN, FrameLayout.LayoutParams(-2, u.dp(15), Gravity.END or Gravity.TOP).apply { setMargins(0, u.dp(4), u.dp(4), 0) })
            minimumWidth = u.dp(52); minimumHeight = u.dp(52)
            contentDescription = "wars"
            visibility = View.GONE
            setOnClickListener { showWars() }
        }
        flame.pivotY = u.dp(18).toFloat()
        flame.pivotX = u.dp(10).toFloat()
        fireAnim = ValueAnimator.ofFloat(0f, 1000f).apply {
            duration = 1000_000L
            repeatCount = ValueAnimator.INFINITE
            interpolator = LinearInterpolator()
            addUpdateListener {
                if (warBtn.visibility != View.VISIBLE) return@addUpdateListener
                val t = (it.animatedValue as Float)
                // soft flicker: a few unrelated waves, small amplitudes
                val f = (0.5f * Math.sin(t * 7.3).toFloat() + 0.3f * Math.sin(t * 17.9 + 1.3).toFloat() + 0.2f * Math.sin(t * 31.1 + 0.7).toFloat())
                val g = (0.6f * Math.sin(t * 3.1).toFloat() + 0.4f * Math.sin(t * 8.7 + 2.1).toFloat())
                flame.scaleY = 1f + 0.08f * f
                flame.scaleX = 1f - 0.04f * f
                flame.rotation = 2.5f * g
                val heat = (0.5f + 0.5f * f).coerceIn(0f, 1f)
                flame.setColorFilter(Color.rgb(255, (140 + 90 * heat).toInt(), (40 + 50 * heat).toInt()))
                val pulse = 0.5f + 0.5f * g
                glow.alpha = 0.55f + 0.35f * pulse
                glow.scaleX = 0.9f + 0.1f * pulse; glow.scaleY = glow.scaleX
                coreBg.setStroke(u.dp(1), Color.argb((120 + 110 * pulse).toInt(), 255, (120 + 80 * heat).toInt(), 50))
            }
            start()
        }
        root.addView(warBtn, u.lp(-2, -2, Gravity.START or Gravity.TOP, 0, 38, 0, 0))
        dateT = u.text("", 12.5f, C.TXT, true); clockT = u.text("", 12f, C.MUT, true)
        val clock = u.row(u.icon("calendar", C.GOLD), dateT, clockT, gap = 6).apply { setPadding(u.dp(4), 0, u.dp(8), 0) }
        tbox = u.row(clock, gap = 2).apply { background = u.bg(C.PANEL, 12f); setPadding(u.dp(8), u.dp(3), u.dp(3), u.dp(3)); visibility = View.GONE }
        val icons = listOf("pause", "play", "chevrons-right", "fast-forward")
        for ((i, ic) in icons.withIndex()) {
            val b = FrameLayout(this).apply {
                addView(u.icon(ic, C.TXT, 18), FrameLayout.LayoutParams(u.dp(18), u.dp(18), Gravity.CENTER))
                setPadding(u.dp(8), u.dp(6), u.dp(8), u.dp(6))
                contentDescription = "speed$i"
                setOnClickListener { Native.cmd("speed", i.toLong(), 0, ""); refreshUi() }
            }
            spdBtns.add(b); tbox.addView(b)
        }
        tbox.addView(FrameLayout(this).apply {
            addView(u.icon("menu", C.TXT, 18), FrameLayout.LayoutParams(u.dp(18), u.dp(18), Gravity.CENTER))
            setPadding(u.dp(8), u.dp(6), u.dp(8), u.dp(6))
            contentDescription = "menu"
            setOnClickListener { menu() }
        })
        root.addView(tbox, u.lp(-2, -2, Gravity.END or Gravity.TOP, 0, 8, 8, 0))
    }

    // ---------------- state screen ----------------
    // full screen, opened by the big flag: tabs on the left, the chosen tab on the right as cards, tiles, bars,
    // rings and charts; the core fills them (cmd "state")
    private var stateView: FrameLayout? = null
    private var stateTab = 0
    private var econSub = 0
    // research branches whose full list of technologies is open
    private val resOpen = HashSet<Int>()
    // the research screen: the branch shown, the card picked in its tree, where each tree was scrolled to
    private var resBranch = 0
    private var resPrevTab = 0
    private var resSel: Pair<Int, Int>? = null
    private val resPos = HashMap<Int, Triple<Float, Float, Float>>()
    private var stateScroll = 0
    private var stateSv: ScrollView? = null
    private val SBG = Color.rgb(8, 12, 22)
    private val SCARD = Color.rgb(17, 25, 44)
    private val SCARD2 = Color.rgb(24, 34, 58)
    private val SLINE = Color.argb(40, 140, 170, 220)

    private fun openState() {
        if (stateView != null || pcView != null) return
        val v = FrameLayout(this).apply {
            setBackgroundColor(SBG)
            isClickable = true // the map underneath gets no touches
            contentDescription = "state"
        }
        stateView = v
        root.addView(v, FrameLayout.LayoutParams(-1, -1))
        fillState()
    }
    private fun closeState() {
        stateView?.let { root.removeView(it) }
        stateView = null
    }
    private fun stateCmd(c: String, a: Long, b: Long) {
        Native.cmd(c, a, b, "")
        stateScroll = stateSv?.scrollY ?: 0
        fillState()
        refreshHudOnly()
    }
    private fun toneColor(t: Int) = when { t > 0 -> C.GOOD; t < 0 -> Color.rgb(255, 110, 100); else -> C.TXT }

    private fun fillState() {
        val v = stateView ?: return
        val j = try { JSONObject(Native.cmd("state", 0, 0, "")) } catch (_: Throwable) { return }
        val tabs = j.optJSONArray("tabs") ?: JSONArray()
        if (stateTab >= tabs.length()) stateTab = 0
        v.removeAllViews()
        // research takes the whole screen, like the research screen of a grand strategy game
        if (tabs.length() > 0 && tabs.getJSONObject(stateTab).optString("id") == "research") {
            researchFull(v, tabs.getJSONObject(stateTab).optJSONObject("body") ?: JSONObject())
            return
        }
        resPrevTab = stateTab
        val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        // ----- left: the country and the tabs
        val left = u.col().apply {
            setPadding(u.dp(14), u.dp(16), u.dp(12), u.dp(14))
            background = GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, intArrayOf(Color.rgb(20, 30, 54), Color.rgb(12, 18, 34)))
        }
        left.addView(u.col().apply {
            addView(u.flag(j.optString("flag"), 84, 56).apply { background = u.bg(Color.WHITE, 4f, Color.TRANSPARENT); elevation = u.dp(3).toFloat() })
            addView(u.text(j.optString("name"), 17f, C.TXT, true).apply { maxLines = 2; setPadding(0, u.dp(10), 0, 0) })
            addView(u.text(j.optString("date"), 12f, C.MUT).apply { setPadding(0, u.dp(2), 0, 0) })
        }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(16) })
        for (i in 0 until tabs.length()) {
            val t = tabs.getJSONObject(i)
            val on = i == stateTab
            val b = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
                setPadding(u.dp(12), u.dp(11), u.dp(10), u.dp(11))
                background = if (on) u.bg(Color.argb(60, 76, 141, 255), 12f, Color.argb(140, 76, 141, 255)) else u.bg(Color.TRANSPARENT, 12f, Color.TRANSPARENT)
                addView(u.icon(t.optString("icon"), if (on) Color.rgb(140, 185, 255) else C.MUT, 19))
                addView(u.space(12, 1))
                addView(u.text(t.optString("name"), 14.5f, if (on) Color.WHITE else C.TXT, on).apply { maxLines = 2 })
                contentDescription = "statetab_" + t.optString("id")
                setOnClickListener { stateTab = i; stateScroll = 0; fillState() }
            }
            left.addView(b, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(4) })
        }
        left.addView(View(this), LinearLayout.LayoutParams(1, 0, 1f))
        left.addView(u.row(u.icon("map_pin", C.TXT, 16), u.text("Показать на карте", 13f, C.TXT), gap = 8).apply {
            setPadding(u.dp(12), u.dp(11), u.dp(10), u.dp(11))
            background = u.bg(SCARD2, 12f, SLINE)
            setOnClickListener { closeState(); Native.cmd("mynat", 0, 0, "") }
        }, LinearLayout.LayoutParams(-1, -2))
        row.addView(ScrollView(this).apply { isVerticalScrollBarEnabled = false; isFillViewport = true; addView(left) },
            LinearLayout.LayoutParams(minOf(u.dp(250), (root.width * 0.32f).toInt()), -1))
        // ----- right: the chosen tab
        val tab = if (tabs.length() > 0) tabs.getJSONObject(stateTab) else JSONObject()
        val body = tab.optJSONObject("body") ?: JSONObject()
        val c = u.col().apply { setPadding(u.dp(22), u.dp(16), u.dp(22), u.dp(26)) }
        val head = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL }
        head.addView(FrameLayout(this).apply {
            background = u.bg(Color.argb(40, 242, 193, 78), 12f, Color.TRANSPARENT)
            addView(u.icon(tab.optString("icon"), C.GOLD, 22), FrameLayout.LayoutParams(u.dp(22), u.dp(22), Gravity.CENTER))
        }, LinearLayout.LayoutParams(u.dp(42), u.dp(42)))
        head.addView(u.space(12, 1))
        head.addView(u.text(tab.optString("name"), 22f, C.TXT, true), LinearLayout.LayoutParams(0, -2, 1f))
        head.addView(FrameLayout(this).apply {
            addView(u.icon("x", C.TXT, 18), FrameLayout.LayoutParams(u.dp(18), u.dp(18), Gravity.CENTER))
            background = u.bg(Color.argb(30, 255, 255, 255), 20f, Color.TRANSPARENT)
            contentDescription = "close"
            setOnClickListener { closeState() }
        }, LinearLayout.LayoutParams(u.dp(40), u.dp(40)))
        c.addView(head, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(14) })
        when (tab.optString("id")) {
            "economy" -> economyTab(c, body)
            "population" -> populationTab(c, body)
            "overview" -> overviewTab(c, body)
            "unions" -> unionsTab(c, body)
            else -> plainTab(c, body)
        }
        val sv = ScrollView(this).apply { isVerticalScrollBarEnabled = false; addView(c) }
        row.addView(sv, LinearLayout.LayoutParams(0, -1, 1f))
        v.addView(row, FrameLayout.LayoutParams(-1, -1))
        // a change redraws the tab: stay where the player was
        val y = stateScroll; stateScroll = 0
        if (y > 0) sv.post { sv.scrollTo(0, y) }
        stateSv = sv
    }

    // ----- building blocks
    // a card: rounded panel with an optional title and hint; returns its inside
    private fun card(c: LinearLayout, title: String = "", hint: String = ""): LinearLayout {
        val k = u.col().apply {
            background = u.bg(SCARD, 16f, SLINE)
            setPadding(u.dp(16), u.dp(14), u.dp(16), u.dp(14))
            if (title.isNotEmpty()) addView(u.text(title, 15f, C.TXT, true))
            if (hint.isNotEmpty()) addView(u.text(hint, 11.5f, C.MUT).apply { setPadding(0, u.dp(3), 0, 0) })
            if (title.isNotEmpty() || hint.isNotEmpty()) addView(u.space(1, 10))
        }
        c.addView(k, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(12) })
        return k
    }
    // tiles in a grid: [label, value, line under, tone]
    private fun tiles(c: LinearLayout, arr: JSONArray, cols: Int = 3) {
        var r: LinearLayout? = null
        for (i in 0 until arr.length()) {
            if (i % cols == 0) { r = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }; c.addView(r, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(10) }) }
            val t = arr.getJSONArray(i)
            val tone = t.optInt(3)
            val tile = u.col().apply {
                background = u.bg(SCARD, 14f, if (tone < 0) Color.argb(90, 255, 110, 100) else SLINE)
                setPadding(u.dp(14), u.dp(11), u.dp(12), u.dp(11))
                addView(u.text(t.optString(0), 11.5f, C.MUT))
                addView(u.text(t.optString(1), 19f, toneColor(tone), true).apply { maxLines = 1; setPadding(0, u.dp(3), 0, u.dp(1)) })
                val sub = t.optString(2)
                if (sub.isNotEmpty()) addView(u.text(sub, 11f, C.MUT).apply { maxLines = 1 })
            }
            r!!.addView(tile, LinearLayout.LayoutParams(0, -1, 1f).apply { setMargins(if (i % cols == 0) 0 else u.dp(5), 0, if (i % cols == cols - 1) 0 else u.dp(5), 0) })
        }
        // fill the last row so tiles keep their width
        val rest = (cols - arr.length() % cols) % cols
        repeat(rest) { r?.addView(View(this), LinearLayout.LayoutParams(0, 1, 1f).apply { leftMargin = u.dp(5) }) }
    }
    // label-value facts inside a card, as a grid of small cells (the label above, the value bold)
    private fun lines(k: LinearLayout, rows: JSONArray) {
        val cells = (0 until rows.length()).map { i ->
            val r = rows.getJSONArray(i)
            u.col().apply {
                background = u.bg(SCARD2, 12f, Color.TRANSPARENT)
                setPadding(u.dp(11), u.dp(8), u.dp(10), u.dp(8))
                addView(u.text(r.optString(0), 11.5f, C.MUT).apply { maxLines = 2 })
                addView(u.text(r.optString(1), 14f, C.TXT, true).apply { maxLines = 2; setPadding(0, u.dp(2), 0, 0) })
            }
        }
        tileGrid(k, cells, if (gridCols() >= 3) 3 else 2)
    }
    // a list of nations or regions as cards: [flag, name, note, (number)]; the number is drawn as a bar (from the
    // middle when `diverging`: relations, the course of a war)
    private fun listCard(c: LinearLayout, title: String, items: JSONArray, diverging: Boolean = false) {
        val k = card(c, title)
        if (items.length() == 0) { k.addView(u.text("Нет", 13f, C.MUT)); return }
        var mx = 0.0
        for (i in 0 until items.length()) mx = maxOf(mx, Math.abs(items.getJSONArray(i).optDouble(3, 0.0)))
        val cells = (0 until items.length()).map { i ->
            val e = items.getJSONArray(i)
            u.col().apply {
                background = u.bg(SCARD2, 12f, Color.TRANSPARENT)
                setPadding(u.dp(10), u.dp(8), u.dp(10), u.dp(8))
                addView(LinearLayout(this@MainActivity).apply {
                    orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
                    val fl = e.optString(0)
                    if (fl.isNotEmpty()) { addView(u.flag(fl, 30, 20)); addView(u.space(9, 1)) }
                    addView(u.col().apply {
                        addView(u.text(e.optString(1), 13.5f, C.TXT, true).apply { maxLines = 1; ellipsize = android.text.TextUtils.TruncateAt.END })
                        val note = e.optString(2)
                        if (note.isNotEmpty()) addView(u.text(note, 11f, C.MUT).apply { maxLines = 2 })
                    }, LinearLayout.LayoutParams(0, -2, 1f))
                })
                if (e.length() > 3 && mx > 0) {
                    val n = e.optDouble(3)
                    val col = if (!diverging) C.ACC else if (n >= 0) C.GOOD else Color.rgb(255, 110, 100)
                    addView(BarView(this@MainActivity, if (diverging) n / 100.0 else n / mx, col, diverging), LinearLayout.LayoutParams(-1, u.dp(5)).apply { topMargin = u.dp(7) })
                }
            }
        }
        tileGrid(k, cells, if (gridCols() >= 3) 3 else 2)
    }
    // which ring legends are open past their top lines (by their caption)
    private val ringOpen = HashSet<String>()
    // a ring with a short legend, from [name, value] pairs: the biggest parts first, each a line with its colour,
    // a bar of its share, the share and (money) the sum; the small rest folded into one line that opens
    private fun ringCard(k: LinearLayout, arr: JSONArray, total: String, sub: String, amounts: Boolean = false, top: Int = 6, ring: Int = 150) {
        val all = (0 until arr.length()).map { Pair(arr.getJSONArray(it).optString(0), arr.getJSONArray(it).optDouble(1).coerceAtLeast(0.0)) }
        val sum = all.sumOf { it.second }.takeIf { it > 0 } ?: 1.0
        val items = all.filter { it.second / sum >= 0.004 }.sortedByDescending { it.second }
        val open = sub in ringOpen
        val shown = if (open || items.size <= top + 1) items.size else top
        val rest = items.drop(shown)
        // the ring: the shown parts in their colours, the folded rest as one grey arc
        val vals = items.take(shown).map { it.second } + listOfNotNull(rest.sumOf { it.second }.takeIf { rest.isNotEmpty() })
        val cols = items.take(shown).indices.map { RING[it % RING.size] } + listOfNotNull(Color.rgb(70, 82, 108).takeIf { rest.isNotEmpty() })
        val r = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.TOP }
        r.addView(DonutView(this, vals, total, sub, cols), LinearLayout.LayoutParams(u.dp(ring), u.dp(ring)))
        val leg = u.col().apply { setPadding(u.dp(14), 0, 0, 0) }
        val mx = items.firstOrNull()?.second ?: 1.0
        fun line(name: String, v: Double, col: Int, bold: Boolean = false) = u.col().apply {
            setPadding(0, u.dp(4), 0, u.dp(4))
            addView(LinearLayout(this@MainActivity).apply {
                orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
                addView(View(this@MainActivity).apply { background = u.bg(col, 3f, Color.TRANSPARENT) }, LinearLayout.LayoutParams(u.dp(9), u.dp(9)))
                addView(u.space(8, 1))
                addView(u.text(name, 12.5f, if (bold) C.MUT else C.TXT, bold).apply { maxLines = 1; ellipsize = android.text.TextUtils.TruncateAt.END }, LinearLayout.LayoutParams(0, -2, 1f))
                if (amounts) addView(u.text(money(v), 11.5f, C.MUT).apply { setPadding(u.dp(8), 0, u.dp(8), 0) })
                addView(u.text(String.format(java.util.Locale.US, "%.0f%%", v / sum * 100), 12.5f, C.TXT, true).apply { gravity = Gravity.END }, LinearLayout.LayoutParams(u.dp(38), -2))
            })
            addView(BarView(this@MainActivity, (v / mx).coerceIn(0.0, 1.0), col), LinearLayout.LayoutParams(-1, u.dp(3)).apply { setMargins(u.dp(17), u.dp(4), 0, 0) })
        }
        for ((i, it) in items.take(shown).withIndex()) leg.addView(line(it.first, it.second, RING[i % RING.size]))
        if (rest.isNotEmpty()) leg.addView(line("Ещё ${rest.size} — показать", rest.sumOf { it.second }, Color.rgb(70, 82, 108), true).apply {
            contentDescription = "ring_more_$sub"; setOnClickListener { ringOpen.add(sub); fillState() }
        })
        else if (open && items.size > top + 1) leg.addView(u.text("Свернуть", 12f, C.ACC, true).apply {
            setPadding(u.dp(17), u.dp(6), 0, u.dp(2)); contentDescription = "ring_less_$sub"; setOnClickListener { ringOpen.remove(sub); fillState() }
        })
        r.addView(leg, LinearLayout.LayoutParams(0, -2, 1f))
        k.addView(r)
    }
    // the year's budget at a glance: what comes in, what goes out and the gap between, then the two rings side by
    // side (one under the other on a narrow screen)
    private fun budgetRings(c: LinearLayout, r: JSONObject) {
        val rev = r.optJSONArray("rev") ?: JSONArray(); val exp = r.optJSONArray("exp") ?: JSONArray()
        fun tot(a: JSONArray) = (0 until a.length()).sumOf { a.getJSONArray(it).optDouble(1).coerceAtLeast(0.0) }
        val rs = tot(rev); val es = tot(exp); val gap = rs - es
        val k = card(c, "Годовой бюджет")
        // the balance: two numbers, the gap, and a bar of income against spending
        val head = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL }
        fun stat(label: String, v: String, col: Int) = u.col().apply {
            addView(u.text(label, 11.5f, C.MUT)); addView(u.text(v, 17f, col, true))
        }
        head.addView(stat("Доходы", money(rs), C.GOOD), LinearLayout.LayoutParams(0, -2, 1f))
        head.addView(stat("Расходы", money(es), Color.rgb(255, 140, 120)), LinearLayout.LayoutParams(0, -2, 1f))
        val ok = gap >= 0
        head.addView(u.col().apply {
            gravity = Gravity.CENTER
            setPadding(u.dp(14), u.dp(6), u.dp(14), u.dp(6))
            background = u.bg(if (ok) Color.argb(36, 63, 208, 122) else Color.argb(46, 230, 80, 70), 12f, Color.TRANSPARENT)
            addView(u.text(if (ok) "Профицит" else "Дефицит", 11f, C.MUT).apply { gravity = Gravity.CENTER })
            addView(u.text((if (ok) "+" else "−") + money(Math.abs(gap)), 15f, if (ok) C.GOOD else Color.rgb(255, 130, 110), true).apply { gravity = Gravity.CENTER })
            if (rs > 0) addView(u.text(String.format(java.util.Locale.US, "%.0f%% доходов", Math.abs(gap) / rs * 100), 10.5f, C.MUT).apply { gravity = Gravity.CENTER })
        }, LinearLayout.LayoutParams(-2, -2))
        k.addView(head)
        val mxs = maxOf(rs, es, 1.0)
        k.addView(BarView(this, rs / mxs, C.GOOD), LinearLayout.LayoutParams(-1, u.dp(6)).apply { topMargin = u.dp(10) })
        k.addView(BarView(this, es / mxs, Color.rgb(255, 140, 120)), LinearLayout.LayoutParams(-1, u.dp(6)).apply { topMargin = u.dp(4); bottomMargin = u.dp(14) })
        val wide = root.width > u.dp(900)
        val box = LinearLayout(this).apply { orientation = if (wide) LinearLayout.HORIZONTAL else LinearLayout.VERTICAL }
        fun side(title: String) = u.col().apply {
            background = u.bg(SCARD2, 14f, Color.TRANSPARENT); setPadding(u.dp(14), u.dp(12), u.dp(14), u.dp(12))
            addView(u.text(title, 13f, C.TXT, true).apply { setPadding(0, 0, 0, u.dp(10)) })
        }
        val a = side("Откуда деньги"); ringCard(a, rev, money(rs), "доходы", amounts = true, top = 5, ring = 116)
        val b = side("Куда уходят"); ringCard(b, exp, money(es), "расходы", amounts = true, top = 5, ring = 116)
        if (wide) {
            box.addView(a, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = u.dp(6) })
            box.addView(b, LinearLayout.LayoutParams(0, -2, 1f).apply { leftMargin = u.dp(6) })
        } else {
            box.addView(a, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(10) })
            box.addView(b, LinearLayout.LayoutParams(-1, -2))
        }
        k.addView(box)
    }
    // two-by-two charts of monthly series: (title, series, colour, formatter)
    private fun chartsCard(c: LinearLayout, title: String, items: List<Triple<String, List<Double>, Pair<Int, (Double) -> String>>>) {
        val k = card(c, title, "по месяцам игры")
        for (r in 0 until (items.size + 1) / 2) {
            val line = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
            for (j in 0 until 2) {
                val i = r * 2 + j
                if (i >= items.size) { line.addView(View(this), LinearLayout.LayoutParams(0, 1, 1f)); continue }
                val (t, s, cf) = items[i]
                line.addView(LineChart(this, s, cf.first, t, s.lastOrNull()?.let { cf.second(it) } ?: "").apply {
                    background = u.bg(SCARD2, 12f, Color.TRANSPARENT)
                    setPadding(u.dp(12), u.dp(10), u.dp(12), u.dp(8))
                }, LinearLayout.LayoutParams(0, u.dp(130), 1f).apply { setMargins(if (j == 0) 0 else u.dp(5), 0, if (j == 0) u.dp(5) else 0, u.dp(10)) })
            }
            k.addView(line)
        }
    }
    private fun series(h: JSONObject?, k: String): List<Double> = h?.optJSONArray(k)?.let { a -> (0 until a.length()).map { a.optDouble(it) } } ?: emptyList()
    private fun pctf(v: Double) = String.format(java.util.Locale.US, "%.1f%%", v).replace('.', ',')
    private fun chip(text: String, on: Boolean, desc: String, onClick: () -> Unit) = u.text(text, 13f, if (on) Color.WHITE else C.TXT, on).apply {
        gravity = Gravity.CENTER
        setPadding(u.dp(14), u.dp(8), u.dp(14), u.dp(8))
        background = if (on) u.bg(C.ACC, 18f, Color.TRANSPARENT) else u.bg(SCARD2, 18f, SLINE)
        contentDescription = desc
        setOnClickListener { onClick() }
    }
    private fun chipBar(c: LinearLayout, names: List<String>, sel: Int, desc: String, onPick: (Int) -> Unit) {
        val bar = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        for ((i, n) in names.withIndex()) bar.addView(chip(n, i == sel, "${desc}_$i") { onPick(i) }, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = u.dp(6) })
        c.addView(HorizontalScrollView(this).apply { isHorizontalScrollBarEnabled = false; addView(bar) }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(12) })
    }
    private fun note(c: LinearLayout, t: String) {
        if (t.isNotEmpty()) c.addView(u.row(u.icon("lightbulb", C.GOLD, 15), u.text(t, 12f, C.MUT), gap = 8).apply {
            setPadding(u.dp(14), u.dp(10), u.dp(14), u.dp(10)); background = u.bg(Color.argb(22, 242, 193, 78), 12f, Color.TRANSPARENT)
            (getChildAt(2).layoutParams as LinearLayout.LayoutParams).apply { width = 0; weight = 1f }
        }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(12) })
    }
    private fun stepBtn(label: String, desc: String, onClick: () -> Unit) = FrameLayout(this).apply {
        addView(u.text(label, 18f, C.TXT, true).apply { gravity = Gravity.CENTER }, FrameLayout.LayoutParams(-2, -2, Gravity.CENTER))
        background = u.bg(SCARD2, 10f, SLINE)
        contentDescription = desc
        setOnClickListener { onClick() }
    }
    // ---------------- compact editors ----------------
    // budget items grouped by their "grp", in the order they come
    private fun grouped(a: JSONArray): List<Pair<String, List<JSONObject>>> {
        val m = LinkedHashMap<String, MutableList<JSONObject>>()
        for (i in 0 until a.length()) { val t = a.getJSONObject(i); m.getOrPut(t.optString("grp", "")) { mutableListOf() }.add(t) }
        return m.map { Pair(it.key, it.value) }
    }
    private fun gridCols() = if (root.width > u.dp(1100)) 4 else if (root.width > u.dp(760)) 3 else 2
    // views in rows of equal width
    private fun tileGrid(k: LinearLayout, views: List<View>, cols: Int = gridCols()) {
        var r: LinearLayout? = null
        for ((i, v) in views.withIndex()) {
            if (i % cols == 0) { r = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }; k.addView(r, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(8) }) }
            r!!.addView(v, LinearLayout.LayoutParams(0, -1, 1f).apply { setMargins(if (i % cols == 0) 0 else u.dp(4), 0, if (i % cols == cols - 1) 0 else u.dp(4), 0) })
        }
        val rest = (cols - views.size % cols) % cols
        repeat(rest) { r?.addView(View(this), LinearLayout.LayoutParams(0, 1, 1f).apply { leftMargin = u.dp(4) }) }
    }
    // a tile: what it is, the value in its colour, a line under it, an optional level bar, a pencil: tap to edit
    private fun editTile(title: String, value: String, col: Int, sub: String, sub2: String, bar: Double?, desc: String, onClick: () -> Unit): View = u.col().apply {
        background = u.bg(SCARD2, 14f, SLINE)
        setPadding(u.dp(12), u.dp(10), u.dp(10), u.dp(10))
        contentDescription = desc
        addView(LinearLayout(this@MainActivity).apply {
            orientation = LinearLayout.HORIZONTAL; gravity = Gravity.TOP
            addView(u.text(title, 12f, C.MUT).apply { maxLines = 2 }, LinearLayout.LayoutParams(0, -2, 1f))
            addView(u.icon("pen_line", Color.argb(150, 147, 163, 196), 13))
        })
        addView(u.text(value, 19f, col, true).apply { maxLines = 1; setPadding(0, u.dp(4), 0, u.dp(1)) })
        if (sub.isNotEmpty()) addView(u.text(sub, 11f, C.MUT).apply { maxLines = 1 })
        if (sub2.isNotEmpty()) addView(u.text(sub2, 11f, Color.rgb(140, 185, 255)).apply { maxLines = 1 })
        if (bar != null) addView(BarView(this@MainActivity, bar.coerceIn(0.0, 1.0), col), LinearLayout.LayoutParams(-1, u.dp(4)).apply { topMargin = u.dp(7) })
        setOnClickListener { onClick() }
    }
    private fun pctTxt(v: Double, unit: String) = String.format(java.util.Locale.US, "%.1f", v).replace('.', ',').removeSuffix(",0") + unit
    // a tax or a spending line as a tile; the tap opens the editor
    private fun budgetTile(t: JSONObject, isTax: Boolean): View {
        val kk = t.optInt("k")
        val max = t.optDouble("max", 1.0); val norm = t.optDouble("norm", 0.0); val num = t.optDouble("num")
        val good: (Double) -> Double = if (isTax) { v -> if (v <= norm) 1.0 else 1.0 - (v - norm) / maxOf(max - norm, 0.01) * 1.4 }
            else { v -> if (norm <= 0.0) 0.8 else minOf(1.0, v / norm) }
        val unit = if (isTax) "%" else "% ВВП"
        val bar = if (isTax) num / max else if (norm > 0) num / (norm * 1.6) else num / max
        return editTile(t.optString("name"), pctTxt(num, if (isTax) " %" else "% ВВП"), goodColor(good(num)), t.optString("amt") + " в год", t.optString("pp"), bar,
            "${if (isTax) "btax" else "bspend"}_$kk") {
            openEditor(t.optString("name"), t.optString("hint"), num, 0.0, max, t.optDouble("step", 0.1), norm,
                if (isTax) "обычная ставка" else "обычный уровень", { v -> pctTxt(v, if (isTax) " %" else "% ВВП") }, good,
                listOf(Pair(if (isTax) "Приносит сейчас" else "Стоит сейчас", t.optString("amt") + " в год")) + (if (t.optString("pp").isNotEmpty()) listOf(Pair("На человека", t.optString("pp"))) else emptyList()),
                unit) { v -> stateCmd(if (isTax) "btaxset" else "bspendset", kk.toLong(), Math.round(v * 10)) }
        }
    }
    // the editor: a panel over the screen with the value, a slider, − and +, a field to type the number,
    // the usual level as a chip, what the item brings or costs; nothing changes until "Применить"
    private var sheet: View? = null
    private fun closeEditor() { sheet?.let { root.removeView(it) }; sheet = null; currentFocus?.let { (getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager).hideSoftInputFromWindow(it.windowToken, 0) } }
    private fun openEditor(title: String, hint: String, cur: Double, min: Double, max: Double, step: Double, norm: Double, normLabel: String,
                           fmt: (Double) -> String, good: (Double) -> Double, info: List<Pair<String, String>>, unit: String, onApply: (Double) -> Unit) {
        closeEditor()
        var v = cur
        val big = u.text(fmt(v), 30f, goodColor(good(v)), true)
        val field = EditText(this).apply {
            inputType = android.text.InputType.TYPE_CLASS_NUMBER or android.text.InputType.TYPE_NUMBER_FLAG_DECIMAL
            setTextColor(C.TXT); setTextSize(android.util.TypedValue.COMPLEX_UNIT_SP, 16f)
            background = u.bg(SCARD, 10f, SLINE); setPadding(u.dp(12), u.dp(8), u.dp(12), u.dp(8))
            contentDescription = "editor_field"
        }
        fun txt(x: Double) = if (step >= 1.0) String.format(java.util.Locale.US, "%.0f", x) else String.format(java.util.Locale.US, "%.1f", x)
        var slider: SliderView? = null
        var typing = false
        fun show(x: Double, fromField: Boolean = false) {
            v = x; big.text = fmt(x); big.setTextColor(goodColor(good(x)))
            if (!fromField) { typing = true; field.setText(txt(x)); typing = false }
            slider?.set(x)
        }
        field.setText(txt(v))
        field.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
            override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
            override fun afterTextChanged(e: Editable?) {
                if (typing) return
                e?.toString()?.replace(',', '.')?.replace(" ", "")?.toDoubleOrNull()?.let { show(it.coerceIn(min, maxOf(max, cur)), true) }
            }
        })
        val sl = SliderView(this, min, maxOf(max, cur), v, step, norm, good, { x -> show(x) }, { x -> show(x) })
        slider = sl
        val panel = u.col().apply {
            background = u.bg(SCARD, 20f, SLINE)
            setPadding(u.dp(20), u.dp(16), u.dp(20), u.dp(16))
            isClickable = true
            addView(LinearLayout(this@MainActivity).apply {
                orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
                addView(u.text(title, 17f, C.TXT, true).apply { maxLines = 2 }, LinearLayout.LayoutParams(0, -2, 1f))
                addView(FrameLayout(this@MainActivity).apply {
                    addView(u.icon("x", C.TXT, 16), FrameLayout.LayoutParams(u.dp(16), u.dp(16), Gravity.CENTER))
                    background = u.bg(Color.argb(30, 255, 255, 255), 16f, Color.TRANSPARENT)
                    setOnClickListener { closeEditor() }
                }, LinearLayout.LayoutParams(u.dp(32), u.dp(32)))
            })
            if (hint.isNotEmpty()) addView(u.text(hint, 12f, C.MUT).apply { setPadding(0, u.dp(4), 0, 0) })
            addView(LinearLayout(this@MainActivity).apply {
                orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL; setPadding(0, u.dp(10), 0, u.dp(4))
                addView(big, LinearLayout.LayoutParams(0, -2, 1f))
                addView(field, LinearLayout.LayoutParams(u.dp(120), -2))
                if (unit.isNotEmpty()) addView(u.text("  $unit", 12f, C.MUT))
            })
            addView(LinearLayout(this@MainActivity).apply {
                orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
                addView(stepBtn("−", "editor_minus") { show((v - step).coerceAtLeast(min)) }, LinearLayout.LayoutParams(u.dp(40), u.dp(36)))
                addView(sl, LinearLayout.LayoutParams(0, u.dp(44), 1f))
                addView(stepBtn("+", "editor_plus") { show((v + step).coerceAtMost(maxOf(max, cur))) }, LinearLayout.LayoutParams(u.dp(40), u.dp(36)))
            })
            // quick values: the usual level, what it was
            val quick = LinearLayout(this@MainActivity).apply { orientation = LinearLayout.HORIZONTAL; setPadding(0, u.dp(8), 0, u.dp(4)) }
            if (norm > 0) quick.addView(chip("${normLabel.replaceFirstChar { it.uppercase() }}: ${fmt(norm)}", false, "editor_norm") { show(norm) }, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = u.dp(6) })
            quick.addView(chip("Было: ${fmt(cur)}", false, "editor_cur") { show(cur) }, LinearLayout.LayoutParams(-2, -2))
            addView(HorizontalScrollView(this@MainActivity).apply { isHorizontalScrollBarEnabled = false; addView(quick) })
            for ((a, b) in info) addView(LinearLayout(this@MainActivity).apply {
                orientation = LinearLayout.HORIZONTAL; setPadding(0, u.dp(6), 0, 0)
                addView(u.text(a, 12.5f, C.MUT), LinearLayout.LayoutParams(0, -2, 1f))
                addView(u.text(b, 12.5f, C.TXT, true))
            })
            addView(LinearLayout(this@MainActivity).apply {
                orientation = LinearLayout.HORIZONTAL; setPadding(0, u.dp(14), 0, 0)
                addView(u.text("Отмена", 14f, C.TXT, true).apply {
                    gravity = Gravity.CENTER; setPadding(0, u.dp(11), 0, u.dp(11)); background = u.bg(SCARD2, 12f, SLINE)
                    setOnClickListener { closeEditor() }
                }, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = u.dp(8) })
                addView(u.text("Применить", 14f, Color.WHITE, true).apply {
                    gravity = Gravity.CENTER; setPadding(0, u.dp(11), 0, u.dp(11)); background = u.bg(C.ACC, 12f, Color.TRANSPARENT)
                    contentDescription = "editor_apply"
                    setOnClickListener { val x = v; closeEditor(); if (Math.abs(x - cur) > 1e-9) onApply(x) }
                }, LinearLayout.LayoutParams(0, -2, 1.4f))
            })
        }
        val dim = FrameLayout(this).apply {
            setBackgroundColor(Color.argb(150, 0, 0, 0))
            isClickable = true
            setOnClickListener { closeEditor() }
            addView(ScrollView(this@MainActivity).apply { isVerticalScrollBarEnabled = false; isFillViewport = false; addView(panel) },
                FrameLayout.LayoutParams(minOf(u.dp(520), (root.width * 0.94f).toInt()), -2, Gravity.CENTER))
        }
        sheet = dim
        root.addView(dim, FrameLayout.LayoutParams(-1, -1))
    }

    // ---------------- social policy ----------------
    // the pension as the main card (amount per pensioner, against the average wage, the retirement age with
    // its own − / +), the other amounts per person as tiles, people and wages as tiles
    private fun socialTab(c: LinearLayout, body: JSONObject) {
        val so = body.optJSONArray("social") ?: JSONArray()
        val items = (0 until so.length()).map { so.getJSONObject(it) }
        fun money(v: Double) = "$" + String.format(java.util.Locale.US, "%,.0f", v).replace(',', ' ')
        fun goodOf(t: JSONObject): (Double) -> Double { val n = t.optDouble("norm", 0.0); return { v -> if (n <= 0.0) 0.8 else minOf(1.0, v / n) } }
        fun edit(t: JSONObject) {
            val isAge = t.optInt("k") == 4
            val norm = t.optDouble("norm", 0.0)
            val fmt: (Double) -> String = if (isAge) { v -> pctTxt(v, " лет") } else { v -> money(v) }
            val good: (Double) -> Double = if (isAge) { v -> 1.0 - Math.abs(v - norm) / 12.0 } else goodOf(t)
            val st = t.optJSONArray("stats") ?: JSONArray()
            val info = (0 until st.length()).map { val e = st.getJSONArray(it); Pair(e.optString(0).replaceFirstChar { ch -> ch.uppercase() }, e.optString(1)) }
            openEditor(t.optString("name"), t.optString("hint"), t.optDouble("num"), t.optDouble("min", 0.0), t.optDouble("max", 1.0) * (if (isAge) 1.0 else 2.0),
                t.optDouble("step", 1.0), norm, "обычно", fmt, good, info, if (isAge) "лет" else "$") { v -> stateCmd("bsoc", t.optInt("k").toLong(), Math.round(v * 10)) }
        }
        val pen = items.firstOrNull { it.optInt("k") == 0 }
        val age = items.firstOrNull { it.optInt("k") == 4 }
        if (pen != null) {
            val k = card(c)
            val num = pen.optDouble("num"); val ratio = pen.optDouble("ratio")
            k.addView(LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
                addView(FrameLayout(this@MainActivity).apply {
                    background = u.bg(Color.argb(40, 242, 193, 78), 14f, Color.TRANSPARENT)
                    addView(u.icon("users", C.GOLD, 22), FrameLayout.LayoutParams(u.dp(22), u.dp(22), Gravity.CENTER))
                }, LinearLayout.LayoutParams(u.dp(44), u.dp(44)))
                addView(u.space(12, 1))
                addView(u.col().apply {
                    addView(u.text("Пенсия", 13f, C.MUT))
                    addView(LinearLayout(this@MainActivity).apply {
                        orientation = LinearLayout.HORIZONTAL; gravity = Gravity.BOTTOM
                        addView(u.text(money(num), 30f, goodColor(goodOf(pen)(num)), true))
                        addView(u.text("  в месяц на пенсионера", 13f, C.MUT).apply { setPadding(0, 0, 0, u.dp(5)) })
                    })
                }, LinearLayout.LayoutParams(0, -2, 1f))
                addView(u.text("Изменить", 13f, Color.WHITE, true).apply {
                    setPadding(u.dp(14), u.dp(9), u.dp(14), u.dp(9)); background = u.bg(C.ACC, 12f, Color.TRANSPARENT)
                    contentDescription = "bsoc_0"; setOnClickListener { edit(pen) }
                })
            })
            // the pension against the average wage (the OECD average replacement rate is ~50 %)
            k.addView(LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL; setPadding(0, u.dp(12), 0, u.dp(4))
                addView(u.text("К средней зарплате", 12.5f, C.MUT), LinearLayout.LayoutParams(0, -2, 1f))
                addView(u.text(String.format(java.util.Locale.US, "%.0f%%", ratio * 100), 12.5f, C.TXT, true))
            })
            k.addView(BarView(this, ratio.coerceIn(0.0, 1.0), goodColor(minOf(1.0, ratio / 0.5))), LinearLayout.LayoutParams(-1, u.dp(8)))
            k.addView(u.text("в среднем по ОЭСР пенсия — около половины зарплаты", 10.5f, C.MUT).apply { setPadding(0, u.dp(3), 0, u.dp(8)) })
            val st = pen.optJSONArray("stats") ?: JSONArray()
            val facts = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
            for (i in 0 until st.length()) {
                val e = st.getJSONArray(i)
                facts.addView(u.col().apply {
                    background = u.bg(SCARD2, 12f, Color.TRANSPARENT); setPadding(u.dp(10), u.dp(8), u.dp(10), u.dp(8))
                    addView(u.text(e.optString(1), 15f, C.TXT, true))
                    addView(u.text(e.optString(0), 11f, C.MUT))
                }, LinearLayout.LayoutParams(0, -2, 1f).apply { setMargins(if (i == 0) 0 else u.dp(4), 0, if (i == st.length() - 1) 0 else u.dp(4), 0) })
            }
            k.addView(facts)
            // the retirement age: a stepper right here (each year up angers people)
            if (age != null) {
                val ra = age.optDouble("num")
                k.addView(View(this).apply { setBackgroundColor(SLINE) }, LinearLayout.LayoutParams(-1, 1).apply { setMargins(0, u.dp(12), 0, u.dp(10)) })
                k.addView(LinearLayout(this).apply {
                    orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
                    addView(u.col().apply {
                        addView(u.text("Пенсионный возраст", 14f, C.TXT, true))
                        addView(u.text("каждый год повышения — протесты, зато меньше пенсионеров и больше работников", 11f, C.MUT).apply { maxLines = 2 })
                    }, LinearLayout.LayoutParams(0, -2, 1f))
                    addView(stepBtn("−", "bsoc_4_minus") { stateCmd("bsoc", 4L, Math.round((ra - 1) * 10)) }, LinearLayout.LayoutParams(u.dp(38), u.dp(36)))
                    addView(u.text(pctTxt(ra, " лет"), 18f, C.TXT, true).apply { gravity = Gravity.CENTER; minWidth = u.dp(86); setOnClickListener { edit(age) } })
                    addView(stepBtn("+", "bsoc_4_plus") { stateCmd("bsoc", 4L, Math.round((ra + 1) * 10)) }, LinearLayout.LayoutParams(u.dp(38), u.dp(36)))
                })
            }
        }
        // the rest as tiles
        val k2 = card(c, "Выплаты и стандарты на человека", "бюджет сам считает, сколько это стоит при нынешнем числе людей")
        val tiles = items.filter { it.optInt("k") !in listOf(0, 4) }.map { t ->
            val num = t.optDouble("num"); val r = t.optDouble("ratio", 0.0)
            val st = t.optJSONArray("stats")
            val sub = if (st != null && st.length() > 1) "${st.getJSONArray(1).optString(1)} ${st.getJSONArray(1).optString(0)}" else ""
            editTile(t.optString("name"), money(num), goodColor(goodOf(t)(num)), t.optString("short"),
                if (r > 0) String.format(java.util.Locale.US, "%.0f%% %s", r * 100, if (t.optInt("k") == 5) "медианной зарплаты" else "средней зарплаты") else sub,
                if (t.optDouble("norm") > 0) num / (t.optDouble("norm") * 1.6) else null, "bsoc_${t.optInt("k")}") { edit(t) }
        }
        tileGrid(k2, tiles)
        // people and wages
        val rows = body.optJSONArray("socrows") ?: JSONArray()
        val t = JSONArray()
        for (i in 0 until rows.length()) { val r = rows.getJSONArray(i); t.put(JSONArray().put(r.optString(0)).put(r.optString(1)).put("").put(0)) }
        tiles(c, t, gridCols())
    }

    // borrowing choices kept between redraws: amount (tenths of a % of GDP), term (years), the chosen lender

    // the debt: who holds it, every loan (repay or default), and where to borrow: bonds at home, eurobonds,
    // the IMF, a country, or a loan against a region's mining rent
    private fun debtCards(c: LinearLayout, d: JSONObject) {
        val cr = d.optJSONArray("creditors") ?: JSONArray()
        if (cr.length() > 0) ringCard(card(c, "Кому мы должны"), cr, d.optString("total"), "госдолг")
        fun btn(text: String, col: Int, txt: Int, desc: String, onClick: () -> Unit) = u.text(text, 12.5f, txt, true).apply {
            gravity = Gravity.CENTER; setPadding(u.dp(10), u.dp(7), u.dp(10), u.dp(7))
            background = u.bg(col, 10f, Color.TRANSPARENT); contentDescription = desc; setOnClickListener { onClick() }
        }
        fun cell(fill: LinearLayout.() -> Unit) = u.col().apply { background = u.bg(SCARD2, 12f, Color.TRANSPARENT); setPadding(u.dp(11), u.dp(9), u.dp(10), u.dp(10)); fill() }
        // loans: one card each, with repay and default
        val loans = d.optJSONArray("loans") ?: JSONArray()
        val lk = card(c, "Займы", if (loans.length() == 0) "кроме старого рыночного долга займов нет" else "выплачиваются равными долями каждый месяц")
        if (loans.length() > 0) tileGrid(lk, (0 until loans.length()).map { i ->
            val l = loans.getJSONObject(i); val idx = l.optInt("i"); val broke = l.optBoolean("broke")
            cell {
                addView(LinearLayout(this@MainActivity).apply {
                    orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
                    val fl = l.optString("flag")
                    if (fl.isNotEmpty()) { addView(u.flag(fl, 27, 18)); addView(u.space(8, 1)) }
                    addView(u.text(l.optString("kind"), 12f, C.MUT).apply { maxLines = 2 }, LinearLayout.LayoutParams(0, -2, 1f))
                })
                addView(u.text(l.optString("amount"), 18f, C.TXT, true).apply { setPadding(0, u.dp(3), 0, 0) })
                addView(u.text(l.optString("who"), 11.5f, C.MUT).apply { maxLines = 1 })
                addView(u.text(l.optString("rate") + " годовых · осталось " + l.optString("left"), 11.5f, if (broke) Color.rgb(255, 120, 100) else C.GOLD).apply { maxLines = 2; setPadding(0, u.dp(2), 0, u.dp(8)) })
                if (broke) addView(u.text("условие МВФ нарушено", 11f, Color.rgb(255, 120, 100)))
                addView(LinearLayout(this@MainActivity).apply {
                    orientation = LinearLayout.HORIZONTAL
                    addView(btn("Погасить", C.ACC, Color.WHITE, "brepayloan_$idx") { stateCmd("brepayloan", idx.toLong(), 0) }, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = u.dp(6) })
                    addView(btn("Дефолт", Color.argb(60, 220, 60, 50), Color.rgb(255, 150, 140), "bdefault_$idx") { stateCmd("bdefault", idx.toLong(), 0) }, LinearLayout.LayoutParams(0, -2, 1f))
                })
            }
        }, if (gridCols() >= 3) 3 else 2)
        // borrowing: one button opening the loan window (who lends, how much, for how long, against what)
        val bk = card(c, "Взять в долг", if (d.optBoolean("defaulted")) "после дефолта ставки выше на несколько лет" else "облигации, МВФ или кредит любой страны — можно под залог региона")
        bk.addView(LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
            fun rate(t: String, v: String) = u.col().apply {
                setPadding(0, 0, u.dp(18), 0)
                addView(u.text(t, 11f, C.MUT)); addView(u.text(v, 15f, C.GOLD, true))
            }
            addView(rate("Облигации", d.optString("dom")))
            addView(rate("Еврооблигации", d.optString("euro")))
            addView(rate("МВФ", d.optString("imf")))
            addView(View(this@MainActivity), LinearLayout.LayoutParams(0, 1, 1f))
            addView(u.button("Новый займ", "plus", null, "p") { loanData = d; loanRegion = -1; loanIds = null; showLoan() }, LinearLayout.LayoutParams(u.dp(190), u.dp(50)))
        })
    }

    // ---------------- the loan window ----------------
    // who lends (0 bonds at home, 1 eurobonds, 2 the IMF, 3 a country), the country, the sum (tenths of a % of
    // GDP), the term (years), a pledge (a region, picked on the map), the search over countries, which pane the
    // right side shows (0 countries, 1 the map)
    private var loanData: JSONObject? = null
    private var loanView: View? = null
    private var loanSrc = 3
    private var loanLender = -1
    private var loanAmt = 20
    private var loanTerm = 5
    private var loanPledge = false
    private var loanRegion = -1
    private var loanQuery = ""
    private var loanPane = 0
    private var loanIds: IntArray? = null
    private val LW = 640; private val LH = 400
    private fun closeLoan() { loanView?.let { root.removeView(it) }; loanView = null }
    private fun showLoan() {
        val d = loanData ?: return
        val keepScroll = (loanView?.findViewWithTag<ScrollView>("loan_left"))?.scrollY ?: 0
        val keepList = (loanView?.findViewWithTag<ScrollView>("loan_list"))?.scrollY ?: 0
        closeLoan()
        val gdp = d.optDouble("gdpv", 1.0)
        val lenders = d.optJSONArray("lenders") ?: JSONArray()
        val pledges = d.optJSONArray("pledges") ?: JSONArray()
        val lender = (0 until lenders.length()).map { lenders.getJSONObject(it) }.firstOrNull { it.optInt("o") == loanLender }
        val preg = (0 until pledges.length()).map { pledges.getJSONObject(it) }.firstOrNull { it.optInt("r") == loanRegion }
        val pledging = loanSrc == 3 && loanPledge
        // the most this source gives (tenths of a % of GDP)
        val maxAmt = when {
            pledging && preg != null -> maxOf(1, Math.floor(preg.optDouble("limv") / gdp * 1000).toInt())
            loanSrc == 3 && lender != null && lender.optBoolean("ok") -> maxOf(1, minOf(100, Math.floor(lender.optDouble("cashv") / gdp * 1000).toInt()))
            else -> 100
        }
        val amt = loanAmt.coerceIn(1, maxOf(1, maxAmt))
        val sum = gdp * amt / 1000.0
        val term = if (loanSrc == 2) minOf(loanTerm, 10) else loanTerm
        val rate: Double? = when (loanSrc) {
            0 -> d.optDouble("domv")
            1 -> d.optDouble("eurov").takeIf { it >= 0 }
            2 -> 2.5
            else -> lender?.takeIf { it.optBoolean("ok") }?.optDouble("ratev")?.let { if (pledging) maxOf(1.0, it - 2.0) else it }
        }
        val why: String? = when {
            loanSrc == 1 && rate == null -> "Мировые рынки закрыты: санкции или недавний дефолт"
            loanSrc == 3 && lender == null -> "Выберите страну-кредитора"
            loanSrc == 3 && !lender!!.optBoolean("ok") -> lender.optString("rate")
            pledging && preg == null -> "Нажмите на регион на карте, чтобы заложить его"
            pledging && preg!!.optBoolean("busy") -> "Этот регион уже в залоге"
            else -> null
        }

        val dim = FrameLayout(this).apply { setBackgroundColor(Color.argb(170, 0, 0, 0)); isClickable = true; setOnClickListener { closeLoan() } }
        val panel = u.col().apply {
            background = GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, intArrayOf(Color.rgb(24, 34, 60), Color.rgb(13, 19, 36))).apply {
                cornerRadius = u.dp(20).toFloat(); setStroke(u.dp(1), Color.argb(90, 140, 170, 220))
            }
            setPadding(u.dp(18), u.dp(14), u.dp(18), u.dp(14)); isClickable = true; elevation = u.dp(16).toFloat()
        }
        // heading
        panel.addView(LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
            addView(FrameLayout(this@MainActivity).apply {
                background = u.bg(Color.argb(50, 242, 193, 78), 12f, Color.TRANSPARENT)
                addView(u.icon("coins", C.GOLD, 20), FrameLayout.LayoutParams(u.dp(20), u.dp(20), Gravity.CENTER))
            }, LinearLayout.LayoutParams(u.dp(40), u.dp(40)))
            addView(u.col().apply {
                setPadding(u.dp(12), 0, 0, 0)
                addView(u.text("Новый займ", 18f, C.TXT, true))
                addView(u.text("госдолг сейчас ${d.optString("total")}", 11.5f, C.MUT))
            }, LinearLayout.LayoutParams(0, -2, 1f))
            addView(FrameLayout(this@MainActivity).apply {
                addView(u.icon("x", C.TXT, 18), FrameLayout.LayoutParams(u.dp(18), u.dp(18), Gravity.CENTER))
                background = u.bg(Color.argb(34, 255, 255, 255), 14f, Color.TRANSPARENT); contentDescription = "loan_close"
                setOnClickListener { closeLoan() }
            }, LinearLayout.LayoutParams(u.dp(40), u.dp(40)))
        }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(12) })

        fun head(t: String) = u.text(t, 12f, C.GOLD, true).apply { setPadding(0, u.dp(12), 0, u.dp(6)) }
        // ---- the left side: source, sum, term, pledge, the total
        val left = u.col()
        left.addView(u.text("Кто даёт", 12f, C.GOLD, true).apply { setPadding(0, 0, 0, u.dp(6)) })
        fun src(i: Int, title: String, sub: String, r: String): View = u.col().apply {
            val on = i == loanSrc
            background = if (on) u.bg(Color.argb(60, 76, 141, 255), 12f, Color.argb(200, 76, 141, 255)) else u.bg(SCARD2, 12f, Color.TRANSPARENT)
            setPadding(u.dp(10), u.dp(8), u.dp(10), u.dp(8))
            addView(u.text(title, 12.5f, C.TXT, true).apply { maxLines = 1; ellipsize = android.text.TextUtils.TruncateAt.END })
            addView(u.text(r, 15f, C.GOLD, true))
            addView(u.text(sub, 10.5f, C.MUT).apply { maxLines = 2 })
            contentDescription = "loan_src_$i"
            setOnClickListener { loanSrc = i; if (i == 3 && loanLender < 0) loanPane = 0; showLoan() }
        }
        tileGrid(left, listOf(
            src(0, "Облигации", "население и банки", d.optString("dom")),
            src(1, "Еврооблигации", "мировой рынок", d.optString("euro")),
            src(2, "МВФ", "до 10% ВВП, условие по дефициту", d.optString("imf")),
            src(3, "Страна", lender?.optString("name") ?: "любая страна мира", lender?.takeIf { it.optBoolean("ok") }?.optString("rate") ?: "—"),
        ), 2)
        if (loanSrc == 3) {
            left.addView(LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL; setPadding(0, u.dp(8), 0, 0)
                if (lender != null) { addView(u.flag(lender.optString("flag"), 27, 18)); addView(u.space(8, 1)) }
                addView(u.text(lender?.optString("name") ?: "Страна не выбрана", 13f, if (lender != null) C.TXT else C.MUT, true), LinearLayout.LayoutParams(0, -2, 1f))
                addView(chip(if (loanPane == 0) "Список стран" else "Сменить страну", loanPane == 0, "loan_pick_lender") { loanPane = 0; showLoan() })
            })
        }
        // the sum
        left.addView(head("Сумма"))
        val big = u.text("", 22f, C.TXT, true)
        val small = u.text("", 11.5f, C.MUT)
        fun sumText(a: Int) { big.text = money(gdp * a / 1000.0); small.text = pctTxt(a / 10.0, "% ВВП") + if (maxAmt < 100) " · можно до " + money(gdp * maxAmt / 1000.0) else "" }
        sumText(amt)
        left.addView(LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL; gravity = Gravity.BOTTOM
            addView(big); addView(u.space(10, 1)); addView(small, LinearLayout.LayoutParams(0, -2, 1f).apply { bottomMargin = u.dp(3) })
        })
        val top = maxOf(1.0, maxAmt / 10.0)
        left.addView(SliderView(this, 0.1, maxOf(top, 0.2), amt / 10.0, 0.1, minOf(2.0, top), { v -> 1.0 - (v - 2.0).coerceAtLeast(0.0) / 8.0 },
            { v -> sumText(Math.round(v * 10).toInt()) }, { v -> loanAmt = Math.round(v * 10).toInt().coerceAtLeast(1); showLoan() }).apply { contentDescription = "loan_amount" },
            LinearLayout.LayoutParams(-1, u.dp(40)))
        // the term
        left.addView(head("Срок"))
        val bar = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        for (t in listOf(1, 3, 5, 10, 15, 20, 30)) {
            if (loanSrc == 2 && t > 10) continue
            bar.addView(chip("$t " + if (t == 1) "год" else if (t < 5) "года" else "лет", t == term, "loan_term_$t") { loanTerm = t; showLoan() }, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = u.dp(5) })
        }
        left.addView(HorizontalScrollView(this).apply { isHorizontalScrollBarEnabled = false; addView(bar) })
        // the pledge
        if (loanSrc == 3) {
            left.addView(head("Залог"))
            left.addView(LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                addView(chip("Без залога", !loanPledge, "loan_nopledge") { loanPledge = false; loanPane = 0; showLoan() }, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = u.dp(6) })
                addView(chip("Регион в залог · −2 п.п.", loanPledge, "loan_pledge") { loanPledge = true; if (loanLender >= 0) loanPane = 1; showLoan() })
            })
            if (loanPledge) left.addView(u.text(if (preg != null) "Залог: ${preg.optString("name")} — кредитору ${preg.optString("rent")}" else "Выберите регион на карте",
                12f, if (preg != null) C.TXT else C.GOLD).apply { setPadding(0, u.dp(6), 0, 0) })
            if (loanPledge && loanLender >= 0 && loanPane == 0) left.addView(chip("Открыть карту регионов", false, "loan_map") { loanPane = 1; showLoan() }.apply { (layoutParams as? LinearLayout.LayoutParams)?.topMargin = u.dp(6) })
        }
        // the total
        val tot = u.col().apply {
            background = u.bg(Color.argb(40, 0, 0, 0), 14f, SLINE); setPadding(u.dp(14), u.dp(12), u.dp(14), u.dp(12))
        }
        fun line(a: String, b: String, col: Int = C.TXT) = tot.addView(LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL; setPadding(0, u.dp(2), 0, u.dp(2))
            addView(u.text(a, 12.5f, C.MUT), LinearLayout.LayoutParams(0, -2, 1f)); addView(u.text(b, 12.5f, col, true))
        })
        val months = term * 12
        if (rate != null) {
            line("Ставка", String.format(java.util.Locale.US, "%.1f%% годовых", rate).replace('.', ','), C.GOLD)
            line("Первый платёж в месяц", money(sum / months + sum * rate / 100.0 / 12.0))
            line("Переплата за весь срок", money(sum * rate / 100.0 * (months + 1) / 24.0), Color.rgb(255, 150, 120))
        }
        line("Срок", "$months мес.")
        if (why != null) tot.addView(u.text(why, 12f, Color.rgb(255, 150, 120)).apply { setPadding(0, u.dp(6), 0, 0) })
        tot.addView(u.button("Взять ${money(sum)}", null, null, if (why == null) "go" else "", why == null) {
            when (loanSrc) {
                0 -> Native.cmd("bdom", amt.toLong(), term.toLong(), "")
                1 -> Native.cmd("beuro", amt.toLong(), term.toLong(), "")
                2 -> Native.cmd("bimf", amt.toLong(), term.toLong(), "")
                else -> if (pledging) Native.cmd("bpledge", loanRegion.toLong(), term.toLong(), "$loanLender,$amt")
                    else Native.cmd("bcountry", loanLender.toLong(), term.toLong(), amt.toString())
            }
            closeLoan(); stateScroll = stateSv?.scrollY ?: 0; fillState(); refreshHudOnly()
        }.apply { contentDescription = "loan_take" }, LinearLayout.LayoutParams(-1, u.dp(50)).apply { topMargin = u.dp(10) })
        left.addView(tot, LinearLayout.LayoutParams(-1, -2).apply { topMargin = u.dp(14) })

        // ---- the right side: countries, the map, or what the source is
        val right = u.col()
        when {
            loanSrc == 3 && loanPane == 1 && loanPledge -> loanMap(right, pledges)
            loanSrc == 3 -> loanCountries(right, lenders, keepList)
            else -> {
                val (t, lines) = when (loanSrc) {
                    0 -> "Облигации внутреннего займа" to listOf("Покупают население и банки вашей страны", "Ставка — рыночная, растёт с долгом и дефицитом", "Отвлекают деньги от частных инвестиций: рост чуть медленнее")
                    1 -> "Еврооблигации" to listOf("Деньги мирового рынка, обычно дешевле внутренних", "Бедной стране дороже, под санкциями — закрыты", "После дефолта рынок закрыт на три года")
                    else -> "Кредит МВФ" to listOf("Самая низкая ставка — 2,5% годовых", "Не больше 10% ВВП на все кредиты МВФ", "Условие: дефицит ниже 3% через два года, иначе ставка +3 п.п.", "Если Запад против вас — откажут")
                }
                right.addView(u.col().apply {
                    background = u.bg(SCARD2, 16f, Color.TRANSPARENT); setPadding(u.dp(18), u.dp(16), u.dp(18), u.dp(16))
                    addView(u.text(t, 16f, C.TXT, true).apply { setPadding(0, 0, 0, u.dp(10)) })
                    for (x in lines) addView(u.text("▸ $x", 13f, C.TXT).apply { setPadding(0, u.dp(3), 0, u.dp(3)) })
                    addView(u.text("Нужен кредит другой страны или под залог региона — выберите «Страна».", 12f, C.MUT).apply { setPadding(0, u.dp(12), 0, 0) })
                })
            }
        }

        val wide = root.width > u.dp(760)
        if (wide) {
            panel.addView(LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                addView(ScrollView(this@MainActivity).apply { tag = "loan_left"; isVerticalScrollBarEnabled = false; addView(left); post { scrollTo(0, keepScroll) } },
                    LinearLayout.LayoutParams(0, -1, 0.95f).apply { rightMargin = u.dp(16) })
                addView(right, LinearLayout.LayoutParams(0, -1, 1.15f))
            }, LinearLayout.LayoutParams(-1, 0, 1f))
        } else {
            panel.addView(ScrollView(this).apply {
                tag = "loan_left"; isVerticalScrollBarEnabled = false
                addView(u.col().apply { addView(left); addView(right, LinearLayout.LayoutParams(-1, u.dp(440)).apply { topMargin = u.dp(14) }) })
                post { scrollTo(0, keepScroll) }
            }, LinearLayout.LayoutParams(-1, 0, 1f))
        }
        dim.addView(panel, FrameLayout.LayoutParams(minOf(u.dp(1180), root.width - u.dp(24)), root.height - u.dp(24), Gravity.CENTER))
        root.addView(dim, FrameLayout.LayoutParams(-1, -1))
        loanView = dim
    }
    // every country of the world: search, then a line each with its flag, rate (or why it will not lend) and
    // free money
    private fun loanCountries(right: LinearLayout, lenders: JSONArray, keep: Int) {
        val list = u.col()
        fun fill(q: String) {
            list.removeAllViews()
            val qq = q.trim().lowercase()
            var n = 0
            for (i in 0 until lenders.length()) {
                val l = lenders.getJSONObject(i)
                if (qq.isNotEmpty() && !l.optString("name").lowercase().contains(qq)) continue
                n++
                val o = l.optInt("o"); val ok = l.optBoolean("ok"); val on = o == loanLender
                list.addView(LinearLayout(this).apply {
                    orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
                    setPadding(u.dp(10), u.dp(8), u.dp(12), u.dp(8))
                    background = if (on) u.bg(Color.argb(60, 76, 141, 255), 10f, Color.argb(200, 76, 141, 255)) else u.bg(if (n % 2 == 0) Color.argb(14, 255, 255, 255) else Color.TRANSPARENT, 10f, Color.TRANSPARENT)
                    addView(u.flag(l.optString("flag"), 30, 20)); addView(u.space(10, 1))
                    addView(u.col().apply {
                        addView(u.text(l.optString("name"), 13.5f, if (ok) C.TXT else C.MUT, true).apply { maxLines = 1; ellipsize = android.text.TextUtils.TruncateAt.END })
                        if (!ok) addView(u.text(l.optString("rate"), 11f, Color.rgb(255, 140, 120)).apply { maxLines = 1; ellipsize = android.text.TextUtils.TruncateAt.END })
                        else addView(u.text("в казне " + l.optString("cash"), 11f, C.MUT))
                    }, LinearLayout.LayoutParams(0, -2, 1f))
                    if (ok) addView(u.text(l.optString("rate"), 15f, C.GOLD, true))
                    alpha = if (ok) 1f else 0.6f
                    contentDescription = "loan_lender_$o"
                    setOnClickListener { if (ok) { loanLender = o; loanSrc = 3; if (loanPledge) loanPane = 1; showLoan() } }
                }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(2) })
            }
            if (n == 0) list.addView(u.text("Ничего не найдено", 12.5f, C.MUT).apply { setPadding(u.dp(10), u.dp(10), 0, 0) })
        }
        right.addView(u.text("Страна-кредитор", 12f, C.GOLD, true).apply { setPadding(0, 0, 0, u.dp(6)) })
        right.addView(EditText(this).apply {
            hint = "Поиск страны"; setHintTextColor(C.MUT); setTextColor(C.TXT); setTextSize(android.util.TypedValue.COMPLEX_UNIT_SP, 14f)
            background = u.bg(SCARD2, 12f, SLINE); setPadding(u.dp(14), u.dp(9), u.dp(14), u.dp(9)); setSingleLine(true)
            setText(loanQuery); contentDescription = "loan_search"
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun afterTextChanged(e: Editable?) { loanQuery = e?.toString() ?: ""; fill(loanQuery) }
            })
        }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(8) })
        fill(loanQuery)
        right.addView(ScrollView(this).apply { tag = "loan_list"; isVerticalScrollBarEnabled = false; addView(list); post { scrollTo(0, keep) } }, LinearLayout.LayoutParams(-1, 0, 1f))
    }
    // the country's map for a pledge, and what the picked region holds
    private fun loanMap(right: LinearLayout, pledges: JSONArray) {
        val ids = loanIds ?: try {
            val b = Native.natregs(LW, LH)
            IntArray(LW * LH).also { java.nio.ByteBuffer.wrap(b).order(java.nio.ByteOrder.LITTLE_ENDIAN).asIntBuffer().get(it) }
        } catch (_: Throwable) { IntArray(LW * LH) { -1 } }
        loanIds = ids
        val value = HashMap<Int, Double>(); val busy = HashSet<Int>()
        for (i in 0 until pledges.length()) { val p = pledges.getJSONObject(i); value[p.optInt("r")] = p.optDouble("val"); if (p.optBoolean("busy")) busy.add(p.optInt("r")) }
        right.addView(LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL; setPadding(0, 0, 0, u.dp(6))
            addView(u.text("Регион в залог — нажмите на карту", 12f, C.GOLD, true), LinearLayout.LayoutParams(0, -2, 1f))
            // the legend: little → a lot, pledged
            addView(u.text("мало", 10.5f, C.MUT)); addView(u.space(4, 1))
            addView(View(this@MainActivity).apply {
                background = GradientDrawable(GradientDrawable.Orientation.LEFT_RIGHT, intArrayOf(Color.rgb(36, 64, 120), Color.rgb(36, 132, 150), Color.rgb(70, 178, 110), Color.rgb(242, 193, 78))).apply { cornerRadius = u.dp(3).toFloat() }
            }, LinearLayout.LayoutParams(u.dp(70), u.dp(7)))
            addView(u.space(4, 1)); addView(u.text("много", 10.5f, C.MUT)); addView(u.space(10, 1))
            addView(View(this@MainActivity).apply { background = u.bg(Color.rgb(120, 58, 62), 3f, Color.TRANSPARENT) }, LinearLayout.LayoutParams(u.dp(10), u.dp(10)))
            addView(u.space(4, 1)); addView(u.text("в залоге", 10.5f, C.MUT))
        })
        right.addView(PledgeMapView(this, ids, LW, LH, value, busy, loanRegion) { r -> loanRegion = r; showLoan() }.apply { contentDescription = "loan_map_view" },
            LinearLayout.LayoutParams(-1, 0, 1.25f))
        // the picked region: what it is, what it raises, what lies in it
        val info = u.col().apply { setPadding(0, u.dp(10), 0, 0) }
        val ri = if (loanRegion >= 0) try { JSONObject(Native.cmd("pledgeinfo", loanRegion.toLong(), 0, "")) } catch (_: Throwable) { null } else null
        if (ri == null || !ri.has("name")) {
            // the richest regions as quick picks
            info.addView(u.text("Самые ценные для залога", 12f, C.MUT, true).apply { setPadding(0, 0, 0, u.dp(6)) })
            val bar = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
            for (i in 0 until minOf(8, pledges.length())) {
                val p = pledges.getJSONObject(i); if (p.optBoolean("busy")) continue
                bar.addView(chip(p.optString("name") + " · " + p.optString("loan"), false, "loan_reg_" + p.optInt("r")) { loanRegion = p.optInt("r"); showLoan() }, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = u.dp(6) })
            }
            info.addView(HorizontalScrollView(this).apply { isHorizontalScrollBarEnabled = false; addView(bar) })
        } else {
            info.addView(LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
                addView(u.col().apply {
                    addView(u.text(ri.optString("name"), 16f, C.TXT, true))
                    addView(u.text("население ${ri.optString("pop")} · ВВП ${ri.optString("gdp")} · рента ${ri.optString("rent")}", 11.5f, C.MUT))
                }, LinearLayout.LayoutParams(0, -2, 1f))
                addView(u.col().apply {
                    gravity = Gravity.END
                    addView(u.text("можно занять", 10.5f, C.MUT).apply { gravity = Gravity.END })
                    addView(u.text(if (ri.optBoolean("busy")) "в залоге" else ri.optString("limit"), 17f, if (ri.optBoolean("busy")) Color.rgb(255, 140, 120) else C.GOLD, true).apply { gravity = Gravity.END })
                    addView(u.text("кредитору " + ri.optString("income"), 10.5f, C.MUT).apply { gravity = Gravity.END })
                })
            })
            val res = ri.optJSONArray("res") ?: JSONArray()
            val main = (0 until res.length()).map { res.getJSONArray(it) }.filter { it.optInt(2) == 0 }
            val build = (0 until res.length()).map { res.getJSONArray(it) }.filter { it.optInt(2) == 1 }
            info.addView(u.text("Ресурсы", 12f, C.GOLD, true).apply { setPadding(0, u.dp(10), 0, u.dp(4)) })
            if (main.isEmpty()) info.addView(u.text("Ценных полезных ископаемых нет — залог держится на налогах региона", 12f, C.MUT))
            else {
                val cells = main.take(12).map { x ->
                    u.col().apply {
                        background = u.bg(SCARD2, 10f, Color.TRANSPARENT); setPadding(u.dp(10), u.dp(6), u.dp(10), u.dp(7))
                        addView(u.text(x.optString(0), 11.5f, C.MUT).apply { maxLines = 1; ellipsize = android.text.TextUtils.TruncateAt.END })
                        addView(u.text(x.optString(1), 13.5f, C.TXT, true).apply { maxLines = 1 })
                    }
                }
                tileGrid(info, cells, 3)
            }
            if (build.isNotEmpty()) info.addView(u.text("Стройматериалы: " + build.joinToString(" · ") { it.optString(0).lowercase() + " " + it.optString(1) }, 11f, C.MUT).apply { setPadding(0, u.dp(6), 0, 0) })
            val deps = ri.optJSONArray("deps") ?: JSONArray()
            if (deps.length() > 0) {
                info.addView(u.text("Месторождения", 12f, C.GOLD, true).apply { setPadding(0, u.dp(10), 0, u.dp(4)) })
                for (j in 0 until minOf(6, deps.length())) {
                    val x = deps.getJSONArray(j)
                    info.addView(u.text("▸ ${x.optString(0)} — ${x.optString(1).lowercase()}" + (x.optString(2).takeIf { it.isNotEmpty() }?.let { ", $it" } ?: ""), 12f, C.TXT).apply { maxLines = 1; ellipsize = android.text.TextUtils.TruncateAt.END })
                }
            }
        }
        right.addView(ScrollView(this).apply { isVerticalScrollBarEnabled = false; addView(info) }, LinearLayout.LayoutParams(-1, 0, 1f))
    }
    private fun stateCmd2(c: String, a: Long, b: Long, s: String) {
        Native.cmd(c, a, b, s)
        stateScroll = stateSv?.scrollY ?: 0
        fillState()
        refreshHudOnly()
    }

    // ----- tabs
    private fun overviewTab(c: LinearLayout, body: JSONObject) {
        // the country on the map
        val mw = 720; val mh = 320
        c.addView(ImageView(this).apply {
            try {
                val px = Native.natmap(mw, mh)
                if (px.size == mw * mh * 4) {
                    val b = android.graphics.Bitmap.createBitmap(mw, mh, android.graphics.Bitmap.Config.ARGB_8888)
                    b.copyPixelsFromBuffer(java.nio.ByteBuffer.wrap(px))
                    setImageBitmap(b)
                }
            } catch (_: Throwable) {}
            scaleType = ImageView.ScaleType.FIT_CENTER
            background = GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, intArrayOf(Color.rgb(14, 32, 64), Color.rgb(9, 20, 42))).apply { cornerRadius = u.dp(16).toFloat() }
            clipToOutline = true
            setOnClickListener { closeState(); Native.cmd("mynat", 0, 0, "") }
        }, LinearLayout.LayoutParams(-1, u.dp(190)).apply { bottomMargin = u.dp(12) })
        // tags
        body.optJSONArray("tags")?.let { tags ->
            val bar = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
            for (i in 0 until tags.length()) {
                val t = tags.optString(i)
                val bad = t.contains("Террор") || t.contains("изгой") || t.contains("Неприятн") || t.contains("санкц") || t.contains("Агрессор")
                bar.addView(u.text(t, 12.5f, if (bad) Color.rgb(255, 150, 140) else C.TXT, true).apply {
                    setPadding(u.dp(12), u.dp(6), u.dp(12), u.dp(6))
                    background = u.bg(if (bad) Color.argb(60, 220, 60, 50) else SCARD2, 14f, if (bad) Color.TRANSPARENT else SLINE)
                }, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = u.dp(6) })
            }
            c.addView(HorizontalScrollView(this).apply { isHorizontalScrollBarEnabled = false; addView(bar) }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(12) })
        }
        body.optJSONArray("kpi")?.let { tiles(c, it) }
        lines(card(c, "Государство"), body.optJSONArray("rows") ?: JSONArray())
        body.optJSONObject("ring")?.let { budgetRings(c, it) }
        val h = body.optJSONObject("hist")
        chartsCard(c, "Динамика", listOf(
            Triple("ВВП", series(h, "gdp"), Pair(Color.rgb(63, 208, 122), { v: Double -> money(v) })),
            Triple("Население", series(h, "pop"), Pair(Color.rgb(76, 141, 255), { v: Double -> String.format(java.util.Locale.US, "%.1f млн", v / 1e6) })),
            Triple("Госдолг, % ВВП", series(h, "debt"), Pair(Color.rgb(255, 120, 100), { v: Double -> String.format(java.util.Locale.US, "%.0f%%", v) })),
            Triple("Стабильность", series(h, "stab"), Pair(Color.rgb(242, 193, 78), { v: Double -> String.format(java.util.Locale.US, "%.0f%%", v) })),
        ))
        val lists = body.optJSONArray("lists") ?: JSONArray()
        for (i in 0 until lists.length()) { val l = lists.getJSONObject(i); listCard(c, l.optString("title"), l.optJSONArray("items") ?: JSONArray(), diverging = true) }
        note(c, body.optString("note"))
    }

    // research on the whole screen, like the research screen of a grand strategy game: the branches as tabs
    // along the top, the science money and what the projects take of it under them, the tree filling the rest
    // (pan, pinch or the buttons to zoom, double tap to see the whole branch); a tap on a technology opens its
    // card with what it is, what it gives, what it needs and buttons to research it or not
    private fun researchFull(v: FrameLayout, body: JSONObject) {
        val br = body.optJSONArray("branches") ?: JSONArray()
        val sci = body.optJSONObject("sci") ?: JSONObject()
        if (resBranch >= br.length()) resBranch = 0
        val page = u.col().apply { setBackgroundColor(Color.rgb(8, 12, 24)) }
        v.addView(page, FrameLayout.LayoutParams(-1, -1))
        // the top: back, the branch tabs, close
        val top = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
            setPadding(u.dp(8), u.dp(6), u.dp(8), u.dp(6))
            background = GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, intArrayOf(Color.rgb(26, 36, 64), Color.rgb(14, 20, 38)))
        }
        fun roundBtn(icon: String, desc: String, onClick: () -> Unit) = FrameLayout(this).apply {
            addView(u.icon(icon, C.TXT, 19), FrameLayout.LayoutParams(u.dp(19), u.dp(19), Gravity.CENTER))
            background = u.bg(Color.argb(34, 255, 255, 255), 14f, Color.TRANSPARENT)
            contentDescription = desc
            setOnClickListener { onClick() }
        }
        top.addView(roundBtn("arrow_left", "res_back") { stateTab = resPrevTab; resSel = null; stateScroll = 0; fillState() }, LinearLayout.LayoutParams(u.dp(46), u.dp(56)).apply { rightMargin = u.dp(6) })
        for (i in 0 until br.length()) {
            val b = br.getJSONObject(i)
            val on = i == resBranch
            val act = b.optInt("active")
            top.addView(FrameLayout(this).apply {
                background = if (on) GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, intArrayOf(Color.argb(120, 242, 193, 78), Color.argb(40, 242, 193, 78))).apply { cornerRadius = u.dp(12).toFloat(); setStroke(u.dp(1), C.GOLD) }
                    else u.bg(Color.argb(24, 255, 255, 255), 12f, Color.TRANSPARENT)
                addView(LinearLayout(this@MainActivity).apply {
                    orientation = LinearLayout.VERTICAL; gravity = Gravity.CENTER
                    setPadding(u.dp(4), u.dp(5), u.dp(4), u.dp(5))
                    addView(u.icon(b.optString("icon"), if (on) C.GOLD else C.MUT, 22))
                    addView(u.text(b.optString("name"), 11.5f, if (on) Color.WHITE else C.TXT, on).apply { maxLines = 1; ellipsize = android.text.TextUtils.TruncateAt.END; gravity = Gravity.CENTER })
                }, FrameLayout.LayoutParams(-1, -1))
                // how many of its technologies are being researched
                if (act > 0) addView(u.text("$act", 10.5f, Color.rgb(30, 22, 4), true).apply {
                    gravity = Gravity.CENTER; background = u.bg(C.GOLD, 9f, Color.TRANSPARENT)
                }, FrameLayout.LayoutParams(u.dp(18), u.dp(18), Gravity.TOP or Gravity.END).apply { setMargins(0, u.dp(3), u.dp(3), 0) })
                contentDescription = "res_tab_$i"
                setOnClickListener { resBranch = i; resSel = null; fillState() }
            }, LinearLayout.LayoutParams(0, u.dp(68), 1f).apply { setMargins(u.dp(2), 0, u.dp(2), 0) })
        }
        top.addView(roundBtn("x", "close") { closeState() }, LinearLayout.LayoutParams(u.dp(46), u.dp(56)).apply { leftMargin = u.dp(6) })
        page.addView(top, LinearLayout.LayoutParams(-1, -2))
        if (br.length() == 0) return
        val b = br.getJSONObject(resBranch)
        val k = b.optInt("k")
        val subs = b.optJSONArray("subs") ?: JSONArray()
        // the science money (set in the budget, shown here) and what the running projects take of the year's money
        val bar2 = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
            setPadding(u.dp(14), u.dp(7), u.dp(14), u.dp(7))
            setBackgroundColor(Color.rgb(13, 19, 35))
        }
        bar2.addView(u.text("Наука", 12f, C.MUT), LinearLayout.LayoutParams(-2, -2).apply { rightMargin = u.dp(8) })
        bar2.addView(u.col().apply {
            gravity = Gravity.CENTER
            addView(u.text("${sci.optString("pct")} ВВП", 13f, C.TXT, true).apply { gravity = Gravity.CENTER })
            addView(u.text(sci.optString("money"), 10.5f, C.GOOD).apply { gravity = Gravity.CENTER })
        }, LinearLayout.LayoutParams(u.dp(104), -2))
        val n = (body.optJSONArray("projects") ?: JSONArray()).length()
        val load = sci.optDouble("load", 0.0)
        bar2.addView(u.col().apply {
            setPadding(u.dp(18), 0, u.dp(12), 0)
            addView(u.text(if (n == 0) "Ничего не изучается — выберите технологию в дереве" else "Изучается: $n · занято ${sci.optString("used")} из ${sci.optString("year")} в год",
                12f, if (n == 0) Color.rgb(255, 150, 120) else C.TXT, true).apply { maxLines = 1; ellipsize = android.text.TextUtils.TruncateAt.END })
            addView(BarView(this@MainActivity, load.coerceIn(0.0, 1.0), if (load > 1.0) Color.rgb(255, 130, 120) else C.GOLD), LinearLayout.LayoutParams(-1, u.dp(5)).apply { topMargin = u.dp(5) })
        }, LinearLayout.LayoutParams(0, -2, 1f))
        page.addView(bar2, LinearLayout.LayoutParams(-1, -2))
        // the tree fills the rest; the zoom buttons sit in its corner
        val area = FrameLayout(this)
        page.addView(area, LinearLayout.LayoutParams(-1, 0, 1f))
        val pos = resPos[k] ?: Triple(0f, 0f, 0f)
        val tree = TechTreeView(this, subs, pos.first, pos.second, pos.third, resSel,
            onMove = { x, y, z -> resPos[k] = Triple(x, y, z) },
            onTap = { si, ti -> resSel = Pair(si, ti); fillState() })
        area.addView(tree, FrameLayout.LayoutParams(-1, -1))
        val zoom = u.col().apply {
            background = u.bg(Color.argb(220, 18, 26, 46), 14f, SLINE)
            setPadding(u.dp(4), u.dp(4), u.dp(4), u.dp(4))
            addView(roundBtn("plus", "res_zoom_in") { tree.zoomBy(1.25f) }, LinearLayout.LayoutParams(u.dp(42), u.dp(42)))
            addView(u.text("−", 22f, C.TXT, true).apply {
                gravity = Gravity.CENTER; background = u.bg(Color.argb(34, 255, 255, 255), 14f, Color.TRANSPARENT); contentDescription = "res_zoom_out"
                setOnClickListener { tree.zoomBy(0.8f) }
            }, LinearLayout.LayoutParams(u.dp(42), u.dp(42)).apply { topMargin = u.dp(4) })
            addView(roundBtn("zoom_in", "res_zoom_all") { tree.fitAll() }, LinearLayout.LayoutParams(u.dp(42), u.dp(42)).apply { topMargin = u.dp(4) })
        }
        area.addView(zoom, FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM or Gravity.END).apply { setMargins(0, 0, u.dp(12), u.dp(12)) })
        // the card of the picked technology, over a dimmed tree
        resSel?.let { (si, ti0) ->
            if (si >= subs.length()) return@let
            val ti = if (ti0 < 0) subs.getJSONObject(si).optInt("lvl") else ti0
            val info = try { JSONObject(Native.cmd("rinfo", k.toLong(), (si * 1000 + ti).toLong(), "")) } catch (_: Throwable) { return@let }
            if (!info.has("name")) return@let
            val dim = FrameLayout(this).apply {
                setBackgroundColor(Color.argb(140, 0, 0, 0))
                isClickable = true
                setOnClickListener { resSel = null; fillState() }
            }
            area.addView(dim, FrameLayout.LayoutParams(-1, -1))
            val card = u.col().apply {
                background = GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, intArrayOf(Color.rgb(28, 38, 66), Color.rgb(16, 22, 40))).apply {
                    cornerRadius = u.dp(18).toFloat(); setStroke(u.dp(1), if (info.optBoolean("active")) C.GOLD else Color.argb(120, 140, 170, 220))
                }
                setPadding(u.dp(20), u.dp(16), u.dp(20), u.dp(16))
                elevation = u.dp(12).toFloat()
                isClickable = true
            }
            // heading: the branch icon, the direction, the name
            card.addView(LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
                addView(FrameLayout(this@MainActivity).apply {
                    background = u.bg(Color.argb(50, 242, 193, 78), 12f, Color.TRANSPARENT)
                    addView(u.icon(info.optString("icon"), C.GOLD, 22), FrameLayout.LayoutParams(u.dp(22), u.dp(22), Gravity.CENTER))
                }, LinearLayout.LayoutParams(u.dp(44), u.dp(44)))
                addView(u.col().apply {
                    setPadding(u.dp(12), 0, 0, 0)
                    addView(u.text("${info.optString("branch")} · ${info.optString("sub")}" + if (info.optBoolean("future")) " · ★ перспектива" else "", 11.5f, C.MUT))
                    addView(u.text(info.optString("name"), 17f, C.TXT, true))
                }, LinearLayout.LayoutParams(0, -2, 1f))
                addView(roundBtn("x", "res_card_close") { resSel = null; fillState() }, LinearLayout.LayoutParams(u.dp(38), u.dp(38)))
            })
            card.addView(u.text(info.optString("about"), 13.5f, C.TXT).apply { setPadding(0, u.dp(12), 0, u.dp(4)); setLineSpacing(u.dp(2).toFloat(), 1f) })
            // what it gives
            val gv = info.optJSONArray("gives") ?: JSONArray()
            if (gv.length() > 0) {
                card.addView(u.text("Что даёт", 12f, C.GOLD, true).apply { setPadding(0, u.dp(10), 0, u.dp(4)) })
                for (j in 0 until gv.length()) card.addView(u.text("▸ " + gv.optString(j), 12.5f, C.GOOD))
            }
            // what it needs
            val nd = info.optJSONArray("need") ?: JSONArray()
            if (nd.length() > 0) {
                card.addView(u.text("Нужно", 12f, C.GOLD, true).apply { setPadding(0, u.dp(10), 0, u.dp(4)) })
                for (j in 0 until nd.length()) {
                    val x = nd.getJSONArray(j); val ok = x.optBoolean(1)
                    card.addView(u.text((if (ok) "✓ " else "🔒 ") + x.optString(0), 12.5f, if (ok) C.GOOD else Color.rgb(255, 160, 110)))
                }
            }
            card.addView(u.text(info.optString("state"), 13f, if (info.optBoolean("done")) C.GOOD else C.GOLD, true).apply { setPadding(0, u.dp(12), 0, 0) })
            val why = info.optString("why")
            if (why.isNotEmpty()) card.addView(u.text(why, 12f, Color.rgb(255, 140, 120)).apply { setPadding(0, u.dp(4), 0, 0) })
            // research it or not
            val btns = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.END; setPadding(0, u.dp(14), 0, 0) }
            if (info.optBoolean("next") && !info.optBoolean("done")) {
                if (info.optBoolean("active")) btns.addView(u.button("Не изучать", "x", null, "r", true) { resSel = null; stateCmd("rstop", k.toLong(), si.toLong()) }, LinearLayout.LayoutParams(0, u.dp(46), 1f))
                else btns.addView(u.button("Изучить", "flask_conical", null, if (info.optBoolean("can")) "p" else "", info.optBoolean("can")) { resSel = null; stateCmd("rstart", k.toLong(), si.toLong()) }, LinearLayout.LayoutParams(0, u.dp(46), 1f))
                btns.addView(u.space(10, 1))
            }
            btns.addView(u.button("Закрыть", null, null, "", true) { resSel = null; fillState() }, LinearLayout.LayoutParams(0, u.dp(46), 1f))
            card.addView(btns)
            area.addView(ScrollView(this).apply { isVerticalScrollBarEnabled = false; isFillViewport = false; addView(card) },
                FrameLayout.LayoutParams(minOf(u.dp(560), root.width - u.dp(32)), -2, Gravity.CENTER).apply { setMargins(0, u.dp(12), 0, u.dp(12)) })
        }
    }

    private fun economyTab(c: LinearLayout, body: JSONObject) {
        val bud = body.optJSONObject("budget") ?: JSONObject()
        chipBar(c, listOf("Обзор", "Налоги", "Расходы", "Соцполитика", "Бюджет и долг", "Прогноз роста"), econSub, "econsub") { econSub = it; stateScroll = 0; fillState() }
        when (econSub) {
            0 -> {
                body.optJSONArray("kpi")?.let { tiles(c, it) }
                econEvents(c, body.optJSONArray("events") ?: JSONArray())
                econGroups(c, body.optJSONArray("groups") ?: JSONArray(), body.optDouble("shadow"))
                val h = body.optJSONObject("hist")
                chartsCard(c, "Динамика экономики", listOf(
                    Triple("ВВП", series(h, "gdp"), Pair(Color.rgb(63, 208, 122), { v: Double -> money(v) })),
                    Triple("Инфляция", series(h, "infl"), Pair(Color.rgb(242, 193, 78), { v: Double -> pctf(v) })),
                    Triple("Безработица", series(h, "unemp"), Pair(Color.rgb(176, 104, 206), { v: Double -> pctf(v) })),
                    Triple("Госдолг, % ВВП", series(h, "debt"), Pair(Color.rgb(255, 120, 100), { v: Double -> String.format(java.util.Locale.US, "%.0f%%", v) })),
                ))
                lines(card(c, "Показатели"), body.optJSONArray("rows") ?: JSONArray())
                val k = card(c, "Мировые цены на сырьё", "к началу игры: война и оккупация в регионах добычи поднимают цены для всех")
                val m = body.optJSONArray("market") ?: JSONArray()
                tileGrid(k, (0 until m.length()).map { i ->
                    val e = m.getJSONArray(i)
                    val p = e.optDouble(3, 1.0)
                    val col = if (p > 1.02) Color.rgb(255, 150, 120) else if (p < 0.98) C.GOOD else C.MUT
                    u.col().apply {
                        background = u.bg(SCARD2, 12f, Color.TRANSPARENT); setPadding(u.dp(11), u.dp(8), u.dp(10), u.dp(9))
                        addView(u.text(e.optString(1), 11.5f, C.MUT))
                        addView(u.text(e.optString(2), 15f, col, true).apply { setPadding(0, u.dp(2), 0, u.dp(6)) })
                        addView(BarView(this@MainActivity, (p - 1.0).coerceIn(-1.0, 1.0), if (p >= 1.0) Color.rgb(255, 150, 120) else C.GOOD, true), LinearLayout.LayoutParams(-1, u.dp(5)))
                    }
                }, if (gridCols() >= 4) 4 else 2)
            }
            1 -> {
                val taxes = bud.optJSONArray("taxes") ?: JSONArray()
                val ring = JSONArray()
                for (i in 0 until taxes.length()) { val t = taxes.getJSONObject(i); ring.put(JSONArray().put(t.optString("name")).put(t.optDouble("val"))) }
                val k0 = card(c, "Откуда налоги", "налоговая нагрузка " + pctf(bud.optDouble("burden")) + " ВВП")
                ringCard(k0, ring, money(bud.optDouble("revv")), "доходы ", amounts = true)
                note(c, "Нажмите на налог, чтобы изменить ставку. Цвет: зелёный — мягко, красный — душит экономику и злит людей")
                for ((grp, items) in grouped(taxes)) {
                    val k = card(c, grp)
                    tileGrid(k, items.map { t -> budgetTile(t, true) })
                }
            }
            2 -> {
                val k0 = card(c, "Готовые бюджеты", "расходы по целям, налоги подстраиваются под допустимый дефицит")
                val pr = bud.optJSONArray("presets") ?: JSONArray()
                val bar = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
                for (i in 0 until pr.length()) bar.addView(chip(pr.optString(i), false, "bpreset_$i") { stateCmd("bpreset", i.toLong(), 0) }, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = u.dp(6) })
                k0.addView(HorizontalScrollView(this).apply { isHorizontalScrollBarEnabled = false; addView(bar) })
                val sp = bud.optJSONArray("spend") ?: JSONArray()
                val ring = JSONArray()
                for (i in 0 until sp.length()) { val t = sp.getJSONObject(i); ring.put(JSONArray().put(t.optString("name")).put(t.optDouble("val"))) }
                ringCard(card(c, "Куда уходят деньги"), ring, money(bud.optDouble("expv")), "расходы ", amounts = true)
                note(c, "Нажмите на статью, чтобы изменить её долю в ВВП. Полоска — уровень против обычного для страны вашего богатства: красная — недофинансировано. Пенсии, пособия, школы и медицину удобнее задавать на человека во вкладке «Соцполитика»")
                val order = listOf("Безопасность и управление", "Образование и наука", "Здоровье и соцзащита", "Инфраструктура", "Экономика и прочее")
                for ((grp, items) in grouped(sp).sortedBy { order.indexOf(it.first) }) {
                    val k = card(c, grp)
                    tileGrid(k, items.map { t -> budgetTile(t, false) })
                }
            }
            3 -> {
                socialTab(c, body)
            }
            4 -> {
                val bal = bud.optDouble("balv"); val neg = bal < 0
                val k = card(c)
                k.addView(u.text(if (neg) "Дефицит бюджета" else "Профицит бюджета", 13f, C.MUT))
                k.addView(u.text(bud.optString("bal") + " в год", 26f, if (neg) Color.rgb(255, 110, 100) else C.GOOD, true).apply { setPadding(0, u.dp(4), 0, u.dp(10)) })
                val rv = bud.optDouble("revv"); val ex = bud.optDouble("expv") + bud.optDouble("intv"); val mx = maxOf(rv, ex, 1.0)
                for ((name, v, col) in listOf(Triple("Доходы", rv, C.GOOD), Triple("Расходы и проценты", ex, Color.rgb(255, 120, 100)))) {
                    k.addView(LinearLayout(this).apply {
                        orientation = LinearLayout.HORIZONTAL; setPadding(0, u.dp(6), 0, u.dp(4))
                        addView(u.text(name, 13f, C.TXT), LinearLayout.LayoutParams(0, -2, 1f))
                        addView(u.text(money(v), 13f, C.TXT, true))
                    })
                    k.addView(BarView(this, v / mx, col), LinearLayout.LayoutParams(-1, u.dp(10)))
                }
                k.addView(u.text("Дефицит покрывается займами: госдолг растёт, а с ним ставка и проценты", 11.5f, C.MUT).apply { setPadding(0, u.dp(10), 0, 0) })
                val dk = card(c, "Госдолг", "до 60% ВВП — спокойно, выше 100% — рынок требует всё больше за риск")
                val dg = bud.optDouble("debtpct")
                dk.addView(LinearLayout(this).apply {
                    orientation = LinearLayout.HORIZONTAL; gravity = Gravity.BOTTOM
                    addView(u.text(String.format(java.util.Locale.US, "%.0f%%", dg), 26f, if (dg > 100) Color.rgb(255, 110, 100) else if (dg < 60) C.GOOD else C.GOLD, true))
                    addView(u.text("  ВВП", 13f, C.MUT))
                })
                dk.addView(BarView(this, dg / 150.0, if (dg > 100) Color.rgb(255, 110, 100) else if (dg < 60) C.GOOD else C.GOLD), LinearLayout.LayoutParams(-1, u.dp(10)).apply { setMargins(0, u.dp(8), 0, u.dp(4)) })
                dk.addView(FrameLayout(this).apply {
                    addView(u.text("0", 10.5f, C.MUT), FrameLayout.LayoutParams(-2, -2, Gravity.START))
                    addView(u.text("60%", 10.5f, C.MUT), FrameLayout.LayoutParams(-2, -2, Gravity.START).apply { leftMargin = 0 })
                    addView(u.text("150%", 10.5f, C.MUT), FrameLayout.LayoutParams(-2, -2, Gravity.END))
                }.also { fl -> fl.post { (fl.getChildAt(1).layoutParams as FrameLayout.LayoutParams).leftMargin = (fl.width * 0.4f).toInt(); fl.getChildAt(1).requestLayout() } })
                dk.addView(u.space(1, 8))
                lines(dk, bud.optJSONArray("debt") ?: JSONArray())
                debtCards(c, body.optJSONObject("debtinfo") ?: JSONObject())
            }
            else -> {
                val f = bud.optJSONArray("factors") ?: JSONArray()
                var sum = 0.0; var mx = 0.5
                for (i in 0 until f.length()) { val v = f.getJSONArray(i).optDouble(2); sum += v; mx = maxOf(mx, Math.abs(v)) }
                val k0 = card(c)
                k0.addView(u.text("Прогноз роста ВВП на год", 13f, C.MUT))
                k0.addView(u.text(String.format(java.util.Locale.US, "%s%.1f%%", if (sum >= 0) "+" else "−", Math.abs(sum)).replace('.', ','), 28f, if (sum >= 0) C.GOOD else Color.rgb(255, 110, 100), true))
                k0.addView(u.text("сумма факторов ниже: вправо — ускоряет рост, влево — тормозит", 11.5f, C.MUT))
                // the biggest movers first
                val idx = (0 until f.length()).sortedByDescending { Math.abs(f.getJSONArray(it).optDouble(2)) }
                val k = card(c, "Из чего складывается", "процентные пункты роста за год")
                tileGrid(k, idx.map { i ->
                    val r = f.getJSONArray(i); val v = r.optDouble(2)
                    val col = if (v >= 0.005) C.GOOD else if (v <= -0.005) Color.rgb(255, 110, 100) else C.MUT
                    u.col().apply {
                        background = u.bg(SCARD2, 12f, Color.TRANSPARENT); setPadding(u.dp(11), u.dp(8), u.dp(10), u.dp(9))
                        addView(u.text(r.optString(0), 11.5f, C.MUT).apply { maxLines = 2 })
                        addView(u.text(r.optString(1), 16f, col, true).apply { setPadding(0, u.dp(2), 0, u.dp(6)) })
                        addView(BarView(this@MainActivity, v / mx, col, true), LinearLayout.LayoutParams(-1, u.dp(5)))
                    }
                })
            }
        }
    }

    // events waiting for a decision: what happened, two answers with what each does, days left
    private fun econEvents(c: LinearLayout, evs: JSONArray) {
        if (evs.length() == 0) return
        val k = card(c, "Требуют решения", "не решите за отведённые дни — будет принят второй вариант")
        for (i in 0 until evs.length()) {
            val e = evs.getJSONObject(i)
            k.addView(u.col().apply {
                background = u.bg(Color.argb(36, 242, 193, 78), 12f, Color.argb(110, 242, 193, 78))
                setPadding(u.dp(12), u.dp(10), u.dp(12), u.dp(12))
                addView(LinearLayout(this@MainActivity).apply {
                    orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
                    addView(u.icon("siren", C.GOLD, 18)); addView(u.space(8, 1))
                    addView(u.text(e.optString("title"), 15f, C.TXT, true), LinearLayout.LayoutParams(0, -2, 1f))
                    addView(u.text("${e.optInt("days")} дн.", 12f, C.GOLD, true))
                })
                addView(u.text(e.optString("text"), 12.5f, C.TXT).apply { setPadding(0, u.dp(6), 0, u.dp(10)) })
                val idx = e.optInt("i").toLong()
                addView(LinearLayout(this@MainActivity).apply {
                    orientation = LinearLayout.HORIZONTAL
                    for ((n, pair) in listOf(Pair(e.optString("a1"), e.optString("e1")), Pair(e.optString("a2"), e.optString("e2"))).withIndex()) {
                        addView(u.col().apply {
                            background = u.bg(if (n == 0) C.ACC else SCARD2, 10f, if (n == 0) Color.TRANSPARENT else SLINE)
                            setPadding(u.dp(10), u.dp(8), u.dp(10), u.dp(9))
                            contentDescription = "evans_${idx}_$n"
                            addView(u.text(pair.first, 13f, Color.WHITE, true))
                            addView(u.text(pair.second, 11f, if (n == 0) Color.argb(220, 255, 255, 255) else C.MUT).apply { maxLines = 3 })
                            setOnClickListener { stateCmd("evans", idx, n.toLong()) }
                        }, LinearLayout.LayoutParams(0, -1, 1f).apply { setMargins(if (n == 0) 0 else u.dp(4), 0, if (n == 0) u.dp(4) else 0, 0) })
                    }
                })
            }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(8) })
        }
    }
    // the interest groups: satisfaction with its bar, where it heads, what angers them, what they do when angry;
    // the shadow economy under them
    private fun econGroups(c: LinearLayout, gs: JSONArray, shadow: Double) {
        if (gs.length() == 0) return
        val k = card(c, "Группы влияния", "каждое решение кого-то радует и кого-то злит; недовольные действуют")
        tileGrid(k, (0 until gs.length()).map { i ->
            val g = gs.getJSONObject(i)
            val sat = g.optDouble("sat"); val tgt = g.optDouble("target"); val angry = g.optBoolean("angry")
            val col = goodColor((sat - 20.0) / 60.0)
            u.col().apply {
                background = u.bg(SCARD2, 12f, if (angry) Color.argb(140, 255, 110, 100) else Color.TRANSPARENT)
                setPadding(u.dp(11), u.dp(9), u.dp(10), u.dp(10))
                addView(LinearLayout(this@MainActivity).apply {
                    orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
                    addView(u.text(g.optString("name"), 12.5f, C.TXT, true), LinearLayout.LayoutParams(0, -2, 1f))
                    val arrow = if (tgt > sat + 2) "↑" else if (tgt < sat - 2) "↓" else ""
                    addView(u.text(String.format(java.util.Locale.US, "%.0f%s", sat, arrow), 17f, col, true))
                })
                addView(BarView(this@MainActivity, sat / 100.0, col), LinearLayout.LayoutParams(-1, u.dp(5)).apply { setMargins(0, u.dp(5), 0, u.dp(5)) })
                val why = g.optJSONArray("why") ?: JSONArray()
                val good = g.optJSONArray("good") ?: JSONArray()
                if (why.length() > 0) addView(u.text("злит: " + (0 until why.length()).joinToString(", ") { why.optString(it) }, 10.5f, Color.rgb(255, 140, 125)).apply { maxLines = 2 })
                if (good.length() > 0) addView(u.text("радует: " + good.optString(0), 10.5f, C.GOOD).apply { maxLines = 1 })
                addView(u.text(if (angry) "сейчас " + g.optString("deed") else "ниже ${g.optInt("limit")} — " + g.optString("deed"), 10.5f, if (angry) Color.rgb(255, 120, 100) else C.MUT).apply { maxLines = 2; setPadding(0, u.dp(3), 0, 0) })
            }
        }, if (gridCols() >= 3) 3 else 2)
        k.addView(LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL; setPadding(0, u.dp(4), 0, u.dp(2))
            addView(u.text("Теневая экономика", 12.5f, C.MUT), LinearLayout.LayoutParams(0, -2, 1f))
            addView(u.text(String.format(java.util.Locale.US, "%.1f%% налоговой базы", shadow).replace('.', ','), 12.5f, if (shadow > 8) Color.rgb(255, 120, 100) else C.TXT, true))
        })
        k.addView(BarView(this, shadow / 35.0, if (shadow > 8) Color.rgb(255, 110, 100) else C.GOLD), LinearLayout.LayoutParams(-1, u.dp(5)))
        k.addView(u.text("Растёт за год-два, если налоги выше привычных и бизнес недоволен: высокие ставки сначала дают деньги, потом всё меньше", 10.5f, C.MUT).apply { setPadding(0, u.dp(3), 0, 0) })
    }
    private fun populationTab(c: LinearLayout, body: JSONObject) {
        body.optJSONArray("kpi")?.let { tiles(c, it) }
        body.optJSONArray("ages")?.let { a ->
            val k = card(c, "Возрастная структура")
            val vals = listOf(a.optDouble(0), a.optDouble(1), a.optDouble(2))
            val cols = intArrayOf(Color.rgb(63, 208, 122), Color.rgb(76, 141, 255), Color.rgb(242, 193, 78))
            k.addView(StackBar(this, vals, cols), LinearLayout.LayoutParams(-1, u.dp(18)))
            val leg = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; setPadding(0, u.dp(10), 0, 0) }
            for ((i, n) in listOf("Дети 0–14", "Трудоспособные 15–64", "Пожилые 65+").withIndex()) {
                leg.addView(LinearLayout(this).apply {
                    orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
                    addView(View(this@MainActivity).apply { background = u.bg(cols[i], 3f, Color.TRANSPARENT) }, LinearLayout.LayoutParams(u.dp(10), u.dp(10)))
                    addView(u.text("  $n " + String.format(java.util.Locale.US, "%.0f%%", vals[i] * 100), 12f, C.TXT))
                }, LinearLayout.LayoutParams(0, -2, 1f))
            }
            k.addView(leg)
        }
        body.optJSONArray("social")?.let { s ->
            val need = s.optDouble(0); val has = s.optDouble(1); val mx = maxOf(need, has, 1.0)
            val k = card(c, "Пенсии и пособия, % ВВП", if (has < need) "денег на соцзащиту меньше, чем нужно стареющему населению: стабильность падает" else "соцзащиты хватает")
            for ((n, v, col) in listOf(Triple("Нужно", need, C.GOLD), Triple("Тратится", has, if (has >= need) C.GOOD else Color.rgb(255, 110, 100)))) {
                k.addView(LinearLayout(this).apply {
                    orientation = LinearLayout.HORIZONTAL; setPadding(0, u.dp(6), 0, u.dp(4))
                    addView(u.text(n, 13f, C.TXT), LinearLayout.LayoutParams(0, -2, 1f))
                    addView(u.text(pctf(v), 13f, C.TXT, true))
                })
                k.addView(BarView(this, v / mx, col), LinearLayout.LayoutParams(-1, u.dp(10)))
            }
        }
        chartsCard(c, "Динамика", listOf(
            Triple("Население", series(body.optJSONObject("hist"), "pop"), Pair(Color.rgb(76, 141, 255), { v: Double -> String.format(java.util.Locale.US, "%.1f млн", v / 1e6) })),
        ))
        lines(card(c, "Подробно"), body.optJSONArray("rows") ?: JSONArray())
        val lists = body.optJSONArray("lists") ?: JSONArray()
        for (i in 0 until lists.length()) { val l = lists.getJSONObject(i); listCard(c, l.optString("title"), l.optJSONArray("items") ?: JSONArray()) }
        note(c, body.optString("note"))
    }

    // research, internal politics, diplomacy, war: figures as tiles, lists as cards
    // unions: economic or military (chips), the player's own first; each card: what the union is, its weight,
    // what it gives the player, the conditions to join, members' flags and the join / leave button
    private var unionKind = 0
    // unions opened to their details (by index)
    private val unionOpen = HashSet<Int>()
    private fun unionsTab(c: LinearLayout, body: JSONObject) {
        tiles(c, body.optJSONArray("kpi") ?: JSONArray())
        chipBar(c, listOf("Экономические союзы", "Военные союзы"), unionKind, "unionkind") { unionKind = it; stateScroll = 0; fillState() }
        val arr = body.optJSONArray(if (unionKind == 0) "econ" else "mil") ?: JSONArray()
        for (i in 0 until arr.length()) unionCard(c, arr.getJSONObject(i))
        note(c, body.optString("note"))
    }
    // a union: a colour stripe, the name, status and weight, the members' flags; a tap opens what it gives,
    // the conditions and the button
    private fun unionCard(c: LinearLayout, un: JSONObject) {
        val idx = un.optInt("i")
        val col = try { Color.parseColor(un.optString("col")) } catch (_: Throwable) { C.ACC }
        val member = un.optBoolean("member"); val can = un.optBoolean("can")
        val open = idx in unionOpen
        val outer = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            background = u.bg(SCARD, 16f, if (member) Color.argb(120, 63, 208, 122) else SLINE)
        }
        outer.addView(View(this).apply { background = u.bg(col, 3f, Color.TRANSPARENT) }, LinearLayout.LayoutParams(u.dp(5), -1).apply { setMargins(u.dp(6), u.dp(10), 0, u.dp(10)) })
        val k = u.col().apply { setPadding(u.dp(12), u.dp(12), u.dp(14), u.dp(12)) }
        outer.addView(k, LinearLayout.LayoutParams(0, -2, 1f))
        c.addView(outer, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(10) })
        // header
        val (pill, pillCol) = when { member -> Pair("Вы член", C.GOOD); can -> Pair("Можно вступить", C.ACC); else -> Pair("Нет условий", C.MUT) }
        k.addView(LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
            contentDescription = "union_${idx}_open"
            addView(u.col().apply {
                addView(u.text(un.optString("short"), 17f, C.TXT, true))
                addView(u.text(un.optString("name"), 11.5f, C.MUT).apply { maxLines = 1; ellipsize = android.text.TextUtils.TruncateAt.END })
            }, LinearLayout.LayoutParams(0, -2, 1f))
            addView(u.text(pill, 11.5f, pillCol, true).apply {
                setPadding(u.dp(10), u.dp(4), u.dp(10), u.dp(4))
                background = u.bg(Color.argb(36, Color.red(pillCol), Color.green(pillCol), Color.blue(pillCol)), 12f, Color.TRANSPARENT)
            })
            addView(u.space(8, 1))
            addView(u.icon("chevrons_right", C.MUT, 16).apply { rotation = if (open) -90f else 90f })
            setOnClickListener { if (open) unionOpen.remove(idx) else unionOpen.add(idx); stateScroll = stateSv?.scrollY ?: 0; fillState() }
        })
        // weight in three small facts
        val facts = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; setPadding(0, u.dp(10), 0, u.dp(8)) }
        for ((i, f) in listOf(Pair("${un.optInt("members")}", "членов"), Pair(un.optString("gdp"), "ВВП"), Pair(un.optString("share").substringBefore(" "), "мировой экономики")).withIndex()) {
            facts.addView(u.col().apply {
                background = u.bg(SCARD2, 10f, Color.TRANSPARENT); setPadding(u.dp(10), u.dp(6), u.dp(10), u.dp(6))
                addView(u.text(f.first, 14f, C.TXT, true).apply { maxLines = 1 })
                addView(u.text(f.second, 10.5f, C.MUT))
            }, LinearLayout.LayoutParams(0, -2, 1f).apply { setMargins(if (i == 0) 0 else u.dp(3), 0, if (i == 2) 0 else u.dp(3), 0) })
        }
        k.addView(facts)
        val fl = un.optJSONArray("flags") ?: JSONArray()
        val fr = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        for (j in 0 until fl.length()) {
            val f = fl.getJSONArray(j)
            fr.addView(u.flag(f.optString(0), 24, 16).apply { contentDescription = f.optString(1) }, LinearLayout.LayoutParams(u.dp(24), u.dp(16)).apply { rightMargin = u.dp(4) })
        }
        k.addView(HorizontalScrollView(this).apply { isHorizontalScrollBarEnabled = false; addView(fr) })
        if (!open) return
        // details
        k.addView(u.text(un.optString("about"), 12.5f, C.TXT).apply { setPadding(0, u.dp(12), 0, u.dp(8)) })
        k.addView(u.text(if (member) "Что даёт вам" else "Что даст вступление", 13f, C.GOLD, true).apply { setPadding(0, u.dp(2), 0, u.dp(6)) })
        val ef = un.optJSONArray("effects") ?: JSONArray()
        tileGrid(k, (0 until ef.length()).map { j ->
            val e = ef.getJSONArray(j)
            u.col().apply {
                background = u.bg(SCARD2, 12f, Color.TRANSPARENT); setPadding(u.dp(10), u.dp(8), u.dp(10), u.dp(8))
                addView(u.text(e.optString(0), 11.5f, C.MUT))
                addView(u.text(e.optString(1), 13.5f, toneColor(e.optInt(3)), true).apply { setPadding(0, u.dp(2), 0, u.dp(2)) })
                addView(u.text(e.optString(2), 10.5f, C.MUT).apply { maxLines = 3 })
            }
        }, if (gridCols() >= 3) 3 else 2)
        val cond = un.optJSONArray("cond") ?: JSONArray()
        if (cond.length() > 0) {
            k.addView(u.text("Условия вступления", 13f, C.GOLD, true).apply { setPadding(0, u.dp(6), 0, u.dp(4)) })
            for (j in 0 until cond.length()) {
                val q = cond.getJSONArray(j)
                val ok = q.optBoolean(1)
                k.addView(u.row(u.text(if (ok) "✓" else "✗", 13f, if (ok) C.GOOD else Color.rgb(255, 110, 100), true), u.text(q.optString(0), 12.5f, if (ok) C.TXT else C.MUT), gap = 8).apply { setPadding(0, u.dp(3), 0, u.dp(3)) })
            }
        }
        k.addView(u.text(if (member) "Выйти из союза" else "Вступить", 14f, if (member || can) Color.WHITE else C.MUT, true).apply {
            gravity = Gravity.CENTER
            setPadding(u.dp(16), u.dp(10), u.dp(16), u.dp(10))
            background = when { member -> u.bg(Color.rgb(170, 60, 60), 12f, Color.TRANSPARENT); can -> u.bg(C.ACC, 12f, Color.TRANSPARENT); else -> u.bg(SCARD2, 12f, SLINE) }
            contentDescription = "union_${idx}_${if (member) "leave" else "join"}"
            setOnClickListener { stateCmd("union", idx.toLong(), if (member) 0 else 1) }
        }, LinearLayout.LayoutParams(-1, -2).apply { topMargin = u.dp(10) })
    }
    private fun plainTab(c: LinearLayout, body: JSONObject) {
        val rows = body.optJSONArray("rows") ?: JSONArray()
        val t = JSONArray()
        for (i in 0 until rows.length()) { val r = rows.getJSONArray(i); t.put(JSONArray().put(r.optString(0)).put(r.optString(1)).put("").put(0)) }
        tiles(c, t, if (gridCols() >= 3) 3 else 2)
        // allies under attack ask for help (military unions)
        body.optJSONArray("calls")?.takeIf { it.length() > 0 }?.let { calls ->
            val k = card(c, "Союзники просят помощи", "по договору о военном союзе: вступите в войну или останьтесь в стороне")
            tileGrid(k, (0 until calls.length()).map { i ->
                val cl = calls.getJSONObject(i)
                u.col().apply {
                    background = u.bg(Color.argb(40, 226, 72, 64), 12f, Color.argb(90, 226, 72, 64)); setPadding(u.dp(11), u.dp(9), u.dp(10), u.dp(10))
                    addView(u.row(u.flag(cl.optString("allyFlag"), 27, 18), u.icon("swords", C.MUT, 14), u.flag(cl.optString("aggrFlag"), 27, 18), gap = 6))
                    addView(u.text(cl.optString("text"), 13f, C.TXT, true).apply { setPadding(0, u.dp(6), 0, 0); maxLines = 2 })
                    addView(u.text("с " + cl.optString("since"), 11f, C.MUT).apply { setPadding(0, 0, 0, u.dp(8)) })
                    addView(u.text("Вступить в войну", 12.5f, Color.WHITE, true).apply {
                        gravity = Gravity.CENTER; setPadding(u.dp(10), u.dp(7), u.dp(10), u.dp(7))
                        background = u.bg(Color.rgb(190, 60, 55), 10f, Color.TRANSPARENT); contentDescription = "joinwar_$i"
                        setOnClickListener { stateCmd("joinwar", cl.optLong("aggr"), cl.optLong("ally")) }
                    })
                }
            })
        }
        note(c, body.optString("note"))
        val lists = body.optJSONArray("lists") ?: JSONArray()
        for (i in 0 until lists.length()) { val l = lists.getJSONObject(i); listCard(c, l.optString("title"), l.optJSONArray("items") ?: JSONArray(), l.optBoolean("div")) }
    }

    // ---------------- minimap ----------------
    // bottom right: the world in miniature with a frame around what is on screen (a tap or drag moves the camera
    // there), the map modes under it: three main ones and "•••", which opens a second row with the rest.
    // Mode ids are the core's (mapmode.rs): 0 political, 1 terrain, 2 GDP, 3 population density, 4 UN,
    // 5 disputed land, 6 natural resources (a tap on a region lists its proven reserves), 7 economic unions,
    // 8 military unions. Above the minimap: what the colours of the current mode mean
    private lateinit var mmBox: LinearLayout
    private lateinit var mm: MiniMap
    private lateinit var mmMore: LinearLayout
    private lateinit var mmMoreBtn: FrameLayout
    private var mmMode = 0
    private var mmT = 0L
    private class MapMode(val id: Int, val icon: String, val name: String)
    private lateinit var mmLegend: LinearLayout
    private val mmMain = listOf(MapMode(0, "crown", "Политическая"), MapMode(1, "map", "Местность"), MapMode(2, "coins", "Экономика (ВВП региона)"))
    private val mmExtra = listOf(MapMode(3, "users", "Плотность населения"), MapMode(4, "un", "ООН"), MapMode(5, "rifle_hand", "Спорные территории"), MapMode(6, "droplet", "Ресурсы (изведанные запасы)"),
        MapMode(7, "link", "Экономические союзы"), MapMode(8, "shield", "Военные союзы"))
    private val mmBtns = HashMap<Int, View>()

    private fun buildMiniMap() {
        mm = MiniMap(this) { fx, fy -> Native.cmd("mmgo", (fx * 10000).toLong(), (fy * 10000).toLong(), "") }
        fun modeBtn(m: MapMode) = FrameLayout(this).apply {
            // the rifle icon keeps its own colours (a dark outline parts the fist from the rifle)
            val ic = if (m.icon == "rifle_hand") ImageView(this@MainActivity).apply { setImageResource(R.drawable.ic_rifle_hand) } else u.icon(m.icon, C.TXT, 18)
            addView(ic, FrameLayout.LayoutParams(u.dp(18), u.dp(18), Gravity.CENTER))
            contentDescription = "mapmode_${m.id}"
            setOnClickListener { setMapMode(m) }
            mmBtns[m.id] = this
        }
        val main = u.row(gap = 4)
        for (m in mmMain) main.addView(modeBtn(m), LinearLayout.LayoutParams(0, u.dp(28), 1f))
        mmMoreBtn = FrameLayout(this).apply {
            addView(u.text("•••", 13f, C.TXT, true).apply { gravity = Gravity.CENTER }, FrameLayout.LayoutParams(-2, -2, Gravity.CENTER))
            contentDescription = "mapmode_more"
            setOnClickListener { mmMore.visibility = if (mmMore.visibility == View.VISIBLE) View.GONE else View.VISIBLE; paintMmModes() }
        }
        main.addView(mmMoreBtn, LinearLayout.LayoutParams(0, u.dp(28), 1f))
        mmMore = u.row(gap = 4).apply { visibility = View.GONE }
        for (m in mmExtra) mmMore.addView(modeBtn(m), LinearLayout.LayoutParams(0, u.dp(28), 1f))
        // keeps the extra buttons as wide as the main ones (4 slots)
        repeat(mmMain.size + 1 - mmExtra.size) { mmMore.addView(View(this), LinearLayout.LayoutParams(0, u.dp(28), 1f)) }
        paintMmModes()
        mmLegend = u.col().apply { visibility = View.GONE; setPadding(u.dp(3), u.dp(1), u.dp(3), u.dp(6)) }
        mmBox = u.col().apply {
            visibility = View.GONE
            background = u.bg(C.PANEL, 12f)
            setPadding(u.dp(5), u.dp(5), u.dp(5), u.dp(5))
            addView(mmLegend, LinearLayout.LayoutParams(u.dp(184), -2))
            addView(mm, LinearLayout.LayoutParams(u.dp(184), u.dp(92)))
            addView(main, LinearLayout.LayoutParams(-1, -2).apply { topMargin = u.dp(5) })
            addView(mmMore, LinearLayout.LayoutParams(-1, -2).apply { topMargin = u.dp(4) })
        }
        root.addView(mmBox, u.lp(-2, -2, Gravity.END or Gravity.BOTTOM, 0, 0, 8, 8))
    }
    private fun setMapMode(m: MapMode) {
        mmMode = m.id
        Native.cmd("mapmode", m.id.toLong(), 0, "")
        paintMmModes()
        mmT = 0L // the minimap is redrawn in the new mode right away
        showMmLegend(m)
        refreshUi() // an open region panel gains or loses its reserves list
    }
    // what the colours mean (same colours as mapmode.rs); nothing for the political and terrain maps
    private fun showMmLegend(m: MapMode) {
        mmLegend.removeAllViews()
        fun swatch(c: Int, label: String) = u.row(View(this).apply { background = u.bg(c, 3f, Color.TRANSPARENT) }, u.text(label, 11.5f, C.TXT), gap = 6).apply {
            (getChildAt(0).layoutParams as LinearLayout.LayoutParams).apply { width = u.dp(14); height = u.dp(10) }
            setPadding(0, u.dp(2), 0, u.dp(2))
        }
        fun ramp(lo: Int, mid: Int, hi: Int, a: String, b: String) = u.col().apply {
            addView(View(this@MainActivity).apply {
                background = GradientDrawable(GradientDrawable.Orientation.LEFT_RIGHT, intArrayOf(lo, mid, hi)).apply { cornerRadius = u.dp(3).toFloat() }
            }, LinearLayout.LayoutParams(-1, u.dp(10)).apply { topMargin = u.dp(3) })
            addView(FrameLayout(this@MainActivity).apply {
                addView(u.text(a, 10.5f, C.MUT), FrameLayout.LayoutParams(-2, -2, Gravity.START))
                addView(u.text(b, 10.5f, C.MUT), FrameLayout.LayoutParams(-2, -2, Gravity.END))
            }, LinearLayout.LayoutParams(-1, -2).apply { topMargin = u.dp(2) })
        }
        val title = u.text(m.name, 12.5f, C.TXT, true)
        when (m.id) {
            2 -> { mmLegend.addView(title); mmLegend.addView(ramp(Color.rgb(252, 244, 186), Color.rgb(230, 120, 60), Color.rgb(112, 18, 30), "меньше ВВП", "больше ВВП")) }
            3 -> { mmLegend.addView(title); mmLegend.addView(ramp(Color.rgb(222, 244, 206), Color.rgb(104, 186, 100), Color.rgb(10, 72, 34), "редко", "густо")) }
            4 -> { mmLegend.addView(title); mmLegend.addView(swatch(Color.rgb(74, 140, 222), "Член ООН")); mmLegend.addView(swatch(Color.rgb(150, 154, 162), "Не член ООН")) }
            6 -> {
                mmLegend.addView(title)
                mmLegend.addView(ramp(Color.rgb(234, 222, 242), Color.rgb(176, 104, 206), Color.rgb(86, 18, 118), "только стройматериалы", "богаче на км²"))
                mmLegend.addView(u.text("Цвет — ценность запасов на км². Нажмите на регион — список его запасов", 10.5f, C.MUT).apply { setPadding(0, u.dp(2), 0, 0) })
            }
            7, 8 -> {
                mmLegend.addView(title)
                val lg = try { JSONArray(Native.cmd("unionlegend", (m.id - 7).toLong(), 0, "")) } catch (_: Throwable) { JSONArray() }
                // two to a line: up to a dozen unions stay compact above the minimap
                val all = (0 until lg.length()).map { val e = lg.getJSONArray(it); Pair(try { Color.parseColor(e.optString(2)) } catch (_: Throwable) { C.ACC }, e.optString(0)) } +
                    listOf(Pair(Color.rgb(86, 92, 104), "Не входит"))
                for (r in all.chunked(2)) {
                    val line = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
                    for (x in r) line.addView(swatch(x.first, x.second).apply { (getChildAt(2) as TextView).maxLines = 1 }, LinearLayout.LayoutParams(0, -2, 1f))
                    if (r.size == 1) line.addView(View(this), LinearLayout.LayoutParams(0, 1, 1f))
                    mmLegend.addView(line)
                }
                mmLegend.addView(u.text("Вступить или выйти: экран государства → Союзы", 10.5f, C.MUT).apply { setPadding(0, u.dp(2), 0, 0) })
            }
            5 -> {
                mmLegend.addView(title)
                mmLegend.addView(swatch(Color.rgb(226, 64, 52), "Спорные территории (ДНР, ЛНР, Крым, Кашмир…)"))
                mmLegend.addView(swatch(Color.rgb(246, 168, 36), "Группировки и повстанцы"))
                mmLegend.addView(swatch(Color.rgb(92, 98, 110), "Остальные"))
            }
        }
        mmLegend.visibility = if (mmLegend.childCount > 0) View.VISIBLE else View.GONE
    }
    private fun paintMmModes() {
        for ((id, b) in mmBtns) b.background = if (id == mmMode) u.bg(C.ACC, 8f, Color.TRANSPARENT) else u.bg(C.PANEL2, 8f)
        val extraOn = mmExtra.any { it.id == mmMode }
        mmMoreBtn.background = when {
            extraOn -> u.bg(C.ACC, 8f, Color.TRANSPARENT)
            ::mmMore.isInitialized && mmMore.visibility == View.VISIBLE -> u.bg(C.PANEL2, 8f, C.ACC)
            else -> u.bg(C.PANEL2, 8f)
        }
    }
    private fun applyMiniMap(j: JSONObject) {
        val show = pcView == null && panel.visibility != View.VISIBLE && seaCard.visibility != View.VISIBLE
        mmBox.visibility = if (show) View.VISIBLE else View.GONE
        if (!show) return
        j.optJSONArray("vp")?.let { if (it.length() == 4) mm.setView(it.optDouble(0).toFloat(), it.optDouble(1).toFloat(), it.optDouble(2).toFloat(), it.optDouble(3).toFloat()) }
        // the owners change slowly: the picture is redrawn every second and a half
        val now = System.currentTimeMillis()
        if (mm.width > 0 && now - mmT > 1500) {
            mmT = now
            val w = minOf(mm.width, 1024); val hh = minOf(mm.height, 512)
            try { mm.setImage(w, hh, Native.minimap(w, hh)) } catch (_: Throwable) {}
        }
    }

    private fun applyHud(j: JSONObject?) {
        if (j == null) { hud.visibility = View.GONE; tbox.visibility = View.GONE; mmBox.visibility = View.GONE; return }
        hud.visibility = View.VISIBLE; tbox.visibility = View.VISIBLE
        val key = j.optString("flag") + j.optString("name")
        if (meChip.tag != key) {
            meChip.tag = key
            meFlag.removeAllViews()
            meFlag.addView(u.flag(j.optString("flag"), 72, 48).apply { background = u.bg(Color.WHITE, 5f, Color.TRANSPARENT) }, FrameLayout.LayoutParams(-1, -1))
        }
        moneyT.text = j.optString("money"); incT.text = j.optString("inc"); popT.text = j.optString("pop"); armyT.text = j.optString("army")
        val wn = j.optInt("war")
        warBtn.visibility = if (wn > 0 && pcView == null) View.VISIBLE else View.GONE
        warN.text = wn.toString(); warN.visibility = if (wn > 1) View.VISIBLE else View.GONE
        if (moneyChip.width > 0) warBtn.translationX = (u.dp(8) + statsRow.left + moneyChip.left - u.dp(4)).toFloat()
        dateT.text = j.optString("date"); clockT.text = j.optString("clock")
        applyMiniMap(j)
        val sp = j.optInt("speed")
        for ((i, b) in spdBtns.withIndex()) b.background = if (i == minOf(sp, 3)) u.bg(C.ACC, 9f, Color.TRANSPARENT) else null
    }
    private fun refreshHudOnly() {
        if (!loaded) return
        try {
            val j = JSONObject(Native.ui())
            applyHud(j.optJSONObject("hud"))
            handleEvents(j)
        } catch (_: Throwable) {}
    }

    // ---------------- UI refresh ----------------
    // coalesce refresh requests from the GL thread (at most ~6 per second)
    private var refreshPending = false
    private var lastRefresh = 0L
    fun requestRefresh() {
        runOnUiThread {
            if (refreshPending) return@runOnUiThread
            val wait = maxOf(0L, 160L - (System.currentTimeMillis() - lastRefresh))
            refreshPending = true
            h.postDelayed({ refreshPending = false; lastRefresh = System.currentTimeMillis(); refreshUi() }, wait)
        }
    }
    fun refreshUi() {
        if (!loaded || inMenu) return
        val j = try { JSONObject(Native.ui()) } catch (_: Throwable) { return }
        started = j.optBoolean("started")
        applyHud(j.optJSONObject("hud"))
        handleEvents(j)
        val pc = j.optJSONObject("pc")
        if (pc != null) { showPc(pc); return } else if (pcView != null) closePcView()
        val p = j.optJSONObject("panel")
        val ps = p?.toString() ?: ""
        if (ps != lastPanel) { lastPanel = ps; showPanel(p) }
        val f = j.optJSONObject("ftb")
        val fs = f?.toString() ?: ""
        if (fs != lastFtb) { lastFtb = fs; showFtb(f) }
    }
    private fun handleEvents(j: JSONObject) {
        val t = j.optJSONArray("toasts")
        if (t != null && t.length() > 0) toast(t.getString(t.length() - 1))
        if (!j.isNull("over")) gameOver(j.optBoolean("over"))
    }
    private var toastR: Runnable? = null
    fun toast(s: String) {
        toastV.text = s; toastV.visibility = View.VISIBLE
        toastR?.let { h.removeCallbacks(it) }
        toastR = Runnable { toastV.visibility = View.GONE }.also { h.postDelayed(it, 2600) }
    }

    fun onTap(r: String) {
        try {
            val j = JSONObject(r)
            if (j.has("pick")) { confirmPick(j.getInt("pick")); return }
        } catch (_: Throwable) {}
        refreshUi()
    }

    // ---------------- region panel / sea card ----------------
    private fun showPanel(p: JSONObject?) {
        if (p == null) { panel.visibility = View.GONE; seaCard.visibility = View.GONE; return }
        if (p.optString("type") == "sea") {
            panel.visibility = View.GONE
            seaCard.removeAllViews()
            val img = ImageView(this).apply {
                scaleType = ImageView.ScaleType.CENTER_CROP
                try { setImageBitmap(assets.open("sea/${p.optString("img")}.jpg").use { BitmapFactory.decodeStream(it) }) } catch (_: Throwable) {}
                layoutParams = LinearLayout.LayoutParams(u.dp(62), -1)
            }
            seaCard.addView(img)
            val st = u.col().apply {
                addView(u.text(p.optString("title"), 13f, C.TXT, true).apply { maxLines = 1; ellipsize = android.text.TextUtils.TruncateAt.END })
                addView(u.space(1, 3))
                addView(u.text(p.optString("tag"), 10f, C.MUT).apply { background = u.bg(Color.argb(18, 255, 255, 255), 7f, Color.TRANSPARENT); setPadding(u.dp(6), u.dp(1), u.dp(6), u.dp(1)) })
                layoutParams = LinearLayout.LayoutParams(0, -2, 1f)
            }
            seaCard.addView(st)
            seaCard.addView(FrameLayout(this).apply {
                addView(u.icon("x", C.TXT, 14), FrameLayout.LayoutParams(u.dp(14), u.dp(14), Gravity.CENTER))
                setPadding(u.dp(8), u.dp(8), u.dp(8), u.dp(8)); setOnClickListener { Native.cmd("close", 0, 0, ""); refreshUi() }
            })
            seaCard.visibility = View.VISIBLE
            return
        }
        seaCard.visibility = View.GONE
        panelBox.removeAllViews()
        val head = u.row(u.flag(p.optString("flag"), 54, 36), u.col().apply {
            addView(u.text(p.optString("title"), 17f, C.TXT, true))
            addView(u.space(1, 4))
            addView(u.row(u.icon("map-pin", C.MUT, 12), u.text(p.optString("tag"), 11f, C.MUT), gap = 4).apply {
                background = u.bg(Color.argb(18, 255, 255, 255), 7f, Color.TRANSPARENT); setPadding(u.dp(7), u.dp(3), u.dp(7), u.dp(3))
            })
            layoutParams = LinearLayout.LayoutParams(0, -2, 1f)
        }, FrameLayout(this).apply {
            addView(u.icon("x", C.TXT, 18), FrameLayout.LayoutParams(u.dp(18), u.dp(18), Gravity.CENTER))
            setPadding(u.dp(6), u.dp(6), u.dp(6), u.dp(6)); setOnClickListener { Native.cmd("close", 0, 0, ""); refreshUi() }
        }, gap = 10)
        panelBox.addView(head)
        p.optJSONObject("hist")?.let { hi ->
            panelBox.addView(u.space(1, 8))
            panelBox.addView(u.chip(u.flag(hi.optString("flag")), u.text("Исторически:", 13f, C.MUT), u.text(hi.optString("name"), 13f, C.TXT, true)))
        }
        panelBox.addView(u.space(1, 8))
        // resources map mode: the proven reserves of the tapped region first
        p.optJSONArray("res")?.let { res ->
            panelBox.addView(u.row(u.icon("droplet", C.GOLD, 16), u.text("Изведанные запасы · " + p.optString("resreg"), 13.5f, C.TXT, true), gap = 6).apply { setPadding(0, 0, 0, u.dp(4)) })
            if (res.length() == 0) panelBox.addView(u.text("Изведанных запасов нет", 13f, C.MUT).apply { setPadding(0, u.dp(2), 0, u.dp(6)) })
            var building = false
            for (i in 0 until res.length()) {
                val r = res.getJSONArray(i)
                // building materials (third item 1) come last, under their own heading
                if (r.optInt(2) == 1 && !building) {
                    building = true
                    panelBox.addView(u.text("Стройматериалы", 12.5f, C.MUT, true).apply { setPadding(0, u.dp(8), 0, u.dp(3)) })
                }
                panelBox.addView(LinearLayout(this).apply {
                    orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL; setPadding(u.dp(8), u.dp(5), u.dp(8), u.dp(5))
                    if (i % 2 == 0) background = u.bg(Color.argb(18, 255, 255, 255), 6f, Color.TRANSPARENT)
                    addView(u.text(r.getString(0), 13f, C.TXT), LinearLayout.LayoutParams(0, -2, 1f))
                    addView(u.text(r.getString(1), 13f, C.GOLD, true))
                })
            }
            panelBox.addView(u.space(1, 10))
        }
        val rows = p.optJSONArray("rows") ?: JSONArray()
        for (i in 0 until rows.length()) {
            val r = rows.getJSONArray(i)
            val rv = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL; setPadding(0, u.dp(4), 0, u.dp(4))
                gravity = Gravity.CENTER_VERTICAL
                addView(u.text(r.getString(0), 13f, C.MUT).apply { layoutParams = LinearLayout.LayoutParams(0, -2, 1f) })
                addView(u.space(8, 1))
                addView(u.text(r.getString(1), 13f, C.TXT, true).apply { gravity = Gravity.END; maxLines = 2; layoutParams = LinearLayout.LayoutParams(-2, -2).apply { width = -2 }; maxWidth = (sizeW() * 0.58f).toInt() })
            }
            panelBox.addView(rv)
            panelBox.addView(View(this).apply { setBackgroundColor(C.LINE); layoutParams = LinearLayout.LayoutParams(-1, u.dp(1)) })
        }
        val bts = p.optJSONArray("buttons") ?: JSONArray()
        val bl = ArrayList<View>()
        for (i in 0 until bts.length()) {
            val b = bts.getJSONObject(i)
            bl.add(u.button(b.optString("label"), b.optString("icon"), b.optString("sub"), b.optString("cls"), b.optBoolean("en", true)) {
                onPanelCmd(b.optString("cmd"), b.optLong("a"), b.optLong("b"))
            })
        }
        val grid = u.buttonRows(bl)
        panelBox.addView(u.space(1, 8))
        panelBox.addView(grid)
        panel.visibility = View.VISIBLE
    }
    private fun onPanelCmd(c: String, a: Long, b: Long) {
        Native.cmd(c, a, b, "")
        if (c == "peace") lastPc = ""
        refreshUi()
    }

    // ---------------- front toolbar ----------------
    private fun showFtb(f: JSONObject?) {
        if (f == null) { ftb.visibility = View.GONE; fctx.visibility = View.GONE; map.drawMode = false; map.frontSel = false; return }
        ftb.removeAllViews()
        // selected front context
        val fr = f.optJSONObject("front")
        map.frontSel = fr != null
        fctx.removeAllViews()
        if (fr != null) {
            fun pill(label: String, icon: String, col: Int, act: () -> Unit) = u.row(u.icon(icon, col, 14), u.text(label, 12f, col, true), gap = 5).apply {
                background = u.bg(Color.argb(22, 255, 255, 255), 10f, Color.TRANSPARENT); setPadding(u.dp(9), u.dp(6), u.dp(10), u.dp(6))
                setOnClickListener { act() }
            }
            fun add(v: View) { if (fctx.childCount > 0) fctx.addView(u.space(8, 1)); fctx.addView(v) }
            add(u.icon("shield", Color.rgb(232, 67, 58), 15))
            add(u.col().apply {
                addView(u.text(fr.optString("name") + " · " + fr.optInt("divs") + " див.", 12.5f, C.TXT, true))
                if (!fr.optBoolean("exec")) addView(u.text("тяните концы линии, чтобы изменить", 10.5f, C.MUT))
            })
            if (fr.optBoolean("plan")) add(pill("Отменить план", "x", C.TXT) { Native.cmd("fplan", 0, 0, ""); refreshUi() })
            add(pill("Распустить", "ban", C.BAD) { Native.cmd("fdel", 0, 0, ""); refreshUi() })
            add(FrameLayout(this).apply {
                addView(u.icon("x", C.MUT, 14), FrameLayout.LayoutParams(u.dp(14), u.dp(14), Gravity.CENTER))
                setPadding(u.dp(7), u.dp(7), u.dp(7), u.dp(7)); contentDescription = "fsel"
                setOnClickListener { Native.cmd("fsel", 0, 0, ""); refreshUi() }
            })
            fctx.visibility = View.VISIBLE
        } else fctx.visibility = View.GONE
        val draw = f.optString("draw")
        map.drawMode = draw.isNotEmpty()
        val n = f.optInt("n")
        fun tb(label: String, icon: String?, on: Boolean, go: Boolean = false, act: () -> Unit) =
            u.button(label, icon, null, if (on) "on" else if (go) "go" else "", true, act).apply {
                background = u.bg(if (on) C.ACC else if (go) C.FTB_GO else C.PANEL, 12f); setPadding(u.dp(11), u.dp(7), u.dp(11), u.dp(7))
            }
        ftb.addView(tb(if (n > 0) "$n выбр." else "Все", "users", f.optBoolean("sel")) { Native.cmd("selall", 0, 0, ""); refreshUi() })
        ftb.addView(u.space(6, 1))
        // stop: only while some selected division is marching or posted on a front
        if (f.optInt("stop") > 0) {
            ftb.addView(tb("Стоп", "pause", false) { Native.cmd("stop", 0, 0, ""); refreshUi() })
            ftb.addView(u.space(6, 1))
        }
        ftb.addView(tb("Фронт", "shield", draw == "front") { Native.cmd("draw", 0, 0, "front"); refreshUi() })
        ftb.addView(u.space(6, 1))
        ftb.addView(tb("План", "arrow-right", draw == "plan") { Native.cmd("draw", 0, 0, "plan"); refreshUi() })
        ftb.addView(u.space(6, 1))
        ftb.addView(u.space(6, 1))
        ftb.addView(tb("Наступать", "swords", false, f.optBoolean("ready")) { Native.cmd("exec", 0, 0, ""); refreshUi() })
        ftb.addView(u.space(6, 1))
        ftb.addView(tb("Отладка", null, f.optBoolean("debug")) { Native.cmd("debug", 0, 0, ""); refreshUi() })
        ftb.visibility = View.VISIBLE
    }

    // ---------------- modals ----------------
    private fun modal(content: View, dismissable: Boolean = true): FrameLayout {
        closeModal()
        val m = FrameLayout(this).apply {
            setBackgroundColor(Color.argb(184, 3, 6, 14))
            isClickable = true
            setOnClickListener { if (dismissable && (started || inMenu)) closeModal() }
        }
        val card = u.col().apply {
            background = u.bg(C.PANEL2, 18f); setPadding(u.dp(20), u.dp(20), u.dp(20), u.dp(20)); gravity = Gravity.CENTER_HORIZONTAL
            isClickable = true
            content.minimumWidth = u.dp(300)
            addView(content)
        }
        m.addView(card, FrameLayout.LayoutParams(-2, -2, Gravity.CENTER).apply { setMargins(u.dp(16), u.dp(16), u.dp(16), u.dp(16)) })
        root.addView(m, FrameLayout.LayoutParams(-1, -1))
        modal = m
        fireAnim?.pause()
        Native.cmd("pause", 1, 0, "")
        return m
    }
    private fun closeModal() {
        modal?.let { root.removeView(it) }; modal = null
        fireAnim?.resume()
        Native.cmd("pause", if (inMenu) 1 else 0, 0, "")
        hideKeyboard()
    }
    private fun hideKeyboard() {
        val imm = getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager
        imm.hideSoftInputFromWindow(root.windowToken, 0)
    }

    private fun pickScreen() {
        val c = u.col()
        c.addView(u.row(u.icon("globe", C.TXT, 22), u.text("Мировая Держава", 22f, C.TXT, true), gap = 8))
        c.addView(u.space(1, 8))
        c.addView(u.text("Выберите страну — коснитесь её на карте или найдите в списке", 14f, C.MUT))
        c.addView(u.space(1, 8))
        val search = EditText(this).apply {
            hint = "Поиск страны…"; setHintTextColor(C.MUT); setTextColor(C.TXT); background = u.bg(Color.argb(77, 0, 0, 0), 12f)
            setPadding(u.dp(12), u.dp(10), u.dp(12), u.dp(10)); isSingleLine = true
        }
        c.addView(search, LinearLayout.LayoutParams(u.dp(420), -2))
        c.addView(u.space(1, 8))
        val list = u.col()
        val sc = ScrollView(this).apply { addView(list) }
        c.addView(sc, LinearLayout.LayoutParams(u.dp(420), (resources.displayMetrics.heightPixels * 0.5).toInt()))
        val all = JSONArray(Native.nations())
        fun fill(q: String) {
            list.removeAllViews()
            var n = 0
            for (i in 0 until all.length()) {
                val o = all.getJSONObject(i)
                if (q.isNotEmpty() && !o.getString("n").lowercase().contains(q) && !o.getString("e").lowercase().contains(q)) continue
                if (++n > 300) break
                val sw = View(this).apply { background = u.bg(Color.parseColor(o.getString("col")), 4f, Color.TRANSPARENT); layoutParams = LinearLayout.LayoutParams(u.dp(12), u.dp(12)) }
                val it = u.row(sw, u.flag(o.getString("f")), u.text(o.getString("n"), 14f).apply { layoutParams = LinearLayout.LayoutParams(0, -2, 1f) },
                    u.text(o.getString("gdp"), 11f, C.MUT).apply { background = u.bg(Color.argb(18, 255, 255, 255), 7f, Color.TRANSPARENT); setPadding(u.dp(7), u.dp(3), u.dp(7), u.dp(3)) }, gap = 10)
                it.setPadding(u.dp(6), u.dp(7), u.dp(6), u.dp(7))
                val idx = o.getInt("i")
                it.setOnClickListener { confirmPick(idx) }
                list.addView(it)
                list.addView(View(this).apply { setBackgroundColor(C.LINE); layoutParams = LinearLayout.LayoutParams(-1, u.dp(1)) })
            }
        }
        fill("")
        search.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
            override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
            override fun afterTextChanged(s: Editable?) { fill(s.toString().lowercase().trim()) }
        })
        c.addView(u.space(1, 10))
        c.addView(u.buttonRows(listOf(u.button("Главное меню", "arrow-left") { loadLatestForMenu(); showMainMenu() }, u.button("Выбрать на карте") { closeModal() }), gap = 8), LinearLayout.LayoutParams(-1, -2))
        modal(c, dismissable = false)
    }
    private fun confirmPick(i: Int) {
        val o = JSONObject(Native.nationInfo(i))
        Native.zoomToNat(i)
        val c = u.col().apply { gravity = Gravity.CENTER_HORIZONTAL }
        c.addView(u.flag(o.getString("f"), 66, 46))
        c.addView(u.space(1, 8))
        c.addView(u.text(o.getString("n"), 22f, C.TXT, true))
        c.addView(u.space(1, 8))
        c.addView(u.text("Население: ${o.getString("pop")}\nВВП: ${o.getString("gdp")}", 14f, C.TXT).apply { gravity = Gravity.CENTER })
        c.addView(u.space(1, 12))
        c.addView(u.buttonRows(listOf(u.button("Назад") { pickScreen() }, u.button("Играть", cls = "p") {
            closeModal(); Native.cmd("new", i.toLong(), 0, ""); started = true; lastPanel = "?"; lastFtb = "?"; refreshUi(); save()
        }), gap = 8), LinearLayout.LayoutParams(u.dp(300), -2))
        modal(c, dismissable = false)
    }
    private fun menu() {
        val c = u.col().apply { gravity = Gravity.CENTER_HORIZONTAL }
        c.addView(u.text("Меню", 22f, C.TXT, true))
        c.addView(u.space(1, 6))
        c.addView(u.text(dateT.text.toString(), 14f, C.MUT))
        c.addView(u.space(1, 10))
        val bl = LinearLayout.LayoutParams(u.dp(240), -2).apply { setMargins(0, u.dp(4), 0, u.dp(4)) }
        c.addView(u.button("Продолжить", cls = "p") { closeModal() }, bl)
        c.addView(u.button("К моей стране") { closeModal(); Native.cmd("mynat", 0, 0, "") }, LinearLayout.LayoutParams(bl))
        c.addView(u.button("Сохранить", "save") { saveAs("s" + System.currentTimeMillis(), "manual"); save(); closeModal(); toast("Игра сохранена") }, LinearLayout.LayoutParams(bl))
        c.addView(u.button("Главное меню", "menu") { save(); showMainMenu() }, LinearLayout.LayoutParams(bl))
        modal(c)
    }
    // conflict window (grand-strategy layout, own style): title with close button; the two sides' summaries
    // with the balance bar between them; two tables, attackers (red) left and defenders (blue) right, each with
    // a side row and member rows (participation, divisions, army) and every member's progress toward
    // capitulation; a peace button that opens the conference. Several conflicts: tabs on top.
    private fun showWars(tab: Int = 0) {
        val j = try { JSONObject(Native.cmd("wars", 0, 0, "")) } catch (_: Throwable) { return }
        val wars = j.optJSONArray("wars") ?: JSONArray()
        if (wars.length() == 0) return
        val ti = tab.coerceIn(0, wars.length() - 1)
        val w = wars.getJSONObject(ti)
        val blue = Color.rgb(74, 132, 238)
        val red = Color.rgb(226, 72, 64)
        val line = Color.argb(30, 255, 255, 255)
        fun tint(col: Int, a: Int) = Color.argb(a, Color.red(col), Color.green(col), Color.blue(col))
        fun caps(t: String, col: Int = C.MUT) = u.text(t.uppercase(), 10f, col, true).apply { letterSpacing = 0.08f }
        val wdt = minOf(u.dp(800), resources.displayMetrics.widthPixels - u.dp(72))
        val c = u.col()
        // tabs (one per conflict)
        if (wars.length() > 1) {
            val tabs = u.row(gap = 6)
            for (k in 0 until wars.length()) {
                val wk = wars.getJSONObject(k)
                val foe = (if (wk.optBoolean("me_red")) wk.optJSONObject("blue") else wk.optJSONObject("red")) ?: continue
                val on = k == ti
                val chip = u.row(u.flag(foe.optString("flag"), 20, 14), u.text(foe.optString("leader"), 12f, if (on) C.TXT else C.MUT, on), gap = 6).apply {
                    background = u.bg(if (on) Color.argb(60, 76, 141, 255) else Color.argb(20, 255, 255, 255), 9f, if (on) Color.argb(140, 76, 141, 255) else Color.TRANSPARENT)
                    setPadding(u.dp(10), u.dp(6), u.dp(10), u.dp(6))
                    setOnClickListener { if (!on) showWars(k) }
                }
                tabs.addView(chip)
            }
            c.addView(HorizontalScrollView(this).apply { isHorizontalScrollBarEnabled = false; addView(tabs) }, LinearLayout.LayoutParams(wdt, -2))
            c.addView(u.space(1, 12))
        }
        // header: title + close
        val head = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL }
        head.addView(u.col().apply {
            addView(u.text(w.optString("title"), 17f, C.TXT, true))
            val since = w.optString("since")
            if (since.isNotEmpty()) { addView(u.space(1, 3)); addView(u.text(since, 11.5f, C.MUT)) }
        }, LinearLayout.LayoutParams(0, -2, 1f))
        head.addView(FrameLayout(this).apply {
            addView(u.icon("x", C.MUT, 16), FrameLayout.LayoutParams(u.dp(16), u.dp(16), Gravity.CENTER))
            background = u.bg(Color.argb(22, 255, 255, 255), 18f, Color.TRANSPARENT)
            contentDescription = "close"
            setOnClickListener { closeModal() }
        }, LinearLayout.LayoutParams(u.dp(34), u.dp(34)))
        c.addView(head, LinearLayout.LayoutParams(wdt, -2))
        c.addView(u.space(1, 14))
        // summaries + balance bar
        val rs = w.optDouble("red_share", 0.5).toFloat().coerceIn(0f, 1f)
        val rsd = w.optJSONObject("red"); val bsd = w.optJSONObject("blue")
        fun summary(o: JSONObject?, col: Int, end: Boolean): LinearLayout = u.col().apply {
            gravity = if (end) Gravity.END else Gravity.START
            val nm = u.text(o?.optString("leader") ?: "", 14f, C.TXT, true)
            val fl = u.flag(o?.optString("flag") ?: "", 30, 20)
            // wrap_content children, so the defending side sits at the right edge (mirror of the attacker), not by the bar
            val g = if (end) Gravity.END else Gravity.START
            addView(if (end) u.row(nm, fl, gap = 8) else u.row(fl, nm, gap = 8), LinearLayout.LayoutParams(-2, -2).apply { gravity = g })
            addView(u.space(1, 4))
            addView(u.text("армия " + (o?.optString("army") ?: ""), 11.5f, tint(col, 230)), LinearLayout.LayoutParams(-2, -2).apply { gravity = g })
        }
        val sum = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL }
        sum.addView(summary(rsd, red, false), LinearLayout.LayoutParams(0, -2, 1f))
        val mid = u.col().apply { setPadding(u.dp(18), 0, u.dp(18), 0) }
        val pr = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.BOTTOM }
        pr.addView(u.text("${Math.round(rs * 100)}%", 15f, red, true), LinearLayout.LayoutParams(0, -2, 1f))
        pr.addView(caps("перевес"), LinearLayout.LayoutParams(-2, -2))
        pr.addView(u.text("${Math.round((1 - rs) * 100)}%", 15f, blue, true).apply { gravity = Gravity.END }, LinearLayout.LayoutParams(0, -2, 1f))
        mid.addView(pr)
        mid.addView(u.space(1, 6))
        val bar = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; clipToOutline = true; background = u.bg(Color.argb(40, 255, 255, 255), 5f, Color.TRANSPARENT) }
        // a side with all of it (the other capitulated) fills the whole bar, without the divider
        if (rs > 0f) bar.addView(View(this).apply { setBackgroundColor(red) }, LinearLayout.LayoutParams(0, u.dp(8), rs))
        if (rs > 0f && rs < 1f) bar.addView(View(this).apply { setBackgroundColor(Color.rgb(15, 22, 38)) }, LinearLayout.LayoutParams(u.dp(2), u.dp(8)))
        if (rs < 1f) bar.addView(View(this).apply { setBackgroundColor(blue) }, LinearLayout.LayoutParams(0, u.dp(8), 1f - rs))
        mid.addView(bar, LinearLayout.LayoutParams(-1, u.dp(8)))
        sum.addView(mid, LinearLayout.LayoutParams(0, -2, 1.5f))
        sum.addView(summary(bsd, blue, true), LinearLayout.LayoutParams(0, -2, 1f))
        c.addView(sum, LinearLayout.LayoutParams(wdt, -2))
        c.addView(u.space(1, 16))
        // the two tables
        fun cell(t: String, size: Float, col: Int, bold: Boolean): TextView = u.text(t, size, col, bold).apply { gravity = Gravity.END; maxLines = 1 }
        val weights = floatArrayOf(2.3f, 1f, 1f, 1.1f)
        fun table(o: JSONObject?, title: String, col: Int): LinearLayout {
            val t = u.col().apply { background = u.bg(Color.argb(16, 255, 255, 255), 12f, line); setPadding(u.dp(12), 0, u.dp(12), u.dp(10)) }
            // colour accent on top
            t.addView(View(this).apply { background = u.bg(col, 2f, Color.TRANSPARENT) }, LinearLayout.LayoutParams(u.dp(36), u.dp(3)).apply { setMargins(0, 0, 0, u.dp(10)) })
            // side row
            val ms = o?.optJSONArray("members") ?: JSONArray()
            val sr = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL }
            sr.addView(u.row(View(this).apply { background = u.bg(col, 4f, Color.TRANSPARENT); layoutParams = LinearLayout.LayoutParams(u.dp(8), u.dp(8)) }, caps(title, C.TXT), gap = 7), LinearLayout.LayoutParams(0, -2, weights[0]))
            val dsum = (0 until ms.length()).map { ms.getJSONObject(it).optString("divs") }.firstOrNull { it != "—" } ?: "—"
            for ((k, v) in listOf("100%", dsum, o?.optString("army") ?: "").withIndex()) sr.addView(cell(v, 12.5f, C.TXT, true), LinearLayout.LayoutParams(0, -2, weights[k + 1]))
            t.addView(sr, LinearLayout.LayoutParams(-1, -2))
            t.addView(u.space(1, 6))
            // column titles
            val hr = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
            hr.addView(caps("страна"), LinearLayout.LayoutParams(0, -2, weights[0]))
            for ((k, tx) in listOf("участие", "дивизии", "армия").withIndex()) hr.addView(caps(tx).apply { gravity = Gravity.END }, LinearLayout.LayoutParams(0, -2, weights[k + 1]))
            t.addView(hr)
            // members
            for (k in 0 until ms.length()) {
                val m = ms.getJSONObject(k)
                t.addView(View(this).apply { setBackgroundColor(line) }, LinearLayout.LayoutParams(-1, u.dp(1)).apply { setMargins(0, u.dp(6), 0, u.dp(8)) })
                val mr = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL }
                mr.addView(u.row(u.flag(m.optString("flag"), 24, 16), u.text(m.optString("name"), 13f, C.TXT, true).apply { maxLines = 1; ellipsize = android.text.TextUtils.TruncateAt.END }, gap = 8), LinearLayout.LayoutParams(0, -2, weights[0]))
                for ((q, v) in listOf(m.optString("part"), m.optString("divs"), m.optString("army")).withIndex()) mr.addView(cell(v, 12.5f, Color.argb(225, 238, 243, 255), false), LinearLayout.LayoutParams(0, -2, weights[q + 1]))
                t.addView(mr, LinearLayout.LayoutParams(-1, -2))
                // progress toward capitulation
                val cp = (m.optDouble("cap", 0.0) / 100.0).toFloat().coerceIn(0f, 1f)
                val capit = m.optBoolean("capit")
                val cc = if (capit || cp > 0.8f) Color.rgb(255, 128, 72) else Color.rgb(242, 193, 78)
                val cr = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL; setPadding(0, u.dp(7), 0, 0) }
                cr.addView(caps("капитуляция"), LinearLayout.LayoutParams(-2, -2))
                cr.addView(u.space(8, 1))
                val cb = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; clipToOutline = true; background = u.bg(Color.argb(36, 255, 255, 255), 2f, Color.TRANSPARENT) }
                if (cp > 0f) cb.addView(View(this).apply { setBackgroundColor(cc) }, LinearLayout.LayoutParams(0, u.dp(4), cp))
                if (cp < 1f) cb.addView(View(this), LinearLayout.LayoutParams(0, u.dp(4), 1f - cp))
                cr.addView(cb, LinearLayout.LayoutParams(0, u.dp(4), 1f))
                cr.addView(u.space(8, 1))
                cr.addView(u.text(if (capit) "сдался" else "${Math.round(cp * 100)}%", 11f, if (capit || cp > 0f) cc else C.MUT, true))
                t.addView(cr, LinearLayout.LayoutParams(-1, -2))
            }
            return t
        }
        val tables = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        tables.addView(table(rsd, "атакующие", red), LinearLayout.LayoutParams(0, -2, 1f))
        tables.addView(u.space(12, 1))
        tables.addView(table(bsd, "обороняющиеся", blue), LinearLayout.LayoutParams(0, -2, 1f))
        c.addView(tables, LinearLayout.LayoutParams(wdt, -2))
        c.addView(u.space(1, 16))
        // peace button, centred
        val x = w.optLong("x")
        val peace = u.row(u.icon("bird", C.TXT, 18), u.text("Мир", 14.5f, C.TXT, true), gap = 8).apply {
            gravity = Gravity.CENTER
            background = u.bg(Color.rgb(36, 128, 74), 12f, Color.argb(90, 140, 255, 180))
            setOnClickListener { closeModal(); Native.cmd("peace", x, 0, ""); refreshUi() }
        }
        c.addView(LinearLayout(this).apply { gravity = Gravity.CENTER; addView(peace, LinearLayout.LayoutParams(u.dp(260), u.dp(42))) }, LinearLayout.LayoutParams(wdt, -2))
        val sc = ScrollView(this).apply { addView(c) }
        modal(sc)
    }
    // income breakdown: own economy, army upkeep, reparations and tribute paid / received
    private fun showIncome() {
        val j = try { JSONObject(Native.cmd("incinfo", 0, 0, "")) } catch (_: Throwable) { return }
        val wdt = minOf(u.dp(420), resources.displayMetrics.widthPixels - u.dp(72))
        val c = u.col()
        val head = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL }
        head.addView(u.icon("coins", C.GOLD, 20))
        head.addView(u.space(8, 1))
        head.addView(u.text("Доход в месяц", 16.5f, C.TXT, true), LinearLayout.LayoutParams(0, -2, 1f))
        head.addView(FrameLayout(this).apply {
            addView(u.icon("x", C.MUT, 16), FrameLayout.LayoutParams(u.dp(16), u.dp(16), Gravity.CENTER))
            background = u.bg(Color.argb(22, 255, 255, 255), 18f, Color.TRANSPARENT)
            contentDescription = "close"
            setOnClickListener { closeModal() }
        }, LinearLayout.LayoutParams(u.dp(34), u.dp(34)))
        c.addView(head, LinearLayout.LayoutParams(wdt, -2))
        c.addView(u.space(1, 12))
        val rows = j.optJSONArray("rows") ?: JSONArray()
        for (i in 0 until rows.length()) {
            val r = rows.getJSONArray(i)
            val line = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL; setPadding(u.dp(10), u.dp(8), u.dp(10), u.dp(8)) }
            if (i % 2 == 0) line.background = u.bg(Color.argb(16, 255, 255, 255), 8f, Color.TRANSPARENT)
            line.addView(u.text(r.optString(0), 13f, C.TXT), LinearLayout.LayoutParams(0, -2, 1f))
            line.addView(u.text(r.optString(1), 13f, if (r.optInt(2) >= 0) C.GOOD else C.BAD, true))
            c.addView(line, LinearLayout.LayoutParams(wdt, -2))
        }
        c.addView(View(this).apply { setBackgroundColor(Color.argb(30, 255, 255, 255)) }, LinearLayout.LayoutParams(wdt, u.dp(1)).apply { setMargins(0, u.dp(8), 0, u.dp(8)) })
        val tot = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; setPadding(u.dp(10), 0, u.dp(10), 0) }
        tot.addView(u.text("Итого", 14f, C.TXT, true), LinearLayout.LayoutParams(0, -2, 1f))
        tot.addView(u.text(j.optString("total"), 14f, if (j.optBoolean("neg")) C.BAD else C.GOOD, true))
        c.addView(tot, LinearLayout.LayoutParams(wdt, -2))
        modal(ScrollView(this).apply { addView(c) })
    }
    private fun gameOver(win: Boolean) {
        saves.delete("quick")
        Native.cmd("speed", 0, 0, "")
        val c = u.col().apply { gravity = Gravity.CENTER_HORIZONTAL }
        c.addView(u.row(u.icon(if (win) "globe" else "skull", C.TXT, 22), u.text(if (win) "Мировое господство!" else "Поражение", 22f, C.TXT, true), gap = 8))
        c.addView(u.space(1, 8))
        c.addView(u.text(if (win) "Весь мир под вашим флагом." else "Ваше государство пало.", 14f))
        c.addView(u.space(1, 12))
        c.addView(u.button("Новая игра", cls = "p") { restart() })
        modal(c, dismissable = false)
    }
    private fun restart() {
        closeModal()
        Native.cmd("restart", 0, 0, "")
        started = false; lastPanel = "?"; lastFtb = "?"
        refreshUi()
        pickScreen()
    }
    // session save (on exit/pause, on leaving to the menu): what "Continue" loads
    private fun save() = saveAs("quick", "quick")
    private fun saveAs(id: String, kind: String) {
        if (!loaded || !started) return
        try {
            val s = Native.cmd("save", 0, 0, "")
            val m = JSONObject(Native.cmd("meta", 0, 0, ""))
            if (s.length > 10) saves.write(id, kind, s, m)
        } catch (_: Throwable) {}
    }
    // autosave when the game date enters a new period (week / month / … as set in the settings)
    private fun autoTick() {
        if (saves.interval == 0 || modal != null) return
        val m = try { JSONObject(Native.cmd("meta", 0, 0, "")) } catch (_: Throwable) { return }
        if (!m.has("y")) return
        val p = saves.period(m)
        val last = autoPeriod
        autoPeriod = p
        if (last == null || last == p) return
        val data = try { Native.cmd("save", 0, 0, "") } catch (_: Throwable) { return }
        val slot = saves.autoSlot()
        Thread { try { saves.write(slot, "auto", data, m) } catch (_: Throwable) {} }.start()
        toast("Автосохранение")
    }

    // ---------------- main menu ----------------
    private var contSave: Saves.Entry? = null
    private fun loadLatestForMenu() {
        contSave = null
        for (e in saves.list()) {
            val ok = try { Native.cmd("load", 0, 0, e.file.readText()) == "ok" } catch (_: Throwable) { false }
            if (ok) {
                contSave = e
                // older saves have no label yet
                if (!e.meta.has("n")) try { saves.relabel(e, JSONObject(Native.cmd("meta", 0, 0, ""))) } catch (_: Throwable) {}
                return
            }
        }
        Native.cmd("restart", 0, 0, "")
    }
    private fun hideGameUi() {
        closeState()
        if (pcView != null) closePcView()
        Native.cmd("close", 0, 0, "")
        panel.visibility = View.GONE; seaCard.visibility = View.GONE; ftb.visibility = View.GONE; fctx.visibility = View.GONE
        hud.visibility = View.GONE; tbox.visibility = View.GONE; warBtn.visibility = View.GONE; mmBox.visibility = View.GONE
        lastPanel = "?"; lastFtb = "?"; lastHud = ""
    }
    private fun showMainMenu() {
        closeModal()
        inMenu = true
        hideGameUi()
        Native.cmd("globe", 1, 0, "")
        Native.cmd("pause", 1, 0, "")
        menuView?.let { root.removeView(it) }
        val m = FrameLayout(this).apply { isClickable = true }
        // the globe turns under a finger; a flick keeps it turning
        var gx = 0f; var gy = 0f
        var vt: android.view.VelocityTracker? = null
        m.setOnTouchListener { _, e ->
            when (e.actionMasked) {
                android.view.MotionEvent.ACTION_DOWN -> { gx = e.x; gy = e.y; vt?.recycle(); vt = android.view.VelocityTracker.obtain().also { it.addMovement(e) } }
                android.view.MotionEvent.ACTION_MOVE -> {
                    vt?.addMovement(e)
                    Native.cmd("gdrag", ((e.x - gx) * 100).toLong(), ((e.y - gy) * 100).toLong(), "")
                    gx = e.x; gy = e.y
                }
                android.view.MotionEvent.ACTION_UP, android.view.MotionEvent.ACTION_CANCEL -> {
                    vt?.let { it.addMovement(e); it.computeCurrentVelocity(1000); Native.cmd("gfling", (it.xVelocity * 100).toLong(), 0, ""); it.recycle() }
                    vt = null
                }
            }
            true
        }
        val w = minOf(u.dp(340), (root.width * 0.42).toInt()).coerceAtLeast(u.dp(240))
        val side = u.col().apply {
            background = GradientDrawable(GradientDrawable.Orientation.LEFT_RIGHT, intArrayOf(Color.argb(235, 4, 8, 20), Color.argb(170, 4, 8, 20), Color.argb(0, 4, 8, 20)))
            setPadding(u.dp(28), u.dp(26), u.dp(40), u.dp(20))
            gravity = Gravity.CENTER_VERTICAL
        }
        side.addView(u.text("МИРОВАЯ", 30f, C.TXT, true).apply { letterSpacing = 0.12f })
        side.addView(u.text("ДЕРЖАВА", 30f, C.GOLD, true).apply { letterSpacing = 0.12f })
        side.addView(u.space(1, 6))
        val e = contSave
        if (e != null && e.meta.has("n")) {
            side.addView(u.row(u.flag(e.meta.optString("f"), 22, 15), u.text("${e.meta.optString("n")} · ${e.meta.optString("date")}", 12f, C.MUT), gap = 7))
        }
        side.addView(u.space(1, 18))
        fun item(label: String, icon: String, enabled: Boolean = true, act: () -> Unit) {
            val r = u.row(u.icon(icon, if (enabled) C.TXT else C.MUT, 20), u.text(label, 18f, if (enabled) C.TXT else C.MUT, true), gap = 14).apply {
                setPadding(u.dp(14), u.dp(11), u.dp(14), u.dp(11))
                background = android.graphics.drawable.StateListDrawable().apply {
                    addState(intArrayOf(android.R.attr.state_pressed), u.bg(Color.argb(90, 76, 141, 255), 12f, Color.TRANSPARENT))
                    addState(intArrayOf(), u.bg(Color.TRANSPARENT, 12f, Color.TRANSPARENT))
                }
                isClickable = enabled
                alpha = if (enabled) 1f else 0.5f
                setOnClickListener { if (enabled) act() }
            }
            side.addView(r, LinearLayout.LayoutParams(-1, -2).apply { topMargin = u.dp(2) })
        }
        if (contSave != null) item("Продолжить", "play") { enterGame() }
        item("Новая игра", "plus") { newGame() }
        item("Загрузить", "save", saves.list().isNotEmpty()) { showLoad() }
        item("Настройки", "menu") { showSettings() }
        item("Выйти", "x") { finishAffinity() }
        m.addView(side, FrameLayout.LayoutParams(w + u.dp(60), -1, Gravity.START))
        root.addView(m, root.indexOfChild(toastV), FrameLayout.LayoutParams(-1, -1))
        menuView = m
    }
    private fun leaveMenu() {
        menuView?.let { root.removeView(it) }; menuView = null
        inMenu = false
        Native.cmd("globe", 0, 0, "")
        Native.cmd("pause", 0, 0, "")
    }
    private fun enterGame() {
        leaveMenu()
        autoPeriod = null
        started = true; lastPanel = "?"; lastFtb = "?"
        Native.cmd("mynat", 0, 0, "")
        refreshUi()
    }
    private fun newGame() {
        leaveMenu()
        Native.cmd("restart", 0, 0, "")
        started = false; lastPanel = "?"; lastFtb = "?"
        autoPeriod = null
        refreshUi()
        pickScreen()
    }
    private fun showLoad() {
        val c = u.col()
        c.addView(u.text("Загрузить", 22f, C.TXT, true))
        c.addView(u.space(1, 10))
        val list = u.col()
        val fmt = java.text.SimpleDateFormat("d MMM, HH:mm", java.util.Locale("ru"))
        fun fill() {
            list.removeAllViews()
            val all = saves.list()
            if (all.isEmpty()) list.addView(u.text("Сохранений нет", 14f, C.MUT))
            for (e in all) {
                val info = u.col().apply {
                    addView(u.text(if (e.meta.has("n")) e.meta.optString("n") else "Игра", 15f, C.TXT, true))
                    addView(u.space(1, 3))
                    addView(u.text("${e.meta.optString("date")}  ·  ${Saves.kindName(e.kind)}  ·  ${fmt.format(java.util.Date(e.time))}", 11.5f, C.MUT))
                }
                val del = u.icon("x", C.MUT, 18).apply {
                    setPadding(u.dp(6), u.dp(6), u.dp(6), u.dp(6)); layoutParams = LinearLayout.LayoutParams(u.dp(32), u.dp(32))
                    setOnClickListener { saves.delete(e.id); fill() }
                }
                val r = u.row(u.flag(e.meta.optString("f")), info.apply { layoutParams = LinearLayout.LayoutParams(0, -2, 1f) }, del, gap = 12)
                r.setPadding(u.dp(8), u.dp(9), u.dp(4), u.dp(9))
                r.background = u.bg(Color.argb(18, 255, 255, 255), 10f, Color.TRANSPARENT)
                r.setOnClickListener {
                    val ok = try { Native.cmd("load", 0, 0, e.file.readText()) == "ok" } catch (_: Throwable) { false }
                    if (ok) { contSave = e; closeModal(); enterGame() } else toast("Не удалось загрузить")
                }
                list.addView(r, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(6) })
            }
        }
        fill()
        c.addView(ScrollView(this).apply { addView(list) }, LinearLayout.LayoutParams(u.dp(420), (resources.displayMetrics.heightPixels * 0.55).toInt()))
        c.addView(u.space(1, 10))
        c.addView(u.button("Назад", "arrow-left") { closeModal(); showMainMenu() })
        modal(c)
    }
    // ---------------- settings: General / Graphics / Extra content ----------------
    private var setTab = 0
    // settings tabs
    private val TAB_GEN = 0; private val TAB_GFX = 1; private val TAB_AUDIO = 2; private val TAB_CONTENT = 3
    private var setTick: Runnable? = null
    // settings open as a separate full-screen window: fixed header (and tabs), scrolling body, optional footer
    private var setView: View? = null
    private var setBack: (() -> Unit)? = null
    private var setScroll: ScrollView? = null
    private var setKey = ""
    private fun setScreen(title: String, onBack: () -> Unit, top: View?, body: View, footer: View? = null, key: String = title) {
        // the same page drawn again (a setting changed): stay where the user scrolled to
        val keepY = if (key == setKey) setScroll?.scrollY ?: 0 else 0
        setKey = key
        setBack = onBack
        openDrop = null
        setView?.let { root.removeView(it) }
        val scr = FrameLayout(this).apply {
            isClickable = true
            background = GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, intArrayOf(Color.rgb(10, 16, 32), Color.rgb(4, 7, 16)))
        }
        val col = u.col().apply { setPadding(u.dp(20), u.dp(14), u.dp(20), u.dp(14)) }
        val head = u.row(u.icon("arrow-left", C.TXT, 24).apply { setPadding(u.dp(4), u.dp(4), u.dp(4), u.dp(4)); layoutParams = LinearLayout.LayoutParams(u.dp(36), u.dp(36)); setOnClickListener { onBack() } },
            u.text(title, 22f, C.TXT, true), gap = 10)
        col.addView(head, LinearLayout.LayoutParams(-1, -2))
        col.addView(u.space(1, 12))
        top?.let { col.addView(it, LinearLayout.LayoutParams(-1, -2)); col.addView(u.space(1, 12)) }
        val sc = ScrollView(this).apply {
            isVerticalScrollBarEnabled = false; isHorizontalScrollBarEnabled = false; overScrollMode = View.OVER_SCROLL_NEVER
            addView(body, FrameLayout.LayoutParams(-1, -2))
        }
        setScroll = sc
        if (keepY > 0) sc.post { sc.scrollTo(0, keepY) }
        col.addView(sc, LinearLayout.LayoutParams(-1, 0, 1f))
        footer?.let { col.addView(u.space(1, 10)); col.addView(it, LinearLayout.LayoutParams(-1, -2)) }
        val w = minOf(u.dp(720), resources.displayMetrics.widthPixels)
        scr.addView(col, FrameLayout.LayoutParams(w, -1, Gravity.CENTER_HORIZONTAL))
        root.addView(scr, root.indexOfChild(toastV), FrameLayout.LayoutParams(-1, -1))
        setView = scr
    }
    private fun showSettings(tab: Int = setTab) {
        setTab = tab
        setTick?.let { h.removeCallbacks(it) }; setTick = null
        closeModal()
        val tabs = u.row(gap = 6)
        listOf("Общее", "Графика", "Аудио", "Доп. контент").forEachIndexed { i, t ->
            val on = i == tab
            tabs.addView(u.text(t, 15f, if (on) C.TXT else C.MUT, true).apply {
                gravity = Gravity.CENTER; setPadding(u.dp(8), u.dp(11), u.dp(8), u.dp(11)); maxLines = 1
                ellipsize = android.text.TextUtils.TruncateAt.END
                background = u.bg(if (on) C.ACC else Color.argb(20, 255, 255, 255), 10f, Color.TRANSPARENT)
                setOnClickListener { showSettings(i) }
            }, LinearLayout.LayoutParams(0, -2, 1f).apply { if (i > 0) leftMargin = u.dp(6) })
        }
        val body = u.col()
        when (tab) {
            TAB_GEN -> settingsGeneral(body)
            TAB_GFX -> settingsGraphics(body)
            TAB_AUDIO -> settingsAudio(body)
            else -> settingsContent(body)
        }
        body.addView(u.space(1, 16))
        setScreen("Настройки", { closeSettings() }, tabs, body, key = "set$tab")
    }
    private fun closeSettings() {
        setTick?.let { h.removeCallbacks(it) }; setTick = null
        closeModal()
        setView?.let { root.removeView(it) }; setView = null
        setBack = null; setScroll = null; setKey = ""
    }
    private fun caption(t: String) = u.text(t.uppercase(), 10f, C.MUT, true).apply { letterSpacing = 0.08f; setPadding(0, u.dp(10), 0, u.dp(6)) }

    // styled drop-down: the current choice (with an optional flag); a tap unfolds the list right under it, inside
    // the page, and the page scrolls so that every option can be seen; another tap (or a choice) folds it
    private var openDrop: (() -> Unit)? = null
    private fun dropdown(items: List<Pair<String, String?>>, cur: Int, onPick: (Int) -> Unit): View {
        fun line(i: Int, size: Float): LinearLayout {
            val r = u.row(gap = 12)
            items[i].second?.let { r.addView(u.flag(it, 26, 18)); r.addView(u.space(12, 1)) }
            r.addView(u.text(items[i].first, size, C.TXT, i == cur))
            return r
        }
        val wrap = u.col()
        val arrow = u.icon("chevrons-right", C.MUT, 16).apply { rotation = 90f }
        val box = line(cur, 15f).apply {
            addView(View(this@MainActivity), LinearLayout.LayoutParams(0, 1, 1f))
            addView(arrow)
            background = u.bg(Color.argb(60, 0, 0, 0), 12f, C.LINE)
            setPadding(u.dp(14), u.dp(11), u.dp(12), u.dp(11))
        }
        val list = u.col().apply {
            background = u.bg(C.PANEL2, 12f, C.LINE); setPadding(u.dp(4), u.dp(4), u.dp(4), u.dp(4)); visibility = View.GONE
        }
        items.indices.forEach { i ->
            list.addView(line(i, 15f).apply {
                setPadding(u.dp(12), u.dp(10), u.dp(12), u.dp(10))
                if (i == cur) background = u.bg(Color.argb(70, 76, 141, 255), 9f, Color.TRANSPARENT)
                setOnClickListener { openDrop = null; list.visibility = View.GONE; arrow.rotation = 90f; if (i != cur) onPick(i) }
            }, LinearLayout.LayoutParams(-1, -2))
        }
        wrap.addView(box, LinearLayout.LayoutParams(-1, -2))
        wrap.addView(list, LinearLayout.LayoutParams(-1, -2).apply { topMargin = u.dp(4) })
        val fold = { list.visibility = View.GONE; arrow.rotation = 90f }
        box.setOnClickListener {
            if (list.visibility == View.VISIBLE) { fold(); openDrop = null; return@setOnClickListener }
            openDrop?.invoke()
            openDrop = fold
            list.visibility = View.VISIBLE; arrow.rotation = -90f
            // scroll the page so the unfolded list is fully visible
            list.post {
                val sc = setScroll ?: return@post
                val r = android.graphics.Rect(0, 0, list.width, list.height + u.dp(12))
                sc.offsetDescendantRectToMyCoords(list, r)
                val over = r.bottom - (sc.scrollY + sc.height)
                if (over > 0) sc.smoothScrollBy(0, over)
            }
        }
        return wrap
    }
    // a value picked with ‹ › arrows (back / forward, dimmed at the ends); the dots show the position and a tap on
    // a dot jumps straight to it
    private fun cycler(opts: List<String>, cur: Int, onChange: (Int) -> Unit): View {
        fun arrow(name: String, target: Int): View {
            val ok = target in opts.indices
            return FrameLayout(this).apply {
                addView(u.icon(name, if (ok) C.TXT else C.MUT, 22).apply { alpha = if (ok) 1f else 0.35f }, FrameLayout.LayoutParams(u.dp(22), u.dp(22), Gravity.CENTER))
                background = android.graphics.drawable.StateListDrawable().apply {
                    addState(intArrayOf(android.R.attr.state_pressed), u.bg(Color.argb(60, 76, 141, 255), 10f, Color.TRANSPARENT))
                    addState(intArrayOf(), u.bg(Color.TRANSPARENT, 10f, Color.TRANSPARENT))
                }
                isClickable = ok
                if (ok) setOnClickListener { onChange(target) }
                layoutParams = LinearLayout.LayoutParams(u.dp(48), u.dp(48))
            }
        }
        val dots = u.row(gap = 0).apply {
            opts.indices.forEach { i ->
                addView(FrameLayout(this@MainActivity).apply {
                    addView(View(this@MainActivity).apply { background = u.bg(if (i == cur) C.ACC else Color.argb(60, 255, 255, 255), 4f, Color.TRANSPARENT) },
                        FrameLayout.LayoutParams(u.dp(if (i == cur) 16 else 7), u.dp(7), Gravity.CENTER))
                    setOnClickListener { if (i != cur) onChange(i) }
                }, LinearLayout.LayoutParams(u.dp(if (i == cur) 22 else 14), u.dp(20)))
            }
        }
        val mid = u.col().apply {
            gravity = Gravity.CENTER_HORIZONTAL
            addView(u.text(opts[cur], 15f, C.TXT, true).apply { gravity = Gravity.CENTER })
            addView(u.space(1, 4))
            addView(dots, LinearLayout.LayoutParams(-2, -2))
        }
        return u.row(arrow("arrow-left", cur - 1), mid.apply { layoutParams = LinearLayout.LayoutParams(0, -2, 1f) }, arrow("arrow-right", cur + 1), gap = 4).apply {
            background = u.bg(Color.argb(60, 0, 0, 0), 12f, C.LINE)
            setPadding(u.dp(6), u.dp(8), u.dp(6), u.dp(6))
        }
    }

    private fun settingsGeneral(b: LinearLayout) {
        b.addView(caption("Язык"))
        b.addView(dropdown(listOf("Русский" to "ru"), 0) { }, LinearLayout.LayoutParams(-1, -2))
        b.addView(caption("Автосохранение"))
        b.addView(dropdown(Saves.INTERVALS.map { it to null }, saves.interval) { saves.interval = it; autoPeriod = null; showSettings(TAB_GEN) }, LinearLayout.LayoutParams(-1, -2))
        if (saves.interval != 0) {
            b.addView(caption("Хранить автосохранений"))
            b.addView(dropdown(Saves.KEEP.map { "$it" to null }, Saves.KEEP.indexOf(saves.keep).coerceAtLeast(0)) { saves.keep = Saves.KEEP[it]; saves.prune(); showSettings(TAB_GEN) }, LinearLayout.LayoutParams(-1, -2))
        }
    }

    private fun settingsAudio(b: LinearLayout) {
        b.addView(u.col().apply {
            gravity = Gravity.CENTER_HORIZONTAL
            background = u.bg(Color.argb(22, 255, 255, 255), 12f, C.LINE)
            setPadding(u.dp(16), u.dp(28), u.dp(16), u.dp(28))
            addView(u.icon("megaphone", C.MUT, 28))
            addView(u.space(1, 10))
            addView(u.text("Звука в игре пока нет", 15f, C.TXT, true).apply { gravity = Gravity.CENTER })
            addView(u.space(1, 4))
            addView(u.text("Здесь появятся громкость музыки и эффектов.", 12.5f, C.MUT).apply { gravity = Gravity.CENTER })
        }, LinearLayout.LayoutParams(-1, -2).apply { topMargin = u.dp(10) })
    }

    // settings read at start (MSAA, map type) and what they were when this run began
    private val startAa by lazy { prefs.getInt("aa", 0) }
    private val startMap by lazy { prefs.getInt("mapmode", 0) }
    private fun settingsGraphics(b: LinearLayout) {
        startAa; startMap
        val aa = prefs.getInt("aa", 0)
        b.addView(caption("Сглаживание"))
        b.addView(cycler(listOf("Выключено", "FXAA", "MSAA 2×", "MSAA 4×", "MSAA 8×"), aa) { v ->
            prefs.edit().putInt("aa", v).apply()
            Native.cmd("post", if (v == 1) 1 else 0, prefs.getInt("cb", 0).toLong(), "")
            showSettings(TAB_GFX)
        }, LinearLayout.LayoutParams(-1, -2))
        b.addView(u.text("FXAA — сразу, мягко сглаживает весь экран. MSAA — аппаратное, чётче, но тяжелее; включается после перезапуска.", 11.5f, C.MUT).apply { setPadding(0, u.dp(6), 0, 0) })
        b.addView(caption("Режим для дальтоников"))
        val cb = prefs.getInt("cb", 0)
        b.addView(cycler(listOf("Выключен", "Протанопия", "Дейтеранопия", "Тританопия"), cb) { v ->
            prefs.edit().putInt("cb", v).apply()
            Native.cmd("post", if (prefs.getInt("aa", 0) == 1) 1 else 0, v.toLong(), "")
            showSettings(TAB_GFX)
        }, LinearLayout.LayoutParams(-1, -2))
        b.addView(caption("Тип карты"))
        val mm = prefs.getInt("mapmode", 0)
        b.addView(u.buttonRows(listOf(
            u.button("Детальная", sub = "точные границы 1:10м", cls = if (mm == 0) "on" else "") { prefs.edit().putInt("mapmode", 0).apply(); showSettings(TAB_GFX) },
            u.button("Производительная", sub = "границы 1:50м, быстрее", cls = if (mm == 1) "on" else "") { prefs.edit().putInt("mapmode", 1).apply(); showSettings(TAB_GFX) }
        )))
        val needAa = (aa >= 2 || startAa >= 2) && aa != startAa
        if (needAa || mm != startMap) {
            b.addView(u.space(1, 12))
            b.addView(u.row(u.icon("zap", C.GOLD, 18), u.text("Изменения вступят в силу после перезапуска игры", 13f, C.GOLD).apply { layoutParams = LinearLayout.LayoutParams(0, -2, 1f) }, gap = 8))
            b.addView(u.space(1, 8))
            b.addView(u.button("Перезапустить игру", "zap", cls = "p") { restartGame() }, LinearLayout.LayoutParams(-1, -2))
        }
    }
    private fun restartGame() {
        save()
        RestartActivity.restart(this)
    }

    // ---- extra content ----
    private val packs = listOf(
        Triple("relief", "Рельеф", "Горы и равнины на всей карте · AWS Terrain Tiles"),
        Triple("places", "Города и посёлки", "Все населённые пункты от 500 жителей · GeoNames"),
        Triple("bld", "Здания", "Контуры зданий по странам · Microsoft Building Footprints")
    )
    private fun packSize(id: String): String = when (id) {
        "relief" -> "≈ 65 МБ"
        "places" -> if (content.placesSize > 0) Content.fmt(content.placesSize) else "≈ 14 МБ"
        else -> content.links?.let { l -> "весь мир " + Content.fmt(l.sumOf { it.size }) } ?: "116.8 ГБ весь мир"
    }
    private var placesAsked = false
    private fun settingsContent(b: LinearLayout) {
        b.addView(u.text("Загружается из официальных источников и обрабатывается на телефоне. После загрузки нужен перезапуск, затем пакет можно включить или удалить.", 12f, C.MUT))
        if (content.placesSize == 0L && !placesAsked) { placesAsked = true; Thread { content.placesSize = content.headSize("https://download.geonames.org/export/dump/cities500.zip") }.start() }
        val job = content.job
        var bar: ProgressBar? = null; var info: TextView? = null
        for ((id, title, desc) in packs) {
            val card = u.col().apply { background = u.bg(Color.argb(22, 255, 255, 255), 12f, C.LINE); setPadding(u.dp(14), u.dp(12), u.dp(14), u.dp(12)) }
            val inst = content.installed(id)
            val top = u.row(u.text(title, 16f, C.TXT, true).apply { layoutParams = LinearLayout.LayoutParams(0, -2, 1f) },
                u.text(if (inst) "на диске " + Content.fmt(content.diskSize(id)) else packSize(id), 12f, C.MUT), gap = 8)
            card.addView(top, LinearLayout.LayoutParams(-1, -2))
            card.addView(u.space(1, 4))
            card.addView(u.text(desc, 12f, C.MUT))
            if (id == "bld" && content.bldCountries().isNotEmpty())
                card.addView(u.text("Установлено: " + content.bldCountries().sorted().joinToString(", ") { bldName(it) }, 12f, C.TXT).apply { setPadding(0, u.dp(4), 0, 0) })
            card.addView(u.space(1, 10))
            val running = job != null && job.state == 0 && job.id == id
            when {
                running -> {
                    val pb = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
                        max = 1000; progressTintList = android.content.res.ColorStateList.valueOf(C.ACC)
                    }
                    bar = pb
                    card.addView(pb, LinearLayout.LayoutParams(-1, u.dp(10)))
                    val t = u.text("", 12f, C.TXT).apply { setPadding(0, u.dp(6), 0, u.dp(6)) }
                    info = t
                    card.addView(t)
                    card.addView(u.button("Отменить", "x", cls = "r") { job?.cancel?.set(true) }, LinearLayout.LayoutParams(-1, -2))
                }
                inst && id in content.fresh -> {
                    card.addView(u.row(u.icon("zap", C.GOLD, 16), u.text("Скачано. Перезапустите игру, чтобы включить.", 12.5f, C.GOLD), gap = 6))
                    card.addView(u.space(1, 8))
                    card.addView(u.button("Перезапустить игру", "zap", cls = "p") { restartGame() }, LinearLayout.LayoutParams(-1, -2))
                }
                inst -> {
                    val on = content.enabled(id)
                    val row = mutableListOf<View>(
                        u.button(if (on) "Включено" else "Выключено", cls = if (on) "g" else "") { content.setEnabled(id, !on); content.apply(); showSettings(TAB_CONTENT) },
                        u.button("Удалить", "x", cls = "r") { content.delete(id); showSettings(TAB_CONTENT) })
                    card.addView(u.buttonRows(row))
                    if (id == "bld") { card.addView(u.space(1, 6)); card.addView(u.button("Другие страны…", "globe") { showCountries() }, LinearLayout.LayoutParams(-1, -2)) }
                }
                else -> {
                    val busy = job != null && job.state == 0
                    card.addView(u.button(if (id == "bld") "Выбрать страны…" else "Скачать", if (id == "bld") "globe" else "arrow-right", cls = "p", enabled = !busy) {
                        when (id) {
                            "relief" -> content.startRelief()
                            "places" -> content.startPlaces()
                            else -> { showCountries(); return@button }
                        }
                        showSettings(TAB_CONTENT)
                    }, LinearLayout.LayoutParams(-1, -2))
                }
            }
            if (job != null && job.id == id && job.state == 2) card.addView(u.text("Ошибка: ${job.err}", 12f, C.BAD).apply { setPadding(0, u.dp(6), 0, 0) })
            b.addView(card, LinearLayout.LayoutParams(-1, -2).apply { topMargin = u.dp(10) })
        }
        // live progress while a download runs; when it ends: the restart question
        if (job != null && job.state == 0) {
            val tick = object : Runnable {
                override fun run() {
                    if (job.state != 0) {
                        setTick = null
                        showSettings(TAB_CONTENT)
                        if (job.state == 1) askRestart()
                        return
                    }
                    val d = job.done.get(); val t = job.total.coerceAtLeast(1)
                    bar?.progress = (d * 1000 / t).toInt().coerceIn(0, 1000)
                    val sp = job.speed
                    val eta = if (sp > 1) ((t - d) / sp).toLong() else -1
                    info?.text = "${job.stage}\n${Content.fmt(d)} из ${Content.fmt(t)} · ${(d * 100 / t).coerceIn(0, 100)}% · " +
                        String.format(java.util.Locale.US, "%.1f МБ/с", sp / 1e6) + if (eta >= 0) " · осталось ${fmtEta(eta)}" else ""
                    h.postDelayed(this, 300)
                }
            }
            setTick = tick
            h.post(tick)
        }
    }
    private fun fmtEta(s: Long) = when { s >= 3600 -> "${s / 3600} ч ${s % 3600 / 60} мин"; s >= 60 -> "${s / 60} мин"; else -> "$s с" }
    private fun askRestart() {
        // fixed width: a wrap-content card with a wrapping text and a row of buttons measured the buttons empty
        val w = minOf(u.dp(400), resources.displayMetrics.widthPixels - u.dp(72))
        val c = u.col().apply { gravity = Gravity.CENTER_HORIZONTAL; layoutParams = LinearLayout.LayoutParams(w, -2) }
        c.addView(u.text("Загрузка завершена", 20f, C.TXT, true).apply { gravity = Gravity.CENTER }, LinearLayout.LayoutParams(-1, -2))
        c.addView(u.space(1, 8))
        c.addView(u.text("Перезапустите игру — после этого пакет можно будет включить в «Доп. контенте».", 14f, C.MUT).apply { gravity = Gravity.CENTER }, LinearLayout.LayoutParams(-1, -2))
        c.addView(u.space(1, 16))
        c.addView(u.buttonRows(listOf(
            u.button("Позже") { closeModal(); showSettings(TAB_CONTENT) },
            u.button("Перезапустить", "zap", cls = "p") { restartGame() }), gap = 8), LinearLayout.LayoutParams(-1, -2))
        modal(c, dismissable = false)
    }

    // building packs by country (names from the game's country list when they match)
    private val natNames by lazy {
        val m = HashMap<String, String>()
        try {
            val a = JSONArray(Native.nations())
            for (i in 0 until a.length()) { val o = a.getJSONObject(i); m[o.getString("e").lowercase().filter { it.isLetter() }] = o.getString("n") }
        } catch (_: Throwable) {}
        m
    }
    private fun bldName(c: String) = natNames[c.lowercase().filter { it.isLetter() }] ?: c.replace(Regex("([a-z])([A-Z])"), "$1 $2")
    private fun showCountries() {
        setTick?.let { h.removeCallbacks(it) }; setTick = null
        val list = u.col()
        val sel = HashSet<String>()
        val total = u.text("", 13f, C.TXT, true)
        val go = u.col()
        // rows are built once; a tap only repaints the check boxes and the total
        val boxes = HashMap<String, View>()
        var worldBox: View? = null
        var by: List<Triple<String, String, Long>> = emptyList()
        var dlBtn: View? = null
        fun box(on: Boolean) = View(this).apply { background = u.bg(if (on) C.ACC else Color.TRANSPARENT, 4f, if (on) C.ACC else C.MUT); layoutParams = LinearLayout.LayoutParams(u.dp(16), u.dp(16)) }
        fun paint() {
            val inst = content.bldCountries()
            for ((k, v) in boxes) { val on = k in sel || k in inst; v.background = u.bg(if (on) C.ACC else Color.TRANSPARENT, 4f, if (on) C.ACC else C.MUT) }
            val all = by.isNotEmpty() && by.all { it.first in sel || it.first in inst }
            worldBox?.background = u.bg(if (all) C.ACC else Color.TRANSPARENT, 4f, if (all) C.ACC else C.MUT)
            val sum = by.filter { it.first in sel }.sumOf { it.third }
            total.text = if (sel.isEmpty()) "Ничего не выбрано" else "Выбрано: ${sel.size} · ${Content.fmt(sum)}"
            val busy = content.job?.state == 0
            dlBtn?.let { go.removeView(it) }
            dlBtn = u.button("Скачать выбранное", "arrow-right", cls = "p", enabled = sel.isNotEmpty() && !busy) {
                content.startBuildings(sel.toList()); showSettings(TAB_CONTENT)
            }.also { go.addView(it, LinearLayout.LayoutParams(-1, -2)) }
        }
        fun fill() {
            list.removeAllViews(); go.removeAllViews(); boxes.clear(); dlBtn = null
            val l = content.links
            if (l == null) {
                if (content.linksErr.isNotEmpty()) {
                    list.addView(u.text("Не удалось загрузить список: ${content.linksErr}", 13f, C.BAD))
                    list.addView(u.space(1, 10))
                    list.addView(u.button("Повторить", "arrow-right") { content.linksErr = ""; fillLater(); content.loadLinks { runOnUiThread { if (setKey == "bld") fillLater() } } }, LinearLayout.LayoutParams(-1, -2))
                } else list.addView(u.row(ProgressBar(this).apply { layoutParams = LinearLayout.LayoutParams(u.dp(18), u.dp(18)) }, u.text("Загрузка списка стран…", 13f, C.MUT), gap = 10))
                return
            }
            by = content.countries.map { (k, size) -> Triple(k, bldName(k), size) }.sortedBy { it.second }
            val inst = content.bldCountries()
            val wb = box(false); worldBox = wb
            list.addView(u.row(wb, u.text("Весь мир", 15f, C.TXT, true).apply { layoutParams = LinearLayout.LayoutParams(0, -2, 1f) }, u.text(Content.fmt(by.sumOf { it.third }), 12f, C.MUT), gap = 10).apply {
                setPadding(u.dp(6), u.dp(9), u.dp(6), u.dp(9))
                setOnClickListener {
                    val ins = content.bldCountries()
                    if (by.all { it.first in sel || it.first in ins }) sel.clear() else by.forEach { if (it.first !in ins) sel.add(it.first) }
                    paint()
                }
            })
            for ((k, name, size) in by) {
                val isIn = k in inst
                val bx = box(false); boxes[k] = bx
                val r = u.row(bx, u.text(name, 14f, C.TXT).apply { layoutParams = LinearLayout.LayoutParams(0, -2, 1f) },
                    u.text(if (isIn) "установлено" else Content.fmt(size), 12f, if (isIn) C.GOOD else C.MUT), gap = 10)
                r.setPadding(u.dp(6), u.dp(8), u.dp(6), u.dp(8))
                if (isIn) {
                    r.addView(u.space(8, 1)); r.addView(u.icon("x", C.MUT, 18).apply { setOnClickListener { content.deleteCountry(k); fill() } })
                } else r.setOnClickListener { if (k in sel) sel.remove(k) else sel.add(k); paint() }
                list.addView(r)
            }
            go.addView(total); go.addView(u.space(1, 8))
            paint()
        }
        fillCountries = { fill() }
        fill()
        if (content.links == null) content.loadLinks { runOnUiThread { if (setKey == "bld") fill() } }
        setScreen("Здания по странам", { fillCountries = null; showSettings(TAB_CONTENT) }, null, list, go, key = "bld")
    }
    private var fillCountries: (() -> Unit)? = null
    private fun fillLater() { fillCountries?.invoke() }
    // ---------------- peace conference ----------------
    private var pcSide: LinearLayout? = null
    private var pcName: EditText? = null
    private var pcSpinner: Spinner? = null
    private var pcRegs = JSONArray()
    private var pcInfo: TextView? = null
    // the bargaining block of a turn-based conference and the sign button (greyed until the bargaining ends)
    private var pcConf: LinearLayout? = null
    private var pcSignBtn: View? = null
    private var pcItems: LinearLayout? = null
    private var pcPupBtn: LinearLayout? = null
    private var pcPupT: TextView? = null
    private var pcRepAmt: SeekBar? = null
    private var pcRepMon: SeekBar? = null
    private var pcRepT: TextView? = null
    private var pcRepSub: TextView? = null
    private var pcRepAmtV: TextView? = null
    private var pcRepMonV: TextView? = null
    private var pcRepAmtHi: TextView? = null
    private var pcRepCap = 0.0
    // money in millions of $: under a billion in millions, then billions, then trillions
    private fun money(m: Double): String {
        val a = Math.abs(m)
        return when {
            a >= 1e6 -> "$" + String.format(java.util.Locale.US, "%.2f", m / 1e6) + " трлн"
            a >= 1e3 -> { val v = m / 1e3; "$" + String.format(java.util.Locale.US, if (v >= 100) "%.0f" else "%.1f", v) + " млрд" }
            a >= 10 -> "$" + String.format(java.util.Locale.US, "%.0f", m) + " млн"
            else -> "$" + String.format(java.util.Locale.US, "%.1f", m) + " млн"
        }
    }
    // a term in months: under 12 in months, from 12 on in years and months
    private fun term(n: Int): String {
        if (n < 12) return "$n мес."
        val y = n / 12; val m = n % 12
        val w = if (y % 10 == 1 && y % 100 != 11) "год" else if (y % 10 in 2..4 && y % 100 !in 12..14) "года" else "лет"
        return if (m == 0) "$y $w" else "$y $w $m мес."
    }
    // reparation figures from the sliders' current positions (instant, while dragging)
    private fun pcRepShow() {
        val st = pcRepAmt?.progress ?: 0
        val n = (pcRepMon?.progress ?: 5) + 1
        val pm = pcRepCap * st / 10.0
        pcRepAmtV?.text = if (st == 0) "нет" else money(pm) + "/мес"
        pcRepMonV?.text = term(n)
        pcRepAmtHi?.text = "макс " + money(pcRepCap) + "/мес"
        if (st == 0) {
            pcRepT?.text = "Без репараций"; pcRepT?.setTextColor(C.MUT)
            pcRepSub?.text = "Сдвиньте «Сумму в месяц», чтобы потребовать выплаты"
        } else {
            pcRepT?.text = money(pm * n); pcRepT?.setTextColor(Color.rgb(63, 208, 122))
            pcRepSub?.text = money(pm) + " в месяц · " + term(n) + " · " + (st * 10) + "% от максимума"
        }
    }
    private var pcRepTouch = false
    private var pcTab = 0
    private var pcTools = HashMap<String, View>()

    private fun showPc(pc: JSONObject) {
        val tool = pc.optString("tool")
        val inc = pc.optJSONObject("inc")
        map.pcMode = true
        map.pcPan = tool == "pan" || inc != null
        if (pcView == null) { if (inc != null) buildPcInc(pc, inc) else buildPc(pc) }
        val s = pc.toString()
        if (s == lastPc) return
        lastPc = s
        if (inc != null) return
        pcInfo?.text = pc.optString("info")
        pc.optJSONObject("conf")?.let { pcConfShow(it) }
        for ((k, v) in pcTools) v.background = if (k == tool) u.bg(Color.argb(70, 76, 141, 255), 10f, Color.argb(170, 76, 141, 255)) else u.bg(Color.argb(18, 255, 255, 255), 10f, Color.TRANSPARENT)
        val regs = pc.optJSONArray("regs") ?: JSONArray()
        if (regs.toString() != pcRegs.toString()) {
            pcRegs = regs
            val names = (0 until regs.length()).map { regs.getJSONArray(it).getString(1) }
            pcSpinner?.adapter = object : ArrayAdapter<String>(this, android.R.layout.simple_spinner_item, names) {
                override fun getView(p: Int, cv: View?, parent: ViewGroup): View = (super.getView(p, cv, parent) as TextView).apply { setTextColor(C.TXT) }
            }.apply { setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item) }
        }
        val pup = pc.optBoolean("puppet")
        pcPupBtn?.tag = pup
        pcPupT?.text = if (pup) "Марионетка: да" else "Сделать марионеткой"
        pcPupBtn?.background = if (pup) u.bg(Color.argb(60, 242, 193, 78), 10f, Color.argb(160, 242, 193, 78)) else u.bg(Color.argb(18, 255, 255, 255), 10f, Color.TRANSPARENT)
        pcRepCap = pc.optDouble("rep_cap", 0.0)
        if (!pcRepTouch) {
            pcRepAmt?.progress = pc.optInt("rep_step")
            pcRepMon?.progress = (pc.optInt("rep_n", 6) - 1).coerceIn(0, 23)
        }
        pcRepShow()
        val items = pc.optJSONArray("items") ?: JSONArray()
        pcItems?.removeAllViews()
        if (items.length() == 0) pcItems?.addView(u.text("Пока пусто: без условий всё вернётся противнику", 12f, C.MUT))
        for (i in 0 until items.length()) {
            val it = items.getJSONObject(i)
            val sw = View(this).apply { background = u.bg(Color.parseColor(it.getString("color")), 3f, Color.TRANSPARENT); layoutParams = LinearLayout.LayoutParams(u.dp(10), u.dp(10)) }
            val k = it.getLong("k")
            val del = FrameLayout(this).apply {
                addView(u.icon("x", C.MUT, 13), FrameLayout.LayoutParams(u.dp(13), u.dp(13), Gravity.CENTER))
                background = u.bg(Color.argb(22, 255, 255, 255), 8f, Color.TRANSPARENT)
                layoutParams = LinearLayout.LayoutParams(u.dp(26), u.dp(26))
                setOnClickListener { Native.cmd("pcdel", k, 0, ""); refreshUi() }
            }
            pcItems?.addView(u.row(sw, u.text(it.getString("label"), 13f).apply { layoutParams = LinearLayout.LayoutParams(0, -2, 1f) }, u.text(it.getString("pop"), 11.5f, C.MUT), del, gap = 8).apply {
                setPadding(u.dp(8), u.dp(6), u.dp(4), u.dp(6)); background = u.bg(Color.argb(14, 255, 255, 255), 9f, Color.TRANSPARENT)
                layoutParams = LinearLayout.LayoutParams(-1, -2).apply { setMargins(0, if (i > 0) u.dp(4) else 0, 0, 0) }
            })
        }
    }
    // the bargaining: both sides' points and what they spent, whose turn, the enemy's demands, the moves, the
    // buttons to end the turn and to propose white peace
    private fun pcConfShow(cf: JSONObject) {
        val k = pcConf ?: return
        k.removeAllViews()
        k.background = u.bg(Color.argb(20, 255, 255, 255), 12f, Color.argb(40, 242, 193, 78))
        k.setPadding(u.dp(10), u.dp(9), u.dp(10), u.dp(10))
        val done = cf.optBoolean("done")
        val pts = cf.optJSONArray("pts") ?: JSONArray()
        val (pm, pe) = Pair(pts.optDouble(0), pts.optDouble(1))
        val cost = cf.optDouble("cost"); val over = cf.optBoolean("over")
        val parties = cf.optJSONArray("parties") ?: JSONArray()
        var fs = 0.0
        for (i in 0 until parties.length()) { val pp = parties.getJSONObject(i); if (pp.optInt("side") == 1) fs += pp.optDouble("spent") }
        k.addView(LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
            addView(u.text("ТОРГ", 10f, C.GOLD, true).apply { letterSpacing = 0.08f }, LinearLayout.LayoutParams(0, -2, 1f))
            addView(u.text(if (done) "окончен" else "раунд ${cf.optInt("round")} · ваш ход", 11.5f, if (done) C.GOOD else C.TXT, true))
        })
        fun side(title: String, spent: Double, total: Double, col: Int, bad: Boolean) = u.col().apply {
            background = u.bg(Color.argb(60, 0, 0, 0), 10f, if (bad) Color.argb(160, 255, 110, 100) else Color.TRANSPARENT)
            setPadding(u.dp(9), u.dp(7), u.dp(9), u.dp(8))
            addView(u.text(title, 11f, C.MUT))
            addView(u.text(String.format(java.util.Locale.US, "%.0f / %.0f", spent, total), 15f, if (bad) Color.rgb(255, 110, 100) else col, true))
            addView(BarView(this@MainActivity, if (total > 0) spent / total else 0.0, col), LinearLayout.LayoutParams(-1, u.dp(5)).apply { topMargin = u.dp(4) })
        }
        k.addView(LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL; setPadding(0, u.dp(7), 0, u.dp(4))
            addView(side("Ваши очки", cost, pm, C.GOOD, over), LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = u.dp(4) })
            addView(side("Сторона противника", fs, pe, Color.rgb(255, 120, 100), false), LinearLayout.LayoutParams(0, -2, 1f).apply { leftMargin = u.dp(4) })
        })
        k.addView(u.text(if (over) "Требования дороже ваших очков — уберите часть" else "Территории стоят очков по доле людей и экономики, марионетка 30, шаг репараций 3", 10.5f, if (over) Color.rgb(255, 130, 120) else C.MUT).apply { setPadding(0, u.dp(2), 0, u.dp(4)) })
        // tension: refusals so far; at the limit the talks break down and the war goes on
        val ten = cf.optInt("tension"); val tmax = cf.optInt("tension_max", 5)
        k.addView(LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL; setPadding(0, u.dp(6), 0, u.dp(2))
            addView(u.text("Напряжённость", 11f, C.MUT), LinearLayout.LayoutParams(0, -2, 1f))
            addView(u.text("$ten / $tmax отказов", 11f, if (ten >= tmax - 1) Color.rgb(255, 120, 100) else C.TXT, true))
        })
        k.addView(BarView(this, ten.toDouble() / tmax, if (ten >= tmax - 1) Color.rgb(255, 110, 100) else C.GOLD), LinearLayout.LayoutParams(-1, u.dp(5)))
        k.addView(u.text("Отказ стоит половину требования. После $tmax отказов переговоры заходят в тупик: война продолжается", 10f, C.MUT).apply { setPadding(0, u.dp(2), 0, u.dp(6)) })
        // who sits at the table and how many points each has left
        if (parties.length() > 0) {
            val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
            for (i in 0 until parties.length()) {
                val pp = parties.getJSONObject(i)
                val col = if (pp.optInt("side") == 1) Color.rgb(255, 130, 120) else Color.rgb(120, 170, 255)
                row.addView(u.row(u.flag(pp.optString("flag"), 20, 14), u.text(String.format(java.util.Locale.US, "%.0f", pp.optDouble("pts") - pp.optDouble("spent")), 11f, col, true), gap = 4).apply {
                    setPadding(u.dp(6), u.dp(3), u.dp(7), u.dp(3)); background = u.bg(Color.argb(40, Color.red(col), Color.green(col), Color.blue(col)), 8f, Color.TRANSPARENT)
                    contentDescription = pp.optString("name")
                }, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = u.dp(4) })
            }
            k.addView(u.text("За столом (осталось очков):", 10.5f, C.MUT))
            k.addView(HorizontalScrollView(this).apply { isHorizontalScrollBarEnabled = false; addView(row); setPadding(0, u.dp(3), 0, u.dp(6)) })
        }
        // the demands as cards: what, whose, the cost, its fate, and what the player may do with it
        val claims = cf.optJSONArray("claims") ?: JSONArray()
        if (claims.length() > 0) k.addView(u.text("Требования", 11.5f, C.GOLD, true).apply { setPadding(0, u.dp(4), 0, u.dp(3)) })
        for (i in 0 until claims.length()) {
            val cl = claims.getJSONObject(i)
            val side = cl.optInt("side"); val st = cl.optInt("st")
            val col = when (side) { 1 -> Color.rgb(255, 130, 120); 2 -> Color.rgb(120, 170, 255); else -> C.GOOD }
            val icon = when (cl.optInt("kind")) { 0 -> "map"; 1 -> "shield"; 2 -> "link"; 3 -> "coins"; else -> "crown" }
            k.addView(u.col().apply {
                background = u.bg(Color.argb(if (st == 2) 18 else 34, Color.red(col), Color.green(col), Color.blue(col)), 10f, if (st == 0) Color.argb(120, Color.red(col), Color.green(col), Color.blue(col)) else Color.TRANSPARENT)
                setPadding(u.dp(9), u.dp(7), u.dp(9), u.dp(8))
                alpha = if (st == 2) 0.55f else 1f
                addView(LinearLayout(this@MainActivity).apply {
                    orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL
                    addView(u.icon(icon, col, 16)); addView(u.space(8, 1))
                    addView(u.col().apply {
                        addView(u.text(cl.optString("title"), 12.5f, C.TXT, true).apply { maxLines = 2; if (st == 2) paintFlags = paintFlags or android.graphics.Paint.STRIKE_THRU_TEXT_FLAG })
                        addView(u.text(cl.optString("sub"), 10.5f, C.MUT).apply { maxLines = 2 })
                    }, LinearLayout.LayoutParams(0, -2, 1f))
                    addView(u.text(String.format(java.util.Locale.US, "%.1f", cl.optDouble("cost")).removeSuffix(".0") + " очк.", 11f, col, true))
                })
                addView(LinearLayout(this@MainActivity).apply {
                    orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL; setPadding(0, u.dp(5), 0, 0)
                    addView(u.flag(cl.optString("flag"), 18, 12)); addView(u.space(5, 1))
                    addView(u.text(cl.optString("by"), 10.5f, C.MUT).apply { maxLines = 1 }, LinearLayout.LayoutParams(0, -2, 1f))
                    val (stT, stC) = when (st) { 0 -> Pair("на столе", C.GOLD); 1 -> Pair("принято", C.GOOD); else -> Pair("отклонено", Color.rgb(255, 120, 100)) }
                    addView(u.text(stT, 10.5f, stC, true))
                    val id = cl.optLong("id")
                    if (cl.optBoolean("reject")) {
                        addView(u.space(6, 1))
                        addView(u.text("Отклонить −" + String.format(java.util.Locale.US, "%.0f", cl.optDouble("rcost")), 11f, Color.WHITE, true).apply {
                            setPadding(u.dp(8), u.dp(4), u.dp(8), u.dp(4)); background = u.bg(Color.rgb(170, 60, 55), 8f, Color.TRANSPARENT)
                            contentDescription = "pcreject_$id"
                            setOnClickListener { Native.cmd("pcreject", id, 0, ""); lastPc = ""; refreshUi() }
                        })
                    }
                    if (cl.optBoolean("withdraw")) {
                        addView(u.space(6, 1))
                        addView(u.text("Отозвать", 11f, C.TXT, true).apply {
                            setPadding(u.dp(8), u.dp(4), u.dp(8), u.dp(4)); background = u.bg(Color.argb(40, 255, 255, 255), 8f, Color.TRANSPARENT)
                            contentDescription = "pcwithdraw_$id"
                            setOnClickListener { Native.cmd("pcwithdraw", id, 0, ""); lastPc = ""; refreshUi() }
                        })
                    }
                })
            }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = u.dp(5) })
        }
        val log = cf.optJSONArray("log") ?: JSONArray()
        if (log.length() > 0) {
            k.addView(u.text("Ходы:", 11f, C.MUT, true).apply { setPadding(0, u.dp(6), 0, u.dp(2)) })
            for (i in maxOf(0, log.length() - 5) until log.length()) k.addView(u.text(log.optString(i), 10.5f, Color.argb(210, 238, 243, 255)))
        }
        if (!done) {
            k.addView(u.text("Завершить ход", 13.5f, Color.WHITE, true).apply {
                gravity = Gravity.CENTER; setPadding(0, u.dp(10), 0, u.dp(10))
                background = u.bg(C.ACC, 10f, Color.TRANSPARENT); contentDescription = "pcturn"
                setOnClickListener { Native.cmd("pcturn", 0, 0, ""); lastPc = ""; refreshUi() }
            }, LinearLayout.LayoutParams(-1, -2).apply { topMargin = u.dp(8) })
        }
        val wok = cf.optBoolean("white_ok")
        k.addView(u.text(if (wok) "Предложить белый мир" else "Белый мир: противник откажет (у него больше ${cf.optInt("white_need")} очков)", 12f, if (wok) C.TXT else C.MUT, true).apply {
            gravity = Gravity.CENTER; setPadding(u.dp(6), u.dp(8), u.dp(6), u.dp(8))
            background = u.bg(Color.argb(22, 255, 255, 255), 10f, Color.TRANSPARENT); contentDescription = "pcwhite"
            setOnClickListener { Native.cmd("pcwhite", 0, 0, ""); lastPc = ""; refreshUi(); save() }
        }, LinearLayout.LayoutParams(-1, -2).apply { topMargin = u.dp(6) })
        pcSignBtn?.alpha = if (done) 1f else 0.4f
    }
    private fun buildPc(pc: JSONObject) {
        panel.visibility = View.GONE; seaCard.visibility = View.GONE; ftb.visibility = View.GONE; hud.visibility = View.GONE; tbox.visibility = View.GONE; warBtn.visibility = View.GONE; mmBox.visibility = View.GONE
        val v = FrameLayout(this)
        val bar = u.row(u.icon("bird", C.GOOD, 18), u.text("Мирная конференция", 15f, C.TXT, true), u.space(14, 1),
            u.row(u.flag(pc.optString("meFlag"), 26, 18), u.text(pc.optString("meName"), 13.5f, C.TXT, true), gap = 6).apply { background = u.bg(Color.argb(22, 255, 255, 255), 10f, Color.TRANSPARENT); setPadding(u.dp(8), u.dp(4), u.dp(10), u.dp(4)) },
            u.icon("swords", C.MUT, 16),
            u.row(u.flag(pc.optString("xFlag"), 26, 18), u.text(pc.optString("xName"), 13.5f, C.TXT, true), gap = 6).apply { background = u.bg(Color.argb(22, 255, 255, 255), 10f, Color.TRANSPARENT); setPadding(u.dp(8), u.dp(4), u.dp(10), u.dp(4)) },
            gap = 8).apply {
            background = GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, intArrayOf(Color.rgb(16, 24, 42), Color.rgb(11, 17, 31)))
            setPadding(u.dp(14), u.dp(6), u.dp(14), u.dp(6))
        }
        v.addView(bar, FrameLayout.LayoutParams(-1, u.dp(44), Gravity.TOP))
        val sideW = minOf(u.dp(320), (root.width * 0.42).toInt())
        val side = u.col().apply { setPadding(u.dp(12), u.dp(12), u.dp(12), u.dp(14)) }
        val sc = ScrollView(this).apply { addView(side); background = GradientDrawable(GradientDrawable.Orientation.LEFT_RIGHT, intArrayOf(Color.rgb(13, 20, 36), Color.rgb(16, 25, 44))) }
        v.addView(sc, FrameLayout.LayoutParams(sideW, -1, Gravity.END).apply { topMargin = u.dp(44) })
        v.addView(View(this).apply { setBackgroundColor(Color.argb(40, 140, 170, 220)) }, FrameLayout.LayoutParams(u.dp(1), -1, Gravity.END).apply { topMargin = u.dp(44); rightMargin = sideW })
        fun caps(t: String) = u.text(t.uppercase(), 10f, C.MUT, true).apply { letterSpacing = 0.08f }
        // two tabs: land (what to take) and terms (puppet, reparations, the treaty)
        val tabLand = u.col()
        val tabTerms = u.col()
        val tabBar = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; background = u.bg(Color.argb(22, 255, 255, 255), 12f, Color.TRANSPARENT); setPadding(u.dp(3), u.dp(3), u.dp(3), u.dp(3)) }
        val tabBtns = ArrayList<LinearLayout>()
        fun selTab(i: Int) {
            pcTab = i
            tabLand.visibility = if (i == 0) View.VISIBLE else View.GONE
            tabTerms.visibility = if (i == 1) View.VISIBLE else View.GONE
            for ((k, b) in tabBtns.withIndex()) {
                b.background = if (k == i) u.bg(Color.argb(70, 76, 141, 255), 9f, Color.argb(150, 76, 141, 255)) else null
                (b.getChildAt(1) as? TextView)?.setTextColor(if (k == i) C.TXT else C.MUT)
            }
        }
        for ((k, pair) in listOf(Pair("Территории", "map"), Pair("Условия", "pen-line")).withIndex()) {
            val b = u.row(u.icon(pair.second, C.TXT, 15), u.text(pair.first, 13f, C.TXT, true), gap = 6).apply {
                gravity = Gravity.CENTER; setPadding(0, u.dp(8), 0, u.dp(8))
                setOnClickListener { selTab(k) }
            }
            tabBtns.add(b)
            tabBar.addView(b, LinearLayout.LayoutParams(0, -2, 1f))
        }
        pcConf = u.col()
        side.addView(pcConf, LinearLayout.LayoutParams(-1, -2).apply { setMargins(0, 0, 0, u.dp(10)) })
        side.addView(tabBar, LinearLayout.LayoutParams(-1, -2).apply { setMargins(0, 0, 0, u.dp(10)) })
        side.addView(tabLand, LinearLayout.LayoutParams(-1, -2))
        side.addView(tabTerms, LinearLayout.LayoutParams(-1, -2))
        var target = tabLand
        fun section(title: String): LinearLayout {
            val box = u.col().apply { background = u.bg(Color.argb(16, 255, 255, 255), 12f, Color.argb(26, 255, 255, 255)); setPadding(u.dp(10), u.dp(9), u.dp(10), u.dp(10)) }
            box.addView(caps(title))
            box.addView(u.space(1, 7))
            target.addView(box, LinearLayout.LayoutParams(-1, -2).apply { setMargins(0, 0, 0, u.dp(10)) })
            return box
        }
        pcInfo = u.text("", 12f, Color.argb(220, 238, 243, 255)).apply { setLineSpacing(u.dp(2).toFloat(), 1f) }
        section("обстановка").addView(pcInfo)
        val ts = section("инструменты")
        val tl = ArrayList<View>()
        for ((t, l, ic) in listOf(Triple("brush", "Кисть", "brush"), Triple("erase", "Ластик", "eraser"), Triple("zone", "Зона", "mouse-pointer-click"), Triple("pan", "Двигать", "move"))) {
            val b = u.button(l, ic) { Native.cmd("pctool", 0, 0, t); refreshUi() }
            pcTools[t] = b
            tl.add(b)
        }
        val tools = u.buttonRows(tl, gap = 4)
        ts.addView(tools)
        val sb = SeekBar(this).apply { max = 13; progress = 3; setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            override fun onProgressChanged(s: SeekBar?, p: Int, f: Boolean) { Native.cmd("pcbr", (p + 1).toLong(), 0, "") }
            override fun onStartTrackingTouch(s: SeekBar?) {}
            override fun onStopTrackingTouch(s: SeekBar?) {}
        }) }
        ts.addView(u.row(u.text("Размер кисти", 12f, C.MUT), sb.apply { layoutParams = LinearLayout.LayoutParams(0, -2, 1f) }, gap = 6).apply { setPadding(u.dp(2), u.dp(6), 0, u.dp(4)) })
        ts.addView(u.buttonRows(listOf(u.button("Выбрать всё", "check-check") { Native.cmd("pcall", 1, 0, ""); refreshUi() },
            u.button("Снять", "x") { Native.cmd("pcall", 0, 0, ""); refreshUi() }), gap = 4))
        val ss = section("выделенное")
        pcName = EditText(this).apply {
            hint = "Название нового региона"; setHintTextColor(C.MUT); setTextColor(C.TXT); textSize = 13.5f
            background = u.bg(Color.argb(90, 0, 0, 0), 9f, Color.argb(30, 255, 255, 255)); isSingleLine = true
            setPadding(u.dp(10), u.dp(8), u.dp(10), u.dp(8))
        }
        ss.addView(pcName, LinearLayout.LayoutParams(-1, -2))
        ss.addView(u.button("Новый регион", "plus") { Native.cmd("pcitem", 0, -1, pcName?.text.toString()); pcName?.setText(""); hideKeyboard(); refreshUi() }, LinearLayout.LayoutParams(-1, -2).apply { setMargins(0, u.dp(6), 0, u.dp(10)) })
        pcSpinner = Spinner(this).apply { background = u.bg(Color.argb(90, 0, 0, 0), 9f, Color.argb(30, 255, 255, 255)) }
        ss.addView(pcSpinner, LinearLayout.LayoutParams(-1, u.dp(40)))
        ss.addView(u.button("Присоединить к региону", "link") {
            val pos = pcSpinner?.selectedItemPosition ?: -1
            val r = if (pos >= 0 && pos < pcRegs.length()) pcRegs.getJSONArray(pos).getLong(0) else -1L
            Native.cmd("pcitem", 1, r, ""); refreshUi()
        }, LinearLayout.LayoutParams(-1, -2).apply { setMargins(0, u.dp(6), 0, 0) })
        ss.addView(u.button("Буферная зона", "shield") { Native.cmd("pcitem", 2, -1, ""); refreshUi() }, LinearLayout.LayoutParams(-1, -2).apply { setMargins(0, u.dp(6), 0, 0) })
        ss.addView(u.text("Буферная зона остаётся за противником, но войска туда входить не могут. Новая война с ним её отменяет.", 10.5f, C.MUT).apply { setPadding(u.dp(2), u.dp(5), u.dp(2), 0) })
        // puppet
        target = tabTerms
        val ps = section("марионетка")
        pcPupT = u.text("Сделать марионеткой", 13.5f, C.TXT, true)
        pcPupBtn = u.row(u.icon("crown", C.GOLD, 16), pcPupT!!, gap = 8).apply {
            gravity = Gravity.CENTER; setPadding(u.dp(10), u.dp(9), u.dp(10), u.dp(9))
            background = u.bg(Color.argb(18, 255, 255, 255), 10f, Color.TRANSPARENT)
            setOnClickListener { Native.cmd("pcpup", if (tag == true) 0 else 1, 0, ""); refreshUi() }
        }
        ps.addView(pcPupBtn, LinearLayout.LayoutParams(-1, -2))
        ps.addView(u.text("Остаток страны станет вашей марионеткой: союзник, платит дань 20% дохода, войну ей объявить нельзя.", 10.5f, C.MUT).apply { setPadding(u.dp(2), u.dp(5), u.dp(2), 0) })
        // reparations
        val rp = section("репарации")
        val green = Color.rgb(63, 208, 122)
        val gold = Color.rgb(242, 193, 78)
        // total of the treaty: big figure + term, or a hint when nothing is demanded
        pcRepT = u.text("", 18f, C.TXT, true)
        pcRepSub = u.text("", 11.5f, C.MUT)
        rp.addView(u.col().apply {
            background = u.bg(Color.argb(70, 0, 0, 0), 10f, Color.argb(26, 255, 255, 255))
            setPadding(u.dp(12), u.dp(9), u.dp(12), u.dp(10))
            addView(u.text("ИТОГО К ВЫПЛАТЕ", 9.5f, C.MUT, true).apply { letterSpacing = 0.08f })
            addView(u.space(1, 3))
            addView(pcRepT)
            addView(u.space(1, 2))
            addView(pcRepSub)
        }, LinearLayout.LayoutParams(-1, -2))
        // one slider: title on the left, live value chip on the right, scale ends under the track
        fun repBar(max: Int, col: Int): SeekBar = SeekBar(this).apply {
            this.max = max
            val track = GradientDrawable().apply { cornerRadius = u.dp(4).toFloat(); setColor(Color.argb(40, 255, 255, 255)); setSize(-1, u.dp(8)) }
            val fill = GradientDrawable(GradientDrawable.Orientation.LEFT_RIGHT, intArrayOf(Color.argb(200, Color.red(col), Color.green(col), Color.blue(col)), col)).apply { cornerRadius = u.dp(4).toFloat(); setSize(-1, u.dp(8)) }
            progressDrawable = android.graphics.drawable.LayerDrawable(arrayOf(track, android.graphics.drawable.ClipDrawable(fill, Gravity.START, android.graphics.drawable.ClipDrawable.HORIZONTAL))).apply {
                setId(0, android.R.id.background); setId(1, android.R.id.progress)
            }
            thumb = GradientDrawable().apply { shape = GradientDrawable.OVAL; setColor(Color.WHITE); setStroke(u.dp(4), col); setSize(u.dp(22), u.dp(22)) }
            splitTrack = false
            if (android.os.Build.VERSION.SDK_INT >= 29) { minHeight = u.dp(8); maxHeight = u.dp(8) }
            setPadding(u.dp(11), u.dp(10), u.dp(11), u.dp(10))
            background = null
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(sb: SeekBar?, p: Int, f: Boolean) {
                    pcRepShow()
                    if (f) { Native.cmd("pcrep", (pcRepAmt?.progress ?: 0).toLong(), ((pcRepMon?.progress ?: 5) + 1).toLong(), ""); requestRefresh() }
                }
                override fun onStartTrackingTouch(sb: SeekBar?) { pcRepTouch = true }
                override fun onStopTrackingTouch(sb: SeekBar?) { pcRepTouch = false; refreshUi() }
            })
        }
        fun chip(col: Int): TextView = u.text("", 12.5f, col, true).apply {
            background = u.bg(Color.argb(38, Color.red(col), Color.green(col), Color.blue(col)), 8f, Color.argb(110, Color.red(col), Color.green(col), Color.blue(col)))
            setPadding(u.dp(8), u.dp(3), u.dp(8), u.dp(3))
        }
        fun slider(title: String, bar: SeekBar, value: TextView, lo: TextView, hi: TextView) {
            rp.addView(u.space(1, 12))
            val head = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL }
            head.addView(u.text(title, 12.5f, Color.argb(225, 238, 243, 255), true), LinearLayout.LayoutParams(0, -2, 1f))
            head.addView(value, LinearLayout.LayoutParams(-2, -2))
            rp.addView(head, LinearLayout.LayoutParams(-1, -2))
            rp.addView(bar, LinearLayout.LayoutParams(-1, -2).apply { setMargins(-u.dp(11), u.dp(2), -u.dp(11), 0) })
            val sc = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
            sc.addView(lo, LinearLayout.LayoutParams(0, -2, 1f))
            sc.addView(hi.apply { gravity = Gravity.END }, LinearLayout.LayoutParams(0, -2, 1f))
            rp.addView(sc, LinearLayout.LayoutParams(-1, -2))
        }
        pcRepAmt = repBar(10, green); pcRepMon = repBar(23, gold)
        pcRepAmtV = chip(green); pcRepMonV = chip(gold)
        pcRepAmtHi = u.text("", 10f, C.MUT)
        slider("Сумма в месяц", pcRepAmt!!, pcRepAmtV!!, u.text("нет", 10f, C.MUT), pcRepAmtHi!!)
        slider("Срок выплаты", pcRepMon!!, pcRepMonV!!, u.text("1 мес.", 10f, C.MUT), u.text(term(24), 10f, C.MUT))
        rp.addView(u.text("Максимум — половина месячного дохода противника. Чем больше требуете, тем труднее ему согласиться.", 10.5f, C.MUT).apply { setPadding(u.dp(2), u.dp(8), u.dp(2), 0) })
        pcItems = u.col()
        section("условия договора").addView(pcItems)
        selTab(pcTab)
        pcSignBtn = u.row(u.icon("pen-line", C.TXT, 18), u.text("Подписать мир", 14.5f, C.TXT, true), gap = 8).apply {
            gravity = Gravity.CENTER
            background = u.bg(Color.rgb(36, 128, 74), 12f, Color.argb(90, 140, 255, 180))
            contentDescription = "pcsign"
            setOnClickListener { Native.cmd("pcsign", 0, 0, ""); lastPc = ""; refreshUi(); save() }
        }
        side.addView(pcSignBtn, LinearLayout.LayoutParams(-1, u.dp(46)).apply { setMargins(0, u.dp(2), 0, u.dp(6)) })
        side.addView(u.text("Отмена", 13f, C.MUT, true).apply {
            gravity = Gravity.CENTER; setPadding(0, u.dp(8), 0, u.dp(8))
            setOnClickListener { Native.cmd("pcclose", 0, 0, ""); lastPc = ""; refreshUi() }
        }, LinearLayout.LayoutParams(-1, -2))
        pcSide = side
        // transparent area over the map: the GL view below receives touches
        root.addView(v, FrameLayout.LayoutParams(-1, -1))
        v.post { Native.pcRect(0f, u.dp(44).toFloat(), (root.width - sideW).toFloat(), (root.height - u.dp(44)).toFloat()) }
        // let touches on the map area fall through to the GL view
        v.isClickable = false
        pcView = v
    }
    // the enemy's terms (it is winning): what it takes is drawn on the map; accept, or refuse while the balance allows
    private fun buildPcInc(pc: JSONObject, inc: JSONObject) {
        panel.visibility = View.GONE; seaCard.visibility = View.GONE; ftb.visibility = View.GONE; hud.visibility = View.GONE; tbox.visibility = View.GONE; warBtn.visibility = View.GONE; mmBox.visibility = View.GONE
        val orange = Color.rgb(255, 145, 30)
        val red = Color.rgb(226, 72, 64)
        val blue = Color.rgb(74, 132, 238)
        val total = inc.optBoolean("total")
        val can = inc.optBoolean("can_refuse")
        val share = inc.optDouble("share", 0.5).toFloat().coerceIn(0f, 1f)
        val need = Math.round(inc.optDouble("need", 0.3) * 100)
        val v = FrameLayout(this)
        val bar = u.row(u.icon("swords", red, 18), u.text(if (total) "Капитуляция" else "Условия мира", 15f, C.TXT, true), u.space(14, 1),
            u.row(u.flag(pc.optString("xFlag"), 26, 18), u.text(pc.optString("xName"), 13.5f, C.TXT, true), gap = 6).apply { background = u.bg(Color.argb(22, 255, 255, 255), 10f, Color.TRANSPARENT); setPadding(u.dp(8), u.dp(4), u.dp(10), u.dp(4)) },
            u.text("требует от", 12.5f, C.MUT),
            u.row(u.flag(pc.optString("meFlag"), 26, 18), u.text(pc.optString("meName"), 13.5f, C.TXT, true), gap = 6).apply { background = u.bg(Color.argb(22, 255, 255, 255), 10f, Color.TRANSPARENT); setPadding(u.dp(8), u.dp(4), u.dp(10), u.dp(4)) },
            gap = 8).apply {
            background = GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, intArrayOf(Color.rgb(16, 24, 42), Color.rgb(11, 17, 31)))
            setPadding(u.dp(14), u.dp(6), u.dp(14), u.dp(6))
        }
        v.addView(bar, FrameLayout.LayoutParams(-1, u.dp(44), Gravity.TOP))
        val sideW = minOf(u.dp(320), (root.width * 0.42).toInt())
        val side = u.col().apply { setPadding(u.dp(12), u.dp(12), u.dp(12), u.dp(14)) }
        val sc = ScrollView(this).apply { addView(side); background = GradientDrawable(GradientDrawable.Orientation.LEFT_RIGHT, intArrayOf(Color.rgb(13, 20, 36), Color.rgb(16, 25, 44))) }
        v.addView(sc, FrameLayout.LayoutParams(sideW, -1, Gravity.END).apply { topMargin = u.dp(44) })
        v.addView(View(this).apply { setBackgroundColor(Color.argb(40, 140, 170, 220)) }, FrameLayout.LayoutParams(u.dp(1), -1, Gravity.END).apply { topMargin = u.dp(44); rightMargin = sideW })
        fun caps(t: String) = u.text(t.uppercase(), 10f, C.MUT, true).apply { letterSpacing = 0.08f }
        fun section(title: String): LinearLayout {
            val box = u.col().apply { background = u.bg(Color.argb(16, 255, 255, 255), 12f, Color.argb(26, 255, 255, 255)); setPadding(u.dp(10), u.dp(9), u.dp(10), u.dp(10)) }
            box.addView(caps(title))
            box.addView(u.space(1, 7))
            side.addView(box, LinearLayout.LayoutParams(-1, -2).apply { setMargins(0, 0, 0, u.dp(10)) })
            return box
        }
        // balance of the war: ours against theirs, and whether that is enough to say no
        val bs = section("перевес в войне")
        val pr = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.BOTTOM }
        pr.addView(u.row(u.flag(pc.optString("meFlag"), 20, 14), u.text("${Math.round(share * 100)}%", 15f, blue, true), gap = 6), LinearLayout.LayoutParams(0, -2, 1f))
        pr.addView(u.row(u.text("${Math.round((1 - share) * 100)}%", 15f, red, true), u.flag(pc.optString("xFlag"), 20, 14), gap = 6).apply { gravity = Gravity.END or Gravity.CENTER_VERTICAL }, LinearLayout.LayoutParams(0, -2, 1f))
        bs.addView(pr, LinearLayout.LayoutParams(-1, -2))
        bs.addView(u.space(1, 6))
        val bb = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; clipToOutline = true; background = u.bg(Color.argb(40, 255, 255, 255), 5f, Color.TRANSPARENT) }
        if (share > 0f) bb.addView(View(this).apply { setBackgroundColor(blue) }, LinearLayout.LayoutParams(0, u.dp(8), share))
        if (share > 0f && share < 1f) bb.addView(View(this).apply { setBackgroundColor(Color.rgb(15, 22, 38)) }, LinearLayout.LayoutParams(u.dp(2), u.dp(8)))
        if (share < 1f) bb.addView(View(this).apply { setBackgroundColor(red) }, LinearLayout.LayoutParams(0, u.dp(8), 1f - share))
        bs.addView(bb, LinearLayout.LayoutParams(-1, u.dp(8)))
        val verdict = when {
            total -> "Ваша страна капитулировала — условия придётся принять."
            can -> "Перевес ${Math.round(share * 100)}% — можно отвергнуть условия и продолжить войну."
            else -> "Перевес всего ${Math.round(share * 100)}% (нужно от $need%) — отказаться нельзя."
        }
        bs.addView(u.text(verdict, 12f, if (can) C.GOOD else C.GOLD).apply { setPadding(0, u.dp(8), 0, 0); setLineSpacing(u.dp(2).toFloat(), 1f) })
        // map legend
        val lg = section("на карте")
        lg.addView(u.row(View(this).apply { background = u.bg(orange, 3f, Color.TRANSPARENT); layoutParams = LinearLayout.LayoutParams(u.dp(12), u.dp(12)) },
            u.text("Земли, которые отходят: ${pc.optString("xName")}", 12.5f, C.TXT), gap = 8))
        lg.addView(u.text("Регионов целиком: ${inc.optInt("regs")} · частей по линии фронта: ${inc.optInt("parts")}", 11.5f, C.MUT).apply { setPadding(0, u.dp(6), 0, 0) })
        // the demands themselves
        val ts = section("требования")
        val terms = inc.optJSONArray("terms") ?: JSONArray()
        for (i in 0 until terms.length()) {
            val t = terms.getString(i)
            val col = if (t.startsWith("Репарации")) C.GOOD else if (t.startsWith("Демилитар")) Color.rgb(200, 205, 216) else orange
            ts.addView(u.row(View(this).apply { background = u.bg(col, 3f, Color.TRANSPARENT); layoutParams = LinearLayout.LayoutParams(u.dp(8), u.dp(8)) },
                u.text(t, 12.5f).apply { layoutParams = LinearLayout.LayoutParams(0, -2, 1f) }, gap = 8).apply {
                setPadding(u.dp(8), u.dp(6), u.dp(6), u.dp(6)); background = u.bg(Color.argb(14, 255, 255, 255), 9f, Color.TRANSPARENT)
                layoutParams = LinearLayout.LayoutParams(-1, -2).apply { setMargins(0, if (i > 0) u.dp(4) else 0, 0, 0) }
            })
        }
        side.addView(u.row(u.icon("pen-line", C.TXT, 18), u.text("Принять условия", 14.5f, C.TXT, true), gap = 8).apply {
            gravity = Gravity.CENTER
            background = u.bg(Color.rgb(150, 70, 30), 12f, Color.argb(110, 255, 160, 90))
            setOnClickListener { Native.cmd("pcsign", 0, 0, ""); lastPc = ""; refreshUi(); save() }
        }, LinearLayout.LayoutParams(-1, u.dp(46)).apply { setMargins(0, u.dp(2), 0, u.dp(8)) })
        side.addView(u.row(u.icon("swords", if (can) C.TXT else C.MUT, 18), u.text("Отказаться и воевать дальше", 14f, if (can) C.TXT else C.MUT, true), gap = 8).apply {
            gravity = Gravity.CENTER
            background = u.bg(if (can) Color.rgb(40, 74, 140) else Color.argb(18, 255, 255, 255), 12f, if (can) Color.argb(110, 120, 170, 255) else Color.TRANSPARENT)
            alpha = if (can) 1f else 0.55f
            setOnClickListener { Native.cmd("pcclose", 0, 0, ""); lastPc = ""; refreshUi() }
        }, LinearLayout.LayoutParams(-1, u.dp(46)))
        if (!can) side.addView(u.text(if (total) "Капитуляция: отказ невозможен" else "Отказ станет возможен при перевесе от $need%", 11f, C.MUT).apply { gravity = Gravity.CENTER; setPadding(0, u.dp(6), 0, 0) }, LinearLayout.LayoutParams(-1, -2))
        pcSide = side
        root.addView(v, FrameLayout.LayoutParams(-1, -1))
        v.post { Native.pcRect(0f, u.dp(44).toFloat(), (root.width - sideW).toFloat(), (root.height - u.dp(44)).toFloat()) }
        v.isClickable = false
        pcView = v
    }
    private fun closePcView() {
        pcView?.let { root.removeView(it) }; pcView = null; pcTools.clear(); lastPc = ""
        map.pcMode = false; map.pcPan = false
        lastPanel = "?"; lastFtb = "?"
        hideKeyboard()
        refreshUi()
    }

    // ---------------- lifecycle ----------------
    private fun hideBars() {
        if (android.os.Build.VERSION.SDK_INT >= 30) {
            window.insetsController?.let {
                it.hide(WindowInsets.Type.systemBars())
                it.systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            }
        } else {
            @Suppress("DEPRECATION")
            window.decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_FULLSCREEN or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
        }
    }
    override fun onPause() { save(); map.onPause(); super.onPause() }
    override fun onResume() { super.onResume(); map.onResume(); hideBars() }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        when {
            loanView != null -> closeLoan()
            modal != null -> { if (started || inMenu) closeModal() }
            stateView != null -> closeState()
            setView != null -> (setBack ?: { closeSettings() })()
            inMenu -> {}
            pcView != null -> { Native.cmd("pcclose", 0, 0, ""); refreshUi() }
            panel.visibility == View.VISIBLE || seaCard.visibility == View.VISIBLE -> { Native.cmd("close", 0, 0, ""); refreshUi() }
            started -> menu()
            else -> @Suppress("DEPRECATION") super.onBackPressed()
        }
    }
}
