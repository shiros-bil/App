package com.geopolit.game

import android.util.Log
import android.view.View
import android.widget.ScrollView
import android.view.ViewGroup
import android.widget.TextView
import org.json.JSONArray
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

// In-app UI test (started with `am start --ez autotest true`): drives the real Kotlin views via performClick
// and the GL map via the same Native calls the touch handler uses. Logs "GeoAT" lines; "SHOT <name>" asks
// the host script to take a screenshot (the test then waits so the frame is stable).
class AutoTest(private val a: MainActivity, private val map: MapView) {
    private val tag = "GeoAT"
    private var fails = 0

    private fun log(s: String) = Log.i(tag, s)
    private fun sleep(ms: Long) = Thread.sleep(ms)

    private fun <T> ui(f: () -> T): T {
        var r: T? = null
        val l = CountDownLatch(1)
        a.runOnUiThread { try { r = f() } finally { l.countDown() } }
        l.await(10, TimeUnit.SECONDS)
        @Suppress("UNCHECKED_CAST")
        return r as T
    }
    private fun <T> gl(f: () -> T): T {
        var r: T? = null
        val l = CountDownLatch(1)
        map.queueEvent { try { r = f() } finally { l.countDown() } }
        l.await(10, TimeUnit.SECONDS)
        @Suppress("UNCHECKED_CAST")
        return r as T
    }

    // the host takes the screenshot when it reads the log line, which can lag: wait well past it
    private fun shot(n: String) { sleep(1500); log("SHOT $n"); sleep(9000) }

    private fun find(v: View, t: String): View? = findBy(v) { it == t }
    private fun findBy(v: View, m: (String) -> Boolean): View? {
        if (v.visibility != View.VISIBLE) return null
        if ((v is TextView && m(v.text.toString())) || (v.contentDescription != null && m(v.contentDescription.toString()))) return v
        if (v is ViewGroup) for (i in 0 until v.childCount) findBy(v.getChildAt(i), m)?.let { return it }
        return null
    }
    // the "N выбр." toolbar button toggles select-all; with everything selected a map tap would order a move
    private fun deselect() {
        ui {
            var v = findBy(a.window.decorView) { it.endsWith("выбр.") }
            while (v != null && !v.isClickable) v = v.parent as? View
            v?.performClick()
        }
        log("deselect")
        sleep(700)
    }
    private fun click(t: String): Boolean {
        val ok = ui {
            var v = find(a.window.decorView, t)
            while (v != null && !v.isClickable) v = v.parent as? View
            if (v != null && v.isEnabled) { v.performClick(); true } else false
        }
        log(if (ok) "click '$t' ok" else "FAIL click '$t'")
        if (!ok) fails++
        sleep(700)
        return ok
    }

    private fun natIdx(name: String): Int {
        val arr = JSONArray(Native.nations())
        for (i in 0 until arr.length()) { val o = arr.getJSONObject(i); if (o.getString("n") == name) return o.getInt("i") }
        return -1
    }
    private fun point(nat: Int, mode: Int): FloatArray? {
        val s = gl { Native.cmd("scr", nat.toLong(), mode.toLong(), "") }
        if (s.isEmpty()) return null
        val p = s.split(",")
        return floatArrayOf(p[0].toFloat(), p[1].toFloat())
    }
    private fun tapAt(p: FloatArray) {
        val r = gl { Native.tap(p[0], p[1]) }
        ui { a.onTap(r) }
        sleep(900)
    }
    private fun tapNat(nat: Int, mode: Int, what: String): Boolean {
        val p = point(nat, mode)
        if (p == null) { log("FAIL no point for $what"); fails++; return false }
        log("tap $what at ${p[0]},${p[1]}")
        tapAt(p)
        return true
    }
    private fun closePanel() { ui { Native.cmd("close", 0, 0, ""); a.refreshUi() }; sleep(500) }

    private fun kzPeace(r: String): String? {
        val l = org.json.JSONObject(r).getJSONArray("log")
        for (i in 0 until l.length()) {
            val e = l.getString(i)
            if (e.contains("Казахстан") && (e.contains("Мир") || e.contains("мир") || e.contains("присоединяет"))) return e
        }
        return null
    }
    private fun aiWar() {
        click("speed0")
        var r = gl { Native.cmd("aitest", 0, 0, "ru,kz") }
        for (i in 0 until 6) r = gl { Native.cmd("aitest", 48, 0, "") }
        log("AI after 12 days: $r")
        val o = org.json.JSONObject(r)
        if (o.getInt("divs") < 10 || o.getInt("fronts") < 2 || o.getInt("offensives") < 1) { log("FAIL AI army ${r}"); fails++ }
        val kz = natIdx("Казахстан")
        ui { a.refreshUi() }
        gl { Native.cmd("zoomnat", kz.toLong(), 0, "") }
        gl { Native.cmd("debug", 0, 0, "") }; sleep(2500); shot("16_ai_war"); gl { Native.cmd("debug", 0, 0, "") }
        for (i in 0 until 40) {
            r = gl { Native.cmd("aitest", 48, 0, "") }
            if (kzPeace(r) != null) break
        }
        log("AI after peace: $r")
        val pc = kzPeace(r)
        if (pc == null) { log("FAIL no AI peace") ; fails++ } else log("AI treaty: $pc")
        ui { a.refreshUi() }
        sleep(2500); shot("17_ai_peace")
    }

    fun run() {
        try {
            log("START")
            for (i in 0 until 120) { if (ui { find(a.window.decorView, "Китай") != null }) break; sleep(500) }
            shot("01_pick")
            click("Китай"); sleep(1500); shot("02_confirm")
            click("Играть"); sleep(3500); shot("03_game")
            val cn = natIdx("Китай"); val mn = natIdx("Монголия")
            log("nations cn=$cn mn=$mn")
            // map modes under the minimap: the second row ("•••"), UN, disputed land, resources and a region's reserves
            click("mapmode_more"); click("mapmode_4"); sleep(1500); shot("03b_map_un")
            click("mapmode_5"); sleep(1500); shot("03c_map_disputed")
            click("mapmode_6"); sleep(1500); shot("03d_map_resources")
            tapNat(cn, 0, "resources panel"); shot("03e_res_panel"); closePanel()
            click("mapmode_7"); sleep(1500); shot("03e2_map_econ_unions")
            click("mapmode_8"); sleep(1500); shot("03e3_map_mil_unions")
            click("mapmode_0"); click("mapmode_more"); sleep(800)
            // the state screen (the big flag): economy, then diplomacy
            click("myflag"); sleep(1500); shot("03f_state_overview")
            click("statetab_economy"); sleep(1000); shot("03f1_econ_overview")
            click("econsub_1"); sleep(1000); shot("03f2_econ_taxes")
            // a tax tile opens the editor
            click("btax_5"); sleep(800); shot("03f2b_tax_editor"); click("editor_plus"); click("editor_apply"); sleep(1000)
            click("econsub_2"); sleep(1000); shot("03f3_econ_spending")
            click("econsub_3"); sleep(1000); shot("03f4_econ_social")
            click("bsoc_0"); sleep(800); shot("03f4a_pension_editor"); click("editor_cur"); click("editor_apply"); sleep(800)
            click("econsub_4"); sleep(1000); shot("03f4b_econ_budget")
            click("econsub_5"); sleep(1000); shot("03f5_econ_forecast")
            click("econsub_0"); click("statetab_population"); sleep(1000); shot("03f6_population")
            click("statetab_diplomacy"); sleep(1000); shot("03g_state_diplomacy")
            // unions: the economic ones, one opened, the military ones
            click("statetab_unions"); sleep(1000); shot("03h_unions")
            click("union_0_open"); sleep(1000); shot("03h2_union_open")
            click("unionkind_1"); sleep(1000); shot("03h3_unions_mil")
            ui { a.onBackPressed() }; sleep(800)
            // divisions from the own region panel
            tapNat(cn, 0, "own region"); shot("04_panel")
            click("Тест: +10 дивизий"); click("Тест: +10 дивизий"); sleep(800); shot("05_divs")
            closePanel()
            // war with Mongolia from its panel
            tapNat(mn, 0, "Mongolia"); shot("06_mongolia")
            ui { var v = find(a.window.decorView, "Объявить войну"); while (v != null && v !is ScrollView) v = v.parent as? View; (v as? ScrollView)?.fullScroll(View.FOCUS_DOWN) }
            sleep(2500); shot("06b_buttons")
            click("Объявить войну"); closePanel()
            // front: one short touch on Mongolia in front mode
            click("Фронт")
            point(mn, 0)?.let { p -> gl { Native.drawTouch(0, p[0], p[1]); Native.drawTouch(2, p[0], p[1]) }; ui { a.refreshUi() } }
            click("speed3"); sleep(10000); shot("07_front")
            // selected front: handles on its ends and one small action line
            click("speed0"); gl { Native.cmd("fpick", 0, 0, "") }; ui { a.refreshUi() }; sleep(6000); shot("07b_front_sel")
            click("fsel"); click("speed3")
            // plan: a line drawn across Mongolia
            click("План")
            point(mn, 0)?.let { p ->
                val x0 = p[0] - a.resources.displayMetrics.widthPixels * 0.18f
                val x1 = p[0] + a.resources.displayMetrics.widthPixels * 0.18f
                val y = p[1] - a.resources.displayMetrics.heightPixels * 0.04f
                gl {
                    Native.drawTouch(0, x0, y)
                    for (i in 1..30) Native.drawTouch(1, x0 + (x1 - x0) * i / 30f, y)
                    Native.drawTouch(2, x1, y)
                }
                ui { a.refreshUi() }
            }
            sleep(800); shot("08_plan")
            click("Наступать"); sleep(25000); shot("09_offensive")
            click("Отладка"); sleep(1500); shot("10_debug"); click("Отладка")
            click("speed0"); sleep(800)
            // conflict window from the flame indicator
            click("wars"); sleep(22000); shot("10b_wars"); click("close")
            deselect()
            // occupied zone panel (if a free spot exists), otherwise any Mongolian region; then the peace conference
            if (point(mn, 1) != null) { tapNat(mn, 1, "occupied zone"); shot("11_zone") } else { tapNat(mn, 0, "Mongolia (peace)"); shot("11_zone") }
            if (!click("Мирная конференция")) { closePanel(); tapNat(mn, 0, "Mongolia (peace)"); click("Мирная конференция") }
            sleep(2500); shot("12_peace")
            click("Выбрать всё"); sleep(1500); shot("13_selected")
            // treaty terms: puppet and reparations (scroll the side panel to them)
            click("Условия"); click("Сделать марионеткой"); sleep(1500)
            ui { var v = find(a.window.decorView, "репарации".uppercase()); while (v != null && v !is ScrollView) v = v.parent as? View; (v as? ScrollView)?.fullScroll(View.FOCUS_DOWN) }
            sleep(3000); shot("13b_terms")
            click("Подписать мир"); sleep(3000); shot("14_signed")
            // the enemy may turn the terms down (it only signs what the war has earned): then the conference is left
            if (ui { find(a.window.decorView, "Подписать мир") != null }) { log("terms refused by the AI"); click("Отмена") }
            click("income"); sleep(15000); shot("14b_income"); click("close")
            // computer nations at war in the real app: Russia attacks Kazakhstan; the AI must field divisions,
            // several fronts and offensives, and end the war with a treaty
            aiWar()
            click("menu"); click("Сохранить"); sleep(1000)
            log("DONE fails=$fails")
        } catch (t: Throwable) {
            log("FAIL exception ${t}")
            log("DONE fails=${fails + 1}")
        }
    }
}
