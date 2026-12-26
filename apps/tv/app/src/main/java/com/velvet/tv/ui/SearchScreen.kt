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
import androidx.compose.ui.input.key.onPreviewKeyEvent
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
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.TvSafeMarginX
import com.velvet.tv.theme.TvSafeMarginY
import com.velvet.tv.theme.VelvetElevated
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusFill
import com.velvet.tv.theme.VelvetFocusRing
import com.velvet.tv.theme.VelvetGlassChip
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.ui.components.VelvetGlidingFocusBox
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetMediaCard
import com.velvet.tv.ui.components.VelvetSkeletonBox
import com.velvet.tv.ui.components.truncateAtWordBoundary
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay

private val KeyboardRows = listOf(
    listOf("A", "B", "C", "D", "E", "F"),
    listOf("G", "H", "I", "J", "K", "L"),
    listOf("M", "N", "O", "P", "Q", "R"),
    listOf("S", "T", "U", "V", "W", "X"),
    listOf("Y", "Z", "0", "1", "2", "3"),
    listOf("4", "5", "6", "7", "8", "9"),
)

private val QuickSearchTerms = listOf(
    "Dune",
    "Blue Eye Samurai",
    "Interstellar",
    "Severance",
    "Attack on Titan",
    "Oppenheimer",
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
        try {
            results = bridge.searchMedia(trimmed)
        } catch (ce: CancellationException) {
            throw ce
        } catch (e: Exception) {
            error = e.message ?: "Search failed"
        }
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
                .padding(
                    start = VelvetContentStart,
                    end = TvSafeMarginX,
                    top = TvSafeMarginY + 6.dp,
                    bottom = TvSafeMarginY,
                ),
            horizontalArrangement = Arrangement.spacedBy(24.dp),
        ) {
            // Left pane: compact D-pad keyboard sized cleanly for 960x540dp with 9.dp gliding focus
            Column(
                modifier = Modifier
                    .width(292.dp)
                    .fillMaxHeight()
                    .onFocusChanged { state ->
                        keyboardFocused = state.hasFocus
                    }
                    .onPreviewKeyEvent { event ->
                        val native = event.nativeKeyEvent
                        if (native.action == KeyEvent.ACTION_DOWN &&
                            native.keyCode == KeyEvent.KEYCODE_DEL &&
                            query.isNotEmpty()
                        ) {
                            query = query.dropLast(1)
                            true
                        } else {
                            false
                        }
                    },
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(9.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(42.dp)
                        .clip(RoundedCornerShape(FocusCornerRadius))
                        .background(VelvetElevated)
                        .border(1.dp, Color(0x1FFFFFFF), RoundedCornerShape(FocusCornerRadius))
                        .padding(horizontal = 12.dp),
                ) {
                    Icon(
                        imageVector = VelvetIcons.Search,
                        contentDescription = null,
                        tint = VelvetMuted,
                        modifier = Modifier.size(16.dp),
                    )
                    Text(
                        text = if (query.isEmpty()) "Search movies, shows, anime…" else query,
                        color = if (query.isEmpty()) VelvetFaint else VelvetFg,
                        fontSize = 13.5.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }

                VelvetGlidingFocusBox(
                    cornerRadius = FocusCornerRadius,
                    fillColor = VelvetFocusFill,
                    borderColor = VelvetFocusRing,
                    borderWidth = 1.5.dp,
                    modifier = Modifier
                        .fillMaxWidth()
                        .focusGroup(),
                ) {
                    Column(
                        verticalArrangement = Arrangement.spacedBy(5.dp),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        KeyboardRows.forEachIndexed { rIdx, rowKeys ->
                            Row(
                                horizontalArrangement = Arrangement.spacedBy(5.dp),
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                rowKeys.forEachIndexed { cIdx, key ->
                                    TvKeyButton(
                                        label = key,
                                        onClick = { query += key.lowercase() },
                                        onEdgeLeft = if (cIdx == 0) onExpandNav else null,
                                        modifier = Modifier
                                            .weight(1f)
                                            .glidingFocusTarget(key = "key_${rIdx}_$cIdx")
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
                            horizontalArrangement = Arrangement.spacedBy(5.dp),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            TvKeyButton(
                                label = "Space",
                                onClick = { if (query.isNotEmpty() && !query.endsWith(" ")) query += " " },
                                onEdgeLeft = onExpandNav,
                                modifier = Modifier
                                    .weight(1.6f)
                                    .glidingFocusTarget(key = "key_space"),
                            )
                            TvKeyButton(
                                label = "⌫",
                                onClick = { if (query.isNotEmpty()) query = query.dropLast(1) },
                                modifier = Modifier
                                    .weight(1f)
                                    .glidingFocusTarget(key = "key_backspace"),
                            )
                            TvKeyButton(
                                label = "Clear",
                                onClick = { query = "" },
                                modifier = Modifier
                                    .weight(1f)
                                    .glidingFocusTarget(key = "key_clear"),
                            )
                        }
                    }
                }
            }

            // Right pane: bounded live 3-column results grid sized cleanly for 960x540dp
            Column(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight(),
            ) {
                Text(
                    text = if (query.isBlank()) "Quick Searches" else "Results for \"${truncateAtWordBoundary(query, 28)}\"",
                    color = VelvetFg,
                    fontSize = 18.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )

                Spacer(Modifier.height(12.dp))

                when {
                    isSearching && results.isEmpty() -> {
                        TvLazyVerticalGrid(
                            columns = TvGridCells.Fixed(3),
                            contentPadding = PaddingValues(top = 4.dp, bottom = 24.dp),
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                            verticalArrangement = Arrangement.spacedBy(14.dp),
                            modifier = Modifier.fillMaxSize(),
                        ) {
                            items(9) {
                                VelvetSkeletonBox(
                                    cornerRadius = FocusCornerRadius,
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .height(96.dp),
                                )
                            }
                        }
                    }
                    error != null -> {
                        Text(error.orEmpty(), color = VelvetMuted, fontSize = 13.sp)
                    }
                    query.isBlank() -> {
                        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            Text(
                                text = "Use the D-pad keyboard or pick a quick search:",
                                color = VelvetMuted,
                                fontSize = 12.5.sp,
                                maxLines = 1,
                            )
                            VelvetGlidingFocusBox(
                                cornerRadius = FocusCornerRadius,
                                fillColor = VelvetFocusFill,
                                borderColor = VelvetFocusRing,
                                borderWidth = 1.5.dp,
                                modifier = Modifier.focusGroup(),
                            ) {
                                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                    QuickSearchTerms.chunked(3).forEachIndexed { rowIdx, rowTerms ->
                                        Row(
                                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                                            modifier = Modifier.fillMaxWidth(),
                                        ) {
                                            rowTerms.forEachIndexed { colIdx, term ->
                                                TvQuickChip(
                                                    label = term,
                                                    onClick = { query = term },
                                                    modifier = Modifier.glidingFocusTarget(key = "chip_${rowIdx}_$colIdx"),
                                                )
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    results.isEmpty() -> {
                        Text("No results found.", color = VelvetFaint, fontSize = 13.5.sp)
                    }
                    else -> {
                        TvLazyVerticalGrid(
                            columns = TvGridCells.Fixed(3),
                            contentPadding = PaddingValues(top = 4.dp, bottom = 28.dp),
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                            verticalArrangement = Arrangement.spacedBy(14.dp),
                            modifier = Modifier.fillMaxSize(),
                        ) {
                            items(results.take(18), key = { "${it.mediaType}_${it.id}" }) { item ->
                                val cardTitle = remember(item.title) { truncateAtWordBoundary(item.title, 22) }
                                VelvetMediaCard(
                                    imageUrl = item.backdropUrl ?: item.posterUrl,
                                    title = item.title,
                                    width = 166.dp,
                                    height = 96.dp,
                                    showBottomScrim = true,
                                    onClick = { onOpenDetail(item.mediaType, item.id) },
                                    onLongClick = { onContextMenu(item, false) },
                                    overlayContent = {
                                        Box(
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .height(48.dp)
                                                .align(Alignment.BottomCenter)
                                                .background(
                                                    Brush.verticalGradient(
                                                        colorStops = arrayOf(
                                                            0.0f to Color.Transparent,
                                                            0.55f to Color(0x7A000000),
                                                            1.0f to Color(0xEA000000),
                                                        ),
                                                    ),
                                                ),
                                        )
                                        Text(
                                            text = cardTitle,
                                            color = VelvetFg,
                                            fontSize = 11.5.sp,
                                            fontWeight = FontWeight.Medium,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                            modifier = Modifier
                                                .align(Alignment.BottomStart)
                                                .padding(horizontal = 8.dp, vertical = 7.dp),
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
    onEdgeLeft: (() -> Unit)? = null,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val shape = RoundedCornerShape(FocusCornerRadius)
    Box(
        modifier = modifier
            .height(38.dp)
            .clip(shape)
            .background(if (focused) Color.Transparent else VelvetGlassChip)
            .then(
                if (onEdgeLeft != null) {
                    Modifier.onPreviewKeyEvent { event ->
                        val native = event.nativeKeyEvent
                        if (native.action == KeyEvent.ACTION_DOWN && native.keyCode == KeyEvent.KEYCODE_DPAD_LEFT) {
                            onEdgeLeft()
                            true
                        } else {
                            false
                        }
                    }
                } else {
                    Modifier
                },
            )
            .tvActivateOnOk(onClick)
            .clickable(interactionSource = interaction, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = if (focused) VelvetFg else VelvetSecondaryText,
            fontSize = 13.sp,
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
    modifier: Modifier = Modifier,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val shape = RoundedCornerShape(FocusCornerRadius)
    Box(
        contentAlignment = Alignment.Center,
        modifier = modifier
            .height(34.dp)
            .clip(shape)
            .background(if (focused) Color.Transparent else VelvetGlassChip)
            .then(
                if (!focused) Modifier.border(1.dp, Color(0x1CFFFFFF), shape) else Modifier,
            )
            .tvActivateOnOk(onClick)
            .clickable(interactionSource = interaction, indication = null, onClick = onClick)
            .padding(horizontal = 13.dp),
    ) {
        Text(
            text = label,
            color = if (focused) VelvetFg else VelvetSecondaryText,
            fontSize = 12.5.sp,
            fontWeight = if (focused) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1,
        )
    }
}
