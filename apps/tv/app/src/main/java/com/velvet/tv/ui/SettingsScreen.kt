package com.velvet.tv.ui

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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.data.BridgeMode
import com.velvet.tv.data.TvPreferences
import com.velvet.tv.model.TvProfile
import com.velvet.tv.model.TvSettings
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetLive
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.theme.VelvetSurface
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetSecondaryPill
import com.velvet.tv.ui.components.VelvetSegmentedPill
import com.velvet.tv.ui.components.VelvetToggle
import kotlinx.coroutines.launch

private enum class SettingsCategory(val label: String, val subtitle: String) {
    Playback("Playback", "Episode progression and HDR video preferences."),
    AudioSubtitles("Audio & Subtitles", "Default languages for audio tracks and captions."),
    SourcesCdn("Sources & CDN", "Active stream bridge and remote navigation controls."),
    CacheStorage("Cache & Storage", "Lightweight rolling stream buffer tuned for Android TV storage (8–16 GB)."),
    ProfilesPrivacy("Profiles & Privacy", "Manage active profile and switch viewers."),
}

private val CacheLimitOptions = TvPreferences.CACHE_LIMIT_OPTIONS_MB
private val CacheLimitLabels = listOf("512 MB", "1 GB", "2 GB", "4 GB")
private val LanguageOptions = listOf("en", "es", "fr", "ja", "ko")
private val LanguageLabels = listOf("English", "Spanish", "French", "Japanese", "Korean")

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun SettingsScreen(
    settings: TvSettings,
    activeProfile: TvProfile,
    bridgeMode: BridgeMode,
    onUpdateSettings: (TvSettings) -> Unit,
    onClearCacheNow: suspend () -> Boolean,
    onOpenRemoteNavMap: () -> Unit,
    onSwitchProfiles: () -> Unit,
    onBack: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var activeCategory by remember { mutableStateOf(SettingsCategory.CacheStorage) }
    var cacheFeedback by remember { mutableStateOf<String?>(null) }
    var clearingCache by remember { mutableStateOf(false) }
    val firstCategoryFocus = remember { FocusRequester() }

    LaunchedEffect(Unit) {
        runCatching { firstCategoryFocus.requestFocus() }
    }

    Row(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack)
            .padding(horizontal = 36.dp, vertical = 28.dp),
        horizontalArrangement = Arrangement.spacedBy(28.dp),
    ) {
        // Left category sidebar
        Column(
            modifier = Modifier
                .width(248.dp)
                .fillMaxHeight()
                .clip(RoundedCornerShape(18.dp))
                .background(VelvetSurface)
                .border(1.dp, Color(0x1AFFFFFF), RoundedCornerShape(18.dp))
                .padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text(
                text = "Settings",
                color = VelvetFg,
                fontSize = 22.sp,
                fontWeight = FontWeight.Bold,
            )
            Text(
                text = activeProfile.name,
                color = VelvetFaint,
                fontSize = 12.sp,
            )

            Spacer(Modifier.height(14.dp))

            SettingsCategory.entries.forEach { category ->
                val isSelected = category == activeCategory
                val interactionSource = remember { MutableInteractionSource() }
                val focused by interactionSource.collectIsFocusedAsState()
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .then(
                            if (category == SettingsCategory.CacheStorage) {
                                Modifier.focusRequester(firstCategoryFocus)
                            } else {
                                Modifier
                            }
                        )
                        .clip(RoundedCornerShape(10.dp))
                        .background(
                            when {
                                focused -> Color(0x26FFFFFF)
                                isSelected -> Color(0x1AFFFFFF)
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
                            activeCategory = category
                            cacheFeedback = null
                        }
                        .padding(horizontal = 12.dp, vertical = 11.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = category.label,
                        color = if (isSelected || focused) VelvetFg else VelvetMuted,
                        fontSize = 14.sp,
                        fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium,
                    )
                    if (isSelected) {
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
                label = "Remote Map",
                icon = VelvetIcons.Info,
                onClick = onOpenRemoteNavMap,
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(4.dp))
            VelvetSecondaryPill(
                label = "Back",
                icon = VelvetIcons.ArrowLeft,
                onClick = onBack,
                modifier = Modifier.fillMaxWidth(),
            )
        }

        // Right detail column
        Column(
            modifier = Modifier
                .weight(1f)
                .fillMaxHeight()
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Text(
                text = activeCategory.label,
                color = VelvetFg,
                fontSize = 30.sp,
                fontWeight = FontWeight.Bold,
            )
            Text(
                text = activeCategory.subtitle,
                color = VelvetMuted,
                fontSize = 14.sp,
            )

            Spacer(Modifier.height(6.dp))

            when (activeCategory) {
                SettingsCategory.CacheStorage -> {
                    val selectedIdx = CacheLimitOptions.indexOf(settings.cacheLimitMb).coerceAtLeast(1)
                    SettingsCardRow(
                        title = "Stream cache limit",
                        subtitle = if (settings.lowStorageMode) {
                            "Overridden to ${TvPreferences.LOW_STORAGE_CACHE_MB} MB while low-storage mode is active."
                        } else {
                            "Oldest buffered segments are evicted automatically while streaming."
                        },
                    ) {
                        VelvetSegmentedPill(
                            options = CacheLimitLabels,
                            selectedIndex = selectedIdx,
                            onSelect = { idx ->
                                onUpdateSettings(settings.copy(cacheLimitMb = CacheLimitOptions[idx]))
                            },
                        )
                    }

                    SettingsCardRow(
                        title = "Android TV low-storage mode",
                        subtitle = "Keep a rolling 768 MB playback window instead of holding larger segments.",
                    ) {
                        VelvetToggle(
                            checked = settings.lowStorageMode,
                            onToggle = {
                                onUpdateSettings(settings.copy(lowStorageMode = !settings.lowStorageMode))
                            },
                        )
                    }

                    SettingsCardRow(
                        title = "Clear stream cache on exit",
                        subtitle = "Removes temporary P2P buffers & scratch files every time you exit.",
                    ) {
                        VelvetToggle(
                            checked = settings.clearCacheOnExit,
                            onToggle = {
                                onUpdateSettings(settings.copy(clearCacheOnExit = !settings.clearCacheOnExit))
                            },
                        )
                    }

                    SettingsCardRow(
                        title = "Rolling stream cache",
                        subtitle = cacheFeedback ?: "Purge cached segments immediately (active playback stays safe).",
                    ) {
                        VelvetSecondaryPill(
                            label = if (clearingCache) "Clearing..." else "Clear cache now",
                            enabled = !clearingCache,
                            onClick = {
                                clearingCache = true
                                cacheFeedback = null
                                scope.launch {
                                    val ok = runCatching { onClearCacheNow() }.getOrDefault(false)
                                    cacheFeedback = if (ok) "Stream cache cleared." else "Unable to clear cache."
                                    clearingCache = false
                                }
                            },
                        )
                    }
                }

                SettingsCategory.Playback -> {
                    SettingsCardRow(
                        title = "Auto-play next episode",
                        subtitle = "Automatically advance to the next episode when playback finishes.",
                    ) {
                        VelvetToggle(
                            checked = settings.autoPlayNext,
                            onToggle = {
                                onUpdateSettings(settings.copy(autoPlayNext = !settings.autoPlayNext))
                            },
                        )
                    }

                    SettingsCardRow(
                        title = "Prefer HDR & Dolby Vision",
                        subtitle = "Rank 4K DV / HDR10+ sources ahead of SDR when resolving streams.",
                    ) {
                        VelvetToggle(
                            checked = settings.preferHdr,
                            onToggle = {
                                onUpdateSettings(settings.copy(preferHdr = !settings.preferHdr))
                            },
                        )
                    }
                }

                SettingsCategory.AudioSubtitles -> {
                    val audioIdx = LanguageOptions.indexOf(settings.audioLang).coerceAtLeast(0)
                    SettingsCardRow(
                        title = "Preferred audio language",
                        subtitle = "Selected automatically when available in the stream.",
                    ) {
                        VelvetSegmentedPill(
                            options = LanguageLabels,
                            selectedIndex = audioIdx,
                            onSelect = { idx ->
                                onUpdateSettings(settings.copy(audioLang = LanguageOptions[idx]))
                            },
                        )
                    }

                    val subIdx = LanguageOptions.indexOf(settings.subtitleLang).coerceAtLeast(0)
                    SettingsCardRow(
                        title = "Preferred subtitle language",
                        subtitle = "Used for initial subtitle selection during playback.",
                    ) {
                        VelvetSegmentedPill(
                            options = LanguageLabels,
                            selectedIndex = subIdx,
                            onSelect = { idx ->
                                onUpdateSettings(settings.copy(subtitleLang = LanguageOptions[idx]))
                            },
                        )
                    }
                }

                SettingsCategory.SourcesCdn -> {
                    SettingsCardRow(
                        title = "Stream bridge mode",
                        subtitle = when (bridgeMode) {
                            BridgeMode.NATIVE_JNI -> "In-process libvelvet_core.so active on device."
                            BridgeMode.LAN_SERVER -> "Connected to LAN velvet-server bridge."
                            BridgeMode.DIRECT_FALLBACK -> "Using direct TMDB v3 + Torrentio HTTP fallback."
                        },
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            modifier = Modifier
                                .clip(RoundedCornerShape(999.dp))
                                .background(Color(0x14FFFFFF))
                                .border(1.dp, Color(0x1FFFFFFF), RoundedCornerShape(999.dp))
                                .padding(horizontal = 14.dp, vertical = 7.dp),
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(RoundedCornerShape(999.dp))
                                    .background(
                                        when (bridgeMode) {
                                            BridgeMode.NATIVE_JNI -> VelvetLive
                                            BridgeMode.LAN_SERVER -> Color(0xFF3D9BFF)
                                            BridgeMode.DIRECT_FALLBACK -> Color(0xFFFFC857)
                                        }
                                    ),
                            )
                            Text(
                                text = bridgeMode.label,
                                color = VelvetFg,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                    }

                    SettingsCardRow(
                        title = "Remote Navigation Map",
                        subtitle = "Review D-pad, OK, Hold OK, and Back controls per screen.",
                    ) {
                        VelvetSecondaryPill(
                            label = "Open Map",
                            onClick = onOpenRemoteNavMap,
                        )
                    }
                }

                SettingsCategory.ProfilesPrivacy -> {
                    SettingsCardRow(
                        title = "Active profile: ${activeProfile.name}",
                        subtitle = if (activeProfile.isKids) "Kids mode enabled" else "Standard profile",
                    ) {
                        VelvetSecondaryPill(
                            label = "Switch / Manage",
                            onClick = onSwitchProfiles,
                        )
                    }
                }
            }

            // Always show compact bridge + remote map footer card below active section
            if (activeCategory != SettingsCategory.SourcesCdn) {
                Spacer(Modifier.height(4.dp))
                SettingsCardRow(
                    title = "Bridge: ${bridgeMode.label}",
                    subtitle = "Effective rolling cache: ${if (settings.lowStorageMode) TvPreferences.LOW_STORAGE_CACHE_MB else settings.cacheLimitMb} MB · No offline downloads on TV.",
                ) {
                    VelvetSecondaryPill(
                        label = "Remote Navigation Map",
                        onClick = onOpenRemoteNavMap,
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun SettingsCardRow(
    title: String,
    subtitle: String,
    trailing: @Composable () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(VelvetSurface)
            .border(1.dp, Color(0x1AFFFFFF), RoundedCornerShape(14.dp))
            .padding(horizontal = 22.dp, vertical = 18.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(
            modifier = Modifier
                .weight(1f)
                .padding(end = 20.dp),
            verticalArrangement = Arrangement.spacedBy(3.dp),
        ) {
            Text(
                text = title,
                color = VelvetFg,
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = subtitle,
                color = VelvetFaint,
                fontSize = 12.sp,
            )
        }
        trailing()
    }
}
