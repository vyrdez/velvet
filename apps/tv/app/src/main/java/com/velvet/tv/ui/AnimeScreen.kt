package com.velvet.tv.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import androidx.tv.foundation.lazy.list.TvLazyColumn
import androidx.tv.foundation.lazy.list.items
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.PillRadius
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPopoverBorder
import com.velvet.tv.theme.VelvetPopoverGlass
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.theme.VelvetSecondaryFill
import com.velvet.tv.ui.components.VelvetFrostedPopover
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetRemoteHintBar

private val AnimeKinds = listOf("Seasons" to "seasons", "Movies" to "movies")
private val AnimeSeasons = listOf("All Seasons" to "all", "Winter" to "winter", "Spring" to "spring", "Summer" to "summer", "Fall" to "fall")
private val AnimeYears = listOf<Pair<String, Int?>>(
    "All Years" to null,
    "2026" to 2026,
    "2025" to 2025,
    "2024" to 2024,
    "2023" to 2023,
    "2022" to 2022,
)

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun AnimeScreen(
    bridge: VelvetCoreBridge,
    activeProfile: TvProfile? = null,
    onSelectTab: (TvNavTab) -> Unit = {},
    onExpandNav: () -> Unit = {},
    onOpenDetail: (mediaType: String, id: Long) -> Unit,
    onPlayNow: (mediaType: String, id: Long) -> Unit = onOpenDetail,
    onContextMenu: (item: MediaItem, isContinueWatching: Boolean) -> Unit = { _, _ -> },
) {
    var selectedKindIdx by remember { mutableIntStateOf(0) }
    var selectedSeasonIdx by remember { mutableIntStateOf(0) }
    var selectedYearIdx by remember { mutableIntStateOf(0) }
    var showSeasonMenu by remember { mutableStateOf(false) }
    var showYearMenu by remember { mutableStateOf(false) }

    var animeItems by remember { mutableStateOf<List<MediaItem>>(emptyList()) }
    var extraItems by remember { mutableStateOf<List<MediaItem>>(emptyList()) }
    var spotlight by remember { mutableStateOf<MediaItem?>(null) }
    var isLoading by remember { mutableStateOf(true) }
    var errorMessage by remember { mutableStateOf<String?>(null) }
    val heroPlayRequester = remember { FocusRequester() }

    val activeKind = AnimeKinds[selectedKindIdx].second
    val activeSeason = AnimeSeasons[selectedSeasonIdx].second
    val activeYear = AnimeYears[selectedYearIdx].second

    LaunchedEffect(activeKind, activeSeason, activeYear) {
        isLoading = true
        errorMessage = null
        runCatching {
            val primary = bridge.getAnimeFeed(kind = activeKind, season = activeSeason, year = activeYear)
            val secondary = runCatching { bridge.getCategoryFeed("airing_now_anime") }.getOrDefault(emptyList())
            primary to secondary
        }.onSuccess { (primary, secondary) ->
            animeItems = primary
            extraItems = secondary
            spotlight = primary.firstOrNull() ?: secondary.firstOrNull()
        }.onFailure { err ->
            errorMessage = err.message ?: "Failed to load Anime catalog"
        }
        isLoading = false
    }

    LaunchedEffect(animeItems.isNotEmpty()) {
        if (animeItems.isNotEmpty()) {
            runCatching { heroPlayRequester.requestFocus() }
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack),
    ) {
        Column(modifier = Modifier.fillMaxSize()) {
            // Dedicated top bar above TvLazyColumn so zero overlap is possible at any scroll/focus state
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .zIndex(2f)
                    .background(VelvetPureBlack)
                    .padding(start = 82.dp, end = 44.dp, top = 22.dp, bottom = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(24.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    AnimeKinds.forEachIndexed { idx, (label, _) ->
                        val isSelected = idx == selectedKindIdx
                        val interaction = remember { MutableInteractionSource() }
                        val focused by interaction.collectIsFocusedAsState()
                        Column(
                            horizontalAlignment = Alignment.CenterHorizontally,
                            modifier = Modifier
                                .clip(RoundedCornerShape(4.dp))
                                .then(
                                    if (focused) Modifier.border(1.5.dp, VelvetFg.copy(alpha = 0.85f), RoundedCornerShape(4.dp))
                                    else Modifier
                                )
                                .focusable(interactionSource = interaction)
                                .clickable(interactionSource = interaction, indication = null) { selectedKindIdx = idx }
                                .padding(horizontal = 4.dp, vertical = 4.dp),
                        ) {
                            Text(
                                text = label,
                                color = if (isSelected || focused) VelvetFg else VelvetMuted,
                                fontSize = 15.sp,
                                fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Normal,
                            )
                            Spacer(Modifier.height(4.dp))
                            Box(
                                modifier = Modifier
                                    .width(32.dp)
                                    .height(2.5.dp)
                                    .clip(RoundedCornerShape(PillRadius))
                                    .background(if (isSelected) VelvetRed else Color.Transparent),
                            )
                        }
                    }
                }

                Row(
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.Top,
                ) {
                    Box {
                        FrostedFilterPill(
                            label = AnimeSeasons[selectedSeasonIdx].first,
                            onClick = {
                                showSeasonMenu = !showSeasonMenu
                                showYearMenu = false
                            },
                        )
                        if (showSeasonMenu) {
                            VelvetFrostedPopover(
                                modifier = Modifier
                                    .padding(top = 42.dp)
                                    .width(156.dp),
                            ) {
                                Column(modifier = Modifier.padding(6.dp)) {
                                    AnimeSeasons.forEachIndexed { idx, (label, _) ->
                                        DropdownMenuRow(
                                            label = label,
                                            selected = idx == selectedSeasonIdx,
                                            onClick = {
                                                selectedSeasonIdx = idx
                                                showSeasonMenu = false
                                            },
                                        )
                                    }
                                }
                            }
                        }
                    }

                    Box {
                        FrostedFilterPill(
                            label = AnimeYears[selectedYearIdx].first,
                            onClick = {
                                showYearMenu = !showYearMenu
                                showSeasonMenu = false
                            },
                        )
                        if (showYearMenu) {
                            VelvetFrostedPopover(
                                modifier = Modifier
                                    .padding(top = 42.dp)
                                    .width(136.dp),
                            ) {
                                Column(modifier = Modifier.padding(6.dp)) {
                                    AnimeYears.forEachIndexed { idx, (label, _) ->
                                        DropdownMenuRow(
                                            label = label,
                                            selected = idx == selectedYearIdx,
                                            onClick = {
                                                selectedYearIdx = idx
                                                showYearMenu = false
                                            },
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            ) {
                when {
                    isLoading -> {
                        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                            Text("Loading Anime...", color = VelvetMuted, fontSize = 14.sp)
                        }
                    }
                    errorMessage != null -> {
                        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                            Text(errorMessage.orEmpty(), color = VelvetMuted, fontSize = 14.sp)
                        }
                    }
                    else -> {
                        val activeHero = spotlight ?: animeItems.firstOrNull()
                        TvLazyColumn(
                            modifier = Modifier.fillMaxSize(),
                            contentPadding = PaddingValues(bottom = 52.dp),
                            verticalArrangement = Arrangement.spacedBy(22.dp),
                        ) {
                            if (activeHero != null) {
                                item(key = "anime_hero") {
                                    CinemaHero(
                                        item = activeHero,
                                        eyebrow = "ANIME",
                                        playFocusRequester = heroPlayRequester,
                                        onPlay = { onPlayNow(activeHero.mediaType, activeHero.id) },
                                        onMoreInfo = { onOpenDetail(activeHero.mediaType, activeHero.id) },
                                        onExpandNav = onExpandNav,
                                        heroHeightDp = 360,
                                        topContentPaddingDp = 0,
                                    )
                                }
                            }

                            val rows = buildList {
                                val primaryLabel = if (activeKind == "movies") "Anime Movies" else "Airing This Season"
                                if (animeItems.isNotEmpty()) add(primaryLabel to animeItems)
                                if (extraItems.isNotEmpty() && extraItems != animeItems) {
                                    add("Popular Anime" to extraItems)
                                }
                            }

                            items(rows, key = { it.first }) { (title, rowItems) ->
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

        TvLeftRail(
            activeTab = TvNavTab.Anime,
            activeProfile = activeProfile,
            onSelectTab = onSelectTab,
            onExpandNav = onExpandNav,
            modifier = Modifier.align(Alignment.CenterStart),
        )

        Box(
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .padding(end = 34.dp, bottom = 8.dp),
        ) {
            VelvetRemoteHintBar(
                hints = VelvetRemoteHintDefaults,
                modifier = Modifier.width(340.dp),
            )
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun FrostedFilterPill(
    label: String,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        modifier = Modifier
            .clip(RoundedCornerShape(PillRadius))
            .background(if (focused) Color(0x36FFFFFF) else VelvetPopoverGlass)
            .border(1.dp, if (focused) VelvetFg else VelvetPopoverBorder, RoundedCornerShape(PillRadius))
            .focusable(interactionSource = interaction)
            .clickable(interactionSource = interaction, indication = null, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 8.dp),
    ) {
        Text(
            text = label,
            color = VelvetFg,
            fontSize = 12.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
        )
        Image(
            imageVector = VelvetIcons.ChevronDown,
            contentDescription = null,
            modifier = Modifier.size(14.dp),
            colorFilter = ColorFilter.tint(VelvetFg),
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun DropdownMenuRow(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(8.dp))
            .background(
                when {
                    focused -> Color(0x2BFFFFFF)
                    selected -> VelvetSecondaryFill
                    else -> Color.Transparent
                },
            )
            .focusable(interactionSource = interaction)
            .clickable(interactionSource = interaction, indication = null, onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 8.dp),
    ) {
        Text(
            text = label,
            color = if (selected || focused) VelvetFg else VelvetMuted,
            fontSize = 12.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
        )
        if (selected) {
            Image(
                imageVector = VelvetIcons.Check,
                contentDescription = null,
                modifier = Modifier.size(14.dp),
                colorFilter = ColorFilter.tint(VelvetRed),
            )
        }
    }
}
