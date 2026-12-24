package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusDurationMs
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.theme.VelvetSurface
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetSecondaryPill

private data class AvatarOption(
    val resName: String,
    val label: String,
    val category: String,
    val bgHex: Long,
)

private val OfficialAvatarOptions = listOf(
    AvatarOption("avatar_0", "V", "Originals", 0xFFE50914L),
    AvatarOption("avatar_1", "A", "Originals", 0xFF3D9BFFL),
    AvatarOption("avatar_2", "M", "Originals", 0xFF34D399L),
    AvatarOption("avatar_3", "K", "Originals", 0xFFF97316L),
    AvatarOption("avatar_4", "S", "Originals", 0xFF9B6BFFL),
    AvatarOption("avatar_mono_crimson", "C", "Monograms", 0xFFB91C1CL),
    AvatarOption("avatar_mono_cobalt", "B", "Monograms", 0xFF2563EBL),
    AvatarOption("avatar_mono_emerald", "E", "Monograms", 0xFF059669L),
    AvatarOption("avatar_mono_amber", "G", "Monograms", 0xFFD97706L),
    AvatarOption("avatar_mono_violet", "N", "Monograms", 0xFF7C3AEDL),
    AvatarOption("avatar_mono_cyan", "T", "Monograms", 0xFF0891B2L),
)

private val AvatarCategories = listOf("All", "Originals", "Monograms")

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun ChooseAvatarScreen(
    selectedAvatarRes: String,
    onSelectAvatar: (String) -> Unit,
    onBack: () -> Unit,
) {
    var selectedCategory by remember { mutableStateOf("All") }
    val firstFocus = remember { FocusRequester() }

    val visibleOptions = remember(selectedCategory) {
        if (selectedCategory == "All") {
            OfficialAvatarOptions
        } else {
            OfficialAvatarOptions.filter { it.category == selectedCategory }
        }
    }

    LaunchedEffect(selectedCategory) {
        runCatching { firstFocus.requestFocus() }
    }

    Row(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack)
            .onPreviewKeyEvent { event ->
                if (event.nativeKeyEvent.action == KeyEvent.ACTION_DOWN &&
                    event.nativeKeyEvent.keyCode == KeyEvent.KEYCODE_BACK
                ) {
                    onBack()
                    true
                } else {
                    false
                }
            }
            .padding(horizontal = 40.dp, vertical = 32.dp),
        horizontalArrangement = Arrangement.spacedBy(28.dp),
    ) {
        // Category Sidebar
        Column(
            modifier = Modifier
                .width(220.dp)
                .fillMaxHeight()
                .clip(RoundedCornerShape(18.dp))
                .background(VelvetSurface)
                .border(1.dp, Color(0x1AFFFFFF), RoundedCornerShape(18.dp))
                .padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                text = "Choose Avatar",
                color = VelvetFg,
                fontSize = 20.sp,
                fontWeight = FontWeight.Bold,
            )
            Text(
                text = "${OfficialAvatarOptions.size} avatars",
                color = VelvetFaint,
                fontSize = 12.sp,
            )
            Spacer(Modifier.height(12.dp))

            AvatarCategories.forEach { category ->
                val active = selectedCategory == category
                val interactionSource = remember { MutableInteractionSource() }
                val focused by interactionSource.collectIsFocusedAsState()
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(
                            when {
                                focused -> Color(0x26FFFFFF)
                                active -> Color(0x1AFFFFFF)
                                else -> Color.Transparent
                            }
                        )
                        .then(
                            if (focused) {
                                Modifier.border(1.5.dp, VelvetFg, RoundedCornerShape(10.dp))
                            } else {
                                Modifier
                            }
                        )
                        .focusable(interactionSource = interactionSource)
                        .clickable(interactionSource = interactionSource, indication = null) {
                            selectedCategory = category
                        }
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = category,
                        color = if (active || focused) VelvetFg else VelvetMuted,
                        fontSize = 14.sp,
                        fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                    )
                    if (active) {
                        Box(
                            modifier = Modifier
                                .size(6.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(VelvetRed),
                        )
                    }
                }
            }

            Spacer(Modifier.weight(1f))

            VelvetSecondaryPill(
                label = "Back",
                icon = VelvetIcons.ArrowLeft,
                onClick = onBack,
                modifier = Modifier.fillMaxWidth(),
            )
        }

        // 11-slot Avatar Grid (4 per row)
        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(20.dp),
        ) {
            Column {
                Text(
                    text = selectedCategory,
                    color = VelvetFg,
                    fontSize = 26.sp,
                    fontWeight = FontWeight.Bold,
                )
                Spacer(Modifier.height(4.dp))
                Text(
                    text = "Select an avatar for this profile.",
                    color = VelvetMuted,
                    fontSize = 13.sp,
                )
            }

            Column(verticalArrangement = Arrangement.spacedBy(18.dp)) {
                visibleOptions.chunked(4).forEachIndexed { rowIdx, rowItems ->
                    Row(horizontalArrangement = Arrangement.spacedBy(18.dp)) {
                        rowItems.forEachIndexed { colIdx, option ->
                            val isSelected = option.resName == selectedAvatarRes
                            AvatarGridTile(
                                option = option,
                                isSelected = isSelected,
                                onClick = {
                                    onSelectAvatar(option.resName)
                                    onBack()
                                },
                                modifier = if (rowIdx == 0 && colIdx == 0) {
                                    Modifier.focusRequester(firstFocus)
                                } else {
                                    Modifier
                                },
                            )
                        }
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun AvatarGridTile(
    option: AvatarOption,
    isSelected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val scale by animateFloatAsState(
        targetValue = if (focused) 1.07f else 1f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "avatarTileScale",
    )
    val shape = RoundedCornerShape(16.dp)

    Box(
        modifier = modifier
            .size(120.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(shape)
            .background(Color(option.bgHex))
            .border(
                width = if (focused) 2.5.dp else if (isSelected) 2.dp else 1.dp,
                color = when {
                    focused -> VelvetFg
                    isSelected -> Color(0xCCFFFFFF)
                    else -> Color(0x1AFFFFFF)
                },
                shape = shape,
            )
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
    ) {
        ProfileAvatarArtwork(
            avatarRes = option.resName,
            name = option.label,
            bgHex = option.bgHex,
            modifier = Modifier.fillMaxSize(),
        )

        if (isSelected) {
            Box(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(8.dp)
                    .size(22.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .background(VelvetRed),
                contentAlignment = Alignment.Center,
            ) {
                Image(
                    imageVector = VelvetIcons.Check,
                    contentDescription = "Selected",
                    colorFilter = ColorFilter.tint(VelvetFg),
                    modifier = Modifier.size(13.dp),
                )
            }
        }
    }
}
