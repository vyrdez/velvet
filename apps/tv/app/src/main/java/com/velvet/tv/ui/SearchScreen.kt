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
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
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
import androidx.tv.material3.Icon
import androidx.tv.material3.Text
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.CardRadius
import com.velvet.tv.theme.PillRadius
import com.velvet.tv.theme.VelvetElevated
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetGlassChip
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetMediaCard
import com.velvet.tv.ui.components.VelvetSkeletonBox
import kotlinx.coroutines.delay

private val KeyboardRows = listOf(
    listOf("A", "B", "C", "D", "E", "F"),
    listOf("G", "H", "I", "J", "K", "L"),
    listOf("M", "N", "O", "P", "Q", "R"),
    listOf("S", "T", "U", "V", "W", "X"),
    listOf("Y", "Z", "0", "1", "2", "3"),
    listOf("4", "5", "6", "7", "8", "9"),
)

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun SearchScreen(
    bridge: VelvetCoreBridge,
    activeProfile: TvProfile? = null,
    onSelectTab: (TvNavTab) -> Unit = {},
    onExpandNav: () -> Unit = {},
    onBack: () -> Unit = {},
    onOpenDetail: (mediaType: String, id: Long) -> Unit,
    onContextMenu: (item: MediaItem, isContinueWatching: Boolean) -> Unit = { _, _ -> },
    onTextInputFocusChanged: (Boolean) -> Unit = {},
) {
    var query by remember { mutableStateOf("") }
    var results by remember { mutableStateOf<List<MediaItem>>(emptyList()) }
    var isSearching by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var keyboardFocused by remember { mutableStateOf(false) }
    val firstKeyRequester = remember { FocusRequester() }

    DisposableEffect(Unit) {
        onDispose { onTextInputFocusChanged(false) }
    }

    LaunchedEffect(keyboardFocused) {
        onTextInputFocusChanged(keyboardFocused)
    }

    LaunchedEffect(Unit) {
        withFrameNanos { }
        runCatching { firstKeyRequester.requestFocus() }
    }

    // Live debounced search as the user types on the flat TV keyboard
    LaunchedEffect(query) {
        val trimmed = query.trim()
        if (trimmed.isEmpty()) {
            results = emptyList()
            error = null
            isSearching = false
            return@LaunchedEffect
        }
        delay(220)
        isSearching = true
        error = null
        runCatching { bridge.searchMedia(trimmed) }
            .onSuccess { results = it }
            .onFailure { error = it.message ?: "Search failed" }
        isSearching = false
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack),
    ) {
        Row(
            modifier = Modifier
                .fillMaxSize()
                .padding(start = VelvetContentStart, end = 44.dp, top = 34.dp, bottom = 24.dp),
            horizontalArrangement = Arrangement.spacedBy(32.dp),
        ) {
            // Left pane: flat D-pad on-screen keyboard
            Column(
                modifier = Modifier
                    .width(340.dp)
                    .fillMaxHeight()
                    .onFocusChanged { state ->
                        keyboardFocused = state.hasFocus
                    },
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(CardRadius))
                        .background(VelvetElevated)
                        .padding(horizontal = 14.dp, vertical = 12.dp),
                ) {
                    Icon(
                        imageVector = VelvetIcons.Search,
                        contentDescription = null,
                        tint = VelvetMuted,
                        modifier = Modifier.size(18.dp),
                    )
                    Text(
                        text = if (query.isEmpty()) "Search movies, shows, anime..." else query,
                        color = if (query.isEmpty()) VelvetFaint else VelvetFg,
                        fontSize = 15.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }

                Spacer(Modifier.height(4.dp))

                KeyboardRows.forEachIndexed { rIdx, rowKeys ->
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        rowKeys.forEachIndexed { cIdx, key ->
                            TvKeyButton(
                                label = key,
                                onClick = { query += key.lowercase() },
                                modifier = Modifier
                                    .weight(1f)
                                    .then(
                                        if (rIdx == 0 && cIdx == 0) Modifier.focusRequester(firstKeyRequester)
                                        else Modifier,
                                    ),
                            )
                        }
                    }
                }

                // Bottom action row: Space / Backspace / Clear
                Row(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    TvKeyButton(
                        label = "Space",
                        onClick = { if (query.isNotEmpty() && !query.endsWith(" ")) query += " " },
                        modifier = Modifier.weight(1.6f),
                    )
                    TvKeyButton(
                        label = "⌫",
                        onClick = { if (query.isNotEmpty()) query = query.dropLast(1) },
                        modifier = Modifier.weight(1f),
                    )
                    TvKeyButton(
                        label = "Clear",
                        onClick = { query = "" },
                        modifier = Modifier.weight(1f),
                    )
                }
            }

            // Right pane: live 3×3 results grid
            Column(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight(),
            ) {
                Text(
                    text = if (query.isBlank()) "Top Searches" else "Results for \"$query\"",
                    color = VelvetFg,
                    fontSize = 20.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )

                Spacer(Modifier.height(14.dp))

                when {
                    isSearching && results.isEmpty() -> {
                        TvLazyVerticalGrid(
                            columns = TvGridCells.Fixed(3),
                            contentPadding = PaddingValues(bottom = 28.dp, top = 4.dp),
                            horizontalArrangement = Arrangement.spacedBy(14.dp),
                            verticalArrangement = Arrangement.spacedBy(16.dp),
                            modifier = Modifier.fillMaxSize(),
                        ) {
                            items(9) {
                                VelvetSkeletonBox(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .height(140.dp),
                                )
                            }
                        }
                    }
                    error != null -> {
                        Text(error.orEmpty(), color = VelvetMuted, fontSize = 14.sp)
                    }
                    query.isBlank() -> {
                        val quickTerms = listOf("Dune", "Blue Eye Samurai", "Interstellar", "Severance", "Attack on Titan", "Oppenheimer")
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text(
                                text = "Use the keyboard or pick a quick search:",
                                color = VelvetMuted,
                                fontSize = 13.sp,
                            )
                            Spacer(Modifier.height(4.dp))
                            Row(
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                quickTerms.take(3).forEach { term ->
                                    TvQuickChip(label = term, onClick = { query = term })
                                }
                            }
                            Row(
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                quickTerms.drop(3).forEach { term ->
                                    TvQuickChip(label = term, onClick = { query = term })
                                }
                            }
                        }
                    }
                    results.isEmpty() -> {
                        Text("No results found.", color = VelvetFaint, fontSize = 14.sp)
                    }
                    else -> {
                        TvLazyVerticalGrid(
                            columns = TvGridCells.Fixed(3),
                            contentPadding = PaddingValues(bottom = 28.dp, top = 4.dp),
                            horizontalArrangement = Arrangement.spacedBy(14.dp),
                            verticalArrangement = Arrangement.spacedBy(16.dp),
                            modifier = Modifier.fillMaxSize(),
                        ) {
                            items(results.take(18), key = { "${it.mediaType}_${it.id}" }) { item ->
                                VelvetMediaCard(
                                    imageUrl = item.backdropUrl ?: item.posterUrl,
                                    title = item.title,
                                    width = 240.dp,
                                    height = 140.dp,
                                    onClick = { onOpenDetail(item.mediaType, item.id) },
                                    onLongClick = { onContextMenu(item, false) },
                                    overlayContent = {
                                        Box(
                                            modifier = Modifier
                                                .fillMaxSize()
                                                .background(
                                                    Brush.verticalGradient(
                                                        colorStops = arrayOf(
                                                            0.48f to Color.Transparent,
                                                            1.0f to Color.Black.copy(alpha = 0.88f),
                                                        ),
                                                    ),
                                                ),
                                        )
                                        Text(
                                            text = item.title,
                                            color = VelvetFg,
                                            fontSize = 12.sp,
                                            fontWeight = FontWeight.Medium,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                            modifier = Modifier
                                                .align(Alignment.BottomStart)
                                                .padding(8.dp),
                                        )
                                    },
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun TvKeyButton(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    Box(
        modifier = modifier
            .height(44.dp)
            .clip(RoundedCornerShape(CardRadius))
            .background(if (focused) VelvetFg else VelvetGlassChip)
            .focusable(interactionSource = interaction)
            .clickable(interactionSource = interaction, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = if (focused) VelvetPureBlack else VelvetFg,
            fontSize = 14.sp,
            fontWeight = if (focused) FontWeight.Bold else FontWeight.Medium,
            maxLines = 1,
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun TvQuickChip(
    label: String,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    Box(
        modifier = Modifier
            .clip(RoundedCornerShape(PillRadius))
            .background(if (focused) VelvetFg else VelvetGlassChip)
            .focusable(interactionSource = interaction)
            .clickable(interactionSource = interaction, indication = null, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 8.dp),
    ) {
        Text(
            text = label,
            color = if (focused) VelvetPureBlack else VelvetFg,
            fontSize = 13.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
        )
    }
}
