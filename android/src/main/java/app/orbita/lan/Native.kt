package app.orbita.lan

import android.app.*
import android.content.Context
import android.content.Intent
import android.net.wifi.WifiManager
import android.os.Build
import android.os.PowerManager
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.*
import org.json.JSONArray
import org.json.JSONObject

fun JSONArray.objects() = List(length()) { getJSONObject(it) }

val JSONObject.jobs
    get() = optJSONArray("jobs")?.objects().orEmpty()
val JSONObject.finished
    get() = optString("state") in setOf("done", "cancelled", "declined")
val JSONObject.paused
    get() = optBoolean("paused") || optBoolean("remotePaused")

fun JSONObject.percent(): Int =
    (optDouble("done", 0.0) * 100 / optDouble("total", 0.0).coerceAtLeast(1.0))
        .toInt()
        .coerceIn(0, 100)

fun sizeText(n: Long): String {
    var value = n.toDouble()
    val units = listOf("Б", "КБ", "МБ", "ГБ", "ТБ", "ПБ", "ЭБ")
    var i = 0
    while (value >= 1024 && i < units.lastIndex) {
        value /= 1024
        i++
    }
    return (if (i == 0) n.toString() else "%.1f".format(value)) + " " + units[i]
}

object Native {
    init {
        System.loadLibrary("orbita")
    }

    private external fun call(input: String): String

    lateinit var disk: Storage
    val state = MutableStateFlow(JSONObject())
    val message = MutableSharedFlow<String>(extraBufferCapacity = 8)
    val preparing = MutableStateFlow(false)
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    fun init(context: Context) {
        if (!::disk.isInitialized) disk = Storage(context.applicationContext)
    }

    fun storage(input: String): String =
        try {
            disk.handle(JSONObject(input)).toString()
        } catch (e: Exception) {
            json("error" to (e.message ?: "Нет доступа к файлу")).toString()
        }

    fun request(action: String, vararg fields: Pair<String, Any?>): JSONObject {
        val response = JSONObject(call(json("action" to action, *fields).toString()))
        if (response.has("error")) error(response.getString("error"))
        return response
    }

    fun run(block: suspend () -> Unit) =
        scope.launch {
            try {
                block()
            } catch (e: Exception) {
                message.emit(e.message ?: "Не удалось выполнить операцию")
            }
        }

    fun action(action: String, vararg fields: Pair<String, Any?>) {
        run { request(action, *fields) }
    }
}

class TransferService : Service() {
    private val worker = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private var multicast: WifiManager.MulticastLock? = null
    private var wake: PowerManager.WakeLock? = null
    private var last = ""
    private var started = false
    private var taskRemoved = false
    private val notices by lazy { getSystemService(NotificationManager::class.java) }

    override fun onBind(intent: Intent?) = null

    private fun notification(jobs: List<JSONObject>): Notification {
        val open =
            PendingIntent.getActivity(
                this,
                0,
                Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_IMMUTABLE,
            )
        val current =
            jobs.firstOrNull { it.optString("state") == "verify" && !it.optBoolean("consent") }
                ?: jobs.firstOrNull()
        val title =
            when {
                current == null && Native.preparing.value -> "Подготовка файлов"
                current == null -> "Orbita · Поиск устройств"
                current.paused -> "Передача на паузе"
                current.optString("state") == "verify" -> "Сверьте код на устройствах"
                current.optString("state") == "error" -> "Ошибка передачи"
                current.optString("state") == "waiting" -> "Ожидание соединения"
                current.optBoolean("sending") -> "Отправка · " + current.percent() + " %"
                else -> "Получение · " + current.percent() + " %"
            }
        val text = current?.optString("title") ?: "Устройство видно в локальной сети"
        val b =
            Notification.Builder(this, "transfer")
                .setSmallIcon(R.drawable.notify)
                .setContentIntent(open)
                .setContentTitle(title)
                .setContentText(text)
                .setOnlyAlertOnce(true)
                .setOngoing(true)
                .setShowWhen(false)
        if (current != null)
            b.setProgress(100, current.percent(), current.optString("state") == "verify")
        return b.build()
    }

    override fun onCreate() {
        super.onCreate()
        Native.init(this)
        notices.createNotificationChannel(
            NotificationChannel("transfer", "Передачи Orbita", NotificationManager.IMPORTANCE_LOW)
        )
        startForeground(23, notification(emptyList()))
        multicast =
            (applicationContext.getSystemService(WIFI_SERVICE) as? WifiManager)
                ?.createMulticastLock("Orbita")
        multicast?.acquire()
        wake =
            getSystemService(PowerManager::class.java)
                .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Orbita:transfer")
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        taskRemoved = false
        if (started) return START_NOT_STICKY
        started = true
        worker.launch {
            var ready = false
            var previous = ""
            var finished = emptySet<String>()
            while (isActive) {
                try {
                    val snap =
                        if (ready) Native.request("tick")
                        else Native.request("start", "home" to filesDir.path, "name" to Build.MODEL)
                    ready = true
                    val serialized = snap.toString()
                    if (serialized != previous) {
                        Native.state.value = snap
                        previous = serialized
                    }
                    if (snap.optString("notice").isNotEmpty())
                        Native.message.emit(snap.getString("notice"))
                    val active = snap.jobs.filterNot { it.finished }
                    val complete =
                        snap.jobs.filter { it.finished }.map { it.getString("id") }.toSet()
                    if (complete != finished) {
                        Native.disk.clean(complete)
                        finished = complete
                    }
                    val busy =
                        Native.preparing.value ||
                            active.any { it.optString("state") == "running" && !it.paused }
                    val lock = wake
                    if (lock != null) {
                        if (busy && !lock.isHeld) lock.acquire(10 * 60 * 1000L)
                        if (!busy && lock.isHeld) lock.release()
                    }
                    val status =
                        active.joinToString {
                            it.optString("id") +
                                it.optString("state") +
                                it.paused +
                                it.percent() +
                                it.optBoolean("consent")
                        } + Native.preparing.value
                    if (status != last) {
                        notices.notify(23, notification(active))
                        last = status
                    }
                    if (taskRemoved && active.isEmpty() && !busy) {
                        stopSelf()
                        break
                    }
                } catch (e: Exception) {
                    Native.message.emit(e.message ?: "Ошибка сети")
                    delay(2200)
                }
                delay(400)
            }
        }
        return START_NOT_STICKY
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        taskRemoved = true
    }

    override fun onDestroy() {
        worker.cancel()
        if (multicast?.isHeld == true) multicast?.release()
        if (wake?.isHeld == true) wake?.release()
        runCatching { Native.request("standby") }
        super.onDestroy()
    }
}
