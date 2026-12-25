package com.velvet.tv.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusGroup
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.focusRestorer
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.data.BridgeMode
import com.velvet.tv.data.TvPreferences
import com.velvet.tv.model.HttpBackendItem
import com.velvet.tv.model.TvProfile
import com.velvet.tv.model.TvSettings
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusPillFill
import com.velvet.tv.theme.VelvetGlassChip
import com.velvet.tv.theme.VelvetGlassSubtle
import com.velvet.tv.theme.VelvetLive
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetSecondaryPill
import com.velvet.tv.ui.components.VelvetSegmentedPill
import com.velvet.tv.ui.components.VelvetSlidingPillHighlight
import com.velvet.tv.ui.components.VelvetToggle
import kotlinx.coroutines.launch

private enum class SettingsCategory(val label: String, val subtitle: String) {
    Playback("Playback", "Quality targets, seeking, episode flow, and hardware decoding."),
    AudioSubtitles("Audio & Subtitles", "Default tracks, subtitle priority, sizing, and sync offset."),
    SourcesCdn("Sources & CDN", "CDN-first ranking, HTTP backends, and stream quality filters."),
    Appearance("Appearance", "App language, motion preferences, and navigation tabs."),
    CacheStorage("Cache & Storage", "Rolling stream buffer tuned for Android TV storage."),
    ProfilesPrivacy("Profiles & Privacy", "Active viewer profile, remote map, and engine bridge status."),
}

private val QualityOptions = listOf("auto", "4k", "1440p", "1080p", "720p")
private val QualityLabels = listOf("Auto", "4K", "1440p", "1080p", "720p")
private val SeekStepOptions = listOf(5, 10, 15, 30)
private val SeekStepLabels = listOf("5s", "10s", "15s", "30s")
private val AudioLangOptions = listOf("en", "es", "fr", "ja", "ko")
private val AudioLangLabels = listOf("English", "Español", "Français", "日本語", "한국어")
private val SubPriorityOptions = listOf("embedded_first", "external_first")
private val SubPriorityLabels = listOf("Embedded", "External")
private val SubSizeOptions = listOf(18, 22, 26, 30)
private val SubSizeLabels = listOf("18px", "22px", "26px", "30px")
private val CodecOptions = listOf("any", "hevc", "av1")
private val CodecLabels = listOf("Any", "HEVC", "AV1")
private val MaxGbOptions = listOf(0, 5, 10, 20, 40)
private val MaxGbLabels = listOf("Off", "5 GB", "10 GB", "20 GB", "40 GB")
private val AppLangOptions = listOf("en", "es", "fr", "id", "ko", "ja", "zh")
private val AppLangLabels = listOf("EN", "ES", "FR", "ID", "KO", "JA", "ZH")
private val MotionOptions = listOf("auto", "on", "off")
private val MotionLabels = listOf("Auto", "On", "Off")
private val CacheLimitOptions = TvPreferences.CACHE_LIMIT_OPTIONS_MB
private val CacheLimitLabels = listOf("512 MB", "1 GB", "2 GB", "4 GB")

private val HairlineDividerColor = Color(0x0FFFFFFF)
private val CategoryItemHeight = 42.dp
private val CategoryItemGap = 4.dp

@OptIn(ExperimentalTvMaterial3Api::class, ExperimentalComposeUiApi::class)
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
    onTestHttpBackend: (suspend (String) -> String)? = null,
) {
    val scope = rememberCoroutineScope()
    var activeCategory by remember { mutableStateOf(SettingsCategory.Playback) }
    var focusedCategoryIndex by remember { mutableIntStateOf(0) }
    var cacheFeedback by remember { mutableStateOf<String?>(null) }
    var clearingCache by remember { mutableStateOf(false) }
    val pingResults = remember { mutableStateMapOf<String, String>() }
    val firstCategoryFocus = remember { FocusRequester() }

    LaunchedEffect(Unit) {
        runCatching { firstCategoryFocus.requestFocus() }
    }

    Row(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack)
            .padding(start = 24.dp, end = 36.dp, top = 28.dp, bottom = 24.dp),
        horizontalArrangement = Arrangement.spacedBy(28.dp),
    ) {
        // Left category sidebar with smooth sliding white pill highlight (zero boxy border, zero red dot!)
        Column(
            modifier = Modifier
                .width(236.dp)
                .fillMaxHeight()
                .clip(RoundedCornerShape(18.dp))
                .background(VelvetGlassSubtle)
                .padding(18.dp),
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

            Spacer(Modifier.height(16.dp))

            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .focusRestorer { firstCategoryFocus }
                    .focusGroup(),
            ) {
                val targetY = (CategoryItemHeight + CategoryItemGap) * focusedCategoryIndex
                VelvetSlidingPillHighlight(
                    targetOffsetY = targetY,
                    itemHeight = CategoryItemHeight,
                    modifier = Modifier.fillMaxWidth(),
                    cornerRadius = 10.dp,
                    color = VelvetFocusPillFill,
                    borderColor = Color.Transparent,
                )

                Column(verticalArrangement = Arrangement.spacedBy(CategoryItemGap)) {
                    SettingsCategory.entries.forEachIndexed { idx, category ->
                        val isSelected = category == activeCategory
                        val interactionSource = remember { MutableInteractionSource() }
                        val focused by interactionSource.collectIsFocusedAsState()
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(CategoryItemHeight)
                                .then(
                                    if (idx == 0) Modifier.focusRequester(firstCategoryFocus) else Modifier
                                )
                                .onFocusChanged { state ->
                                    if (state.isFocused) {
                                        focusedCategoryIndex = idx
                                    }
                                }
                                .clip(RoundedCornerShape(10.dp))
                                .focusable(interactionSource = interactionSource)
                                .clickable(interactionSource = interactionSource, indication = null) {
                                    activeCategory = category
                                    focusedCategoryIndex = idx
                                    cacheFeedback = null
                                }
                                .padding(horizontal = 14.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = category.label,
                                color = if (isSelected || focused) VelvetFg else VelvetMuted,
                                fontSize = 14.sp,
                                fontWeight = if (isSelected || focused) FontWeight.SemiBold else FontWeight.Medium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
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
            Spacer(Modifier.height(6.dp))
            VelvetSecondaryPill(
                label = "Back",
                icon = VelvetIcons.ArrowLeft,
                onClick = onBack,
                modifier = Modifier.fillMaxWidth(),
            )
        }

        // Right detail pane with smooth AnimatedContent crossfade/slide transitions
        Column(
            modifier = Modifier
                .weight(1f)
                .fillMaxHeight()
                .verticalScroll(rememberScrollState()),
        ) {
            AnimatedContent(
                targetState = activeCategory,
                transitionSpec = {
                    (fadeIn(tween(180, easing = VelvetEaseOut)) +
                        slideInVertically(tween(180, easing = VelvetEaseOut)) { it / 16 }) togetherWith
                        (fadeOut(tween(110)) + slideOutVertically(tween(110)) { -it / 24 })
                },
                label = "settingsCategoryPane",
            ) { category ->
                Column(
                    modifier = Modifier.fillMaxWidth(),
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    Text(
                        text = category.label,
                        color = VelvetFg,
                        fontSize = 28.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Spacer(Modifier.height(4.dp))
                    Text(
                        text = category.subtitle,
                        color = VelvetMuted,
                        fontSize = 13.5.sp,
                    )
                    Spacer(Modifier.height(18.dp))

                    // Borderless flat Harbor section container with hairline dividers
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(16.dp))
                            .background(VelvetGlassSubtle),
                    ) {
                        when (category) {
                            SettingsCategory.Playback -> {
                                val qIdx = QualityOptions.indexOf(settings.defaultQuality).coerceAtLeast(0)
                                SettingsFlatRow("Default quality", "Target resolution when ranking playable streams.") {
                                    VelvetSegmentedPill(
                                        options = QualityLabels,
                                        selectedIndex = qIdx,
                                        onSelect = { onUpdateSettings(settings.copy(defaultQuality = QualityOptions[it])) },
                                    )
                                }
                                HairlineDivider()

                                val seekIdx = SeekStepOptions.indexOf(settings.seekStepSecs).coerceAtLeast(1)
                                SettingsFlatRow("Seek step", "Jump duration when pressing D-pad Left/Right.") {
                                    VelvetSegmentedPill(
                                        options = SeekStepLabels,
                                        selectedIndex = seekIdx,
                                        onSelect = { onUpdateSettings(settings.copy(seekStepSecs = SeekStepOptions[it])) },
                                    )
                                }
                                HairlineDivider()

                                SettingsFlatRow("Auto-play next episode", "Continue seamlessly when an episode ends.") {
                                    VelvetToggle(
                                        checked = settings.autoPlayNext,
                                        onToggle = { onUpdateSettings(settings.copy(autoPlayNext = !settings.autoPlayNext)) },
                                    )
                                }
                                HairlineDivider()

                                SettingsFlatRow("Auto-skip intro", "Skip opening sequences automatically.") {
                                    VelvetToggle(
                                        checked = settings.autoSkipIntro,
                                        onToggle = { onUpdateSettings(settings.copy(autoSkipIntro = !settings.autoSkipIntro)) },
                                    )
                                }
                                HairlineDivider()

                                SettingsFlatRow("Auto-skip recap", "Skip previously-on recaps automatically.") {
                                    VelvetToggle(
                                        checked = settings.autoSkipRecap,
                                        onToggle = { onUpdateSettings(settings.copy(autoSkipRecap = !settings.autoSkipRecap)) },
                                    )
                                }
                                HairlineDivider()

                                SettingsFlatRow("Auto-skip credits", "Advance past end credits faster.") {
                                    VelvetToggle(
                                        checked = settings.autoSkipCredits,
                                        onToggle = { onUpdateSettings(settings.copy(autoSkipCredits = !settings.autoSkipCredits)) },
                                    )
                                }
                                HairlineDivider()

                                SettingsFlatRow("Prefer HDR & Dolby Vision", "Prioritize DV / HDR10+ releases over SDR.") {
                                    VelvetToggle(
                                        checked = settings.preferHdr,
                                        onToggle = { onUpdateSettings(settings.copy(preferHdr = !settings.preferHdr)) },
                                    )
                                }
                                HairlineDivider()

                                SettingsFlatRow("Hardware tunneling", "Zero-copy display path on supported TVs (auto-off on emulators).") {
                                    VelvetToggle(
                                        checked = settings.useTunneling,
                                        onToggle = { onUpdateSettings(settings.copy(useTunneling = !settings.useTunneling)) },
                                    )
                                }
                            }

                            SettingsCategory.AudioSubtitles -> {
                                val audioIdx = AudioLangOptions.indexOf(settings.audioLang).coerceAtLeast(0)
                                SettingsFlatRow("Preferred audio language", "Selected automatically when present in the stream.") {
                                    VelvetSegmentedPill(
                                        options = AudioLangLabels,
                                        selectedIndex = audioIdx,
                                        onSelect = { onUpdateSettings(settings.copy(audioLang = AudioLangOptions[it])) },
                                    )
                                }
                                HairlineDivider()

                                val subIdx = AudioLangOptions.indexOf(settings.subtitleLang).coerceAtLeast(0)
                                SettingsFlatRow("Preferred subtitle language", "Default caption language during playback.") {
                                    VelvetSegmentedPill(
                                        options = AudioLangLabels,
                                        selectedIndex = subIdx,
                                        onSelect = { onUpdateSettings(settings.copy(subtitleLang = AudioLangOptions[it])) },
                                    )
                                }
                                HairlineDivider()

                                val prioIdx = SubPriorityOptions.indexOf(settings.subtitleSourcePriority).coerceAtLeast(0)
                                SettingsFlatRow("Subtitle source priority", "Choose embedded MKV tracks or external subs first.") {
                                    VelvetSegmentedPill(
                                        options = SubPriorityLabels,
                                        selectedIndex = prioIdx,
                                        onSelect = { onUpdateSettings(settings.copy(subtitleSourcePriority = SubPriorityOptions[it])) },
                                    )
                                }
                                HairlineDivider()

                                val sizeIdx = SubSizeOptions.indexOf(settings.subtitleFontSize).coerceAtLeast(1)
                                SettingsFlatRow("Subtitle font size", "Adjust caption legibility from the couch.") {
                                    VelvetSegmentedPill(
                                        options = SubSizeLabels,
                                        selectedIndex = sizeIdx,
                                        onSelect = { onUpdateSettings(settings.copy(subtitleFontSize = SubSizeOptions[it])) },
                                    )
                                }
                                HairlineDivider()

                                SettingsFlatRow("Subtitle sync offset", "Fine-tune caption timing in milliseconds.") {
                                    Row(
                                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        VelvetSecondaryPill(
                                            label = "−100ms",
                                            onClick = {
                                                onUpdateSettings(
                                                    settings.copy(subtitleOffsetMs = (settings.subtitleOffsetMs - 100).coerceAtLeast(-5000))
                                                )
                                            },
                                        )
                                        Text(
                                            text = "${if (settings.subtitleOffsetMs > 0) "+" else ""}${settings.subtitleOffsetMs} ms",
                                            color = VelvetFg,
                                            fontSize = 13.sp,
                                            fontWeight = FontWeight.SemiBold,
                                        )
                                        VelvetSecondaryPill(
                                            label = "+100ms",
                                            onClick = {
                                                onUpdateSettings(
                                                    settings.copy(subtitleOffsetMs = (settings.subtitleOffsetMs + 100).coerceAtMost(5000))
                                                )
                                            },
                                        )
                                    }
                                }
                            }

                            SettingsCategory.SourcesCdn -> {
                                SettingsFlatRow("Use CDN first", "Start instant HTTP/CDN streams ahead of P2P magnets.") {
                                    VelvetToggle(
                                        checked = settings.useCdnFirst,
                                        onToggle = { onUpdateSettings(settings.copy(useCdnFirst = !settings.useCdnFirst)) },
                                    )
                                }
                                HairlineDivider()

                                SettingsFlatRow("Enable HTTP / CDN streams", "Query built-in PlavioHD, HdHub, Hyper, 4KHDHub & more.") {
                                    VelvetToggle(
                                        checked = settings.httpStreamsEnabled,
                                        onToggle = { onUpdateSettings(settings.copy(httpStreamsEnabled = !settings.httpStreamsEnabled)) },
                                    )
                                }
                                HairlineDivider()

                                SettingsFlatRow("Auto-sort by latency", "Rank responsive CDN backends higher automatically.") {
                                    VelvetToggle(
                                        checked = settings.httpAutoSortByLatency,
                                        onToggle = { onUpdateSettings(settings.copy(httpAutoSortByLatency = !settings.httpAutoSortByLatency)) },
                                    )
                                }
                                HairlineDivider()

                                SettingsFlatRow("Exclude CAM / TS releases", "Filter out low-quality theatrical recordings.") {
                                    VelvetToggle(
                                        checked = settings.excludeCamTs,
                                        onToggle = { onUpdateSettings(settings.copy(excludeCamTs = !settings.excludeCamTs)) },
                                    )
                                }
                                HairlineDivider()

                                SettingsFlatRow("Prefer 4K HDR Debrid over HTTP", "Favor cached 4K Debrid releases when available.") {
                                    VelvetToggle(
                                        checked = settings.prefer4kDebridOverHttp,
                                        onToggle = { onUpdateSettings(settings.copy(prefer4kDebridOverHttp = !settings.prefer4kDebridOverHttp)) },
                                    )
                                }
                                HairlineDivider()

                                val maxGbIdx = MaxGbOptions.indexOf(settings.maxStreamGb).coerceAtLeast(0)
                                SettingsFlatRow("Max stream size", "Cap file size for smoother playback on slower links.") {
                                    VelvetSegmentedPill(
                                        options = MaxGbLabels,
                                        selectedIndex = maxGbIdx,
                                        onSelect = { onUpdateSettings(settings.copy(maxStreamGb = MaxGbOptions[it])) },
                                    )
                                }
                                HairlineDivider()

                                val codecIdx = CodecOptions.indexOf(settings.preferCodec).coerceAtLeast(0)
                                SettingsFlatRow("Preferred codec", "Bias source selection toward a target video codec.") {
                                    VelvetSegmentedPill(
                                        options = CodecLabels,
                                        selectedIndex = codecIdx,
                                        onSelect = { onUpdateSettings(settings.copy(preferCodec = CodecOptions[it])) },
                                    )
                                }
                            }

                            SettingsCategory.Appearance -> {
                                val langIdx = AppLangOptions.indexOf(settings.appLanguage).coerceAtLeast(0)
                                SettingsFlatRow("App language", "Interface language (EN, ES, FR, ID, KO, JA, ZH).") {
                                    VelvetSegmentedPill(
                                        options = AppLangLabels,
                                        selectedIndex = langIdx,
                                        onSelect = { onUpdateSettings(settings.copy(appLanguage = AppLangOptions[it])) },
                                    )
                                }
                                HairlineDivider()

                                val motionIdx = MotionOptions.indexOf(settings.reduceMotionMode).coerceAtLeast(0)
                                SettingsFlatRow("Reduce motion", "Tone down parallax and hero transitions.") {
                                    VelvetSegmentedPill(
                                        options = MotionLabels,
                                        selectedIndex = motionIdx,
                                        onSelect = { onUpdateSettings(settings.copy(reduceMotionMode = MotionOptions[it])) },
                                    )
                                }
                                HairlineDivider()

                                SettingsFlatRow("Show Anime tab", "Display Anime inside the persistent navigation rail.") {
                                    VelvetToggle(
                                        checked = settings.showAnimeTab,
                                        onToggle = { onUpdateSettings(settings.copy(showAnimeTab = !settings.showAnimeTab)) },
                                    )
                                }
                            }

                            SettingsCategory.CacheStorage -> {
                                val selectedIdx = CacheLimitOptions.indexOf(settings.cacheLimitMb).coerceAtLeast(1)
                                SettingsFlatRow(
                                    title = "Rolling stream cache",
                                    subtitle = if (settings.lowStorageMode) {
                                        "Overridden to ${TvPreferences.LOW_STORAGE_CACHE_MB} MB while low-storage mode is active."
                                    } else {
                                        "Oldest buffered segments are evicted automatically while streaming."
                                    },
                                ) {
                                    VelvetSegmentedPill(
                                        options = CacheLimitLabels,
                                        selectedIndex = selectedIdx,
                                        onSelect = { onUpdateSettings(settings.copy(cacheLimitMb = CacheLimitOptions[it])) },
                                    )
                                }
                                HairlineDivider()

                                SettingsFlatRow(
                                    title = "Low-storage mode (768 MB)",
                                    subtitle = "Optimized rolling buffer for 8–16 GB Android TV boxes.",
                                ) {
                                    VelvetToggle(
                                        checked = settings.lowStorageMode,
                                        onToggle = { onUpdateSettings(settings.copy(lowStorageMode = !settings.lowStorageMode)) },
                                    )
                                }
                                HairlineDivider()

                                SettingsFlatRow(
                                    title = "Clear cache on exit",
                                    subtitle = "Deletes temporary stream buffers when closing Velvet TV.",
                                ) {
                                    VelvetToggle(
                                        checked = settings.clearCacheOnExit,
                                        onToggle = { onUpdateSettings(settings.copy(clearCacheOnExit = !settings.clearCacheOnExit)) },
                                    )
                                }
                                HairlineDivider()

                                SettingsFlatRow(
                                    title = "Purge cached segments",
                                    subtitle = cacheFeedback ?: "Removes scratch files immediately without interrupting active playback.",
                                ) {
                                    VelvetSecondaryPill(
                                        label = if (clearingCache) "Clearing…" else "Clear cache now",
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

                            SettingsCategory.ProfilesPrivacy -> {
                                SettingsFlatRow(
                                    title = activeProfile.name,
                                    subtitle = if (activeProfile.isKids) "Kids profile · PG only" else "Active viewer profile",
                                ) {
                                    Row(
                                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        ProfileAvatarArtwork(
                                            avatarRes = activeProfile.avatarRes,
                                            name = activeProfile.name,
                                            bgHex = activeProfile.avatarBgHex,
                                            modifier = Modifier
                                                .size(42.dp)
                                                .clip(CircleShape),
                                        )
                                        VelvetSecondaryPill(
                                            label = "Switch / Manage",
                                            onClick = onSwitchProfiles,
                                        )
                                    }
                                }
                                HairlineDivider()

                                SettingsFlatRow(
                                    title = "Engine bridge",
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
                                            .background(VelvetGlassChip)
                                            .padding(horizontal = 14.dp, vertical = 7.dp),
                                    ) {
                                        Box(
                                            modifier = Modifier
                                                .size(7.dp)
                                                .clip(CircleShape)
                                                .background(
                                                    when (bridgeMode) {
                                                        BridgeMode.NATIVE_JNI -> VelvetLive
                                                        BridgeMode.LAN_SERVER -> Color(0xFF60A5FA)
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
                                HairlineDivider()

                                SettingsFlatRow(
                                    title = "Remote Navigation Map",
                                    subtitle = "Review D-pad, OK, Hold OK, and Back shortcuts.",
                                ) {
                                    VelvetSecondaryPill(
                                        label = "Open Map",
                                        onClick = onOpenRemoteNavMap,
                                    )
                                }
                            }
                        }
                    }

                    // HTTP/CDN Backends section (with enable toggle & live Ping test)
                    if (category == SettingsCategory.SourcesCdn) {
                        Spacer(Modifier.height(18.dp))
                        Text(
                            text = "HTTP / CDN Backends",
                            color = VelvetFg,
                            fontSize = 16.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Spacer(Modifier.height(4.dp))
                        Text(
                            text = "Built-in streaming providers seeded from Velvet Core.",
                            color = VelvetFaint,
                            fontSize = 12.sp,
                        )
                        Spacer(Modifier.height(10.dp))

                        val backends = settings.httpBackends
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(16.dp))
                                .background(VelvetGlassSubtle),
                        ) {
                            if (backends.isEmpty()) {
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .padding(horizontal = 22.dp, vertical = 18.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Text(
                                        text = "Built-in backends (PlavioHD, HdHub, Hyper, Stravo II, 4KHDHub, HDHub4u, MoviesDrive) are active automatically.",
                                        color = VelvetMuted,
                                        fontSize = 13.sp,
                                    )
                                }
                            } else {
                                backends.forEachIndexed { idx, backend ->
                                    if (idx > 0) HairlineDivider()
                                    HttpBackendRow(
                                        backend = backend,
                                        pingLabel = pingResults[backend.name],
                                        onToggle = {
                                            val updated = backends.toMutableList()
                                            updated[idx] = backend.copy(enabled = !backend.enabled)
                                            onUpdateSettings(settings.copy(httpBackends = updated))
                                        },
                                        onPing = if (onTestHttpBackend != null && backend.url.isNotBlank()) {
                                            {
                                                pingResults[backend.name] = "Testing…"
                                                scope.launch {
                                                    val res = runCatching { onTestHttpBackend(backend.url) }
                                                        .getOrElse { "Error" }
                                                    pingResults[backend.name] = formatPingSummary(res)
                                                }
                                            }
                                        } else {
                                            null
                                        },
                                    )
                                }
                            }
                        }
                    }

                    Spacer(Modifier.height(24.dp))
                }
            }
        }
    }
}

@Composable
private fun HairlineDivider() {
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp)
            .height(1.dp)
            .background(HairlineDividerColor),
    )
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun SettingsFlatRow(
    title: String,
    subtitle: String,
    trailing: @Composable () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 22.dp, vertical = 16.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(
            modifier = Modifier
                .weight(1f)
                .padding(end = 20.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = title,
                color = VelvetFg,
                fontSize = 14.5.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = subtitle,
                color = VelvetFaint,
                fontSize = 12.sp,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        trailing()
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun HttpBackendRow(
    backend: HttpBackendItem,
    pingLabel: String?,
    onToggle: () -> Unit,
    onPing: (() -> Unit)?,
) {
    val latencyText = pingLabel
        ?: backend.latencyMs?.let { "${it} ms" }
        ?: backend.kind.replace('_', ' ').uppercase()
    SettingsFlatRow(
        title = backend.name,
        subtitle = latencyText,
    ) {
        Row(
            horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (onPing != null) {
                VelvetSecondaryPill(
                    label = if (pingLabel == "Testing…") "Testing…" else "Ping",
                    enabled = pingLabel != "Testing…",
                    onClick = onPing,
                )
            }
            VelvetToggle(
                checked = backend.enabled,
                onToggle = onToggle,
            )
        }
    }
}

private fun formatPingSummary(rawJson: String): String {
    val msMatch = Regex("\"latency_?ms\"\\s*:\\s*(\\d+)", RegexOption.IGNORE_CASE).find(rawJson)
    val okMatch = Regex("\"ok\"\\s*:\\s*(true|false)", RegexOption.IGNORE_CASE).find(rawJson)
    val ok = okMatch?.groupValues?.getOrNull(1)?.equals("true", ignoreCase = true)
    val ms = msMatch?.groupValues?.getOrNull(1)
    return when {
        ok == true && ms != null -> "Online · ${ms} ms"
        ok == true -> "Online"
        ok == false -> "Unreachable"
        else -> rawJson.take(28).ifBlank { "Done" }
    }
}
