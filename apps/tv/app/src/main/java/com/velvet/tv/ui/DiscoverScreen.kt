package com.velvet.tv.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.foundation.lazy.list.TvLazyColumn
import androidx.tv.foundation.lazy.list.items
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.PillRadius
import com.velvet.tv.theme.VelvetActivePillFill
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusPillFill
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.ui.components.VelvetSkeletonHero
import com.velvet.tv.ui.components.VelvetSkeletonRow
import java.util.Locale

private val NetflixGenreCarousels: List<Pair<String, Int>> = listOf(
    "Action & Adventure" to 28,
    "Sci-Fi & Fantasy" to 878,
    "Thrillers" to 53,
    "Top Drama" to 18,
    "Comedy" to 35,
    "Horror & Mystery" to 27,
)

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun DiscoverScreen(
    bridge: VelvetCoreBridge,
    activeProfile: TvProfile? = null,
    onSelectTab: (TvNavTab) -> Unit = {},
    onExpandNav: () -> Unit = {},
    onOpenDetail: (mediaType: String, id: Long) -> Unit,
    onPlayNow: (mediaType: String, id: Long) -> Unit = onOpenDetail,
    onContextMenu: (item: MediaItem, isContinueWatching: Boolean) -> Unit = { _, _ -> },
) {
    val localCountry = remember {
        val code = Locale.getDefault().country.uppercase(Locale.ROOT)
        val name = Locale.getDefault().displayCountry
        if (code.length == 2 && code !in setOf("KR", "JP") && name.isNotBlank()) {
            name to code
        } else {
            "Indonesian" to "ID"
        }
    }
    val regionTabs = remember(localCountry) {
        listOf(
            "All" to "all",
            "Korean" to "korean",
            "Japanese" to "japanese",
            "Asian" to "asian",
            localCountry.first to localCountry.second,
        )
    }

    var selectedRegionIdx by remember { mutableIntStateOf(0) }
    var carousels by remember { mutableStateOf<List<Pair<String, List<MediaItem>>>>(emptyList()) }
    var spotlight by remember { mutableStateOf<MediaItem?>(null) }
    var isLoading by remember { mutableStateOf(true) }
    val heroPlayRequester = remember { FocusRequester() }

    val activeRegion = regionTabs[selectedRegionIdx].second

    LaunchedEffect(activeRegion) {
        if (carousels.isEmpty()) isLoading = true
        runCatching {
            val built = mutableListOf<Pair<String, List<MediaItem>>>()
            val kr = runCatching { bridge.getDiscoverFeed(genreId = null, region = "korean") }.getOrDefault(emptyList())
            val jp = runCatching { bridge.getDiscoverFeed(genreId = null, region = "japanese") }.getOrDefault(emptyList())
            if (activeRegion != "all" && activeRegion != "korean" && activeRegion != "japanese") {
                val regional = runCatching { bridge.getDiscoverFeed(genreId = null, region = activeRegion) }.getOrDefault(emptyList())
                if (regional.isNotEmpty()) built += "${regionTabs[selectedRegionIdx].first} Picks" to regional
            }
            if (kr.isNotEmpty()) built += "Trending in Korea" to kr
            if (jp.isNotEmpty()) built += "Japanese Cinema" to jp
            NetflixGenreCarousels.forEach { (title, genreId) ->
                val list = runCatching { bridge.getDiscoverFeed(genreId = genreId, region = activeRegion) }.getOrDefault(emptyList())
                if (list.isNotEmpty()) built += title to list
            }
            built
        }.onSuccess { built ->
            if (built.isNotEmpty()) {
                carousels = built
                spotlight = built.firstOrNull()?.second?.firstOrNull()
            }
        }
        isLoading = false
    }

    LaunchedEffect(carousels.isNotEmpty()) {
        if (carousels.isNotEmpty()) {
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
            isLoading && carousels.isEmpty() -> {
                Column(
                    modifier = Modifier.fillMaxSize(),
                    verticalArrangement = Arrangement.spacedBy(22.dp),
                ) {
                    VelvetSkeletonHero(height = 420.dp)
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
            else -> {
                val activeHero = spotlight ?: carousels.firstOrNull()?.second?.firstOrNull()
                TvLazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(bottom = 48.dp),
                    verticalArrangement = Arrangement.spacedBy(22.dp),
                ) {
                    if (activeHero != null) {
                        item(key = "discover_hero") {
                            CinemaHero(
                                item = activeHero,
                                eyebrow = "DISCOVER",
                                playFocusRequester = heroPlayRequester,
                                onPlay = { onPlayNow(activeHero.mediaType, activeHero.id) },
                                onMoreInfo = { onOpenDetail(activeHero.mediaType, activeHero.id) },
                                onExpandNav = onExpandNav,
                                heroHeightDp = 420,
                            )
                        }
                    }

                    // Sleek borderless monochrome regional filter pills (no boxy genre tile grid!)
                    item(key = "discover_region_pills") {
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(start = VelvetContentStart, end = 44.dp),
                        ) {
                            regionTabs.forEachIndexed { idx, (label, _) ->
                                val isSelected = idx == selectedRegionIdx
                                val interaction = remember { MutableInteractionSource() }
                                val focused by interaction.collectIsFocusedAsState()
                                Box(
                                    modifier = Modifier
                                        .clip(RoundedCornerShape(PillRadius))
                                        .background(
                                            when {
                                                focused -> VelvetFocusPillFill
                                                isSelected -> VelvetActivePillFill
                                                else -> Color(0x0FFFFFFF)
                                            },
                                        )
                                        .focusable(interactionSource = interaction)
                                        .clickable(interactionSource = interaction, indication = null) {
                                            selectedRegionIdx = idx
                                        }
                                        .padding(horizontal = 16.dp, vertical = 8.dp),
                                ) {
                                    Text(
                                        text = label,
                                        color = if (isSelected || focused) VelvetFg else VelvetMuted,
                                        fontSize = 13.sp,
                                        fontWeight = if (isSelected || focused) FontWeight.SemiBold else FontWeight.Normal,
                                        maxLines = 1,
                                    )
                                }
                            }
                        }
                    }

                    items(carousels, key = { it.first }) { (title, rowItems) ->
                        MediaPosterRail(
                            title = title,
                            items = rowItems,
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
