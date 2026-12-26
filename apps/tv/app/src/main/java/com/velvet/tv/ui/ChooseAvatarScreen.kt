package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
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
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.TvSafeMarginX
import com.velvet.tv.theme.TvSafeMarginY
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusBorderWidth
import com.velvet.tv.theme.VelvetFocusDurationMs
import com.velvet.tv.theme.VelvetFocusHalo
import com.velvet.tv.theme.VelvetFocusRing
import com.velvet.tv.theme.VelvetFocusRingSoft
import com.velvet.tv.theme.VelvetFocusScale
import com.velvet.tv.theme.VelvetGlassSubtle
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.ui.components.VelvetGlidingFocusBox
import com.velvet.tv.ui.components.VelvetIcons

@OptIn(ExperimentalTvMaterial3Api::class, ExperimentalComposeUiApi::class)
@Composable
fun ChooseAvatarScreen(
    selectedAvatarRes: String,
    onSelectAvatar: (String) -> Unit,
    onBack: () -> Unit,
) {
    BackHandler { onBack() }

    var selectedCategory by remember { mutableStateOf(AvatarCategory.ALL) }
    val firstAvatarFocus = remember { FocusRequester() }
    val categoryFocusFallback = remember { FocusRequester() }

    val visibleAvatars = remember(selectedCategory) {
        TvAvatarCatalog.filter(selectedCategory)
    }

    LaunchedEffect(Unit) {
        withFrameNanos { }
        runCatching { firstAvatarFocus.requestFocus() }
    }

    Row(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack)
            .onPreviewKeyEvent { event ->
                val native = event.nativeKeyEvent
                if (native.action == KeyEvent.ACTION_DOWN &&
                    (native.keyCode == KeyEvent.KEYCODE_BACK ||
                        native.keyCode == KeyEvent.KEYCODE_DEL ||
                        native.keyCode == KeyEvent.KEYCODE_ESCAPE)
                ) {
                    onBack()
                    true
                } else {
                    false
                }
            }
            .padding(horizontal = TvSafeMarginX, vertical = TvSafeMarginY),
        horizontalArrangement = Arrangement.spacedBy(24.dp),
    ) {
        // Translucent category sidebar with gliding 9dp white focus highlight (hardware Back exits)
        Column(
            modifier = Modifier
                .width(196.dp)
                .fillMaxHeight()
                .clip(RoundedCornerShape(14.dp))
                .background(VelvetGlassSubtle)
                .padding(horizontal = 14.dp, vertical = 14.dp)
                .focusRestorer { categoryFocusFallback }
                .focusGroup(),
        ) {
            Text(
                text = "Choose Avatar",
                color = VelvetFg,
                fontSize = 18.sp,
                fontWeight = FontWeight.Bold,
            )
            Text(
                text = "${TvAvatarCatalog.entries.size} Studio avatars",
                color = VelvetMuted,
                fontSize = 11.5.sp,
            )
            Spacer(Modifier.height(10.dp))

            VelvetGlidingFocusBox(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
                    .verticalScroll(rememberScrollState()),
                cornerRadius = FocusCornerRadius,
            ) {
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    AvatarCategory.ALL_TABS.forEach { category ->
                        val active = selectedCategory == category
                        val count = remember(category) {
                            if (category == AvatarCategory.ALL) {
                                TvAvatarCatalog.entries.size
                            } else {
                                TvAvatarCatalog.filter(category).size
                            }
                        }
                        val interactionSource = remember { MutableInteractionSource() }
                        val focused by interactionSource.collectIsFocusedAsState()
                        val itemShape = RoundedCornerShape(FocusCornerRadius)

                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .glidingFocusTarget(category)
                                .then(
                                    if (category == AvatarCategory.ALL) {
                                        Modifier.focusRequester(categoryFocusFallback)
                                    } else {
                                        Modifier
                                    },
                                )
                                .clip(itemShape)
                                .background(if (active && !focused) Color(0x14FFFFFF) else Color.Transparent)
                                .clickable(interactionSource = interactionSource, indication = null) {
                                    selectedCategory = category
                                }
                                .padding(horizontal = 11.dp, vertical = 8.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = category.label,
                                color = if (active || focused) VelvetFg else VelvetSecondaryText,
                                fontSize = 13.sp,
                                fontWeight = if (active || focused) FontWeight.SemiBold else FontWeight.Medium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = count.toString(),
                                color = if (active || focused) VelvetSecondaryText else VelvetFaint,
                                fontSize = 11.sp,
                            )
                        }
                    }
                }
            }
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
                    fontSize = 20.sp,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = "${visibleAvatars.size} avatars",
                    color = VelvetMuted,
                    fontSize = 12.sp,
                )
            }
            Spacer(Modifier.height(12.dp))

            LazyVerticalGrid(
                columns = GridCells.Adaptive(minSize = 104.dp),
                contentPadding = PaddingValues(top = 6.dp, bottom = 56.dp, end = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(14.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
                modifier = Modifier.fillMaxSize().focusGroup(),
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
        targetValue = if (focused) VelvetFocusScale else 1f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "studioAvatarScale",
    )
    val tileShape = RoundedCornerShape(FocusCornerRadius)

    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = modifier
            .clip(tileShape)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(vertical = 4.dp, horizontal = 2.dp),
    ) {
        Box(
            modifier = Modifier
                .size(92.dp)
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                }
                .shadow(
                    elevation = if (focused) 12.dp else 0.dp,
                    shape = tileShape,
                    ambientColor = VelvetFocusHalo,
                    spotColor = VelvetFocusHalo,
                )
                .clip(tileShape)
                .background(parseHexColor(entry.defaultBgHex))
                .then(
                    when {
                        focused -> Modifier.border(VelvetFocusBorderWidth, VelvetFocusRing, tileShape)
                        selected -> Modifier.border(1.5.dp, VelvetFocusRingSoft, tileShape)
                        else -> Modifier
                    },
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
                        .padding(5.dp)
                        .size(20.dp)
                        .clip(CircleShape)
                        .background(VelvetFg),
                    contentAlignment = Alignment.Center,
                ) {
                    Image(
                        imageVector = VelvetIcons.Check,
                        contentDescription = "Selected",
                        colorFilter = ColorFilter.tint(VelvetPureBlack),
                        modifier = Modifier.size(12.dp),
                    )
                }
            }
        }
        Spacer(Modifier.height(6.dp))
        Text(
            text = entry.label,
            color = if (focused || selected) VelvetFg else VelvetSecondaryText,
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
