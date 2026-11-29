package com.geopolit.game

import android.content.SharedPreferences
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import java.util.zip.ZipInputStream

// Extra content downloaded from the official sources and converted on the device by the core:
//  relief  — AWS Terrain Tiles (terrarium PNG, zoom 5): s3.amazonaws.com/elevation-tiles-prod
//  places  — GeoNames cities500 (all settlements over 500 people): download.geonames.org
//  bld     — Microsoft Global ML Building Footprints, per country: minedbuildings.z5.web.core.windows.net
// A finished download asks for a restart; after it the pack can be switched on/off or deleted.
class Content(private val dir: File, private val prefs: SharedPreferences) {
    class Job(val id: String) {
        val done = AtomicLong(0)
        @Volatile var total = 0L
        @Volatile var speed = 0.0
        @Volatile var stage = "Подготовка…"
        // 0 running, 1 finished, 2 failed, 3 cancelled
        @Volatile var state = 0
        @Volatile var err = ""
        val cancel = AtomicBoolean(false)
    }
    class Link(val country: String, val quadkey: String, val url: String, val size: Long)

    @Volatile var job: Job? = null
    // packs installed in this run of the game (they need a restart before they can be switched on)
    val fresh = HashSet<String>()
    @Volatile var links: List<Link>? = null
    @Volatile var linksErr = ""
    @Volatile var placesSize = 0L

    val bldDir get() = File(dir, "bld")
    val reliefFile get() = File(dir, "relief.rlf")
    val placesFile get() = File(dir, "places.bin")

    init { dir.mkdirs() }

    fun installed(id: String) = when (id) {
        "relief" -> reliefFile.exists()
        "places" -> placesFile.exists()
        else -> bldCountries().isNotEmpty()
    }
    fun enabled(id: String) = installed(id) && prefs.getBoolean("on_$id", true)
    fun setEnabled(id: String, on: Boolean) = prefs.edit().putBoolean("on_$id", on).apply()
    fun bldCountries(): Set<String> = prefs.getStringSet("bld_countries", emptySet()) ?: emptySet()
    fun diskSize(id: String): Long = when (id) {
        "relief" -> reliefFile.length()
        "places" -> placesFile.length()
        else -> (bldDir.listFiles() ?: emptyArray()).sumOf { it.length() }
    }

    // what the core should show (called at start and after toggles)
    fun apply() {
        Native.cmd("relief", 0, 0, if (enabled("relief")) reliefFile.absolutePath else "")
        Native.cmd("places", 0, 0, if (enabled("places")) placesFile.absolutePath else "")
        Native.cmd("bld", 0, 0, if (enabled("bld")) bldDir.absolutePath else "")
    }

    fun delete(id: String) {
        when (id) {
            "relief" -> reliefFile.delete()
            "places" -> placesFile.delete()
            else -> { bldDir.deleteRecursively(); prefs.edit().putStringSet("bld_countries", emptySet()).apply() }
        }
        fresh.remove(id)
        apply()
    }
    fun deleteCountry(c: String) {
        val lst = File(bldDir, "$c.list")
        val mine = lst.takeIf { it.exists() }?.readLines()?.toSet() ?: emptySet()
        // a quadkey can be shared by two countries: keep it if another installed country lists it
        val others = bldCountries().filter { it != c }.flatMap { File(bldDir, "$it.list").takeIf { f -> f.exists() }?.readLines() ?: emptyList() }.toSet()
        for (q in mine) if (q !in others) File(bldDir, "$q.bld").delete()
        lst.delete()
        prefs.edit().putStringSet("bld_countries", bldCountries() - c).apply()
        apply()
    }

    // ---------------- HTTP ----------------
    private fun open(url: String): HttpURLConnection {
        var u = url
        repeat(5) {
            val c = URL(u).openConnection() as HttpURLConnection
            c.connectTimeout = 20000; c.readTimeout = 60000
            c.instanceFollowRedirects = false
            c.setRequestProperty("User-Agent", "GeoPolit")
            val code = c.responseCode
            if (code in 300..399) { u = URL(URL(u), c.getHeaderField("Location")).toString(); c.disconnect(); return@repeat }
            if (code != 200) { c.disconnect(); throw Exception("HTTP $code") }
            return c
        }
        throw Exception("too many redirects")
    }
    fun headSize(url: String): Long = try {
        val c = URL(url).openConnection() as HttpURLConnection
        c.requestMethod = "HEAD"; c.connectTimeout = 15000; c.readTimeout = 15000
        val n = c.getHeaderField("Content-Length")?.toLongOrNull() ?: 0L
        c.disconnect(); n
    } catch (_: Throwable) { 0L }

    private fun download(url: String, dst: File, j: Job) {
        var last: Throwable? = null
        for (attempt in 0 until 4) {
            if (j.cancel.get()) throw InterruptedException()
            val before = j.done.get()
            try {
                val c = open(url)
                val tmp = File(dst.path + ".part")
                c.inputStream.use { inp ->
                    tmp.outputStream().use { out ->
                        val buf = ByteArray(1 shl 16)
                        while (true) {
                            if (j.cancel.get()) throw InterruptedException()
                            val n = inp.read(buf)
                            if (n < 0) break
                            out.write(buf, 0, n)
                            j.done.addAndGet(n.toLong())
                        }
                    }
                }
                c.disconnect()
                tmp.renameTo(dst)
                return
            } catch (e: InterruptedException) { throw e } catch (e: Throwable) {
                last = e
                j.done.set(before)
                Thread.sleep(1500L * (attempt + 1))
            }
        }
        throw last ?: Exception("download failed")
    }

    // speed meter: bytes over the last couple of seconds
    private fun meter(j: Job) = Thread {
        var lastB = j.done.get(); var lastT = System.nanoTime()
        while (j.state == 0) {
            Thread.sleep(500)
            val b = j.done.get(); val t = System.nanoTime()
            val inst = (b - lastB) / ((t - lastT) / 1e9)
            j.speed = if (j.speed == 0.0) inst else j.speed * 0.7 + inst * 0.3
            lastB = b; lastT = t
        }
    }.apply { isDaemon = true; start() }

    private fun run(id: String, body: (Job) -> Unit): Job? {
        if (job?.state == 0) return null
        val j = Job(id)
        job = j
        Thread {
            meter(j)
            try {
                body(j)
                j.state = 1
                fresh.add(id)
            } catch (e: InterruptedException) { j.state = 3 } catch (e: Throwable) { j.err = e.message ?: e.toString(); j.state = 2 }
        }.start()
        return j
    }

    // ---------------- packs ----------------
    fun startRelief() = run("relief") { j ->
        val n = 32
        val tiles = File(dir, "relief_tiles").apply { mkdirs() }
        j.total = 64_600_000L
        j.stage = "Скачивание рельефа"
        val pool = Executors.newFixedThreadPool(6)
        val fail = AtomicBoolean(false)
        var err: Throwable? = null
        for (x in 0 until n) for (y in 0 until n) pool.execute {
            if (fail.get() || j.cancel.get()) return@execute
            val f = File(tiles, "${x}_$y.png")
            if (f.exists() && f.length() > 0) { j.done.addAndGet(f.length()); return@execute }
            try { download("https://s3.amazonaws.com/elevation-tiles-prod/terrarium/5/$x/$y.png", f, j) } catch (e: Throwable) { if (e !is InterruptedException) err = e; fail.set(true) }
        }
        pool.shutdown()
        while (!pool.awaitTermination(200, TimeUnit.MILLISECONDS)) {}
        if (j.cancel.get()) throw InterruptedException()
        if (fail.get()) throw err ?: Exception("download failed")
        j.stage = "Обработка рельефа"
        val r = Native.convert("relief", tiles.absolutePath, reliefFile.absolutePath, "")
        if (!r.startsWith("ok")) throw Exception(r)
        tiles.deleteRecursively()
    }

    fun startPlaces() = run("places") { j ->
        val url = "https://download.geonames.org/export/dump/cities500.zip"
        j.total = headSize(url).takeIf { it > 0 } ?: 14_000_000L
        j.stage = "Скачивание городов и посёлков"
        val zip = File(dir, "cities500.zip")
        download(url, zip, j)
        j.stage = "Обработка"
        val txt = File(dir, "cities500.txt")
        ZipInputStream(zip.inputStream()).use { z ->
            while (true) {
                val e = z.nextEntry ?: break
                if (e.name.endsWith(".txt")) { txt.outputStream().use { z.copyTo(it) }; break }
            }
        }
        val r = Native.convert("places", txt.absolutePath, placesFile.absolutePath, "")
        zip.delete(); txt.delete()
        if (!r.startsWith("ok")) throw Exception(r)
    }

    fun loadLinks(done: () -> Unit) {
        if (links != null) { done(); return }
        Thread {
            try {
                val c = open("https://minedbuildings.z5.web.core.windows.net/global-buildings/dataset-links.csv")
                val out = ArrayList<Link>()
                c.inputStream.bufferedReader().useLines { ls ->
                    ls.drop(1).forEach { l ->
                        val f = l.split(',')
                        if (f.size >= 4) out.add(Link(f[0], f[1], f[2], parseSize(f[3])))
                    }
                }
                c.disconnect()
                links = out; linksErr = ""
            } catch (e: Throwable) { linksErr = e.message ?: "нет связи" }
            done()
        }.start()
    }

    fun startBuildings(countries: List<String>) = run("bld") { j ->
        val all = links ?: throw Exception("список стран не загружен")
        val want = all.filter { it.country in countries }
        bldDir.mkdirs()
        j.total = want.sumOf { it.size }
        j.stage = "Скачивание зданий"
        val pool = Executors.newFixedThreadPool(4)
        val fail = AtomicBoolean(false)
        var err: Throwable? = null
        val doneQ = java.util.Collections.synchronizedList(ArrayList<Pair<String, String>>())
        for (l in want) pool.execute {
            if (fail.get() || j.cancel.get()) return@execute
            val out = File(bldDir, "${l.quadkey}.bld")
            if (out.exists()) { j.done.addAndGet(l.size); doneQ.add(l.country to l.quadkey); return@execute }
            val gz = File(bldDir, "${l.quadkey}_${Thread.currentThread().id}.gz")
            try {
                download(l.url, gz, j)
                val r = Native.convert("bld", gz.absolutePath, out.absolutePath, l.quadkey)
                if (!r.startsWith("ok")) throw Exception(r)
                doneQ.add(l.country to l.quadkey)
            } catch (e: Throwable) { if (e !is InterruptedException) err = e; fail.set(true) } finally { gz.delete() }
        }
        pool.shutdown()
        while (!pool.awaitTermination(200, TimeUnit.MILLISECONDS)) {}
        // remember what each country brought, even after a cancel (the next run resumes)
        val byC = doneQ.groupBy({ it.first }, { it.second })
        for ((c, qs) in byC) File(bldDir, "$c.list").appendText(qs.joinToString("\n", postfix = "\n"))
        if (j.cancel.get()) throw InterruptedException()
        if (fail.get()) throw err ?: Exception("download failed")
        prefs.edit().putStringSet("bld_countries", bldCountries() + countries).apply()
    }

    companion object {
        fun parseSize(s: String): Long {
            val t = s.trim()
            val (num, mul) = when {
                t.endsWith("GB") -> t.dropLast(2) to 1e9
                t.endsWith("MB") -> t.dropLast(2) to 1e6
                t.endsWith("KB") -> t.dropLast(2) to 1e3
                t.endsWith("B") -> t.dropLast(1) to 1.0
                else -> t to 1.0
            }
            return ((num.toDoubleOrNull() ?: 0.0) * mul).toLong()
        }
        fun fmt(b: Long): String = when {
            b >= 1e9 -> String.format(java.util.Locale.US, "%.1f ГБ", b / 1e9)
            b >= 1e6 -> String.format(java.util.Locale.US, "%.0f МБ", b / 1e6)
            else -> String.format(java.util.Locale.US, "%.0f КБ", b / 1e3)
        }
    }
}
