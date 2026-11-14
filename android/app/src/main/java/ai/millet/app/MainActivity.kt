package ai.millet.app

import android.os.Bundle
import android.widget.Button
import android.widget.EditText
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import ai.millet.ffi.FfiFeedback
import ai.millet.ffi.MilletSession

class MainActivity : AppCompatActivity() {
    private lateinit var session: MilletSession
    private lateinit var statusView: TextView
    private lateinit var logView: TextView
    private lateinit var command: EditText

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)

        statusView = findViewById(R.id.status)
        logView = findViewById(R.id.log)
        command = findViewById(R.id.command)

        val db = filesDir.resolve("millet.db").absolutePath
        val allow = intent.getStringArrayListExtra(EXTRA_ALLOW_HOSTS)?.toList().orEmpty()
        session = MilletSession.create(db, allow)
        append("session ${session.version()} db=$db allow=$allow")
        ensureDefaultSlm()
        val tok = filesDir.resolve("tokenizer.mltk")
        val weights = filesDir.resolve("model.mlnn")
        if (tok.isFile && weights.isFile) {
            runCatching {
                session.loadSlm(tok.absolutePath, weights.absolutePath)
                append("slm loaded from filesDir")
            }.onFailure { append("slm load: ${it.message}") }
        }
        refreshStatus()

        findViewById<Button>(R.id.observe).setOnClickListener { observe() }
        findViewById<Button>(R.id.fetch).setOnClickListener { fetch() }
        findViewById<Button>(R.id.add).setOnClickListener { add() }
        findViewById<Button>(R.id.propose).setOnClickListener { propose() }
        findViewById<Button>(R.id.approve).setOnClickListener { approve() }
        findViewById<Button>(R.id.run).setOnClickListener { runPlan() }
        findViewById<Button>(R.id.donePos).setOnClickListener { done(FfiFeedback.POSITIVE) }
        findViewById<Button>(R.id.doneNeg).setOnClickListener { done(FfiFeedback.NEGATIVE) }
        findViewById<Button>(R.id.refresh).setOnClickListener { refreshStatus() }
    }

    private fun observe() {
        runCatching {
            val out = session.observe(command.text.toString())
            append("exit=${out.exitCode} $ ${out.command}\n${out.stdout}${out.stderr}")
        }.onFailure { append("observe: ${it.message}") }
        refreshStatus()
    }

    private fun fetch() {
        runCatching {
            val out = session.fetch(command.text.toString())
            append("fetch status=${out.exitCode} type=${out.stderr} url=${out.command}\n${out.stdout}")
        }.onFailure { append("fetch: ${it.message}") }
        refreshStatus()
    }

    private fun add() {
        runCatching {
            val n = session.add(command.text.toString())
            append("draft=$n")
        }.onFailure { append("add: ${it.message}") }
        refreshStatus()
    }

    private fun propose() {
        runCatching {
            val intentText = command.text.toString().ifBlank { null }
            val plan = session.propose(intentText)
            append("pending origin=${plan.origin} steps=${plan.steps.size}")
            plan.steps.forEach { append("  [${it.index}] (${it.access}) ${it.command}") }
        }.onFailure { append("propose: ${it.message}") }
        refreshStatus()
    }

    private fun approve() {
        runCatching {
            session.approve()
            append("approved")
        }.onFailure { append("approve: ${it.message}") }
        refreshStatus()
    }

    private fun runPlan() {
        runCatching {
            val outs = session.run()
            outs.forEach { append("exit=${it.exitCode} $ ${it.command}\n${it.stdout}${it.stderr}") }
        }.onFailure { append("run: ${it.message}") }
        refreshStatus()
    }

    private fun done(feedback: FfiFeedback) {
        runCatching {
            append("learned=${session.done(feedback)}")
        }.onFailure { append("done: ${it.message}") }
        refreshStatus()
    }

    private fun refreshStatus() {
        runCatching {
            val s = session.status()
            statusView.text =
                "millet ${session.version()}  mode=${s.mode}  net=${s.network}  slm=${s.slm}  draft=${s.draft}  pending=${s.pending}  audit=${s.audit}"
        }.onFailure {
            statusView.text = "status error: ${it.message}"
        }
    }

    private fun append(line: String) {
        if (logView.text.isNotEmpty()) {
            logView.append("\n")
        }
        logView.append(line)
    }

    private fun ensureDefaultSlm() {
        val tok = filesDir.resolve("tokenizer.mltk")
        val weights = filesDir.resolve("model.mlnn")
        if (tok.isFile && weights.isFile) {
            return
        }
        val copied = runCatching {
            copyAssetIfPresent("tokenizer.mltk", tok) &&
                copyAssetIfPresent("model.mlnn", weights)
        }.getOrDefault(false)
        if (copied) {
            append("slm seeded from assets")
        }
    }

    private fun copyAssetIfPresent(name: String, dest: java.io.File): Boolean {
        val names = assets.list("")?.toList().orEmpty()
        if (name !in names) {
            return false
        }
        assets.open(name).use { input ->
            dest.outputStream().use { output -> input.copyTo(output) }
        }
        return dest.isFile
    }

    companion object {
        const val EXTRA_ALLOW_HOSTS = "ai.millet.app.ALLOW_HOSTS"
    }
}
