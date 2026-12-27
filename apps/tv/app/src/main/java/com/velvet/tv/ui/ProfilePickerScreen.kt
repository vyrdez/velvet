package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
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
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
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
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.data.TvAvatarCatalog
import com.velvet.tv.data.TvPreferences
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.ModalRadius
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
import com.velvet.tv.theme.VelvetGlassChip
import com.velvet.tv.theme.VelvetGlassSubtle
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetModalSurface
import com.velvet.tv.ui.components.VelvetRegisterModalOverlay
import com.velvet.tv.ui.components.VelvetSecondaryPill
import kotlinx.coroutines.delay

private enum class PendingProfileAction { SELECT, EDIT, DELETE }
private data class PendingPinChallenge(val profile: TvProfile, val action: PendingProfileAction)

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun ProfilePickerScreen(
    profiles: List<TvProfile>,
    activeProfileId: String? = null,
    maxProfiles: Int = 5,
    onSelectProfile: (TvProfile) -> Unit,
    onEditProfile: (TvProfile) -> Unit,
    onAddProfile: () -> Unit,
    onDeleteProfile: ((TvProfile) -> Unit)? = null,
) {
    var manageMode by remember { mutableStateOf(false) }
    var visible by remember { mutableStateOf(false) }
    var pinChallenge by remember { mutableStateOf<PendingPinChallenge?>(null) }
    var deleteConfirmProfile by remember { mutableStateOf<TvProfile?>(null) }
    var restoreFocusProfileId by remember { mutableStateOf<String?>(null) }
    var restoreFocusTick by remember { mutableIntStateOf(0) }
    val strings = LocalTvStrings.current
    val profileRequesters = remember { mutableStateMapOf<String, FocusRequester>() }
    val firstFocus = remember { FocusRequester() }

    LaunchedEffect(Unit) {
        visible = true
    }

    LaunchedEffect(profiles.size) {
        withFrameNanos { }
        if (profiles.isNotEmpty() && pinChallenge == null && deleteConfirmProfile == null) {
            runCatching { firstFocus.requestFocus() }
        }
    }

    LaunchedEffect(restoreFocusTick) {
        val targetId = restoreFocusProfileId
        if (restoreFocusTick > 0 && targetId != null) {
            withFrameNanos { }
            withFrameNanos { }
            runCatching { (profileRequesters[targetId] ?: firstFocus).requestFocus() }
        }
    }

    fun requestProfileFocusRestore(profileId: String) {
        restoreFocusProfileId = profileId
        restoreFocusTick++
    }

    fun dispatchProfileAction(profile: TvProfile, action: PendingProfileAction) {
        if (!profile.pinHash.isNullOrEmpty()) {
            pinChallenge = PendingPinChallenge(profile = profile, action = action)
        } else {
            when (action) {
                PendingProfileAction.SELECT -> onSelectProfile(profile)
                PendingProfileAction.EDIT -> onEditProfile(profile)
                PendingProfileAction.DELETE -> deleteConfirmProfile = profile
            }
        }
    }

    val screenAlpha by animateFloatAsState(
        targetValue = if (visible) 1f else 0f,
        animationSpec = tween(180, easing = VelvetEaseOut),
        label = "profilePickerAlpha",
    )
    val screenOffsetY by animateFloatAsState(
        targetValue = if (visible) 0f else 12f,
        animationSpec = tween(200, easing = VelvetEaseOut),
        label = "profilePickerOffsetY",
    )

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack)
            .background(
                Brush.radialGradient(
                    colors = listOf(Color(0x14FFFFFF), Color.Transparent),
                    radius = 680f,
                ),
            )
            .graphicsLayer {
                alpha = screenAlpha
                translationY = screenOffsetY
            }
            .padding(horizontal = TvSafeMarginX, vertical = TvSafeMarginY),
    ) {
        Text(
            text = "VELVET",
            color = VelvetFg.copy(alpha = 0.85f),
            fontSize = 14.sp,
            fontWeight = FontWeight.Bold,
            letterSpacing = 5.sp,
            modifier = Modifier
                .align(Alignment.TopCenter)
                .padding(top = 18.dp),
        )

        Column(
            modifier = Modifier.align(Alignment.Center),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                text = if (manageMode) strings.profilesManage else strings.profilesWhoIsWatching,
                color = VelvetFg,
                fontSize = 32.sp,
                fontWeight = FontWeight.Bold,
            )

            Spacer(Modifier.height(30.dp))

            Row(
                modifier = Modifier.focusGroup(),
                horizontalArrangement = Arrangement.spacedBy(20.dp),
                verticalAlignment = Alignment.Top,
            ) {
                profiles.forEachIndexed { idx, profile ->
                    val tileRequester = if (idx == 0) firstFocus else remember(profile.id) { FocusRequester() }
                    DisposableEffect(profile.id, tileRequester) {
                        profileRequesters[profile.id] = tileRequester
                        onDispose {
                            if (profileRequesters[profile.id] === tileRequester) {
                                profileRequesters.remove(profile.id)
                            }
                        }
                    }
                    ProfileTile(
                        profile = profile,
                        isActive = profile.id == activeProfileId,
                        manageMode = manageMode,
                        onClick = {
                            dispatchProfileAction(
                                profile = profile,
                                action = if (manageMode) PendingProfileAction.EDIT else PendingProfileAction.SELECT,
                            )
                        },
                        modifier = Modifier.focusRequester(tileRequester),
                    )
                }

                if (profiles.size < maxProfiles) {
                    AddProfileTile(onClick = onAddProfile)
                }
            }

            Spacer(Modifier.height(34.dp))

            VelvetSecondaryPill(
                label = if (manageMode) strings.profilesDone else strings.profilesManage,
                active = manageMode,
                onClick = { manageMode = !manageMode },
            )
        }
    }

    val activeChallenge = pinChallenge
    if (activeChallenge != null) {
        ProfilePinGateModal(
            profile = activeChallenge.profile,
            onUnlocked = {
                pinChallenge = null
                when (activeChallenge.action) {
                    PendingProfileAction.SELECT -> onSelectProfile(activeChallenge.profile)
                    PendingProfileAction.EDIT -> onEditProfile(activeChallenge.profile)
                    PendingProfileAction.DELETE -> deleteConfirmProfile = activeChallenge.profile
                }
            },
            onDismiss = {
                val restoreId = activeChallenge.profile.id
                pinChallenge = null
                requestProfileFocusRestore(restoreId)
            },
        )
    }

    val pendingDelete = deleteConfirmProfile
    if (pendingDelete != null && onDeleteProfile != null) {
        DeleteProfileConfirmModal(
            profile = pendingDelete,
            onConfirm = {
                deleteConfirmProfile = null
                onDeleteProfile(pendingDelete)
            },
            onDismiss = {
                val restoreId = pendingDelete.id
                deleteConfirmProfile = null
                requestProfileFocusRestore(restoreId)
            },
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class, ExperimentalComposeUiApi::class)
@Composable
private fun ProfilePinGateModal(
    profile: TvProfile,
    onUnlocked: () -> Unit,
    onDismiss: () -> Unit,
) {
    VelvetRegisterModalOverlay(visible = true)
    val strings = LocalTvStrings.current
    var digits by remember(profile.id) { mutableStateOf("") }
    var isError by remember(profile.id) { mutableStateOf(false) }
    var errorTick by remember(profile.id) { mutableIntStateOf(0) }
    var visible by remember { mutableStateOf(false) }
    val shakeOffset = remember { Animatable(0f) }
    val key1Focus = remember { FocusRequester() }

    BackHandler { onDismiss() }

    LaunchedEffect(Unit) {
        visible = true
        withFrameNanos { }
        withFrameNanos { }
        runCatching { key1Focus.requestFocus() }
    }

    fun appendDigit(digit: Char) {
        if (digits.length >= 4 || isError) return
        digits += digit
    }

    fun removeDigit() {
        if (isError) return
        if (digits.isNotEmpty()) {
            digits = digits.dropLast(1)
        }
    }

    fun clearDigits() {
        isError = false
        digits = ""
    }

    LaunchedEffect(digits) {
        if (digits.length == 4) {
            if (TvPreferences.verifyPin(profile, digits)) {
                onUnlocked()
            } else {
                isError = true
                errorTick++
            }
        }
    }

    LaunchedEffect(errorTick) {
        if (errorTick > 0) {
            listOf(-14f, 14f, -10f, 10f, -5f, 5f, 0f).forEach { target ->
                shakeOffset.animateTo(target, tween(45, easing = VelvetEaseOut))
            }
            delay(320)
            digits = ""
            isError = false
        }
    }

    val scrimAlpha by animateFloatAsState(
        targetValue = if (visible) 1f else 0f,
        animationSpec = tween(150, easing = VelvetEaseOut),
        label = "pinGateScrim",
    )
    val panelScale by animateFloatAsState(
        targetValue = if (visible) 1f else 0.96f,
        animationSpec = tween(170, easing = VelvetEaseOut),
        label = "pinGateScale",
    )

    Box(
        modifier = Modifier
            .fillMaxSize()
            .graphicsLayer { alpha = scrimAlpha }
            .background(Color(0xC2000000))
            .padding(horizontal = TvSafeMarginX, vertical = TvSafeMarginY)
            .onPreviewKeyEvent { event ->
                val native = event.nativeKeyEvent
                if (native.action != KeyEvent.ACTION_DOWN) return@onPreviewKeyEvent false
                when (native.keyCode) {
                    KeyEvent.KEYCODE_BACK, KeyEvent.KEYCODE_ESCAPE -> {
                        onDismiss()
                        true
                    }
                    KeyEvent.KEYCODE_DEL -> {
                        if (digits.isNotEmpty()) {
                            removeDigit()
                        } else {
                            onDismiss()
                        }
                        true
                    }
                    in KeyEvent.KEYCODE_0..KeyEvent.KEYCODE_9 -> {
                        appendDigit(('0' + (native.keyCode - KeyEvent.KEYCODE_0)))
                        true
                    }
                    in KeyEvent.KEYCODE_NUMPAD_0..KeyEvent.KEYCODE_NUMPAD_9 -> {
                        appendDigit(('0' + (native.keyCode - KeyEvent.KEYCODE_NUMPAD_0)))
                        true
                    }
                    else -> false
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        Box(
            modifier = Modifier
                .width(336.dp)
                .graphicsLayer {
                    scaleX = panelScale
                    scaleY = panelScale
                    alpha = scrimAlpha
                    translationX = shakeOffset.value
                }
                .clip(RoundedCornerShape(22.dp))
                .background(Color(0xFF0A0A0D))
                .border(1.dp, Color(0x1FFFFFFF), RoundedCornerShape(22.dp))
                .focusGroup()
                .focusProperties { exit = { FocusRequester.Cancel } },
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 32.dp, vertical = 28.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                ProfileAvatarArtwork(
                    avatarRes = profile.avatarRes,
                    name = profile.name,
                    bgHex = profile.avatarBgHex,
                    modifier = Modifier
                        .size(42.dp)
                        .clip(RoundedCornerShape(FocusCornerRadius)),
                )
                Spacer(Modifier.height(12.dp))
                Text(
                    text = "Enter PIN",
                    color = VelvetFg,
                    fontSize = 18.sp,
                    fontWeight = FontWeight.SemiBold,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                )
                Spacer(Modifier.height(2.dp))
                Text(
                    text = profile.name,
                    color = VelvetMuted,
                    fontSize = 12.sp,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(18.dp))

                // 4 minimal circular PIN dot indicators
                Row(
                    horizontalArrangement = Arrangement.spacedBy(16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    repeat(4) { idx ->
                        val filled = idx < digits.length
                        val dotScale by animateFloatAsState(
                            targetValue = if (filled) 1.18f else 1f,
                            animationSpec = tween(120, easing = VelvetEaseOut),
                            label = "pinDotScale",
                        )
                        val dotColor by animateColorAsState(
                            targetValue = when {
                                isError -> Color(0xFFE05A66)
                                filled -> VelvetFg
                                else -> Color(0x33FFFFFF)
                            },
                            animationSpec = tween(110, easing = VelvetEaseOut),
                            label = "pinDotColor",
                        )
                        Box(
                            modifier = Modifier
                                .size(10.dp)
                                .graphicsLayer {
                                    scaleX = dotScale
                                    scaleY = dotScale
                                }
                                .clip(CircleShape)
                                .background(dotColor),
                        )
                    }
                }

                Spacer(Modifier.height(10.dp))
                Text(
                    text = if (isError) strings.profilesIncorrectPin else " ",
                    color = if (isError) Color(0xFFE87A84) else Color.Transparent,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                )
                Spacer(Modifier.height(12.dp))

                // Minimalist borderless floating 3x4 keypad
                val clearLabel = strings.profilesClear
                val keypadRows = listOf(
                    listOf("1", "2", "3"),
                    listOf("4", "5", "6"),
                    listOf("7", "8", "9"),
                    listOf(clearLabel, "0", "⌫"),
                )
                Column(
                    modifier = Modifier.fillMaxWidth().focusGroup(),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    keypadRows.forEach { row ->
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceEvenly,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            row.forEach { key ->
                                val isClear = key == clearLabel
                                val isBackspace = key == "⌫"
                                PinPadKey(
                                    label = key,
                                    isClear = isClear,
                                    isBackspace = isBackspace,
                                    onClick = {
                                        when {
                                            isClear -> clearDigits()
                                            isBackspace -> removeDigit()
                                            else -> appendDigit(key.first())
                                        }
                                    },
                                    modifier = if (key == "1") Modifier.focusRequester(key1Focus) else Modifier,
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
private fun PinPadKey(
    label: String,
    isClear: Boolean,
    isBackspace: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val scale by animateFloatAsState(
        targetValue = if (focused) 1.08f else 1f,
        animationSpec = tween(120, easing = VelvetEaseOut),
        label = "pinKeyScale",
    )
    val bg by animateColorAsState(
        targetValue = if (focused) Color(0x22FFFFFF) else Color.Transparent,
        animationSpec = tween(120, easing = VelvetEaseOut),
        label = "pinKeyBg",
    )
    val borderColor by animateColorAsState(
        targetValue = if (focused) VelvetFg else Color.Transparent,
        animationSpec = tween(120, easing = VelvetEaseOut),
        label = "pinKeyBorder",
    )
    val glyphColor by animateColorAsState(
        targetValue = when {
            focused -> VelvetFg
            isClear || isBackspace -> VelvetMuted
            else -> VelvetFg.copy(alpha = 0.90f)
        },
        animationSpec = tween(120, easing = VelvetEaseOut),
        label = "pinKeyGlyph",
    )

    Box(
        modifier = modifier
            .size(56.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(CircleShape)
            .background(bg)
            .border(1.5.dp, borderColor, CircleShape)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        if (isBackspace) {
            Canvas(modifier = Modifier.size(22.dp)) {
                val w = size.width
                val h = size.height
                val tag = Path().apply {
                    moveTo(w * 0.34f, h * 0.22f)
                    lineTo(w * 0.90f, h * 0.22f)
                    lineTo(w * 0.90f, h * 0.78f)
                    lineTo(w * 0.34f, h * 0.78f)
                    lineTo(w * 0.10f, h * 0.50f)
                    close()
                }
                drawPath(
                    path = tag,
                    color = glyphColor,
                    style = Stroke(width = 1.8.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round),
                )
                drawLine(
                    color = glyphColor,
                    start = Offset(w * 0.48f, h * 0.38f),
                    end = Offset(w * 0.72f, h * 0.62f),
                    strokeWidth = 1.8.dp.toPx(),
                    cap = StrokeCap.Round,
                )
                drawLine(
                    color = glyphColor,
                    start = Offset(w * 0.72f, h * 0.38f),
                    end = Offset(w * 0.48f, h * 0.62f),
                    strokeWidth = 1.8.dp.toPx(),
                    cap = StrokeCap.Round,
                )
            }
        } else {
            Text(
                text = label,
                color = glyphColor,
                fontSize = if (isClear) 12.sp else 22.sp,
                fontWeight = when {
                    isClear -> FontWeight.Medium
                    focused -> FontWeight.SemiBold
                    else -> FontWeight.Normal
                },
                maxLines = 1,
            )
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun ProfileTile(
    profile: TvProfile,
    isActive: Boolean,
    manageMode: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val strings = LocalTvStrings.current
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val scale by animateFloatAsState(
        targetValue = if (focused) VelvetFocusScale else 1f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "profileTileScale",
    )
    val manageAlpha by animateFloatAsState(
        targetValue = if (manageMode) 1f else 0f,
        animationSpec = tween(160, easing = VelvetEaseOut),
        label = "profileManageAlpha",
    )
    val borderColor by animateColorAsState(
        targetValue = when {
            focused -> VelvetFocusRing
            isActive -> VelvetFocusRingSoft.copy(alpha = 0.55f)
            else -> Color.Transparent
        },
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "profileTileBorder",
    )
    val nameColor by animateColorAsState(
        targetValue = if (focused) VelvetFg else VelvetSecondaryText,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "profileTileNameColor",
    )
    val shape = RoundedCornerShape(FocusCornerRadius)

    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = modifier
            .width(114.dp)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
    ) {
        Box(
            modifier = Modifier
                .size(110.dp)
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                }
                .shadow(
                    elevation = if (focused) 14.dp else 0.dp,
                    shape = shape,
                    ambientColor = VelvetFocusHalo,
                    spotColor = VelvetFocusHalo,
                )
                .clip(shape)
                .background(Color(profile.avatarBgHex))
                .border(
                    width = if (focused) VelvetFocusBorderWidth else 1.25.dp,
                    color = borderColor,
                    shape = shape,
                ),
            contentAlignment = Alignment.Center,
        ) {
            ProfileAvatarArtwork(
                avatarRes = profile.avatarRes,
                name = profile.name,
                bgHex = profile.avatarBgHex,
                modifier = Modifier.fillMaxSize(),
            )

            if (profile.isKids) {
                Box(
                    modifier = Modifier
                        .align(Alignment.BottomEnd)
                        .padding(6.dp)
                        .clip(RoundedCornerShape(6.dp))
                        .background(Color(0xD9000000))
                        .padding(horizontal = 6.dp, vertical = 2.dp),
                ) {
                    Text(
                        text = "KIDS",
                        color = VelvetFg,
                        fontSize = 9.sp,
                        fontWeight = FontWeight.Bold,
                    )
                }
            }

            if (manageAlpha > 0f) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .graphicsLayer { alpha = manageAlpha }
                        .background(Color(0x88000000)),
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        modifier = Modifier
                            .graphicsLayer {
                                val badgeScale = 0.92f + 0.08f * manageAlpha
                                scaleX = badgeScale
                                scaleY = badgeScale
                            }
                            .clip(RoundedCornerShape(FocusCornerRadius))
                            .background(Color(0xE6FFFFFF))
                            .padding(horizontal = 12.dp, vertical = 4.dp),
                    ) {
                        Text(
                            text = strings.profilesEdit,
                            color = VelvetPureBlack,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.Bold,
                        )
                    }
                }
            }
        }

        Spacer(Modifier.height(10.dp))

        Text(
            text = profile.name,
            color = nameColor,
            fontSize = 14.sp,
            fontWeight = if (focused) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )

        Spacer(Modifier.height(2.dp))

        Text(
            text = when {
                profile.isKids -> "PG Only"
                profile.pinHash != null -> strings.profilesPinLocked
                isActive -> "Active"
                else -> "Profile"
            },
            color = if (focused) VelvetMuted else VelvetFaint,
            fontSize = 11.sp,
            maxLines = 1,
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun AddProfileTile(
    onClick: () -> Unit,
) {
    val strings = LocalTvStrings.current
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val scale by animateFloatAsState(
        targetValue = if (focused) VelvetFocusScale else 1f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "addProfileScale",
    )
    val shape = RoundedCornerShape(FocusCornerRadius)

    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = Modifier
            .width(114.dp)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
    ) {
        Box(
            modifier = Modifier
                .size(110.dp)
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                }
                .shadow(
                    elevation = if (focused) 14.dp else 0.dp,
                    shape = shape,
                    ambientColor = VelvetFocusHalo,
                    spotColor = VelvetFocusHalo,
                )
                .clip(shape)
                .background(if (focused) VelvetFocusFill else VelvetGlassChip)
                .then(
                    if (focused) {
                        Modifier.border(VelvetFocusBorderWidth, VelvetFocusRing, shape)
                    } else {
                        Modifier
                    },
                ),
            contentAlignment = Alignment.Center,
        ) {
            Image(
                imageVector = VelvetIcons.MyList,
                contentDescription = strings.profilesAdd,
                colorFilter = ColorFilter.tint(if (focused) VelvetFg else VelvetMuted),
                modifier = Modifier.size(30.dp),
            )
        }

        Spacer(Modifier.height(10.dp))

        Text(
            text = strings.profilesAdd,
            color = if (focused) VelvetFg else VelvetSecondaryText,
            fontSize = 14.sp,
            fontWeight = if (focused) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1,
        )

        Spacer(Modifier.height(2.dp))

        Text(
            text = "New profile",
            color = VelvetFaint,
            fontSize = 11.sp,
            maxLines = 1,
        )
    }
}

@Composable
internal fun ProfileAvatarArtwork(
    avatarRes: String,
    name: String,
    bgHex: Long,
    modifier: Modifier = Modifier,
) {
    val resId = remember(avatarRes) { TvAvatarCatalog.drawableResFor(avatarRes) }
    Box(
        modifier = modifier.background(Color(bgHex)),
        contentAlignment = Alignment.Center,
    ) {
        Image(
            painter = painterResource(id = resId),
            contentDescription = name,
            contentScale = ContentScale.Crop,
            modifier = Modifier.fillMaxSize(),
        )
    }
}
