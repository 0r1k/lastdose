package net.or1k.lastdose

import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import kotlinx.coroutines.launch
import net.or1k.lastdose.ui.LastDoseRoute
import net.or1k.lastdose.ui.LastDoseTheme
import net.or1k.lastdose.ui.MainViewModel

class MainActivity : ComponentActivity() {
    private val model: MainViewModel by viewModels {
        val app = application as LastDoseApp
        viewModelFactory { initializer { MainViewModel(app.repository, app.clock, app.settings) } }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val bars = SystemBarStyle.dark(Color.TRANSPARENT)
        enableEdgeToEdge(bars, bars)
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) { model.keepFresh() }
        }
        setContent {
            LastDoseTheme { LastDoseRoute(model) }
        }
    }
}
