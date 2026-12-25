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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.foundation.lazy.grid.TvGridCells
import androidx.tv.foundation.lazy.grid.TvLazyVerticalGrid
import androidx.tv.foundation.lazy.grid.items
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.PillRadius
import com.velvet.tv.theme.VelvetActivePillFill
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusPillFill
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.ui.components.VelvetMediaCard

private val MyListFilters = listOf("All", "Movies", "TV Shows")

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
    var selectedFilter by remember { mutableIntStateOf(0) }
    val firstTabRequester = remember { FocusRequester() }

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

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack),
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(start = VelvetContentStart, end = 44.dp, top = 32.dp),
        ) {
            Text(
                text = "My List",
                color = VelvetFg,
                fontSize = 30.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = (-0.5).sp,
                maxLines = 1,
            )

            Spacer(Modifier.height(14.dp))

            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                MyListFilters.forEachIndexed { idx, label ->
                    val isSelected = idx == selectedFilter
                    val interaction = remember { MutableInteractionSource() }
                    val focused by interaction.collectIsFocusedAsState()
                    Box(
                        modifier = Modifier
                            .then(if (idx == 0) Modifier.focusRequester(firstTabRequester) else Modifier)
                            .clip(RoundedCornerShape(PillRadius))
                            .background(
                                when {
                                    focused -> VelvetFocusPillFill
                                    isSelected -> VelvetActivePillFill
                                    else -> Color.Transparent
                                },
                            )
                            .focusable(interactionSource = interaction)
                            .clickable(interactionSource = interaction, indication = null) { selectedFilter = idx }
                            .padding(horizontal = 16.dp, vertical = 8.dp),
                    ) {
                        Text(
                            text = label,
                            color = if (isSelected || focused) VelvetFg else VelvetMuted,
                            fontSize = 14.sp,
                            fontWeight = if (isSelected || focused) FontWeight.SemiBold else FontWeight.Normal,
                            maxLines = 1,
                        )
                    }
                }
            }

            Spacer(Modifier.height(22.dp))

            if (filtered.isEmpty()) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f),
                    contentAlignment = Alignment.Center,
                ) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Text(
                            text = "Nothing in your list yet",
                            color = VelvetFg,
                            fontSize = 18.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Spacer(Modifier.height(6.dp))
                        Text(
                            text = "Press + My List on any movie or series to save it here.",
                            color = VelvetMuted,
                            fontSize = 13.sp,
                        )
                    }
                }
            } else {
                TvLazyVerticalGrid(
                    columns = TvGridCells.Fixed(4),
                    contentPadding = PaddingValues(bottom = 48.dp, top = 4.dp),
                    horizontalArrangement = Arrangement.spacedBy(16.dp),
                    verticalArrangement = Arrangement.spacedBy(20.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f),
                ) {
                    items(filtered, key = { "${it.mediaType}_${it.id}" }) { item ->
                        VelvetMediaCard(
                            imageUrl = item.posterUrl ?: item.backdropUrl,
                            title = item.title,
                            width = 230.dp,
                            height = 310.dp,
                            onClick = { onOpenDetail(item.mediaType, item.id) },
                            onLongClick = { onContextMenu(item, false) },
                            overlayContent = {
                                Box(
                                    modifier = Modifier
                                        .fillMaxSize()
                                        .background(
                                            Brush.verticalGradient(
                                                colorStops = arrayOf(
                                                    0.6f to Color.Transparent,
                                                    1.0f to Color.Black.copy(alpha = 0.85f),
                                                ),
                                            ),
                                        ),
                                )
                                Text(
                                    text = item.title,
                                    color = VelvetFg,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.Medium,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier
                                        .align(Alignment.BottomStart)
                                        .padding(10.dp),
                                )
                            },
                        )
                    }
                }
            }
        }
    }
}
