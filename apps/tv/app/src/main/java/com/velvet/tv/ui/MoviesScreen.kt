package com.velvet.tv.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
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
import androidx.tv.foundation.lazy.list.itemsIndexed
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.ui.components.VelvetSkeletonHero
import com.velvet.tv.ui.components.VelvetSkeletonRow
import kotlinx.coroutines.CancellationException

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
    var feed by remember { mutableStateOf(TvBrowseFeedCache.moviesFeed) }
    var isLoading by remember { mutableStateOf(TvBrowseFeedCache.moviesFeed == null) }
    var errorMessage by remember { mutableStateOf<String?>(null) }
    val heroPlayRequester = remember { FocusRequester() }

    LaunchedEffect(Unit) {
        if (feed == null) isLoading = true
        errorMessage = null
        try {
            val loaded = bridge.getMoviesFeed()
            TvBrowseFeedCache.moviesFeed = loaded
            feed = loaded
        } catch (ce: CancellationException) {
            throw ce
        } catch (err: Exception) {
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
                    verticalArrangement = Arrangement.spacedBy(18.dp),
                ) {
                    VelvetSkeletonHero(height = 316.dp)
                    VelvetSkeletonRow(
                        cardWidth = TvRowCardWidth,
                        cardHeight = TvRowCardHeight,
                        count = 4,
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
                val activeHero = remember(moviesFeed) {
                    moviesFeed.hero ?: moviesFeed.rows.firstOrNull()?.items?.firstOrNull()
                }
                val rows = remember(moviesFeed, activeHero) {
                    moviesFeed.rows
                        .mapIndexedNotNull { idx, row ->
                            val items = if (idx == 0) deduplicateHeroItem(row.items, activeHero) else row.items
                            if (items.isNotEmpty()) row.title to items else null
                        }
                }

                // Hero lives cleanly as item 0 inside TvLazyColumn so scrolling down never orphans Play/More Info
                TvLazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(bottom = 36.dp),
                    verticalArrangement = Arrangement.spacedBy(18.dp),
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

                    itemsIndexed(rows, key = { _, pair -> pair.first }) { _, (title, items) ->
                        MediaPosterRail(
                            title = title,
                            items = items,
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
