package com.geopolit.game

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.os.Process

// Restarting the game for settings and content that are read at start: this activity runs in its own
// process (":restart"), ends the game's process and starts the game again.
class RestartActivity : Activity() {
    override fun onCreate(s: Bundle?) {
        super.onCreate(s)
        val pid = intent.getIntExtra("pid", -1)
        if (pid > 0) Process.killProcess(pid)
        startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK))
        finish()
        Runtime.getRuntime().exit(0)
    }

    companion object {
        fun restart(a: Activity) {
            a.startActivity(Intent(a, RestartActivity::class.java).putExtra("pid", Process.myPid()).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            a.finish()
        }
    }
}
