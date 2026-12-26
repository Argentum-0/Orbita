package app.orbita.lan

import android.content.ContentResolver
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import android.net.Uri
import android.os.Environment
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract as Docs
import android.provider.DocumentsContract.Document as Doc
import android.provider.OpenableColumns
import android.system.Os
import android.system.OsConstants
import android.webkit.MimeTypeMap
import java.io.File
import java.util.UUID
import org.json.JSONArray
import org.json.JSONObject

data class Pick(val uri: Uri, val folder: Boolean = false)

data class Saved(
    val path: String,
    val uri: Uri,
    val folder: Boolean,
    val size: Long,
    val published: Boolean,
    val modified: Long,
    val display: String,
)

private data class Info(val name: String, val size: Long, val modified: Long)

fun json(vararg entries: Pair<String, Any?>) =
    JSONObject().apply { entries.forEach { put(it.first, it.second) } }

fun mime(name: String) =
    MimeTypeMap.getSingleton()
        .getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase())
        ?: "application/octet-stream"

class Storage(private val context: Context) : SQLiteOpenHelper(context, "received.db", null, 2) {
    private val cr = context.contentResolver
    private val spool = File(context.filesDir, "outgoing")
    private val trees = java.util.concurrent.ConcurrentHashMap<String, Uri>()

    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL(
            "CREATE TABLE files (job TEXT, path TEXT, uri TEXT UNIQUE, dir INTEGER, size INTEGER, ready INTEGER, modified INTEGER, display TEXT, PRIMARY KEY(job,path))"
        )
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) {
        if (oldVersion < 2) db.execSQL("ALTER TABLE files ADD COLUMN display TEXT")
    }

    private fun root(tree: Uri) = Docs.buildDocumentUriUsingTree(tree, Docs.getTreeDocumentId(tree))

    private fun children(parent: Uri) =
        Docs.buildChildDocumentsUriUsingTree(parent, Docs.getDocumentId(parent))

    private fun info(uri: Uri): Info {
        val cursor = cr.query(uri, null, null, null, null) ?: error("Не удалось прочитать файл")
        cursor.use { c ->
            if (!c.moveToFirst())
                throw java.io.FileNotFoundException("Файл перемещён или недоступен")
            fun text(column: String) =
                c.getColumnIndex(column)
                    .takeIf { it >= 0 && !c.isNull(it) }
                    ?.let { c.getString(it) }
            return Info(
                text(OpenableColumns.DISPLAY_NAME) ?: "Файл",
                text(OpenableColumns.SIZE)?.toLongOrNull() ?: -1,
                text(Doc.COLUMN_LAST_MODIFIED)?.toLongOrNull() ?: 0,
            )
        }
    }

    fun folderName(uri: Uri) = info(root(uri)).name

    fun requireFolder(uri: Uri) {
        val flags = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
        cr.takePersistableUriPermission(uri, flags)
        check(
            cr.query(root(uri), arrayOf(Doc.COLUMN_FLAGS), null, null, null)?.use {
                it.moveToFirst() && it.getInt(0) and Doc.FLAG_DIR_SUPPORTS_CREATE != 0
            } == true
        ) {
            "В этой папке нельзя создавать файлы"
        }
    }

    fun display(pick: Pick) = if (pick.folder) folderName(pick.uri) else info(pick.uri).name

    // Streams received via the share sheet may expire as soon as the Activity
    // closes. Only spool those that cannot be reopened and sought after restart.
    fun packageFor(picks: List<Pick>, cache: File): JSONObject {
        val items = JSONArray()
        val sources = JSONArray()
        val seen = hashSetOf<Uri>()
        var budget = 0L
        fun visit(uri: Uri, folder: Boolean, parent: String, persistent: Boolean) {
            require(uri.scheme == ContentResolver.SCHEME_CONTENT && seen.add(uri)) {
                "Повтор или недопустимый адрес"
            }
            val meta = info(uri)
            val name = meta.name
            require(
                name.isNotBlank() && name != "." && name != ".." && '/' !in name && '\\' !in name
            ) {
                "Недопустимое имя файла"
            }
            val path = if (parent.isEmpty()) name else "$parent/$name"
            budget += path.toByteArray().size + 100
            require(items.length() < 100000 && budget < 31 * 1024 * 1024) {
                "Разделите отправку на части"
            }
            var source = uri.toString()
            var size = if (folder) 0L else meta.size
            var modified = meta.modified
            if (!folder) {
                val seekable =
                    persistent &&
                        size >= 0 &&
                        runCatching {
                                cr.openFileDescriptor(uri, "r")!!.use {
                                    Os.lseek(it.fileDescriptor, 0, OsConstants.SEEK_SET) == 0L
                                }
                            }
                            .getOrDefault(false)
                if (!seekable) {
                    cache.mkdirs()
                    val tmp = File(cache, UUID.randomUUID().toString())
                    cr.openInputStream(uri)?.use { input ->
                        tmp.outputStream().use { input.copyTo(it, 256 * 1024) }
                    } ?: error("Нет доступа к файлу")
                    source = tmp.absolutePath
                    size = tmp.length()
                    modified = tmp.lastModified()
                }
            }
            items.put(
                json(
                    "path" to path,
                    "size" to size,
                    "dir" to folder,
                    "modified" to modified.coerceAtLeast(0),
                )
            )
            sources.put(source)
            if (folder) {
                val rows =
                    cr.query(
                        children(uri),
                        arrayOf(Doc.COLUMN_DOCUMENT_ID, Doc.COLUMN_MIME_TYPE),
                        null,
                        null,
                        null,
                    ) ?: error("Не удалось открыть папку")
                val next =
                    rows.use { c ->
                        buildList {
                            while (c.moveToNext()) add(
                                Pick(
                                    Docs.buildDocumentUriUsingTree(uri, c.getString(0)),
                                    c.getString(1) == Doc.MIME_TYPE_DIR,
                                )
                            )
                        }
                    }
                next.forEach { visit(it.uri, it.folder, path, true) }
            }
        }
        picks.distinct().forEach { p ->
            val saved =
                runCatching {
                        cr.takePersistableUriPermission(
                            p.uri,
                            Intent.FLAG_GRANT_READ_URI_PERMISSION,
                        )
                    }
                    .isSuccess
            visit(if (p.folder) root(p.uri) else p.uri, p.folder, "", saved)
        }
        return json("items" to items, "sources" to sources)
    }

    fun enqueue(peer: String, picks: List<Pick>) {
        val cache = File(spool, UUID.randomUUID().toString())
        try {
            val pack = packageFor(picks, cache)
            val id = Native.request("send", "id" to peer, "package" to pack).getString("id")
            if (cache.exists()) File(cache, "job").writeText(id)
        } catch (e: Exception) {
            if (!File(cache, "job").exists()) clearCache(cache)
            throw e
        }
    }

    private fun clearCache(dir: File) {
        if (dir.parentFile == spool && runCatching { UUID.fromString(dir.name) }.isSuccess) {
            dir.listFiles()?.forEach { if (it.isFile) it.delete() }
            dir.delete()
        }
    }

    fun clean(finished: Set<String>) {
        spool.listFiles()?.forEach { dir ->
            val marker = File(dir, "job")
            if (marker.isFile && marker.readText() in finished) clearCache(dir)
        }
    }

    private fun source(q: JSONObject): ParcelFileDescriptor {
        val src = q.getString("uri")
        val expected = q.getLong("size")
        val time = q.getLong("modified")
        if (src.startsWith('/')) {
            val file = File(src).canonicalFile
            check(
                file.parentFile?.parentFile == spool.canonicalFile &&
                    file.length() == expected &&
                    file.lastModified() == time
            ) {
                "Копия файла изменилась"
            }
            return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
        }
        val uri = Uri.parse(src)
        require(uri.scheme == "content")
        val now = info(uri)
        check(now.size == expected && (time == 0L || now.modified == time)) {
            "Исходный файл изменился"
        }
        return cr.openFileDescriptor(uri, "r") ?: error("Нет доступа к файлу")
    }

    fun entries(id: String, path: String? = null): List<Saved> {
        val args = if (path == null) arrayOf(id) else arrayOf(id, path)
        return readableDatabase
            .query(
                "files",
                null,
                if (path == null) "job=?" else "job=? AND path=?",
                args,
                null,
                null,
                "rowid",
            )
            .use { c ->
                buildList {
                    while (c.moveToNext()) add(
                        Saved(
                            c.getString(1),
                            Uri.parse(c.getString(2)),
                            c.getInt(3) != 0,
                            c.getLong(4),
                            c.getInt(5) != 0,
                            c.getLong(6),
                            c.getString(7) ?: c.getString(1),
                        )
                    )
                }
            }
    }

    private fun create(id: String, item: JSONObject): Saved {
        val path = item.getString("path")
        entries(id, path).firstOrNull()?.let {
            return it
        }
        val parent = path.substringBeforeLast('/', "")
        val parentRow = if (parent.isEmpty()) null else entries(id, parent).single()
        val dir = parentRow?.uri ?: root(trees.getValue(id))
        val folder = item.getBoolean("dir")
        val name = path.substringAfterLast('/')
        val type = if (folder) Doc.MIME_TYPE_DIR else "application/octet-stream"
        val draft = if (folder) name else "orbita-" + UUID.randomUUID() + ".partial"
        val uri = Docs.createDocument(cr, dir, type, draft) ?: error("Не удалось создать $name")
        val size = item.getLong("size")
        val prefix = parentRow?.let { it.display + "/" } ?: ""
        val display = prefix + if (folder) info(uri).name else name
        writableDatabase.insertOrThrow(
            "files",
            null,
            ContentValues().apply {
                put("job", id)
                put("path", path)
                put("uri", uri.toString())
                put("dir", if (folder) 1 else 0)
                put("size", size)
                put("ready", if (folder) 1 else 0)
                put("modified", 0)
                put("display", display)
            },
        )
        return Saved(path, uri, folder, size, folder, 0L, display)
    }

    private fun names(parent: Uri): MutableSet<String> {
        val existing = hashSetOf<String>()
        val cursor =
            cr.query(children(parent), arrayOf(Doc.COLUMN_DISPLAY_NAME), null, null, null)
                ?: error("Не удалось проверить имена файлов")
        cursor.use { c -> while (c.moveToNext()) existing.add(c.getString(0).lowercase()) }
        return existing
    }

    private fun unique(files: MutableSet<String>, name: String): String {
        val dot = name.lastIndexOf('.').takeIf { it > 0 } ?: name.length
        var result = name
        var n = 2
        while (!files.add(result.lowercase())) result =
            name.take(dot) + " (" + (n++) + ")" + name.drop(dot)
        return result
    }

    @Synchronized
    private fun finish(id: String): JSONObject {
        val namesByParent = mutableMapOf<String, MutableSet<String>>()
        for (file in entries(id).filter { !it.published }) {
            val old = info(file.uri)
            check(old.size == file.size) { "Размер принятого файла изменился" }
            val parent = file.path.substringBeforeLast('/', "")
            val taken =
                namesByParent.getOrPut(parent) {
                    names(
                        if (parent.isEmpty()) root(trees.getValue(id))
                        else entries(id, parent).single().uri
                    )
                }
            val name = unique(taken, file.path.substringAfterLast('/'))
            val uri = Docs.renameDocument(cr, file.uri, name) ?: error("Не удалось сохранить файл")
            val result = info(uri)
            writableDatabase.update(
                "files",
                ContentValues().apply {
                    put("uri", uri.toString())
                    put("ready", 1)
                    put("modified", result.modified)
                    put(
                        "display",
                        file.display.dropLast(file.display.substringAfterLast('/').length) +
                            result.name,
                    )
                },
                "job=? AND path=?",
                arrayOf(id, file.path),
            )
        }
        trees.remove(id)
        val roots = entries(id).filter { '/' !in it.path }
        val suffix = if (roots.size > 1) " и ещё " + (roots.size - 1) else ""
        return json("title" to roots.first().display + suffix)
    }

    fun handle(q: JSONObject): JSONObject {
        val id = q.optString("id")
        when (q.getString("op")) {
            "source" -> return json("fd" to source(q).detachFd())
            "begin" -> {
                val tree = Uri.parse(q.getString("tree"))
                require(Docs.isTreeUri(tree)) { "Выберите папку приёма" }
                trees[id] = tree
            }
            "space" ->
                if (Docs.getTreeDocumentId(trees.getValue(id)).startsWith("primary:"))
                    return json("bytes" to Environment.getExternalStorageDirectory().usableSpace)
            "directory" -> create(id, q.getJSONObject("item"))
            "file" -> {
                val row = create(id, q.getJSONObject("item"))
                val p =
                    cr.openFileDescriptor(row.uri, if (row.published) "r" else "rw")
                        ?: error("Файл недоступен")
                return json("fd" to p.detachFd())
            }
            "finish" -> return finish(id)
        }
        return JSONObject()
    }

    fun delete(id: String, paths: Set<String>) {
        val all = entries(id)
        val chosen = all.filter { !it.folder && it.path in paths }
        check(chosen.size == paths.size)
        val existing =
            chosen.filter { f ->
                val meta =
                    runCatching { info(f.uri) }
                        .getOrElse { e ->
                            if (e is java.io.FileNotFoundException) return@filter false
                            throw e
                        }
                check(
                    f.published &&
                        meta.size == f.size &&
                        (f.modified == 0L || meta.modified == f.modified)
                ) {
                    "Файл изменился. Проверьте папку приёма."
                }
                true
            }
        for (f in existing) check(Docs.deleteDocument(cr, f.uri)) { "Не удалось удалить файл" }
        for (f in chosen) writableDatabase.delete("files", "job=? AND path=?", arrayOf(id, f.path))
        val left = all.filter { !it.folder && it.path !in paths }
        if (left.isEmpty()) {
            // Document providers may delete a tree recursively. Leave directories and unrelated
            // content alone.
            Native.request("forget", "id" to id)
            writableDatabase.delete("files", "job=?", arrayOf(id))
        } else {
            val title =
                left.first().display.substringAfterLast('/') +
                    if (left.size > 1) " и ещё " + (left.size - 1) else ""
            Native.request(
                "trim",
                "id" to id,
                "count" to left.size,
                "title" to title,
                "total" to left.sumOf { it.size },
            )
        }
    }
}
