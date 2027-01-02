package com.velvet.tv.ui

import android.view.KeyEvent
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.foundation.lazy.grid.TvGridCells
import androidx.tv.foundation.lazy.grid.TvLazyVerticalGrid
import androidx.tv.foundation.lazy.grid.itemsIndexed
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.TvSafeMarginX
import com.velvet.tv.theme.TvSafeMarginY
import com.velvet.tv.theme.VelvetActivePillFill
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusFill
import com.velvet.tv.theme.VelvetFocusRing
import com.velvet.tv.theme.LocalVelvetSurfaceTheme
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.theme.surfaceCanvasColor
import com.velvet.tv.ui.components.RegisterPrimaryContentFocus
import com.velvet.tv.ui.components.VelvetGlidingFocusBox
import com.velvet.tv.ui.components.VelvetMediaCard
import com.velvet.tv.ui.components.truncateAtWordBoundary

private const val MY_LIST_COLUMNS = 5

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun MyListScreen(
    items: List<MediaItem>,
    activeProfile: TvProfile? = null,
    onSelectTab: (TvNavTab) -> Unit = {},
    onExpandNav: () -> Unit = {},
    onOpenDetail: (mediaType: String, id: Long) -> Unit,
    onContextMenu: (item: MediaItem, isContinueWatching: Boolean) -> Unit = { _, _ -> },
) {
    val strings = LocalTvStrings.current
    val filterLabels = remember(strings) {
        listOf(strings.filterAll, strings.navMovies, strings.navTvShows)
    }
    var selectedFilter by remember { mutableIntStateOf(0) }
    val firstTabRequester = remember { FocusRequester() }
    RegisterPrimaryContentFocus(firstTabRequester)

    val filtered = remember(items, selectedFilter) {
        when (selectedFilter) {
            1 -> items.filter { it.mediaType == "movie" }
            2 -> items.filter { it.mediaType == "tv" }
            else -> items
        }
    }

    LaunchedEffect(Unit) {
        withFrameNanos { }
        runCatching { firstTabRequester.requestFocus() }
    }

    val canvasColor = surfaceCanvasColor(LocalVelvetSurfaceTheme.current)
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(canvasColor),
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(
                    start = VelvetContentStart,
                    end = TvSafeMarginX,
                    top = TvSafeMarginY + 6.dp,
                ),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    verticalAlignment = Alignment.Bottom,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text(
                        text = strings.myListTitle,
                        color = VelvetFg,
                        fontSize = 24.sp,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = (-0.4).sp,
                        maxLines = 1,
                    )
                    Text(
                        text = if (filtered.size == 1) "1 title" else "${filtered.size} titles",
                        color = VelvetMuted,
                        fontSize = 12.sp,
                        maxLines = 1,
                        modifier = Modifier.padding(bottom = 3.dp),
                    )
                }

                // Gliding 9.dp rounded monochrome filter strip
                VelvetGlidingFocusBox(
                    cornerRadius = FocusCornerRadius,
                    fillColor = VelvetFocusFill,
                    borderColor = VelvetFocusRing,
                    borderWidth = 1.5.dp,
                    modifier = Modifier
                        .clip(RoundedCornerShape(FocusCornerRadius + 2.dp))
                        .background(Color(0x16FFFFFF))
                        .border(1.dp, Color(0x1CFFFFFF), RoundedCornerShape(FocusCornerRadius + 2.dp))
                        .padding(3.dp)
                        .focusGroup(),
                ) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(3.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        filterLabels.forEachIndexed { idx, label ->
                            val isSelected = idx == selectedFilter
                            val interaction = remember { MutableInteractionSource() }
                            val focused by interaction.collectIsFocusedAsState()
                            val selectFilter = { selectedFilter = idx }
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .height(30.dp)
                                    .glidingFocusTarget(key = idx)
                                    .then(if (idx == 0) Modifier.focusRequester(firstTabRequester) else Modifier)
                                    .clampDpadUp()
                                    .clip(RoundedCornerShape(FocusCornerRadius))
                                    .background(if (isSelected && !focused) VelvetActivePillFill else Color.Transparent)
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
                                    .tvActivateOnOk(selectFilter)
                                    .clickable(
                                        interactionSource = interaction,
                                        indication = null,
                                        onClick = selectFilter,
                                    )
                                    .padding(horizontal = 14.dp),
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
                }
            }

            Spacer(Modifier.height(16.dp))

            if (filtered.isEmpty()) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f),
                    contentAlignment = Alignment.Center,
                ) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Text(
                            text = strings.myListEmpty,
                            color = VelvetFg,
                            fontSize = 17.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                        )
                        Spacer(Modifier.height(6.dp))
                        Text(
                            text = "Select + My List on any movie or series to save it here.",
                            color = VelvetMuted,
                            fontSize = 12.5.sp,
                            maxLines = 2,
                        )
                    }
                }
            } else {
                TvLazyVerticalGrid(
                    columns = TvGridCells.Fixed(MY_LIST_COLUMNS),
                    contentPadding = PaddingValues(top = 6.dp, bottom = 36.dp),
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f),
                ) {
                    itemsIndexed(filtered, key = { _, item -> "${item.mediaType}_${item.id}" }) { idx, item ->
                        val cardTitle = remember(item.title) { truncateAtWordBoundary(item.title, 22) }
                        val year = remember(item.year, item.releaseDate) {
                            item.year?.takeIf { it.isNotBlank() } ?: item.releaseDate?.take(4).orEmpty()
                        }
                        VelvetMediaCard(
                            imageUrl = item.posterUrl ?: item.backdropUrl,
                            title = item.title,
                            width = 154.dp,
                            height = 220.dp,
                            mediaType = item.mediaType,
                            mediaId = item.id,
                            logoUrl = item.logoUrl,
                            showTitleOverlay = true,
                            showBottomScrim = true,
                            onClick = { onOpenDetail(item.mediaType, item.id) },
                            onLongClick = { onContextMenu(item, false) },
                            modifier = if (idx % MY_LIST_COLUMNS == 0) {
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
                            overlayContent = if (year.isNotBlank()) {
                                {
                                    Text(
                                        text = year,
                                        color = VelvetFg.copy(alpha = 0.85f),
                                        fontSize = 10.sp,
                                        fontWeight = FontWeight.Medium,
                                        maxLines = 1,
                                        modifier = Modifier
                                            .align(Alignment.TopEnd)
                                            .padding(7.dp)
                                            .clip(RoundedCornerShape(4.dp))
                                            .background(Color(0x99000000))
                                            .padding(horizontal = 5.dp, vertical = 2.dp),
                                    )
                                }
                            } else {
                                null
                            },
                        )
                    }
                }
            }
        }
    }
}
