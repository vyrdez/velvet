package com.velvet.tv

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.ActiveStreamInfo
import com.velvet.tv.model.StreamSource
import com.velvet.tv.theme.VelvetCanvas
import com.velvet.tv.theme.VelvetTvTheme
import com.velvet.tv.ui.DetailScreen
import com.velvet.tv.ui.HomeScreen
import com.velvet.tv.ui.PlayerScreen
import com.velvet.tv.ui.SearchScreen
import kotlinx.coroutines.launch

private data class ActivePlaybackSession(
    val title: String,
    val source: StreamSource,
    val info: ActiveStreamInfo,
)

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val bridge = VelvetCoreBridge(applicationContext)

        setContent {
            VelvetTvTheme {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(VelvetCanvas)
                ) {
                    VelvetTvApp(bridge = bridge)
                }
            }
        }
    }
}

@Composable
private fun VelvetTvApp(bridge: VelvetCoreBridge) {
    val navController = rememberNavController()
    val scope = rememberCoroutineScope()
    var activePlayback by remember { mutableStateOf<ActivePlaybackSession?>(null) }

    NavHost(
        navController = navController,
        startDestination = "home",
    ) {
        composable("home") {
            HomeScreen(
                bridge = bridge,
                onOpenDetail = { mediaType, id ->
                    navController.navigate("detail/$mediaType/$id")
                },
                onOpenSearch = {
                    navController.navigate("search")
                },
            )
        }

        composable("search") {
            SearchScreen(
                bridge = bridge,
                onBack = { navController.popBackStack() },
                onOpenDetail = { mediaType, id ->
                    navController.navigate("detail/$mediaType/$id")
                },
            )
        }

        composable(
            route = "detail/{mediaType}/{id}",
            arguments = listOf(
                navArgument("mediaType") { type = NavType.StringType },
                navArgument("id") { type = NavType.LongType },
            ),
        ) { backStackEntry ->
            val mediaType = backStackEntry.arguments?.getString("mediaType") ?: "movie"
            val id = backStackEntry.arguments?.getLong("id") ?: 0L

            DetailScreen(
                bridge = bridge,
                mediaType = mediaType,
                mediaId = id,
                onBack = { navController.popBackStack() },
                onPlayStream = { title, source, info ->
                    activePlayback = ActivePlaybackSession(title, source, info)
                    navController.navigate("player")
                },
            )
        }

        composable("player") {
            val session = activePlayback
            if (session != null) {
                PlayerScreen(
                    bridge = bridge,
                    title = session.title,
                    source = session.source,
                    initialStreamInfo = session.info,
                    onExit = {
                        val hash = session.info.infoHash
                        activePlayback = null
                        scope.launch { bridge.stopStream(hash) }
                        navController.popBackStack()
                    },
                )
            }
        }
    }
}
