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
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.ModalRadius
import com.velvet.tv.theme.TvSafeMarginX
import com.velvet.tv.theme.TvSafeMarginY
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusBorderWidth
import com.velvet.tv.theme.VelvetFocusFill
import com.velvet.tv.theme.VelvetFocusRing
import com.velvet.tv.theme.VelvetGlassChip
import com.velvet.tv.theme.VelvetGlassSubtle
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetModalSurface
import com.velvet.tv.ui.components.VelvetPrimaryPill
import com.velvet.tv.ui.components.VelvetRegisterModalOverlay
import com.velvet.tv.ui.components.VelvetSecondaryPill
import com.velvet.tv.ui.components.VelvetToggle
import java.util.UUID

private val ProfilePaletteColors = listOf(
    0xFF1F2937L,
    0xFF334155L,
    0xFF3D9BFFL,
    0xFF9B6BFFL,
    0xFF06B6D4L,
    0xFF34D399L,
    0xFFF97316L,
    0xFFF472B6L,
)

@OptIn(ExperimentalTvMaterial3Api::class, ExperimentalComposeUiApi::class)
@Composable
fun EditProfileModal(
    initialProfile: TvProfile?,
    selectedAvatarRes: String? = null,
    canDelete: Boolean = false,
    onChooseAvatar: () -> Unit,
    onSave: (TvProfile) -> Unit,
    onDelete: ((TvProfile) -> Unit)? = null,
    onDismiss: () -> Unit,
    onTextInputFocusChanged: (Boolean) -> Unit = {},
) {
    VelvetRegisterModalOverlay(visible = true)
    BackHandler { onDismiss() }

    val isNew = initialProfile == null
    var name by remember(initialProfile?.id) { mutableStateOf(initialProfile?.name ?: "") }
    var bgHex by remember(initialProfile?.id) {
        mutableLongStateOf(initialProfile?.avatarBgHex ?: ProfilePaletteColors.first())
    }
    var isKids by remember(initialProfile?.id) { mutableStateOf(initialProfile?.isKids ?: false) }
    var pinDigits by remember(initialProfile?.id) {
        mutableStateOf(initialProfile?.pinHash.orEmpty())
    }
    var showPinEditor by remember { mutableStateOf(false) }
    var nameFieldFocused by remember { mutableStateOf(false) }
    var pinFieldFocused by remember { mutableStateOf(false) }
    var visible by remember { mutableStateOf(false) }

    val avatarRes = selectedAvatarRes ?: initialProfile?.avatarRes ?: "f-red"
    val saveFocus = remember { FocusRequester() }

    LaunchedEffect(Unit) {
        visible = true
        withFrameNanos { }
        withFrameNanos { }
        runCatching { saveFocus.requestFocus() }
    }

    LaunchedEffect(nameFieldFocused, pinFieldFocused) {
        onTextInputFocusChanged(nameFieldFocused || pinFieldFocused)
    }

    DisposableEffect(Unit) {
        onDispose { onTextInputFocusChanged(false) }
    }

    val scrimAlpha by animateFloatAsState(
        targetValue = if (visible) 1f else 0f,
        animationSpec = tween(160, easing = VelvetEaseOut),
        label = "editProfileScrim",
    )
    val panelScale by animateFloatAsState(
        targetValue = if (visible) 1f else 0.96f,
        animationSpec = tween(180, easing = VelvetEaseOut),
        label = "editProfileScale",
    )

    Box(
        modifier = Modifier
            .fillMaxSize()
            .graphicsLayer { alpha = scrimAlpha }
            .background(Color(0xB8000000))
            .padding(horizontal = TvSafeMarginX, vertical = TvSafeMarginY)
            .onPreviewKeyEvent { event ->
                val native = event.nativeKeyEvent
                if (native.action == KeyEvent.ACTION_DOWN) {
                    val isBackKey = native.keyCode == KeyEvent.KEYCODE_BACK ||
                        native.keyCode == KeyEvent.KEYCODE_ESCAPE ||
                        (native.keyCode == KeyEvent.KEYCODE_DEL && !nameFieldFocused && !pinFieldFocused)
                    if (isBackKey) {
                        onDismiss()
                        return@onPreviewKeyEvent true
                    }
                }
                false
            },
        contentAlignment = Alignment.Center,
    ) {
        VelvetModalSurface(
            modifier = Modifier
                .width(610.dp)
                .heightIn(max = 504.dp)
                .graphicsLayer {
                    scaleX = panelScale
                    scaleY = panelScale
                    alpha = scrimAlpha
                }
                .focusGroup()
                .focusProperties { exit = { FocusRequester.Cancel } },
            shape = RoundedCornerShape(ModalRadius),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 28.dp, vertical = 22.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                // Header
                Box(modifier = Modifier.fillMaxWidth()) {
                    Text(
                        text = if (isNew) "New Profile" else "Edit ${initialProfile?.name.orEmpty()}",
                        color = VelvetFg,
                        fontSize = 20.sp,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.align(Alignment.Center),
                    )
                    val closeInteraction = remember { MutableInteractionSource() }
                    val closeFocused by closeInteraction.collectIsFocusedAsState()
                    val closeShape = RoundedCornerShape(FocusCornerRadius)
                    Box(
                        modifier = Modifier
                            .align(Alignment.CenterEnd)
                            .size(32.dp)
                            .clip(closeShape)
                            .background(if (closeFocused) VelvetFocusFill else VelvetGlassChip)
                            .then(
                                if (closeFocused) {
                                    Modifier.border(VelvetFocusBorderWidth, VelvetFocusRing, closeShape)
                                } else {
                                    Modifier
                                },
                            )
                            .clickable(interactionSource = closeInteraction, indication = null, onClick = onDismiss),
                        contentAlignment = Alignment.Center,
                    ) {
                        Image(
                            imageVector = VelvetIcons.Close,
                            contentDescription = "Close",
                            colorFilter = ColorFilter.tint(VelvetFg),
                            modifier = Modifier.size(15.dp),
                        )
                    }
                }

                // Avatar + Name + Choose Avatar
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(20.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    ProfileAvatarArtwork(
                        avatarRes = avatarRes,
                        name = name.ifBlank { "V" },
                        bgHex = bgHex,
                        modifier = Modifier
                            .size(88.dp)
                            .clip(RoundedCornerShape(FocusCornerRadius))
                            .border(1.5.dp, Color(0x88FFFFFF), RoundedCornerShape(FocusCornerRadius)),
                    )

                    Column(
                        modifier = Modifier.weight(1f),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = "Display name",
                            color = VelvetSecondaryText,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                        )
                        val inputShape = RoundedCornerShape(FocusCornerRadius)
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(inputShape)
                                .background(if (nameFieldFocused) VelvetFocusFill else VelvetGlassChip)
                                .then(
                                    if (nameFieldFocused) {
                                        Modifier.border(VelvetFocusBorderWidth, VelvetFocusRing, inputShape)
                                    } else {
                                        Modifier
                                    },
                                )
                                .padding(horizontal = 14.dp, vertical = 10.dp),
                        ) {
                            BasicTextField(
                                value = name,
                                onValueChange = { if (it.length <= 20) name = it },
                                singleLine = true,
                                textStyle = TextStyle(color = VelvetFg, fontSize = 14.sp),
                                cursorBrush = SolidColor(VelvetFg),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .onFocusChanged { nameFieldFocused = it.isFocused },
                                decorationBox = { inner ->
                                    if (name.isEmpty()) {
                                        Text("Profile name", color = VelvetFaint, fontSize = 14.sp)
                                    }
                                    inner()
                                },
                            )
                        }

                        val avatarBtnInteraction = remember { MutableInteractionSource() }
                        val avatarBtnFocused by avatarBtnInteraction.collectIsFocusedAsState()
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(inputShape)
                                .background(if (avatarBtnFocused) VelvetFocusFill else VelvetGlassChip)
                                .then(
                                    if (avatarBtnFocused) {
                                        Modifier.border(VelvetFocusBorderWidth, VelvetFocusRing, inputShape)
                                    } else {
                                        Modifier
                                    },
                                )
                                .clickable(
                                    interactionSource = avatarBtnInteraction,
                                    indication = null,
                                    onClick = onChooseAvatar,
                                )
                                .padding(horizontal = 14.dp, vertical = 9.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Text(
                                text = "Choose from 56 Studio avatars",
                                color = VelvetFg,
                                fontSize = 13.sp,
                                fontWeight = FontWeight.Medium,
                            )
                            Image(
                                imageVector = VelvetIcons.ChevronRight,
                                contentDescription = null,
                                colorFilter = ColorFilter.tint(if (avatarBtnFocused) VelvetFg else VelvetMuted),
                                modifier = Modifier.size(16.dp),
                            )
                        }
                    }
                }

                // Color swatches
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        text = "AVATAR BACKDROP",
                        color = VelvetMuted,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.SemiBold,
                        letterSpacing = 1.sp,
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        ProfilePaletteColors.forEach { colorHex ->
                            val selected = bgHex == colorHex
                            val dotInteraction = remember { MutableInteractionSource() }
                            val dotFocused by dotInteraction.collectIsFocusedAsState()
                            Box(
                                modifier = Modifier
                                    .size(28.dp)
                                    .clip(CircleShape)
                                    .background(Color(colorHex))
                                    .then(
                                        when {
                                            dotFocused -> Modifier.border(2.25.dp, VelvetFg, CircleShape)
                                            selected -> Modifier.border(1.75.dp, VelvetFocusRing, CircleShape)
                                            else -> Modifier
                                        },
                                    )
                                    .clickable(interactionSource = dotInteraction, indication = null) {
                                        bgHex = colorHex
                                    },
                            )
                        }
                    }
                }

                // Single-focus Kids toggle & Security PIN rows
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    val rowShape = RoundedCornerShape(FocusCornerRadius)

                    val kidsInteraction = remember { MutableInteractionSource() }
                    val kidsFocused by kidsInteraction.collectIsFocusedAsState()
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(rowShape)
                            .background(if (kidsFocused) VelvetFocusFill else VelvetGlassSubtle)
                            .then(
                                if (kidsFocused) {
                                    Modifier.border(VelvetFocusBorderWidth, VelvetFocusRing, rowShape)
                                } else {
                                    Modifier
                                },
                            )
                            .clickable(interactionSource = kidsInteraction, indication = null) {
                                isKids = !isKids
                            }
                            .padding(horizontal = 14.dp, vertical = 10.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                            Text("Kids Profile", color = VelvetFg, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                            Text("Shows PG / family-friendly titles only", color = VelvetMuted, fontSize = 12.sp)
                        }
                        VelvetToggle(
                            checked = isKids,
                            onToggle = { isKids = !isKids },
                            modifier = Modifier.focusProperties { canFocus = false },
                        )
                    }

                    val pinInteraction = remember { MutableInteractionSource() }
                    val pinFocused by pinInteraction.collectIsFocusedAsState()
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(rowShape)
                            .background(if (pinFocused) VelvetFocusFill else VelvetGlassSubtle)
                            .then(
                                if (pinFocused) {
                                    Modifier.border(VelvetFocusBorderWidth, VelvetFocusRing, rowShape)
                                } else {
                                    Modifier
                                },
                            )
                            .clickable(interactionSource = pinInteraction, indication = null) {
                                showPinEditor = !showPinEditor
                            }
                            .padding(horizontal = 14.dp, vertical = 10.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                                Text("Security PIN", color = VelvetFg, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                                Text(
                                    text = if (pinDigits.length == 4) "PIN enabled · 4 digits set" else "PIN off · Optional 4-digit lock",
                                    color = VelvetMuted,
                                    fontSize = 12.sp,
                                )
                            }
                            Image(
                                imageVector = VelvetIcons.ChevronRight,
                                contentDescription = null,
                                colorFilter = ColorFilter.tint(if (pinFocused) VelvetFg else VelvetMuted),
                                modifier = Modifier.size(16.dp),
                            )
                        }
                        if (showPinEditor) {
                            Spacer(Modifier.height(8.dp))
                            val pinBoxShape = RoundedCornerShape(FocusCornerRadius)
                            BasicTextField(
                                value = pinDigits,
                                onValueChange = { next ->
                                    pinDigits = next.filter { it.isDigit() }.take(4)
                                },
                                singleLine = true,
                                textStyle = TextStyle(color = VelvetFg, fontSize = 15.sp, letterSpacing = 6.sp),
                                cursorBrush = SolidColor(VelvetFg),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(pinBoxShape)
                                    .background(if (pinFieldFocused) VelvetFocusFill else VelvetGlassChip)
                                    .then(
                                        if (pinFieldFocused) {
                                            Modifier.border(VelvetFocusBorderWidth, VelvetFocusRing, pinBoxShape)
                                        } else {
                                            Modifier
                                        },
                                    )
                                    .onFocusChanged { pinFieldFocused = it.isFocused }
                                    .padding(horizontal = 12.dp, vertical = 8.dp),
                                decorationBox = { inner ->
                                    if (pinDigits.isEmpty()) {
                                        Text("Enter 4-digit PIN (blank to disable)", color = VelvetFaint, fontSize = 12.5.sp)
                                    }
                                    inner()
                                },
                            )
                        }
                    }
                }

                // Actions
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        VelvetSecondaryPill(label = "Cancel", onClick = onDismiss)
                        if (canDelete && initialProfile != null && onDelete != null) {
                            VelvetSecondaryPill(
                                label = "Delete",
                                icon = VelvetIcons.Trash,
                                onClick = { onDelete(initialProfile) },
                            )
                        }
                    }

                    VelvetPrimaryPill(
                        label = "Save changes",
                        modifier = Modifier.focusRequester(saveFocus),
                        onClick = {
                            val cleanName = name.trim().ifEmpty { initialProfile?.name ?: "Profile" }
                            val profile = TvProfile(
                                id = initialProfile?.id ?: UUID.randomUUID().toString(),
                                name = cleanName,
                                avatarRes = avatarRes,
                                avatarBgHex = bgHex,
                                isKids = isKids,
                                pinHash = pinDigits.takeIf { it.length == 4 },
                            )
                            onSave(profile)
                        },
                    )
                }
            }
        }
    }
}
