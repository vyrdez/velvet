package com.velvet.tv.ui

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
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusDurationMs
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetRed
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
    val firstFocus = remember { FocusRequester() }

    LaunchedEffect(profiles.size) {
        runCatching { firstFocus.requestFocus() }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack)
            .background(
                Brush.radialGradient(
                    colors = listOf(VelvetRed.copy(alpha = 0.16f), Color.Transparent),
                    radius = 760f,
                )
            ),
    ) {
        Text(
            text = "VELVET",
            color = VelvetFg.copy(alpha = 0.92f),
            fontSize = 16.sp,
            fontWeight = FontWeight.Bold,
            letterSpacing = 5.sp,
            modifier = Modifier
                .align(Alignment.TopCenter)
                .padding(top = 44.dp),
        )

        Column(
            modifier = Modifier.align(Alignment.Center),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                text = if (manageMode) "Manage profiles" else "Who's watching?",
                color = VelvetFg,
                fontSize = 36.sp,
                fontWeight = FontWeight.Bold,
            )

            Spacer(Modifier.height(40.dp))

            Row(
                horizontalArrangement = Arrangement.spacedBy(24.dp),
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

            Spacer(Modifier.height(44.dp))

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
        targetValue = if (focused) 1.07f else 1f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "profileTileScale",
    )
    val shape = RoundedCornerShape(16.dp)

    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = modifier
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
    ) {
        Box(
            modifier = Modifier
                .size(124.dp)
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                }
                .clip(shape)
                .background(Color(profile.avatarBgHex))
                .border(
                    width = if (focused) 2.5.dp else 1.dp,
                    color = when {
                        focused -> VelvetFg
                        isActive -> Color(0x55FFFFFF)
                        else -> Color(0x1AFFFFFF)
                    },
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
                        .padding(8.dp)
                        .clip(RoundedCornerShape(6.dp))
                        .background(VelvetRed)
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

            if (manageMode) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color(0x80000000)),
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        modifier = Modifier
                            .clip(RoundedCornerShape(999.dp))
                            .background(Color(0xCCFFFFFF))
                            .padding(horizontal = 12.dp, vertical = 5.dp),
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

        Spacer(Modifier.height(12.dp))

        Text(
            text = profile.name,
            color = if (focused) VelvetFg else VelvetMuted,
            fontSize = 15.sp,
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
            color = VelvetFaint,
            fontSize = 11.sp,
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
        targetValue = if (focused) 1.07f else 1f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "addProfileScale",
    )
    val shape = RoundedCornerShape(16.dp)

    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = Modifier
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
    ) {
        Box(
            modifier = Modifier
                .size(124.dp)
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                }
                .clip(shape)
                .background(if (focused) Color(0x26FFFFFF) else Color(0x14FFFFFF))
                .border(
                    width = if (focused) 2.5.dp else 1.dp,
                    color = if (focused) VelvetFg else Color(0x1FFFFFFF),
                    shape = shape,
                ),
            contentAlignment = Alignment.Center,
        ) {
            Image(
                imageVector = VelvetIcons.MyList,
                contentDescription = "Add Profile",
                colorFilter = ColorFilter.tint(if (focused) VelvetFg else VelvetMuted),
                modifier = Modifier.size(34.dp),
            )
        }

        Spacer(Modifier.height(12.dp))

        Text(
            text = "Add Profile",
            color = if (focused) VelvetFg else VelvetMuted,
            fontSize = 15.sp,
            fontWeight = if (focused) FontWeight.SemiBold else FontWeight.Medium,
        )

        Spacer(Modifier.height(2.dp))

        Text(
            text = "New profile",
            color = VelvetFaint,
            fontSize = 11.sp,
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
internal fun ProfileAvatarArtwork(
    avatarRes: String,
    name: String,
    bgHex: Long,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val resId = remember(avatarRes) {
        context.resources.getIdentifier(avatarRes, "drawable", context.packageName)
    }
    Box(
        modifier = modifier.background(Color(bgHex)),
        contentAlignment = Alignment.Center,
    ) {
        if (resId != 0) {
            Image(
                painter = painterResource(id = resId),
                contentDescription = name,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        } else {
            Text(
                text = name.trim().firstOrNull()?.uppercaseChar()?.toString() ?: "V",
                color = VelvetFg,
                fontSize = 40.sp,
                fontWeight = FontWeight.Bold,
            )
        }
    }
}
