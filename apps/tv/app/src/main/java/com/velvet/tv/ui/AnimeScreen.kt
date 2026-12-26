package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusGroup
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
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.text.font.FontWeight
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
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.TvSafeMarginX
import com.velvet.tv.theme.TvSafeMarginY
import com.velvet.tv.theme.VelvetActivePillFill
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusFill
import com.velvet.tv.theme.VelvetFocusRing
import com.velvet.tv.theme.VelvetGlassChip
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.ui.components.VelvetGlidingFocusBox
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetPickerOption
import com.velvet.tv.ui.components.VelvetSkeletonHero
import com.velvet.tv.ui.components.VelvetSkeletonRow
import com.velvet.tv.ui.components.VelvetTvPickerModal
import com.velvet.tv.ui.components.velvetBlockFocusWhen
import kotlinx.coroutines.CancellationException

private val AnimeKinds = listOf("Seasons" to "seasons", "Movies" to "movies")

private val AnimeSeasonOptions: List<VelvetPickerOption<String>> = listOf(
    VelvetPickerOption(value = "all", label = "All Seasons", subtitle = "Show anime from every season"),
    VelvetPickerOption(value = "winter", label = "Winter", subtitle = "January – March"),
    VelvetPickerOption(value = "spring", label = "Spring", subtitle = "April – June"),
    VelvetPickerOption(value = "summer", label = "Summer", subtitle = "July – September"),
    VelvetPickerOption(value = "fall", label = "Fall", subtitle = "October – December"),
)

private val AnimeYearOptions: List<VelvetPickerOption<Int?>> = listOf(
    VelvetPickerOption(value = null, label = "All Years"),
    VelvetPickerOption(value = 2026, label = "2026"),
    VelvetPickerOption(value = 2025, label = "2025"),
    VelvetPickerOption(value = 2024, label = "2024"),
    VelvetPickerOption(value = 2023, label = "2023"),
    VelvetPickerOption(value = 2022, label = "2022"),
)

private fun shortSeasonLabel(value: String): String = when (value) {
    "winter" -> "Winter"
    "spring" -> "Spring"
    "summer" -> "Summer"
    "fall" -> "Fall"
    else -> "All"
}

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
    var selectedSeason by remember { mutableStateOf("all") }
    var selectedYear by remember { mutableStateOf<Int?>(null) }
    var showSeasonModal by remember { mutableStateOf(false) }
    var showYearModal by remember { mutableStateOf(false) }

    val activeKind = AnimeKinds[selectedKindIdx].second
    val cacheKey = "${activeKind}_${selectedSeason}_${selectedYear ?: "all"}"

    val initialCached = TvBrowseFeedCache.animeByKey[cacheKey]
    var animeItems by remember { mutableStateOf(initialCached?.first.orEmpty()) }
    var extraItems by remember { mutableStateOf(initialCached?.second.orEmpty()) }
    var isLoading by remember { mutableStateOf(initialCached == null) }
    var errorMessage by remember { mutableStateOf<String?>(null) }
    var didInitialFocus by remember { mutableStateOf(false) }

    val heroPlayRequester = remember { FocusRequester() }
    val seasonsTabRequester = remember { FocusRequester() }
    val seasonTriggerRequester = remember { FocusRequester() }
    val yearTriggerRequester = remember { FocusRequester() }
    val anyModalOpen = showSeasonModal || showYearModal

    LaunchedEffect(cacheKey) {
        val cached = TvBrowseFeedCache.animeByKey[cacheKey]
        if (cached != null) {
            animeItems = cached.first
            extraItems = cached.second
            isLoading = false
        } else if (animeItems.isEmpty()) {
            isLoading = true
        }
        errorMessage = null
        try {
            val primary = bridge.getAnimeFeed(kind = activeKind, season = selectedSeason, year = selectedYear)
            val secondary = try {
                bridge.getCategoryFeed("airing_now_anime")
            } catch (ce: CancellationException) {
                throw ce
            } catch (_: Exception) {
                emptyList()
            }
            TvBrowseFeedCache.animeByKey[cacheKey] = primary to secondary
            animeItems = primary
            extraItems = secondary
        } catch (ce: CancellationException) {
            throw ce
        } catch (err: Exception) {
            if (animeItems.isEmpty()) {
                errorMessage = err.message ?: "Failed to load Anime catalog"
            }
        }
        isLoading = false
    }

    LaunchedEffect(animeItems.isNotEmpty()) {
        if (animeItems.isNotEmpty() && !didInitialFocus) {
            didInitialFocus = true
            withFrameNanos { }
            runCatching { heroPlayRequester.requestFocus() }
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack),
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .velvetBlockFocusWhen(anyModalOpen),
        ) {
            // ONE unified D-pad control bar pinned cleanly above TvLazyColumn so top bar + hero + row #1
            // are ALL immediately visible above the fold at 960x540dp on initial entry.
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(VelvetPureBlack)
                    .padding(
                        start = VelvetContentStart,
                        end = TvSafeMarginX,
                        top = TvSafeMarginY,
                        bottom = 8.dp,
                    ),
            ) {
                VelvetGlidingFocusBox(
                    cornerRadius = FocusCornerRadius,
                    fillColor = VelvetFocusFill,
                    borderColor = VelvetFocusRing,
                    borderWidth = 1.5.dp,
                    modifier = Modifier.focusGroup(),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        // Segmented control: Seasons | Movies
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(3.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier
                                .clip(RoundedCornerShape(FocusCornerRadius + 2.dp))
                                .background(Color(0x22FFFFFF))
                                .border(1.dp, Color(0x1EFFFFFF), RoundedCornerShape(FocusCornerRadius + 2.dp))
                                .padding(3.dp),
                        ) {
                            AnimeKinds.forEachIndexed { idx, (label, _) ->
                                val isSelected = idx == selectedKindIdx
                                val interaction = remember { MutableInteractionSource() }
                                val focused by interaction.collectIsFocusedAsState()
                                val selectKind = { selectedKindIdx = idx }
                                Box(
                                    contentAlignment = Alignment.Center,
                                    modifier = Modifier
                                        .height(30.dp)
                                        .then(if (idx == 0) Modifier.focusRequester(seasonsTabRequester) else Modifier)
                                        .then(
                                            if (animeItems.isNotEmpty() || extraItems.isNotEmpty()) {
                                                Modifier.focusProperties { down = heroPlayRequester }
                                            } else {
                                                Modifier
                                            },
                                        )
                                        .glidingFocusTarget(key = "kind_$idx")
                                        .clip(RoundedCornerShape(FocusCornerRadius))
                                        .background(
                                            if (isSelected && !focused) VelvetActivePillFill else Color.Transparent,
                                        )
                                        .then(
                                            if (idx == 0) {
                                                Modifier.onPreviewKeyEvent { event ->
                                                    val native = event.nativeKeyEvent
                                                    if (native.action == KeyEvent.ACTION_DOWN &&
                                                        native.keyCode == KeyEvent.KEYCODE_DPAD_LEFT
                                                    ) {
                                                        onExpandNav()
                                                        true
                                                    } else {
                                                        false
                                                    }
                                                }
                                            } else {
                                                Modifier
                                            },
                                        )
                                        .tvActivateOnOk(selectKind)
                                        .clickable(
                                            interactionSource = interaction,
                                            indication = null,
                                            onClick = selectKind,
                                        )
                                        .padding(horizontal = 13.dp),
                                ) {
                                    Text(
                                        text = label,
                                        color = if (isSelected || focused) VelvetFg else VelvetSecondaryText,
                                        fontSize = 12.5.sp,
                                        fontWeight = if (isSelected || focused) FontWeight.SemiBold else FontWeight.Medium,
                                        maxLines = 1,
                                    )
                                }
                            }
                        }

                        Spacer(Modifier.width(4.dp))

                        // Single-focus trigger button -> VelvetTvPickerModal (Season)
                        UnifiedPickerTrigger(
                            prefix = "Season:",
                            value = shortSeasonLabel(selectedSeason),
                            modifier = Modifier
                                .glidingFocusTarget(key = "season_trigger")
                                .focusRequester(seasonTriggerRequester)
                                .then(
                                    if (animeItems.isNotEmpty() || extraItems.isNotEmpty()) {
                                        Modifier.focusProperties { down = heroPlayRequester }
                                    } else {
                                        Modifier
                                    },
                                ),
                            onClick = { showSeasonModal = true },
                        )

                        // Single-focus trigger button -> VelvetTvPickerModal (Year)
                        UnifiedPickerTrigger(
                            prefix = "Year:",
                            value = selectedYear?.toString() ?: "All",
                            modifier = Modifier
                                .glidingFocusTarget(key = "year_trigger")
                                .focusRequester(yearTriggerRequester)
                                .then(
                                    if (animeItems.isNotEmpty() || extraItems.isNotEmpty()) {
                                        Modifier.focusProperties { down = heroPlayRequester }
                                    } else {
                                        Modifier
                                    },
                                ),
                            onClick = { showYearModal = true },
                        )
                    }
                }
            }

            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f),
            ) {
                when {
                    isLoading && animeItems.isEmpty() -> {
                        Column(
                            modifier = Modifier.fillMaxSize(),
                            verticalArrangement = Arrangement.spacedBy(16.dp),
                        ) {
                            VelvetSkeletonHero(height = 266.dp)
                            VelvetSkeletonRow(
                                cardWidth = TvRowCardWidth,
                                cardHeight = TvRowCardHeight,
                                count = 4,
                            )
                        }
                    }
                    errorMessage != null && animeItems.isEmpty() -> {
                        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                            Text(errorMessage.orEmpty(), color = VelvetMuted, fontSize = 14.sp)
                        }
                    }
                    else -> {
                        val activeHero = remember(animeItems, extraItems) {
                            animeItems.firstOrNull() ?: extraItems.firstOrNull()
                        }
                        val rows = remember(animeItems, extraItems, activeKind, activeHero) {
                            buildList {
                                val primaryLabel = if (activeKind == "movies") "Anime Movies" else "Airing This Season"
                                val dedupedPrimary = deduplicateHeroItem(animeItems, activeHero)
                                if (dedupedPrimary.isNotEmpty()) add(primaryLabel to dedupedPrimary)
                                if (extraItems.isNotEmpty() && extraItems != animeItems) {
                                    add("Popular Anime" to extraItems)
                                }
                            }
                        }

                        TvLazyColumn(
                            modifier = Modifier.fillMaxSize(),
                            contentPadding = PaddingValues(bottom = 36.dp),
                            verticalArrangement = Arrangement.spacedBy(16.dp),
                        ) {
                            if (activeHero != null) {
                                item(key = "anime_hero") {
                                    CinemaHero(
                                        item = activeHero,
                                        eyebrow = if (activeKind == "movies") "ANIME FILM" else "ANIME",
                                        playFocusRequester = heroPlayRequester,
                                        onPlay = { onPlayNow(activeHero.mediaType, activeHero.id) },
                                        onMoreInfo = { onOpenDetail(activeHero.mediaType, activeHero.id) },
                                        onExpandNav = onExpandNav,
                                        heroHeightDp = 266,
                                        topContentPaddingDp = 0,
                                        upFocusRequester = seasonsTabRequester,
                                    )
                                }
                            }

                            itemsIndexed(rows, key = { _, pair -> "${cacheKey}_${pair.first}" }) { _, (title, rowItems) ->
                                MediaPosterRail(
                                    title = title,
                                    items = rowItems,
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

        VelvetTvPickerModal(
            visible = showSeasonModal,
            title = "Anime Season",
            subtitle = "Filter catalog by broadcast season",
            options = AnimeSeasonOptions,
            selectedValue = selectedSeason,
            onSelect = { selectedSeason = it },
            onDismiss = { showSeasonModal = false },
            restoreFocusRequester = seasonTriggerRequester,
        )

        VelvetTvPickerModal(
            visible = showYearModal,
            title = "Release Year",
            subtitle = "Filter catalog by release year",
            options = AnimeYearOptions,
            selectedValue = selectedYear,
            onSelect = { selectedYear = it },
            onDismiss = { showYearModal = false },
            restoreFocusRequester = yearTriggerRequester,
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun UnifiedPickerTrigger(
    prefix: String,
    value: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val shape = RoundedCornerShape(FocusCornerRadius)
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
        modifier = modifier
            .height(34.dp)
            .clip(shape)
            .background(if (focused) Color.Transparent else VelvetGlassChip)
            .then(
                if (!focused) Modifier.border(1.dp, Color(0x1EFFFFFF), shape) else Modifier,
            )
            .tvActivateOnOk(onClick)
            .clickable(interactionSource = interaction, indication = null, onClick = onClick)
            .padding(horizontal = 12.dp),
    ) {
        Text(
            text = prefix,
            color = if (focused) VelvetSecondaryText else VelvetMuted,
            fontSize = 12.sp,
            fontWeight = FontWeight.Normal,
            maxLines = 1,
        )
        Text(
            text = value,
            color = VelvetFg,
            fontSize = 12.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
        )
        Image(
            imageVector = VelvetIcons.ChevronDown,
            contentDescription = null,
            modifier = Modifier.size(13.dp),
            colorFilter = ColorFilter.tint(VelvetFg),
        )
    }
}
