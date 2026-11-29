package com.geopolit.game

import android.content.SharedPreferences
import org.json.JSONObject
import java.io.File

// Save slots in <files>/saves: <id>.json (game state from the core) + <id>.meta (country, flag, game date,
// kind, time written). Kinds: "quick" — the session save written on exit/pause (what "Continue" usually
// loads), "auto" — periodic autosaves in rotating slots auto1..autoN, "manual" — saves made from the menu.
class Saves(private val dir: File, private val prefs: SharedPreferences) {
    class Entry(val id: String, val file: File, val meta: JSONObject) {
        val time get() = meta.optLong("ts", file.lastModified())
        val kind get() = meta.optString("kind", "manual")
    }

    init {
        dir.mkdirs()
    }

    // an old single save.json becomes the session save
    fun migrate(old: File) {
        if (!old.exists()) return
        val f = File(dir, "quick.json")
        if (!f.exists()) old.copyTo(f, true)
        if (!File(dir, "quick.meta").exists()) File(dir, "quick.meta").writeText(JSONObject().put("kind", "quick").put("ts", old.lastModified()).toString())
        old.delete()
    }

    fun list(): List<Entry> = (dir.listFiles() ?: emptyArray())
        .filter { it.name.endsWith(".json") && it.length() > 10 }
        .map { f ->
            val id = f.name.removeSuffix(".json")
            val m = try { JSONObject(File(dir, "$id.meta").readText()) } catch (_: Throwable) { JSONObject() }
            Entry(id, f, m)
        }
        .sortedByDescending { it.time }

    fun latest(): Entry? = list().firstOrNull()

    fun write(id: String, kind: String, data: String, meta: JSONObject) {
        if (data.length <= 10) return
        val tmp = File(dir, "$id.tmp")
        tmp.writeText(data)
        tmp.renameTo(File(dir, "$id.json"))
        File(dir, "$id.meta").writeText(JSONObject(meta.toString()).put("kind", kind).put("ts", System.currentTimeMillis()).toString())
    }

    // refresh the label of a slot without touching its data (e.g. after migrating an old save)
    fun relabel(e: Entry, meta: JSONObject) {
        File(dir, "${e.id}.meta").writeText(JSONObject(meta.toString()).put("kind", e.kind).put("ts", e.time).toString())
    }

    fun delete(id: String) {
        File(dir, "$id.json").delete()
        File(dir, "$id.meta").delete()
    }

    // ---- autosave settings ----
    var interval: Int
        get() = prefs.getInt("autosave_interval", 2)
        set(v) = prefs.edit().putInt("autosave_interval", v).apply()
    var keep: Int
        get() = prefs.getInt("autosave_keep", 3)
        set(v) = prefs.edit().putInt("autosave_keep", v).apply()

    // period number of a game date for the current interval (an autosave is due when it changes)
    fun period(m: JSONObject): Long {
        val y = m.optLong("y"); val mo = m.optLong("m"); val day = m.optLong("day")
        return when (interval) {
            1 -> day / 7
            2 -> y * 12 + mo
            3 -> (y * 12 + mo) / 3
            4 -> (y * 12 + mo) / 6
            5 -> y
            else -> -1
        }
    }

    // drop autosave slots above the current limit (right after the limit is lowered)
    fun prune() { for (i in keep.coerceIn(1, 10) + 1..10) delete("auto$i") }

    // next autosave slot: a free one, else the oldest; slots above the limit are dropped
    fun autoSlot(): String {
        val n = keep.coerceIn(1, 10)
        for (i in n + 1..10) delete("auto$i")
        var best = "auto1"; var bt = Long.MAX_VALUE
        for (i in 1..n) {
            val f = File(dir, "auto$i.json")
            if (!f.exists()) return "auto$i"
            val t = try { JSONObject(File(dir, "auto$i.meta").readText()).optLong("ts", f.lastModified()) } catch (_: Throwable) { f.lastModified() }
            if (t < bt) { bt = t; best = "auto$i" }
        }
        return best
    }

    companion object {
        val INTERVALS = listOf("Выключено", "Каждую неделю", "Каждый месяц", "Каждые 3 месяца", "Каждые полгода", "Каждый год")
        val KEEP = listOf(1, 3, 5, 10)
        fun kindName(k: String) = when (k) { "quick" -> "Последняя сессия"; "auto" -> "Автосохранение"; else -> "Сохранение" }
    }
}
