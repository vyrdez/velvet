package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusGroup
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
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.focusRestorer
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.data.AvatarCategory
import com.velvet.tv.data.TvAvatarCatalog
import com.velvet.tv.data.TvAvatarEntry
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusDurationMs
import com.velvet.tv.theme.VelvetFocusPillFill
import com.velvet.tv.theme.VelvetGlassSubtle
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetSecondaryPill

@OptIn(ExperimentalTvMaterial3Api::class, ExperimentalComposeUiApi::class)
@Composable
fun ChooseAvatarScreen(
    selectedAvatarRes: String,
    onSelectAvatar: (String) -> Unit,
    onBack: () -> Unit,
) {
    var selectedCategory by remember { mutableStateOf(AvatarCategory.ALL) }
    val firstAvatarFocus = remember { FocusRequester() }
    val categoryFocusFallback = remember { FocusRequester() }

    val visibleAvatars = remember(selectedCategory) {
        TvAvatarCatalog.filter(selectedCategory)
    }

    LaunchedEffect(Unit) {
        runCatching { firstAvatarFocus.requestFocus() }
    }

    Row(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack)
            .onPreviewKeyEvent { event ->
                if (event.nativeKeyEvent.action == KeyEvent.ACTION_DOWN &&
                    (event.nativeKeyEvent.keyCode == KeyEvent.KEYCODE_BACK ||
                        event.nativeKeyEvent.keyCode == KeyEvent.KEYCODE_ESCAPE)
                ) {
                    onBack()
                    true
                } else {
                    false
                }
            }
            .padding(horizontal = 40.dp, vertical = 28.dp),
        horizontalArrangement = Arrangement.spacedBy(28.dp),
    ) {
        // Borderless translucent category sidebar
        Column(
            modifier = Modifier
                .width(216.dp)
                .fillMaxHeight()
                .clip(RoundedCornerShape(18.dp))
                .background(VelvetGlassSubtle)
                .padding(18.dp)
                .focusRestorer { categoryFocusFallback }
                .focusGroup(),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Text(
                text = "Choose Avatar",
                color = VelvetFg,
                fontSize = 20.sp,
                fontWeight = FontWeight.Bold,
            )
            Text(
                text = "${TvAvatarCatalog.entries.size} Studio avatars",
                color = VelvetFaint,
                fontSize = 12.sp,
            )
            Spacer(Modifier.height(10.dp))

            AvatarCategory.ALL_TABS.forEach { category ->
                val active = selectedCategory == category
                val count = if (category == AvatarCategory.ALL) {
                    TvAvatarCatalog.entries.size
                } else {
                    TvAvatarCatalog.filter(category).size
                }
                val interactionSource = remember { MutableInteractionSource() }
                val focused by interactionSource.collectIsFocusedAsState()
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .then(
                            if (category == AvatarCategory.ALL) {
                                Modifier.focusRequester(categoryFocusFallback)
                            } else {
                                Modifier
                            }
                        )
                        .clip(RoundedCornerShape(10.dp))
                        .background(
                            when {
                                focused -> VelvetFocusPillFill
                                active -> Color(0x17FFFFFF)
                                else -> Color.Transparent
                            }
                        )
                        .focusable(interactionSource = interactionSource)
                        .clickable(interactionSource = interactionSource, indication = null) {
                            selectedCategory = category
                        }
                        .padding(horizontal = 12.dp, vertical = 9.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = category.label,
                        color = if (active || focused) VelvetFg else VelvetMuted,
                        fontSize = 13.sp,
                        fontWeight = if (active || focused) FontWeight.SemiBold else FontWeight.Medium,
                    )
                    Text(
                        text = count.toString(),
                        color = if (active || focused) VelvetMuted else VelvetFaint,
                        fontSize = 11.sp,
                    )
                }
            }

            Spacer(Modifier.weight(1f))
            VelvetSecondaryPill(
                label = "Back",
                onClick = onBack,
                modifier = Modifier.fillMaxWidth(),
            )
        }

        // Scrollable 56 Studio Avatar PNG Grid
        Column(modifier = Modifier.weight(1f).fillMaxHeight()) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = selectedCategory.label,
                    color = VelvetFg,
                    fontSize = 22.sp,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = "${visibleAvatars.size} avatars",
                    color = VelvetFaint,
                    fontSize = 13.sp,
                )
            }
            Spacer(Modifier.height(14.dp))

            LazyVerticalGrid(
                columns = GridCells.Adaptive(minSize = 116.dp),
                contentPadding = PaddingValues(bottom = 28.dp, top = 4.dp, end = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(16.dp),
                verticalArrangement = Arrangement.spacedBy(18.dp),
                modifier = Modifier.fillMaxSize(),
            ) {
                itemsIndexed(visibleAvatars, key = { _, entry -> entry.id }) { idx, entry ->
                    StudioAvatarTile(
                        entry = entry,
                        selected = entry.id == selectedAvatarRes || entry.drawableName == selectedAvatarRes,
                        onClick = { onSelectAvatar(entry.id) },
                        modifier = if (idx == 0) Modifier.focusRequester(firstAvatarFocus) else Modifier,
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun StudioAvatarTile(
    entry: TvAvatarEntry,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val scale by animateFloatAsState(
        targetValue = if (focused) 1.08f else 1f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "studioAvatarScale",
    )

    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = modifier
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
    ) {
        Box(
            modifier = Modifier
                .size(104.dp)
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                }
                .clip(CircleShape)
                .background(parseHexColor(entry.defaultBgHex))
                .then(
                    when {
                        focused -> Modifier.border(2.5.dp, VelvetFg, CircleShape)
                        selected -> Modifier.border(2.dp, Color(0x99FFFFFF), CircleShape)
                        else -> Modifier
                    }
                ),
            contentAlignment = Alignment.Center,
        ) {
            Image(
                painter = painterResource(id = entry.drawableRes),
                contentDescription = entry.label,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
            if (selected) {
                Box(
                    modifier = Modifier
                        .align(Alignment.BottomEnd)
                        .padding(4.dp)
                        .size(22.dp)
                        .clip(CircleShape)
                        .background(VelvetFg),
                    contentAlignment = Alignment.Center,
                ) {
                    Image(
                        imageVector = VelvetIcons.Check,
                        contentDescription = "Selected",
                        colorFilter = ColorFilter.tint(VelvetPureBlack),
                        modifier = Modifier.size(13.dp),
                    )
                }
            }
        }
        Spacer(Modifier.height(6.dp))
        Text(
            text = entry.label,
            color = if (focused || selected) VelvetFg else VelvetMuted,
            fontSize = 11.sp,
            fontWeight = if (focused || selected) FontWeight.SemiBold else FontWeight.Normal,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

private fun parseHexColor(hex: String): Color = try {
    Color(android.graphics.Color.parseColor(hex))
} catch (_: Throwable) {
    Color(0xFF1F2937)
}
