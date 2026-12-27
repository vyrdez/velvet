package com.velvet.tv.ui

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
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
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
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.data.TvAvatarCatalog
import com.velvet.tv.model.TvProfile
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
import com.velvet.tv.theme.VelvetGlassChip
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetSecondaryPill

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun ProfilePickerScreen(
    profiles: List<TvProfile>,
    activeProfileId: String? = null,
    maxProfiles: Int = 5,
    onSelectProfile: (TvProfile) -> Unit,
    onEditProfile: (TvProfile) -> Unit,
    onAddProfile: () -> Unit,
) {
    var manageMode by remember { mutableStateOf(false) }
    var visible by remember { mutableStateOf(false) }
    val firstFocus = remember { FocusRequester() }

    LaunchedEffect(Unit) {
        visible = true
    }

    LaunchedEffect(profiles.size) {
        withFrameNanos { }
        if (profiles.isNotEmpty()) {
            runCatching { firstFocus.requestFocus() }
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
                text = if (manageMode) "Manage profiles" else "Who's watching?",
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
                    ProfileTile(
                        profile = profile,
                        isActive = profile.id == activeProfileId,
                        manageMode = manageMode,
                        onClick = {
                            if (manageMode) onEditProfile(profile) else onSelectProfile(profile)
                        },
                        modifier = if (idx == 0) Modifier.focusRequester(firstFocus) else Modifier,
                    )
                }

                if (profiles.size < maxProfiles) {
                    AddProfileTile(onClick = onAddProfile)
                }
            }

            Spacer(Modifier.height(34.dp))

            VelvetSecondaryPill(
                label = if (manageMode) "Done" else "Manage Profiles",
                active = manageMode,
                onClick = { manageMode = !manageMode },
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
                            text = "Edit",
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
                profile.pinHash != null -> "PIN Locked"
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
                contentDescription = "Add Profile",
                colorFilter = ColorFilter.tint(if (focused) VelvetFg else VelvetMuted),
                modifier = Modifier.size(30.dp),
            )
        }

        Spacer(Modifier.height(10.dp))

        Text(
            text = "Add Profile",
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
