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
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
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
import com.velvet.tv.theme.ModalRadius
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusPillFill
import com.velvet.tv.theme.VelvetGlassChip
import com.velvet.tv.theme.VelvetGlassSubtle
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetModalSurface
import com.velvet.tv.ui.components.VelvetPrimaryPill
import com.velvet.tv.ui.components.VelvetSecondaryPill
import com.velvet.tv.ui.components.VelvetToggle
import java.util.UUID

private val ProfilePaletteColors = listOf(
    0xFFE50914L,
    0xFF3D9BFFL,
    0xFF9B6BFFL,
    0xFFF472B6L,
    0xFFF97316L,
    0xFFFACC15L,
    0xFF34D399L,
    0xFF06B6D4L,
)

@OptIn(ExperimentalTvMaterial3Api::class)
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
        animationSpec = tween(180, easing = VelvetEaseOut),
        label = "editProfileScrim",
    )
    val panelScale by animateFloatAsState(
        targetValue = if (visible) 1f else 0.95f,
        animationSpec = tween(200, easing = VelvetEaseOut),
        label = "editProfileScale",
    )

    Box(
        modifier = Modifier
            .fillMaxSize()
            .graphicsLayer { alpha = scrimAlpha }
            .background(Color(0xA6000000))
            .onPreviewKeyEvent { event ->
                if (event.nativeKeyEvent.action == KeyEvent.ACTION_DOWN &&
                    (event.nativeKeyEvent.keyCode == KeyEvent.KEYCODE_BACK ||
                        event.nativeKeyEvent.keyCode == KeyEvent.KEYCODE_ESCAPE)
                ) {
                    onDismiss()
                    true
                } else {
                    false
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        VelvetModalSurface(
            modifier = Modifier
                .width(640.dp)
                .graphicsLayer {
                    scaleX = panelScale
                    scaleY = panelScale
                    alpha = scrimAlpha
                },
            shape = RoundedCornerShape(ModalRadius),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 32.dp, vertical = 28.dp),
                verticalArrangement = Arrangement.spacedBy(20.dp),
            ) {
                // Header
                Box(modifier = Modifier.fillMaxWidth()) {
                    Text(
                        text = if (isNew) "New Profile" else "Edit ${initialProfile?.name.orEmpty()}",
                        color = VelvetFg,
                        fontSize = 22.sp,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.align(Alignment.Center),
                    )
                    val closeInteraction = remember { MutableInteractionSource() }
                    val closeFocused by closeInteraction.collectIsFocusedAsState()
                    Box(
                        modifier = Modifier
                            .align(Alignment.CenterEnd)
                            .size(34.dp)
                            .clip(CircleShape)
                            .background(if (closeFocused) VelvetFocusPillFill else VelvetGlassChip)
                            .focusable(interactionSource = closeInteraction)
                            .clickable(interactionSource = closeInteraction, indication = null, onClick = onDismiss),
                        contentAlignment = Alignment.Center,
                    ) {
                        Image(
                            imageVector = VelvetIcons.Close,
                            contentDescription = "Close",
                            colorFilter = ColorFilter.tint(VelvetFg),
                            modifier = Modifier.size(16.dp),
                        )
                    }
                }

                // Avatar + Name + Choose Avatar
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(24.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    ProfileAvatarArtwork(
                        avatarRes = avatarRes,
                        name = name.ifBlank { "V" },
                        bgHex = bgHex,
                        modifier = Modifier
                            .size(104.dp)
                            .clip(CircleShape)
                            .border(2.dp, Color(0xCCFFFFFF), CircleShape),
                    )

                    Column(
                        modifier = Modifier.weight(1f),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Text(
                            text = "Display name",
                            color = VelvetMuted,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                        )
                        val nameInteraction = remember { MutableInteractionSource() }
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(10.dp))
                                .background(if (nameFieldFocused) VelvetFocusPillFill else VelvetGlassChip)
                                .then(
                                    if (nameFieldFocused) {
                                        Modifier.border(1.5.dp, VelvetFg, RoundedCornerShape(10.dp))
                                    } else {
                                        Modifier
                                    }
                                )
                                .padding(horizontal = 14.dp, vertical = 12.dp),
                        ) {
                            BasicTextField(
                                value = name,
                                onValueChange = { if (it.length <= 20) name = it },
                                singleLine = true,
                                textStyle = TextStyle(color = VelvetFg, fontSize = 15.sp),
                                cursorBrush = SolidColor(VelvetFg),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .onFocusChanged { nameFieldFocused = it.isFocused }
                                    .focusable(interactionSource = nameInteraction),
                                decorationBox = { inner ->
                                    if (name.isEmpty()) {
                                        Text("Profile name", color = VelvetFaint, fontSize = 15.sp)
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
                                .clip(RoundedCornerShape(10.dp))
                                .background(if (avatarBtnFocused) VelvetFocusPillFill else VelvetGlassChip)
                                .focusable(interactionSource = avatarBtnInteraction)
                                .clickable(
                                    interactionSource = avatarBtnInteraction,
                                    indication = null,
                                    onClick = onChooseAvatar,
                                )
                                .padding(horizontal = 14.dp, vertical = 10.dp),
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
                                imageVector = VelvetIcons.ArrowRight,
                                contentDescription = null,
                                colorFilter = ColorFilter.tint(VelvetMuted),
                                modifier = Modifier.size(16.dp),
                            )
                        }
                    }
                }

                // Color dots
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text(
                        text = "YOUR COLOR",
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
                                    .size(30.dp)
                                    .clip(CircleShape)
                                    .background(Color(colorHex))
                                    .then(
                                        if (selected || dotFocused) {
                                            Modifier.border(
                                                width = 2.5.dp,
                                                color = VelvetFg,
                                                shape = CircleShape,
                                            )
                                        } else {
                                            Modifier
                                        }
                                    )
                                    .focusable(interactionSource = dotInteraction)
                                    .clickable(interactionSource = dotInteraction, indication = null) {
                                        bgHex = colorHex
                                    },
                            )
                        }
                    }
                }

                // Kids toggle & Security / PIN row (borderless flat surfaces)
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(VelvetGlassSubtle)
                            .padding(horizontal = 16.dp, vertical = 12.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column {
                            Text("Kids Profile", color = VelvetFg, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                            Text("Shows PG / family-friendly titles only", color = VelvetFaint, fontSize = 12.sp)
                        }
                        VelvetToggle(checked = isKids, onToggle = { isKids = !isKids })
                    }

                    val pinInteraction = remember { MutableInteractionSource() }
                    val pinFocused by pinInteraction.collectIsFocusedAsState()
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(if (pinFocused) VelvetFocusPillFill else VelvetGlassSubtle)
                            .focusable(interactionSource = pinInteraction)
                            .clickable(interactionSource = pinInteraction, indication = null) {
                                showPinEditor = !showPinEditor
                            }
                            .padding(horizontal = 16.dp, vertical = 12.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column {
                                Text("Security PIN", color = VelvetFg, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                                Text(
                                    text = if (pinDigits.length == 4) "PIN enabled · 4 digits set" else "PIN off · Optional 4-digit lock",
                                    color = VelvetFaint,
                                    fontSize = 12.sp,
                                )
                            }
                            Image(
                                imageVector = VelvetIcons.ArrowRight,
                                contentDescription = null,
                                colorFilter = ColorFilter.tint(VelvetMuted),
                                modifier = Modifier.size(16.dp),
                            )
                        }
                        if (showPinEditor) {
                            Spacer(Modifier.height(10.dp))
                            BasicTextField(
                                value = pinDigits,
                                onValueChange = { next ->
                                    pinDigits = next.filter { it.isDigit() }.take(4)
                                },
                                singleLine = true,
                                textStyle = TextStyle(color = VelvetFg, fontSize = 16.sp, letterSpacing = 6.sp),
                                cursorBrush = SolidColor(VelvetFg),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(8.dp))
                                    .background(VelvetGlassChip)
                                    .onFocusChanged { pinFieldFocused = it.isFocused }
                                    .padding(horizontal = 12.dp, vertical = 8.dp),
                                decorationBox = { inner ->
                                    if (pinDigits.isEmpty()) {
                                        Text("Enter 4-digit PIN (blank to disable)", color = VelvetFaint, fontSize = 13.sp)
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
