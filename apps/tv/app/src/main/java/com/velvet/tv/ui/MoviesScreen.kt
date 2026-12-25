package com.velvet.tv.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.foundation.lazy.list.TvLazyColumn
import androidx.tv.foundation.lazy.list.items
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.data.CategoryFeed
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.ui.components.VelvetSkeletonHero
import com.velvet.tv.ui.components.VelvetSkeletonRow

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun MoviesScreen(
    bridge: VelvetCoreBridge,
    activeProfile: TvProfile? = null,
    onSelectTab: (TvNavTab) -> Unit = {},
    onExpandNav: () -> Unit = {},
    onOpenDetail: (mediaType: String, id: Long) -> Unit,
    onPlayNow: (mediaType: String, id: Long) -> Unit = onOpenDetail,
    onContextMenu: (item: MediaItem, isContinueWatching: Boolean) -> Unit = { _, _ -> },
) {
    var feed by remember { mutableStateOf<CategoryFeed?>(null) }
    var spotlight by remember { mutableStateOf<MediaItem?>(null) }
    var isLoading by remember { mutableStateOf(true) }
    var errorMessage by remember { mutableStateOf<String?>(null) }
    val heroPlayRequester = remember { FocusRequester() }

    LaunchedEffect(Unit) {
        if (feed == null) isLoading = true
        errorMessage = null
        runCatching { bridge.getMoviesFeed() }
            .onSuccess { loaded ->
                feed = loaded
                spotlight = loaded.hero ?: loaded.rows.firstOrNull()?.items?.firstOrNull()
            }
            .onFailure { err ->
                if (feed == null) {
                    errorMessage = err.message ?: "Failed to load Movies"
                }
            }
        isLoading = false
    }

    LaunchedEffect(feed != null) {
        if (feed != null) {
            withFrameNanos { }
            runCatching { heroPlayRequester.requestFocus() }
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack),
    ) {
        when {
            isLoading && feed == null -> {
                Column(
                    modifier = Modifier.fillMaxSize(),
                    verticalArrangement = Arrangement.spacedBy(22.dp),
                ) {
                    VelvetSkeletonHero(height = 440.dp)
                    VelvetSkeletonRow(
                        cardWidth = 248.dp,
                        cardHeight = 140.dp,
                        count = 5,
                        modifier = Modifier.padding(start = VelvetContentStart),
                    )
                    VelvetSkeletonRow(
                        cardWidth = 248.dp,
                        cardHeight = 140.dp,
                        count = 5,
                        modifier = Modifier.padding(start = VelvetContentStart),
                    )
                }
            }
            errorMessage != null && feed == null -> {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Text(errorMessage.orEmpty(), color = VelvetMuted, fontSize = 14.sp)
                }
            }
            feed != null -> {
                val moviesFeed = feed!!
                val activeHero = spotlight ?: moviesFeed.hero
                TvLazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(bottom = 48.dp),
                    verticalArrangement = Arrangement.spacedBy(22.dp),
                ) {
                    if (activeHero != null) {
                        item(key = "movies_hero") {
                            CinemaHero(
                                item = activeHero,
                                eyebrow = "FILM",
                                playFocusRequester = heroPlayRequester,
                                onPlay = { onPlayNow(activeHero.mediaType, activeHero.id) },
                                onMoreInfo = { onOpenDetail(activeHero.mediaType, activeHero.id) },
                                onExpandNav = onExpandNav,
                            )
                        }
                    }

                    items(moviesFeed.rows.filter { it.items.isNotEmpty() }, key = { it.title }) { row ->
                        MediaPosterRail(
                            title = row.title,
                            items = row.items,
                            onItemFocused = { spotlight = it },
                            onItemClick = { onOpenDetail(it.mediaType, it.id) },
                            onItemLongClick = { onContextMenu(it, false) },
                            onEdgeLeft = onExpandNav,
                        )
                    }
                }
            }
        }
    }
}
