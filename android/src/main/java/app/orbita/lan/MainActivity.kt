package app.orbita.lan

import android.Manifest
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.util.Base64
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.ByteArrayOutputStream
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.*
import org.json.JSONObject

private val bg = Color(0xff0a0a0d)
private val panel = Color(0xff17181d)
private val line = Color(0xff2b2d35)
private val muted = Color(0xffabb0bf)
private val blue = Color(0xff345bff)
private val sky = Color(0xff8bb7ff)
private val mint = Color(0xff65efd5)
private val danger = Color(0xffff8588)
private val colors =
    mapOf(
        "blue" to blue,
        "violet" to Color(0xff854cec),
        "mint" to Color(0xff007e7b),
        "sun" to Color(0xffde7825),
        "rose" to Color(0xffc93769),
        "ice" to Color(0xff57657f),
    )
private val curve = RoundedCornerShape(20.dp)

class MainActivity : ComponentActivity() {
    private var shared by mutableStateOf<List<Pick>>(emptyList())

    @Suppress("DEPRECATION")
    private fun receive(i: Intent) {
        if (i.action != Intent.ACTION_SEND && i.action != Intent.ACTION_SEND_MULTIPLE) return
        val uris = mutableListOf<Uri>()
        if (i.action == Intent.ACTION_SEND)
            i.getParcelableExtra<Uri>(Intent.EXTRA_STREAM)?.let { uris.add(it) }
        else i.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)?.let { uris.addAll(it) }
        i.clipData?.let { clip ->
            repeat(clip.itemCount) { clip.getItemAt(it).uri?.let(uris::add) }
        }
        shared = uris.distinct().filter { it.scheme == "content" }.map { Pick(it) }
        if (shared.isEmpty())
            Toast.makeText(this, "Выберите файл или фотографию", Toast.LENGTH_SHORT).show()
        setIntent(Intent(this, MainActivity::class.java))
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        receive(intent)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Native.init(this)
        if (savedInstanceState == null) receive(intent)
        setContent {
            MaterialTheme(
                colorScheme =
                    darkColorScheme(
                        primary = sky,
                        onPrimary = Color.White,
                        background = bg,
                        surface = panel,
                        onSurface = Color.White,
                        surfaceVariant = line,
                        onSurfaceVariant = muted,
                    )
            ) {
                CompositionLocalProvider(LocalContentColor provides Color.White) {
                    Orbita(shared) { shared = emptyList() }
                }
            }
        }
    }

    override fun onStart() {
        super.onStart()
        startForegroundService(Intent(this, TransferService::class.java))
    }
}

private fun photo(context: Context, uri: Uri): String {
    val cr = context.contentResolver
    val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    cr.openInputStream(uri)!!.use { BitmapFactory.decodeStream(it, null, opts) }
    require(opts.outWidth > 0 && opts.outHeight > 0) { "Не удалось прочитать изображение" }
    opts.inJustDecodeBounds = false
    while (maxOf(opts.outWidth, opts.outHeight) / opts.inSampleSize.coerceAtLeast(1) > 512) {
        opts.inSampleSize = opts.inSampleSize.coerceAtLeast(1) * 2
    }
    val raw = cr.openInputStream(uri)!!.use { BitmapFactory.decodeStream(it, null, opts) }!!
    val n = minOf(raw.height, raw.width)
    val small =
        Bitmap.createScaledBitmap(
            Bitmap.createBitmap(raw, (raw.width - n) / 2, (raw.height - n) / 2, n, n),
            80,
            80,
            true,
        )
    val out = ByteArrayOutputStream()
    small.compress(Bitmap.CompressFormat.JPEG, 75, out)
    return Base64.encodeToString(out.toByteArray(), Base64.NO_WRAP)
}

@Composable
private fun Avatar(color: String, name: String) {
    val bmp =
        remember(color) {
            if (color.startsWith("/9j/") && color.length < 12000)
                runCatching {
                        val b = Base64.decode(color, Base64.DEFAULT)
                        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                        BitmapFactory.decodeByteArray(b, 0, b.size, bounds)
                        if (bounds.outWidth in 1..256 && bounds.outHeight in 1..256)
                            BitmapFactory.decodeByteArray(b, 0, b.size).asImageBitmap()
                        else null
                    }
                    .getOrNull()
            else null
        }
    Box(
        Modifier.size(46.dp).clip(CircleShape).background(colors[color] ?: blue),
        contentAlignment = Alignment.Center,
    ) {
        if (bmp != null) Image(bmp, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        else Text(name.take(1).uppercase(), fontWeight = FontWeight.Bold, fontSize = 20.sp)
    }
}

@Composable
private fun Title(t: String) =
    Text(t, fontSize = 19.sp, fontWeight = FontWeight.Bold, letterSpacing = (-.4).sp)

@Composable
private fun Sub(t: String) = Text(t, color = muted, fontSize = 13.sp, lineHeight = 18.sp)

@Composable
private fun Label(t: String) =
    Text(
        t,
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
        fontWeight = FontWeight.SemiBold,
        fontSize = 15.sp,
    )

@Composable private fun Gap() = Spacer(Modifier.height(10.dp))

@Composable
private fun CardBox(content: @Composable ColumnScope.() -> Unit) {
    Column(
        Modifier.fillMaxWidth().background(panel, curve).border(1.dp, line, curve).padding(17.dp),
        content = content,
    )
}

@Composable
private fun Action(
    label: String,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    primary: Boolean = true,
    click: () -> Unit,
) {
    Button(
        onClick = click,
        modifier = modifier.heightIn(min = 46.dp),
        enabled = enabled,
        shape = RoundedCornerShape(14.dp),
        colors =
            ButtonDefaults.buttonColors(
                containerColor = if (primary) blue else line,
                contentColor = Color.White,
            ),
        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 10.dp),
    ) {
        Text(label, fontWeight = FontWeight.SemiBold, fontSize = 15.sp)
    }
}

@Composable
private fun Tool(icon: ImageVector, label: String, color: Color = muted, click: () -> Unit) {
    IconButton(onClick = click, modifier = Modifier.size(44.dp)) {
        Icon(icon, label, tint = color, modifier = Modifier.size(22.dp))
    }
}

@Composable
private fun Person(p: JSONObject, chosen: Boolean = false, click: () -> Unit) {
    val name = p.optString("name")
    Row(
        Modifier.fillMaxWidth()
            .clip(RoundedCornerShape(15.dp))
            .background(if (chosen) Color(0xff213568) else Color.Transparent)
            .clickable(onClick = click)
            .padding(horizontal = 6.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Avatar(p.optString("avatar"), name)
        Column(Modifier.padding(horizontal = 12.dp).weight(1f)) {
            Label(name)
            Sub(p.optString("ip"))
        }
        Icon(
            if (chosen) Icons.Default.Check else Icons.AutoMirrored.Filled.KeyboardArrowRight,
            null,
            tint = sky,
        )
    }
}

@Composable
private fun Hero(choose: () -> Unit, folder: () -> Unit) {
    val ctx = LocalContext.current
    val image = remember {
        ctx.assets.open("orbita.png").use { BitmapFactory.decodeStream(it).asImageBitmap() }
    }
    Box(
        Modifier.fillMaxWidth()
            .clip(curve)
            .background(
                Brush.linearGradient(listOf(Color(0xff14151e), Color.Black, Color(0xff071448)))
            )
            .border(1.dp, line, curve)
    ) {
        Image(
            image,
            null,
            Modifier.align(Alignment.TopEnd)
                .offset(x = 57.dp, y = (-18).dp)
                .width(260.dp)
                .height(190.dp),
            contentScale = ContentScale.Fit,
        )
        Column(
            Modifier.fillMaxWidth()
                .background(
                    Brush.horizontalGradient(
                        listOf(Color(0xff111218), Color(0xa6101117), Color.Transparent)
                    )
                )
                .padding(20.dp)
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Default.Lock, null, tint = mint, modifier = Modifier.size(14.dp))
                Text("  TLS 1.3", fontSize = 12.sp, color = Color(0xffc4cfdf))
            }
            Spacer(Modifier.height(15.dp))
            Text(
                "Отправить\nфайлы",
                fontSize = 33.sp,
                lineHeight = 35.sp,
                letterSpacing = (-1.1).sp,
                fontWeight = FontWeight.Bold,
            )
            Spacer(Modifier.height(23.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Action("Выбрать файлы", Modifier.weight(1.35f), click = choose)
                Action("Папка", Modifier.weight(1f), primary = false, click = folder)
            }
        }
    }
}

@Composable
private fun JobCard(j: JSONObject, verify: () -> Unit, details: () -> Unit, cancel: () -> Unit) {
    val state = j.getString("state")
    val id = j.getString("id")
    val send = j.getBoolean("sending")
    val total = j.optLong("total")
    val paused = j.optBoolean("paused")
    val status =
        when {
            state == "done" -> if (send) "Отправлено" else "Получено"
            state == "declined" -> "Отклонено"
            state == "cancelled" -> "Отменено"
            state == "verify" ->
                if (j.optBoolean("consent")) "Ждём подтверждения" else "Сверьте код"
            state == "error" -> "Ошибка"
            paused -> "На паузе"
            j.optBoolean("remotePaused") -> "Пауза на другом устройстве"
            state == "waiting" -> "Ждём подключения"
            else -> if (send) "Отправка" else "Получение"
        }
    CardBox {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(
                    status,
                    color =
                        when (state) {
                            "error" -> danger
                            "done" -> mint
                            else -> sky
                        },
                    fontSize = 13.sp,
                    fontWeight = FontWeight.Medium,
                )
                Label(j.optString("title"))
                Sub(j.optString("peer") + "  ·  " + sizeText(total))
            }
            if (j.finished)
                Tool(
                    if (!send && state == "done") Icons.Default.MoreVert else Icons.Default.Delete,
                    "Управление",
                    sky,
                    details,
                )
            else {
                if (state == "verify") TextButton(onClick = verify) { Text("Код") }
                else if (state != "error" || send) {
                    if (paused || state == "error")
                        Tool(Icons.Default.PlayArrow, "Продолжить", sky) {
                            Native.action("resume", "id" to id)
                        }
                    else
                        TextButton(onClick = { Native.action("pause", "id" to id) }) {
                            Text("Пауза")
                        }
                }
                Tool(Icons.Default.Close, "Отменить", muted, cancel)
            }
        }
        if (j.finished) {
            Gap()
            Sub(
                DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT)
                    .format(Date(j.getLong("time")))
            )
        } else if (state == "error") {
            Gap()
            Text(j.optString("message"), color = danger, fontSize = 13.sp)
        } else if (state != "verify") {
            Gap()
            LinearProgressIndicator(
                progress = { j.percent() / 100f },
                modifier = Modifier.fillMaxWidth().height(6.dp).clip(CircleShape),
                color = blue,
                trackColor = line,
            )
            Gap()
            val speed = j.optLong("rate")
            Sub(
                sizeText(j.optLong("done")) +
                    "  ·  " +
                    j.percent() +
                    " %" +
                    if (speed > 0 && !j.paused) "  ·  " + sizeText(speed) + "/с" else ""
            )
        }
    }
}

@Composable
private fun Sheet(title: String, close: () -> Unit, body: @Composable ColumnScope.() -> Unit) {
    androidx.compose.ui.window.Dialog(
        onDismissRequest = close,
        properties = androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Column(
            Modifier.widthIn(max = 530.dp)
                .padding(16.dp)
                .fillMaxWidth()
                .heightIn(max = 700.dp)
                .clip(curve)
                .background(panel)
                .border(1.dp, line, curve)
                .verticalScroll(rememberScrollState())
                .padding(19.dp)
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.weight(1f)) { Title(title) }
                Tool(Icons.Default.Close, "Закрыть", click = close)
            }
            Gap()
            body()
        }
    }
}

@Composable
private fun Orbita(shared: List<Pick>, consumed: () -> Unit) {
    val context = LocalContext.current
    val snap by Native.state.collectAsState()
    val preparing by Native.preparing.collectAsState()
    val me = snap.optJSONObject("me") ?: JSONObject()
    val peers = snap.optJSONArray("peers")?.objects().orEmpty()
    val jobs = snap.jobs
    val ips =
        snap.optJSONArray("ips")?.let { ip -> List(ip.length()) { ip.getString(it) } }.orEmpty()
    var history by rememberSaveable { mutableStateOf(false) }
    var filter by rememberSaveable { mutableIntStateOf(0) }
    var mode by rememberSaveable { mutableStateOf("") }
    var peer by rememberSaveable { mutableStateOf("") }
    var jobId by rememberSaveable { mutableStateOf("") }
    var hiddenCode by rememberSaveable { mutableStateOf("") }
    var encoded by rememberSaveable { mutableStateOf(arrayListOf<String>()) }
    val picks =
        remember(encoded) { encoded.map { Pick(Uri.parse(it.drop(1)), it.startsWith("d")) } }
    val inbox = me.optString("inbox")
    var inboxLabel by remember { mutableStateOf("Не выбрана") }
    val job = jobs.find { it.optString("id") == jobId }
    val pending =
        jobs.find {
            it.optString("state") == "verify" &&
                !it.optBoolean("consent") &&
                it.optString("id") + it.optString("code") != hiddenCode
        }
    fun toast(msg: String) = Toast.makeText(context, msg, Toast.LENGTH_LONG).show()
    fun close() {
        if (mode == "send") {
            if (preparing) return
            encoded = arrayListOf()
            peer = ""
        }
        if (mode == "verify") hiddenCode = jobId + (job?.optString("code") ?: "")
        mode = ""
    }
    fun add(list: List<Pick>) {
        if (list.isEmpty()) return
        encoded =
            ArrayList((encoded + list.map { (if (it.folder) "d" else "f") + it.uri }).distinct())
        mode = "send"
    }
    LaunchedEffect(Unit) { Native.message.collect { toast(it) } }
    LaunchedEffect(inbox) {
        inboxLabel =
            if (inbox.isBlank()) "Выбрать папку"
            else
                withContext(Dispatchers.IO) {
                    runCatching { Native.disk.folderName(Uri.parse(inbox)) }
                        .getOrDefault("Выберите заново")
                }
    }
    LaunchedEffect(shared) {
        if (shared.isNotEmpty()) {
            add(shared)
            consumed()
        }
    }
    LaunchedEffect(mode, pending?.optString("id"), job?.optString("state")) {
        if (mode == "verify" && job?.optString("state") != "verify") mode = ""
        if (mode.isEmpty() && pending != null) {
            jobId = pending.getString("id")
            history = false
            mode = "verify"
        }
    }
    LaunchedEffect(mode, peers.map { it.optString("id") }) {
        if (mode == "send" && peers.none { it.getString("id") == peer })
            peer = peers.singleOrNull()?.getString("id") ?: ""
    }
    val files =
        rememberLauncherForActivityResult(OpenMultipleDocuments()) {
            add(it.map { uri -> Pick(uri) })
        }
    val folder =
        rememberLauncherForActivityResult(OpenDocumentTree()) { uri ->
            uri?.let { add(listOf(Pick(it, true))) }
        }
    val dest =
        rememberLauncherForActivityResult(OpenDocumentTree()) { uri ->
            if (uri != null)
                Native.run {
                    Native.disk.requireFolder(uri)
                    Native.request("inbox", "folder" to uri.toString())
                    Native.message.emit("Папка приёма выбрана")
                }
        }
    val permission = rememberLauncherForActivityResult(RequestPermission()) {}
    LaunchedEffect(Unit) {
        if (
            Build.VERSION.SDK_INT >= 33 &&
                !context.getSharedPreferences("settings", 0).getBoolean("asked", false)
        ) {
            context.getSharedPreferences("settings", 0).edit().putBoolean("asked", true).apply()
            permission.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }
    fun chooseFiles() {
        files.launch(arrayOf("*/*"))
    }
    fun chooseFolder() {
        folder.launch(null)
    }
    fun destination() {
        val initial =
            if (inbox.isNotBlank()) Uri.parse(inbox)
            else
                Uri.parse(
                    "content://com.android.externalstorage.documents/document/primary%3ADownload"
                )
        dest.launch(initial)
    }
    val active = jobs.filterNot { it.finished }
    Scaffold(
        containerColor = bg,
        contentWindowInsets = WindowInsets.safeDrawing,
        bottomBar = {
            NavigationBar(
                containerColor = Color(0xff111216),
                tonalElevation = 0.dp,
                modifier = Modifier.heightIn(min = 64.dp),
            ) {
                listOf("Передача", "История").forEachIndexed { index, title ->
                    NavigationBarItem(
                        selected = history == (index == 1),
                        onClick = { history = index == 1 },
                        icon = {
                            Icon(
                                if (index == 0) Icons.AutoMirrored.Filled.Send
                                else Icons.Default.DateRange,
                                title,
                            )
                        },
                        label = { Text(title, fontSize = 12.sp) },
                        colors =
                            NavigationBarItemDefaults.colors(
                                selectedIconColor = Color.White,
                                selectedTextColor = Color.White,
                                indicatorColor = blue,
                                unselectedIconColor = muted,
                                unselectedTextColor = muted,
                            ),
                    )
                }
            }
        },
    ) { pad ->
        LazyColumn(
            Modifier.padding(pad).fillMaxSize(),
            contentPadding = PaddingValues(start = 17.dp, end = 17.dp, bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            item {
                Row(
                    Modifier.fillMaxWidth().padding(top = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Image(painterResource(R.drawable.orbita), null, Modifier.size(38.dp))
                    Text(
                        " Orbita",
                        fontSize = 26.sp,
                        letterSpacing = (-1).sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Spacer(Modifier.weight(1f))
                    if (!history) {
                        Box(
                            Modifier.size(7.dp)
                                .background(if (ips.isEmpty()) danger else mint, CircleShape)
                        )
                        Text(
                            if (ips.isEmpty()) "  Нет сети" else "  В сети",
                            fontSize = 12.sp,
                            color = muted,
                        )
                    }
                    Tool(Icons.Default.Settings, "Настройки") { mode = "settings" }
                }
            }
            if (!history) {
                item { Hero(::chooseFiles, ::chooseFolder) }
                if (preparing)
                    item {
                        LinearProgressIndicator(Modifier.fillMaxWidth())
                        Sub("Подготовка файлов…")
                    }
                items(active, key = { it.getString("id") }) { j ->
                    JobCard(
                        j,
                        {
                            jobId = j.getString("id")
                            mode = "verify"
                        },
                        {},
                        {
                            jobId = j.getString("id")
                            mode = "cancel"
                        },
                    )
                }
                item {
                    CardBox {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Title("Устройства рядом")
                            Text("  " + peers.size, fontSize = 15.sp, color = sky)
                            Spacer(Modifier.weight(1f))
                            Tool(Icons.Default.Refresh, "Обновить", sky) {
                                Native.action("refresh")
                            }
                        }
                        if (peers.isEmpty()) {
                            Text(
                                if (ips.isEmpty()) "Подключитесь к Wi-Fi" else "Поиск устройств…",
                                fontSize = 16.sp,
                                fontWeight = FontWeight.SemiBold,
                                modifier = Modifier.padding(top = 10.dp, bottom = 4.dp),
                            )
                            Sub("Откройте Orbita на другом устройстве в этой же сети.")
                        }
                        peers.forEach { p ->
                            Person(p) {
                                peer = p.getString("id")
                                mode = "send"
                            }
                        }
                        TextButton(
                            onClick = { mode = "probe" },
                            contentPadding = PaddingValues(0.dp),
                        ) {
                            Text("+  Найти по IP", color = sky)
                        }
                    }
                }
                item {
                    CardBox {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Avatar(me.optString("avatar"), me.optString("name"))
                            Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                                Label(me.optString("name", "Моё устройство"))
                                Sub(ips.joinToString(" · ").ifEmpty { "Нет подключения" })
                            }
                            Tool(Icons.Default.Edit, "Изменить профиль") { mode = "settings" }
                        }
                        HorizontalDivider(Modifier.padding(vertical = 13.dp), color = line)
                        Row(
                            Modifier.fillMaxWidth().clickable { destination() },
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column(Modifier.weight(1f)) {
                                Sub("Папка приёма")
                                Label(inboxLabel)
                            }
                            Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, tint = muted)
                        }
                    }
                }
            } else {
                item { Text("История передач", fontSize = 27.sp, fontWeight = FontWeight.Bold) }
                item {
                    Row(
                        Modifier.horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(7.dp),
                    ) {
                        listOf("Все", "Отправленные", "Полученные").forEachIndexed { i, t ->
                            FilterChip(
                                selected = filter == i,
                                onClick = { filter = i },
                                label = { Text(t) },
                            )
                        }
                    }
                }
                val shown =
                    jobs.filter {
                        it.finished && (filter == 0 || it.optBoolean("sending") == (filter == 1))
                    }
                if (shown.isEmpty())
                    item {
                        CardBox {
                            Title("Передач пока нет")
                            Gap()
                            Sub("Здесь появятся завершённые и отменённые передачи.")
                        }
                    }
                items(shown, key = { it.getString("id") }) { j ->
                    JobCard(
                        j,
                        {},
                        {
                            jobId = j.getString("id")
                            mode = "details"
                        },
                        {},
                    )
                }
            }
        }
    }
    when (mode) {
        "settings" -> Profile(me, inboxLabel, ::destination, ::close)
        "probe" -> {
            var ip by rememberSaveable { mutableStateOf("") }
            fun back() {
                mode = if (encoded.isEmpty()) "" else "send"
            }
            Sheet("Найти по IP", ::back) {
                Sub("Введите адрес из Orbita на втором устройстве.")
                Gap()
                OutlinedTextField(
                    ip,
                    { ip = it.take(15) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
                    placeholder = { Text("192.168.1.15") },
                )
                Gap()
                Action("Найти устройство", Modifier.fillMaxWidth()) {
                    Native.run {
                        Native.request("probe", "ip" to ip.trim())
                        withContext(Dispatchers.Main) { back() }
                    }
                }
            }
        }
        "send" ->
            Sheet("Новая передача", ::close) {
                var labels by remember { mutableStateOf(emptyList<String>()) }
                LaunchedEffect(encoded) {
                    labels =
                        withContext(Dispatchers.IO) {
                            picks.map { p ->
                                runCatching { Native.disk.display(p) }
                                    .getOrDefault("Файл недоступен")
                            }
                        }
                }
                if (picks.isEmpty()) Sub("Добавьте файлы или целую папку.")
                if (picks.isNotEmpty())
                    LazyColumn(Modifier.fillMaxWidth().heightIn(max = 230.dp)) {
                        items(picks.size) { i ->
                            val p = picks[i]
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Column(Modifier.weight(1f)) {
                                    Label(labels.getOrNull(i) ?: "…")
                                    if (p.folder) Sub("Папка")
                                }
                                Tool(Icons.Default.Close, "Убрать") {
                                    if (!preparing)
                                        encoded = ArrayList(encoded).apply { removeAt(i) }
                                }
                            }
                        }
                    }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    TextButton(onClick = ::chooseFiles, enabled = !preparing) { Text("+ Файлы") }
                    TextButton(onClick = ::chooseFolder, enabled = !preparing) { Text("+ Папка") }
                }
                Gap()
                Title("Получатель")
                peers.forEach { p ->
                    Person(p, p.getString("id") == peer) { peer = p.getString("id") }
                }
                if (peers.isEmpty()) {
                    Gap()
                    Sub("Поиск устройств в сети…")
                    TextButton(onClick = { mode = "probe" }) { Text("Найти по IP") }
                }
                Gap()
                Action(
                    if (preparing) "Подготовка…" else "Отправить",
                    Modifier.fillMaxWidth(),
                    peer.isNotEmpty() && picks.isNotEmpty() && !preparing,
                ) {
                    val target = peer
                    Native.preparing.value = true
                    Native.run {
                        try {
                            Native.disk.enqueue(target, picks)
                            withContext(Dispatchers.Main) {
                                mode = ""
                                peer = ""
                                encoded = arrayListOf()
                                history = false
                            }
                        } finally {
                            Native.preparing.value = false
                        }
                    }
                }
            }
        "verify" ->
            if (job != null && job.optString("state") == "verify") {
                val sending = job.optBoolean("sending")
                val code = job.optString("code")
                Sheet(if (sending) "Сверьте код" else "Входящая передача", ::close) {
                    Label(job.optString("peer"))
                    Gap()
                    Sub(job.optString("title") + "  ·  " + sizeText(job.optLong("total")))
                    Text(
                        code.chunked(3).joinToString(" "),
                        fontSize = 35.sp,
                        color = sky,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = 3.sp,
                        modifier = Modifier.padding(vertical = 16.dp),
                    )
                    Sub("Проверьте все шесть цифр на обоих устройствах.")
                    Gap()
                    if (!sending) {
                        Sub("Папка приёма")
                        TextButton(onClick = ::destination) { Text(inboxLabel) }
                        if (inbox.isEmpty())
                            Sub(
                                "Создайте папку Orbita в загрузках или выберите существующую папку."
                            )
                    }
                    Gap()
                    val needFolder =
                        !sending && (inbox.isBlank() || inboxLabel == "Выберите заново")
                    Action(
                        if (needFolder) "Выбрать папку"
                        else if (job.optBoolean("consent")) "Ждём ответа…"
                        else if (sending) "Код совпадает" else "Принять",
                        Modifier.fillMaxWidth(),
                        !job.optBoolean("consent"),
                    ) {
                        if (needFolder) destination()
                        else Native.action("confirm", "id" to jobId, "code" to code)
                    }
                    TextButton(
                        onClick = {
                            Native.action("cancel", "id" to jobId)
                            close()
                        },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text("Отклонить", color = danger)
                    }
                }
            }
        "cancel" ->
            Sheet("Отменить передачу?", ::close) {
                Sub("Чтобы передать файлы позже, начните новую отправку.")
                Gap()
                Action("Отменить передачу", Modifier.fillMaxWidth()) {
                    Native.action("cancel", "id" to jobId)
                    close()
                }
            }
        "details" -> if (job != null) Details(job, ::close)
    }
}

@Composable
private fun Profile(me: JSONObject, folder: String, choose: () -> Unit, close: () -> Unit) {
    var name by rememberSaveable { mutableStateOf(me.optString("name", Build.MODEL).take(32)) }
    var avatar by rememberSaveable { mutableStateOf(me.optString("avatar", "blue")) }
    val ctx = LocalContext.current
    val picture =
        rememberLauncherForActivityResult(GetContent()) { uri ->
            if (uri != null)
                Native.run {
                    val jpeg = photo(ctx, uri)
                    withContext(Dispatchers.Main) { avatar = jpeg }
                }
        }
    Sheet("Настройки", close) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Avatar(avatar, name)
            TextButton(onClick = { picture.launch("image/*") }) { Text("Загрузить фотографию") }
        }
        Gap()
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            colors.forEach { (key, color) ->
                Box(
                    Modifier.size(35.dp).clip(CircleShape).background(color).clickable {
                        avatar = key
                    },
                    contentAlignment = Alignment.Center,
                ) {
                    if (key == avatar) Icon(Icons.Default.Check, "Выбрано", tint = Color.White)
                }
            }
        }
        Gap()
        OutlinedTextField(
            name,
            { name = it.take(32) },
            label = { Text("Имя устройства") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        Gap()
        Sub("Папка приёма")
        Sub("Выберите отдельную папку, например Orbita в загрузках.")
        TextButton(onClick = choose) { Text(folder) }
        Gap()
        Sub("Имя и аватар видны другим пользователям Orbita в этой сети.")
        Gap()
        Action("Сохранить", Modifier.fillMaxWidth(), name.isNotBlank()) {
            Native.run {
                Native.request("profile", "name" to name, "avatar" to avatar)
                withContext(Dispatchers.Main) { close() }
            }
        }
        Gap()
        Sub("Orbita 0.2.0  ·  Android")
    }
}

@Composable
private fun Details(job: JSONObject, close: () -> Unit) {
    val context = LocalContext.current
    val id = job.getString("id")
    var rows by remember { mutableStateOf<List<Saved>?>(null) }
    var selected by remember { mutableStateOf(setOf<String>()) }
    var confirm by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    LaunchedEffect(id) {
        rows =
            withContext(Dispatchers.IO) {
                if (job.optBoolean("sending") || job.optString("state") != "done") emptyList()
                else Native.disk.entries(id).filter { !it.folder }
            }
    }
    val files = rows ?: return
    Sheet(
        if (confirm) "Подтвердите удаление"
        else if (files.isEmpty()) "Удалить запись?" else "Полученные файлы",
        close,
    ) {
        when {
            files.isEmpty() ->
                Sub(
                    "Из истории исчезнет запись «${job.optString("title")}». Файлы останутся на месте."
                )
            confirm ->
                Sub(
                    "Выбрано файлов — ${selected.size}. Они будут безвозвратно удалены из папки приёма и из истории."
                )
            else -> {
                Sub("Нажмите на файл, чтобы открыть его. Отметьте файлы для удаления.")
                TextButton(
                    onClick = {
                        selected =
                            if (selected.size == files.size) emptySet()
                            else files.map { it.path }.toSet()
                    }
                ) {
                    Text(if (selected.size == files.size) "Снять выделение" else "Выбрать все")
                }
                LazyColumn(Modifier.fillMaxWidth().heightIn(max = 300.dp)) {
                    items(files, key = { it.path }) { file ->
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Checkbox(
                                checked = file.path in selected,
                                onCheckedChange = { v ->
                                    selected = if (v) selected + file.path else selected - file.path
                                },
                            )
                            Column(
                                Modifier.weight(1f)
                                    .clickable {
                                        val open =
                                            Intent(Intent.ACTION_VIEW)
                                                .setDataAndType(file.uri, mime(file.display))
                                                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                                        runCatching { context.startActivity(open) }
                                            .onFailure {
                                                Toast.makeText(
                                                        context,
                                                        "Нет приложения для этого файла",
                                                        Toast.LENGTH_SHORT,
                                                    )
                                                    .show()
                                            }
                                    }
                                    .padding(vertical = 10.dp)
                            ) {
                                Label(file.display)
                                Sub(sizeText(file.size))
                            }
                        }
                    }
                }
            }
        }
        Gap()
        Button(
            onClick = {
                if (files.isNotEmpty() && !confirm) confirm = true
                else {
                    busy = true
                    Native.run {
                        try {
                            Native.disk.delete(id, selected)
                            withContext(Dispatchers.Main) { close() }
                        } finally {
                            withContext(Dispatchers.Main) { busy = false }
                        }
                    }
                }
            },
            enabled = !busy && (files.isEmpty() || selected.isNotEmpty()),
            modifier = Modifier.fillMaxWidth(),
            colors =
                ButtonDefaults.buttonColors(
                    containerColor = Color(0xffbb3045),
                    contentColor = Color.White,
                ),
        ) {
            Text(
                if (files.isEmpty()) "Удалить запись"
                else if (confirm) "Удалить с устройства" else "Удалить (${selected.size})"
            )
        }
    }
}
