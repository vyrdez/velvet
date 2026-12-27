package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.animation.animateColorAsState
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
import androidx.compose.foundation.layout.BoxWithConstraints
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
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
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
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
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
import com.velvet.tv.theme.VelvetFocusFill
import com.velvet.tv.theme.VelvetFocusHalo
import com.velvet.tv.theme.VelvetFocusRing
import com.velvet.tv.theme.VelvetFocusRingSoft
import com.velvet.tv.theme.VelvetFocusScale
import com.velvet.tv.theme.VelvetGlassSubtle
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.ui.components.VelvetIcons

@OptIn(ExperimentalTvMaterial3Api::class, ExperimentalComposeUiApi::class)
@Composable
fun ChooseAvatarScreen(
    selectedAvatarRes: String,
    onSelectAvatar: (String) -> Unit,
    onBack: () -> Unit,
) {
    BackHandler { onBack() }

    val strings = LocalTvStrings.current
    var selectedCategory by remember { mutableStateOf(AvatarCategory.ALL) }
    var visible by remember { mutableStateOf(false) }
    var lastFocusedAvatarId by remember(selectedCategory) { mutableStateOf<String?>(null) }

    val gridState = rememberLazyGridState()
    val categoryRequesters = remember {
        AvatarCategory.ALL_TABS.associateWith { FocusRequester() }
    }
    val attachedCategories = remember { mutableStateMapOf<AvatarCategory, Boolean>() }
    val avatarRequesters = remember { mutableStateMapOf<String, FocusRequester>() }

    val visibleAvatars = remember(selectedCategory) {
        TvAvatarCatalog.filter(selectedCategory)
    }

    fun requestCategoryFocus(): Boolean {
        val activeReq = categoryRequesters[selectedCategory]
        if (attachedCategories[selectedCategory] == true && activeReq != null) {
            if (runCatching { activeReq.requestFocus() }.isSuccess) return true
        }
        val fallbackReq = categoryRequesters[AvatarCategory.ALL]
        if (attachedCategories[AvatarCategory.ALL] == true && fallbackReq != null) {
            if (runCatching { fallbackReq.requestFocus() }.isSuccess) return true
        }
        return attachedCategories.entries.firstOrNull { it.value }?.key?.let { cat ->
            categoryRequesters[cat]?.let { runCatching { it.requestFocus() }.isSuccess }
        } ?: false
    }

    fun requestGridFocus(): Boolean {
        if (visibleAvatars.isEmpty()) return false
        val preferredId = lastFocusedAvatarId
        if (preferredId != null) {
            avatarRequesters[preferredId]?.let { req ->
                if (runCatching { req.requestFocus() }.isSuccess) return true
            }
        }
        val firstVisibleKey = gridState.layoutInfo.visibleItemsInfo.firstOrNull()?.key as? String
        if (firstVisibleKey != null) {
            avatarRequesters[firstVisibleKey]?.let { req ->
                if (runCatching { req.requestFocus() }.isSuccess) return true
            }
        }
        val firstId = visibleAvatars.firstOrNull()?.id
        if (firstId != null) {
            avatarRequesters[firstId]?.let { req ->
                if (runCatching { req.requestFocus() }.isSuccess) return true
            }
        }
        return false
    }

    LaunchedEffect(Unit) {
        visible = true
        withFrameNanos { }
        withFrameNanos { }
        if (!requestGridFocus()) {
            requestCategoryFocus()
        }
    }

    val screenAlpha by animateFloatAsState(
        targetValue = if (visible) 1f else 0f,
        animationSpec = tween(180, easing = VelvetEaseOut),
        label = "chooseAvatarAlpha",
    )
    val screenOffsetY by animateFloatAsState(
        targetValue = if (visible) 0f else 14f,
        animationSpec = tween(200, easing = VelvetEaseOut),
        label = "chooseAvatarOffsetY",
    )

    Row(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack)
            .graphicsLayer {
                alpha = screenAlpha
                translationY = screenOffsetY
            }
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
        // Translucent category sidebar with crisp focus ring & direct DPAD_LEFT/RIGHT routing
        Column(
            modifier = Modifier
                .width(196.dp)
                .fillMaxHeight()
                .clip(RoundedCornerShape(14.dp))
                .background(VelvetGlassSubtle)
                .padding(horizontal = 14.dp, vertical = 14.dp)
                .focusProperties {
                    enter = {
                        when {
                            attachedCategories[selectedCategory] == true ->
                                categoryRequesters[selectedCategory] ?: FocusRequester.Default
                            attachedCategories[AvatarCategory.ALL] == true ->
                                categoryRequesters[AvatarCategory.ALL] ?: FocusRequester.Default
                            else -> FocusRequester.Default
                        }
                    }
                }
                .focusGroup(),
        ) {
            Text(
                text = strings.profilesChooseAvatar,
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

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                AvatarCategory.ALL_TABS.forEach { category ->
                    val active = selectedCategory == category
                    val count = remember(category) {
                        if (category == AvatarCategory.ALL) {
                            TvAvatarCatalog.entries.size
                        } else {
                            TvAvatarCatalog.filter(category).size
                        }
                    }
                    val requester = categoryRequesters.getValue(category)
                    DisposableEffect(category) {
                        attachedCategories[category] = true
                        onDispose { attachedCategories.remove(category) }
                    }

                    val interactionSource = remember { MutableInteractionSource() }
                    val interactionFocused by interactionSource.collectIsFocusedAsState()
                    var nodeFocused by remember { mutableStateOf(false) }
                    val focused = nodeFocused || interactionFocused
                    val itemShape = RoundedCornerShape(FocusCornerRadius)
                    val bgColor by animateColorAsState(
                        targetValue = when {
                            focused -> VelvetFocusFill
                            active -> Color(0x18FFFFFF)
                            else -> Color.Transparent
                        },
                        animationSpec = tween(140, easing = VelvetEaseOut),
                        label = "catBg",
                    )
                    val borderColor by animateColorAsState(
                        targetValue = if (focused) VelvetFocusRing else Color.Transparent,
                        animationSpec = tween(140, easing = VelvetEaseOut),
                        label = "catBorder",
                    )
                    val labelColor by animateColorAsState(
                        targetValue = if (active || focused) VelvetFg else VelvetSecondaryText,
                        animationSpec = tween(140, easing = VelvetEaseOut),
                        label = "catLabel",
                    )
                    val itemScale by animateFloatAsState(
                        targetValue = if (focused) 1.03f else 1f,
                        animationSpec = tween(140, easing = VelvetEaseOut),
                        label = "catScale",
                    )

                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 2.dp, vertical = 1.dp)
                            .graphicsLayer {
                                scaleX = itemScale
                                scaleY = itemScale
                            }
                            .clip(itemShape)
                            .background(bgColor)
                            .border(VelvetFocusBorderWidth, borderColor, itemShape)
                            .onPreviewKeyEvent { event ->
                                val native = event.nativeKeyEvent
                                if (native.keyCode == KeyEvent.KEYCODE_DPAD_RIGHT) {
                                    if (native.action == KeyEvent.ACTION_DOWN) {
                                        requestGridFocus()
                                    }
                                    true
                                } else {
                                    false
                                }
                            }
                            .focusRequester(requester)
                            .onFocusChanged { state -> nodeFocused = state.isFocused || state.hasFocus }
                            .clickable(interactionSource = interactionSource, indication = null) {
                                selectedCategory = category
                            }
                            .padding(horizontal = 11.dp, vertical = 8.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = category.label,
                            color = labelColor,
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

            if (visibleAvatars.isEmpty()) {
                Box(
                    modifier = Modifier.fillMaxSize(),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = "No avatars in this category",
                        color = VelvetMuted,
                        fontSize = 14.sp,
                    )
                }
            } else {
                BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
                    val gridAvailableWidth = (maxWidth - 6.dp).coerceAtLeast(104.dp)
                    val columnCount = remember(gridAvailableWidth) {
                        val minCell = 104.dp
                        val gap = 14.dp
                        ((gridAvailableWidth + gap) / (minCell + gap)).toInt().coerceAtLeast(1)
                    }

                    LazyVerticalGrid(
                        state = gridState,
                        columns = GridCells.Fixed(columnCount),
                        contentPadding = PaddingValues(top = 6.dp, bottom = 56.dp, end = 6.dp),
                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                        verticalArrangement = Arrangement.spacedBy(16.dp),
                        modifier = Modifier.fillMaxSize().focusGroup(),
                    ) {
                        itemsIndexed(visibleAvatars, key = { _, entry -> entry.id }) { idx, entry ->
                            val itemRequester = remember(entry.id) { FocusRequester() }
                            DisposableEffect(entry.id) {
                                avatarRequesters[entry.id] = itemRequester
                                onDispose { avatarRequesters.remove(entry.id) }
                            }

                            val isLeftEdge = columnCount > 0 && idx % columnCount == 0
                            val leftTarget = when {
                                !isLeftEdge -> FocusRequester.Default
                                attachedCategories[selectedCategory] == true ->
                                    categoryRequesters[selectedCategory] ?: FocusRequester.Default
                                attachedCategories[AvatarCategory.ALL] == true ->
                                    categoryRequesters[AvatarCategory.ALL] ?: FocusRequester.Default
                                else -> FocusRequester.Default
                            }
                            StudioAvatarTile(
                                entry = entry,
                                selected = entry.id == selectedAvatarRes || entry.drawableName == selectedAvatarRes,
                                onClick = { onSelectAvatar(entry.id) },
                                modifier = Modifier
                                    .focusRequester(itemRequester)
                                    .focusProperties {
                                        if (isLeftEdge) {
                                            left = leftTarget
                                        }
                                    }
                                    .onFocusChanged { state ->
                                        if (state.isFocused) {
                                            lastFocusedAvatarId = entry.id
                                        }
                                    }
                                    .onPreviewKeyEvent { event ->
                                        val native = event.nativeKeyEvent
                                        if (isLeftEdge && native.keyCode == KeyEvent.KEYCODE_DPAD_LEFT) {
                                            if (native.action == KeyEvent.ACTION_DOWN) {
                                                requestCategoryFocus()
                                            }
                                            true
                                        } else {
                                            false
                                        }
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
    val labelColor by animateColorAsState(
        targetValue = if (focused || selected) VelvetFg else VelvetSecondaryText,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "studioAvatarLabelColor",
    )
    val borderColor by animateColorAsState(
        targetValue = when {
            focused -> VelvetFocusRing
            selected -> VelvetFocusRingSoft
            else -> Color.Transparent
        },
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "studioAvatarBorderColor",
    )
    val badgeAlpha by animateFloatAsState(
        targetValue = if (selected) 1f else 0f,
        animationSpec = tween(140, easing = VelvetEaseOut),
        label = "studioAvatarBadgeAlpha",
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
                .border(
                    width = if (focused) VelvetFocusBorderWidth else 1.5.dp,
                    color = borderColor,
                    shape = tileShape,
                ),
            contentAlignment = Alignment.Center,
        ) {
            Image(
                painter = painterResource(id = entry.drawableRes),
                contentDescription = entry.label,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
            if (badgeAlpha > 0f) {
                Box(
                    modifier = Modifier
                        .align(Alignment.BottomEnd)
                        .padding(5.dp)
                        .size(20.dp)
                        .graphicsLayer {
                            alpha = badgeAlpha
                            val badgeScale = 0.85f + 0.15f * badgeAlpha
                            scaleX = badgeScale
                            scaleY = badgeScale
                        }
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
            color = labelColor,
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
