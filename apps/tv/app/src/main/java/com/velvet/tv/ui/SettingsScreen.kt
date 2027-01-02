package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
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
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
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
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.data.BridgeMode
import com.velvet.tv.data.DebridVerifyResult
import com.velvet.tv.data.StorageBreakdown
import com.velvet.tv.data.TvPreferences
import com.velvet.tv.model.HttpBackendItem
import com.velvet.tv.model.TvProfile
import com.velvet.tv.model.TvSettings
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
import com.velvet.tv.theme.VelvetLive
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.theme.surfaceCanvasColor
import com.velvet.tv.ui.components.RegisterPrimaryContentFocus
import com.velvet.tv.ui.components.VelvetGlidingFocusBox
import com.velvet.tv.ui.components.VelvetGlidingFocusScope
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetModalSurface
import com.velvet.tv.ui.components.VelvetPickerOption
import com.velvet.tv.ui.components.VelvetPrimaryPill
import com.velvet.tv.ui.components.VelvetRegisterModalOverlay
import com.velvet.tv.ui.components.VelvetSecondaryPill
import com.velvet.tv.ui.components.VelvetToggle
import com.velvet.tv.ui.components.VelvetTvPickerModal
import com.velvet.tv.ui.components.velvetBlockFocusWhen
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.net.HttpURLConnection
import java.net.URL

private enum class SettingsCategory(val label: String, val subtitle: String) {
    Playback("Playback", "Quality, seeking, episode flow, HDR, and audio output."),
    Languages("Languages & Subs", "App language, audio/subtitle defaults, and caption styling."),
    SourcesCdn("Sources & CDN", "CDN-first ranking, Debrid, P2P limits, and HTTP backends."),
    LibraryDisplay("Library & Display", "Badges, regional discovery, TMDB key, and list hygiene."),
    Appearance("Appearance", "OLED surface theme, accent tone, scale, and motion."),
    SystemCache("System & Cache", "Rolling TV cache, diagnostics, backup, and updates."),
    ProfilesControls("Profiles & Controls", "Active profile, parental PIN, and remote navigation.");

    fun localizedLabel(s: TvStrings): String = when (this) {
        Playback -> s.settingsCatPlayback
        Languages -> s.settingsCatLanguages
        SourcesCdn -> s.settingsCatSources
        LibraryDisplay -> s.settingsCatLibrary
        Appearance -> s.settingsCatAppearance
        SystemCache -> s.settingsCatSystem
        ProfilesControls -> s.settingsCatProfiles
    }
}

private data class SettingsPickerSpec(
    val title: String,
    val subtitle: String? = null,
    val options: List<VelvetPickerOption<String>>,
    val selectedValue: String? = null,
    val multiSelectedValues: Set<String>? = null,
    val closeOnSelect: Boolean = true,
    val restoreFocus: FocusRequester? = null,
    val onSelect: (String) -> Unit,
)

private data class SettingsTextInputSpec(
    val title: String,
    val subtitle: String,
    val initialValue: String,
    val placeholder: String,
    val restoreFocus: FocusRequester? = null,
    val allowClear: Boolean = true,
    val onSave: (String) -> Unit,
)

private val PlayBehaviorOptions = listOf(
    VelvetPickerOption("auto_best", "Auto-play best source", "Start the top-ranked CDN or 4K HDR stream immediately"),
    VelvetPickerOption("ask_source", "Ask source first", "Open the Source Chooser before playback"),
)

private val QualityOptions = listOf(
    VelvetPickerOption("auto", "Auto", "Match screen and bandwidth automatically"),
    VelvetPickerOption("4k", "4K UHD", "Prefer 2160p HDR / Dolby Vision"),
    VelvetPickerOption("1440p", "1440p QHD", "Prefer 1440p streams"),
    VelvetPickerOption("1080p", "1080p Full HD", "Balanced speed and sharpness"),
    VelvetPickerOption("720p", "720p HD", "Faster startup on slower links"),
)

private val SeekStepOptions = listOf(
    VelvetPickerOption("5", "5 seconds"),
    VelvetPickerOption("10", "10 seconds"),
    VelvetPickerOption("15", "15 seconds"),
    VelvetPickerOption("30", "30 seconds"),
)

private val CountdownOptions = listOf(
    VelvetPickerOption("0", "Instant", "Start next episode right away"),
    VelvetPickerOption("5", "5 seconds"),
    VelvetPickerOption("10", "10 seconds"),
    VelvetPickerOption("15", "15 seconds"),
    VelvetPickerOption("20", "20 seconds"),
    VelvetPickerOption("30", "30 seconds"),
)

private val AutoHideSkipOptions = listOf(
    VelvetPickerOption("0", "Off", "Keep skip button visible until segment ends"),
    VelvetPickerOption("5", "5 seconds"),
    VelvetPickerOption("10", "10 seconds"),
    VelvetPickerOption("15", "15 seconds"),
    VelvetPickerOption("30", "30 seconds"),
)

private val HoverDwellOptions = listOf(
    VelvetPickerOption("0", "Off", "Disable trailer preview dwell"),
    VelvetPickerOption("400", "400 ms", "Fast preview start"),
    VelvetPickerOption("600", "600 ms"),
    VelvetPickerOption("800", "800 ms", "Recommended"),
    VelvetPickerOption("1000", "1.0 second"),
    VelvetPickerOption("1500", "1.5 seconds"),
)

private val OsdHideDelayOptions = listOf(
    VelvetPickerOption("2000", "2 seconds"),
    VelvetPickerOption("3000", "3 seconds"),
    VelvetPickerOption("4000", "4 seconds", "Recommended"),
    VelvetPickerOption("5000", "5 seconds"),
    VelvetPickerOption("8000", "8 seconds"),
)

private val AppLangOptions = listOf(
    VelvetPickerOption("en", "English"),
    VelvetPickerOption("es", "Español"),
    VelvetPickerOption("fr", "Français"),
    VelvetPickerOption("id", "Bahasa Indonesia"),
    VelvetPickerOption("ko", "한국어"),
    VelvetPickerOption("ja", "日本語"),
    VelvetPickerOption("zh", "中文"),
)

private val AudioLangOptions = listOf(
    VelvetPickerOption("original", "Original", "Keep the title's native language track"),
    VelvetPickerOption("en", "English"),
    VelvetPickerOption("id", "Bahasa Indonesia"),
    VelvetPickerOption("es", "Español"),
    VelvetPickerOption("fr", "Français"),
    VelvetPickerOption("ja", "日本語"),
    VelvetPickerOption("ko", "한국어"),
    VelvetPickerOption("zh", "中文"),
)

private val SubLangOptions = listOf(
    VelvetPickerOption("off", "Off", "Subtitles disabled by default"),
    VelvetPickerOption("en", "English"),
    VelvetPickerOption("id", "Bahasa Indonesia"),
    VelvetPickerOption("es", "Español"),
    VelvetPickerOption("fr", "Français"),
    VelvetPickerOption("ja", "日本語"),
    VelvetPickerOption("ko", "한국어"),
    VelvetPickerOption("zh", "中文"),
)

private val SubMenuLangOptions = listOf(
    VelvetPickerOption("en", "English"),
    VelvetPickerOption("id", "Bahasa Indonesia"),
    VelvetPickerOption("es", "Español"),
    VelvetPickerOption("fr", "Français"),
    VelvetPickerOption("ja", "日本語"),
    VelvetPickerOption("ko", "한국어"),
    VelvetPickerOption("zh", "中文"),
)

private val SubPriorityOptions = listOf(
    VelvetPickerOption("embedded_first", "Embedded first", "Prefer MKV / container tracks before external"),
    VelvetPickerOption("opensubtitles_first", "OpenSubtitles first", "Prefer online OpenSubtitles releases"),
    VelvetPickerOption("local_first", "Local first", "Prefer sidecar / cached subtitle files"),
)

private val SubOffsetOptions = listOf(
    -2000, -1000, -500, -300, -200, -100, 0, 100, 200, 300, 500, 1000, 2000,
).map { ms ->
    val label = when {
        ms == 0 -> "0 ms (Default)"
        ms > 0 -> "+$ms ms"
        else -> "$ms ms"
    }
    VelvetPickerOption(ms.toString(), label)
}

private val SubFontSizeOptions = listOf(18, 20, 22, 26, 30, 34, 36).map { px ->
    VelvetPickerOption(px.toString(), "${px}px")
}

private val SubFontStyleOptions = listOf(
    VelvetPickerOption("sans", "Sans-serif", "Clean cinema default"),
    VelvetPickerOption("bold_sans", "Bold Sans", "Higher couch legibility"),
    VelvetPickerOption("rounded", "Rounded", "Softer contemporary captions"),
    VelvetPickerOption("serif", "Serif", "Editorial theatrical style"),
    VelvetPickerOption("mono", "Monospace", "Fixed-width broadcast captions"),
)

private val SubColorOptions = listOf(
    VelvetPickerOption("#FFFFFF", "White", swatchColor = Color(0xFFFFFFFF)),
    VelvetPickerOption("#FDE047", "Yellow", swatchColor = Color(0xFFFDE047)),
    VelvetPickerOption("#67E8F9", "Cyan", swatchColor = Color(0xFF67E8F9)),
    VelvetPickerOption("#6EE7B7", "Mint", swatchColor = Color(0xFF6EE7B7)),
    VelvetPickerOption("#FDA4AF", "Rose", swatchColor = Color(0xFFFDA4AF)),
)

private val SubAlignmentOptions = listOf(
    VelvetPickerOption("left", "Left"),
    VelvetPickerOption("center", "Center"),
    VelvetPickerOption("right", "Right"),
)

private val SubEdgeStyleOptions = listOf(
    VelvetPickerOption("drop_shadow", "Drop shadow", "Soft cinema shadow"),
    VelvetPickerOption("outline", "Outline", "Crisp dark border around text"),
    VelvetPickerOption("raised", "Raised"),
    VelvetPickerOption("depressed", "Depressed"),
    VelvetPickerOption("none", "None"),
)

private val SubBgOpacityOptions = listOf(0, 25, 50, 75, 100).map { pct ->
    VelvetPickerOption(pct.toString(), if (pct == 0) "Transparent (0%)" else "$pct%")
}

private val SubOutlineSizeOptions = listOf(0, 1, 2, 3, 4, 5).map { px ->
    VelvetPickerOption(px.toString(), "${px}px")
}

private val SubMarginOptions = listOf(
    VelvetPickerOption("16", "16px (Low)"),
    VelvetPickerOption("36", "36px (Standard)"),
    VelvetPickerOption("60", "60px (Elevated)"),
    VelvetPickerOption("90", "90px (High)"),
)

private val DebridProviderOptions = listOf(
    VelvetPickerOption("none", "None", "Use built-in CDN + P2P without Debrid"),
    VelvetPickerOption("realdebrid", "Real-Debrid"),
    VelvetPickerOption("torbox", "TorBox"),
    VelvetPickerOption("alldebrid", "AllDebrid"),
)

private val MaxGbOptions = listOf(
    VelvetPickerOption("0", "Unlimited"),
    VelvetPickerOption("5", "5 GB"),
    VelvetPickerOption("10", "10 GB"),
    VelvetPickerOption("20", "20 GB"),
    VelvetPickerOption("40", "40 GB"),
    VelvetPickerOption("80", "80 GB"),
)

private val CodecOptions = listOf(
    VelvetPickerOption("any", "Any (Auto)"),
    VelvetPickerOption("hevc", "HEVC (H.265)"),
    VelvetPickerOption("av1", "AV1"),
    VelvetPickerOption("h264", "H.264 / AVC"),
)

private val P2pPortOptions = listOf(
    VelvetPickerOption("0", "Auto", "Choose an available ephemeral port"),
    VelvetPickerOption("6881", "6881"),
    VelvetPickerOption("51413", "51413"),
    VelvetPickerOption("47912", "47912"),
)

private val P2pConcurrentOptions = listOf(1, 2, 4, 6, 8).map { n ->
    VelvetPickerOption(n.toString(), "$n active")
}

private val P2pPeerLimitOptions = listOf(16, 32, 64, 128, 256).map { n ->
    VelvetPickerOption(n.toString(), "$n peers")
}

private val CountryOverrideOptions = listOf(
    VelvetPickerOption("", "Auto", "Use detected region"),
    VelvetPickerOption("US", "United States (US)"),
    VelvetPickerOption("GB", "United Kingdom (GB)"),
    VelvetPickerOption("CA", "Canada (CA)"),
    VelvetPickerOption("AU", "Australia (AU)"),
    VelvetPickerOption("KR", "South Korea (KR)"),
    VelvetPickerOption("JP", "Japan (JP)"),
    VelvetPickerOption("ID", "Indonesia (ID)"),
    VelvetPickerOption("DE", "Germany (DE)"),
    VelvetPickerOption("FR", "France (FR)"),
    VelvetPickerOption("IN", "India (IN)"),
    VelvetPickerOption("BR", "Brazil (BR)"),
)

private val SurfaceThemeOptions = listOf(
    VelvetPickerOption("pure_black", "Pure Black (OLED)", "True #000000 cinema canvas"),
    VelvetPickerOption("cinema_obsidian", "Cinema Obsidian", "Deep #08080B theatrical black"),
    VelvetPickerOption("graphite_slate", "Graphite Slate", "Soft #101116 matte slate"),
)

private val AccentColorOptions = listOf(
    VelvetPickerOption("#FFFFFF", "Monochrome White", "Restrained pure OLED chrome", Color(0xFFFFFFFF)),
    VelvetPickerOption("#E5E5EA", "Silver Mist", swatchColor = Color(0xFFE5E5EA)),
    VelvetPickerOption("#3D9BFF", "Cinema Blue", swatchColor = Color(0xFF3D9BFF)),
    VelvetPickerOption("#34D399", "Emerald", swatchColor = Color(0xFF34D399)),
    VelvetPickerOption("#F59E0B", "Amber Gold", swatchColor = Color(0xFFF59E0B)),
)

private val UiScaleOptions = listOf(90, 100, 110, 120).map { pct ->
    VelvetPickerOption(pct.toString(), "$pct%")
}

private val MotionOptions = listOf(
    VelvetPickerOption("auto", "Auto", "Follow Android TV system setting"),
    VelvetPickerOption("on", "Reduced", "Minimize motion and crossfades"),
    VelvetPickerOption("off", "Full Motion", "Enable full cinema springs"),
)

private val CacheLimitOptions = TvPreferences.CACHE_LIMIT_OPTIONS_MB.map { mb ->
    val label = if (mb >= 1024) "${mb / 1024} GB" else "$mb MB"
    VelvetPickerOption(mb.toString(), label)
}

private val CacheTtlOptions = listOf(
    VelvetPickerOption("12", "12 hours"),
    VelvetPickerOption("24", "24 hours"),
    VelvetPickerOption("168", "7 days"),
    VelvetPickerOption("0", "Forever", "Keep until cache cap is reached"),
)

private val HairlineColor = Color(0x14FFFFFF)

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
    continueWatchingCount: Int = 0,
    myListCount: Int = 0,
    onClearContinueWatching: (() -> Unit)? = null,
    onClearMyList: (() -> Unit)? = null,
    onEditActiveProfile: (() -> Unit)? = null,
    onTextInputFocusChanged: (Boolean) -> Unit = {},
    onVerifyDebrid: (suspend (provider: String, apiKey: String) -> DebridVerifyResult)? = null,
    onGetStorageBreakdown: (suspend () -> StorageBreakdown)? = null,
    onClearMetadataCache: (suspend () -> Boolean)? = null,
    onRunSpeedTest: (suspend () -> Double?)? = null,
    onExportBackup: (() -> String)? = null,
) {
    val s = LocalTvStrings.current
    val scope = rememberCoroutineScope()
    var activeCategory by remember { mutableStateOf(SettingsCategory.Playback) }
    var activePicker by remember { mutableStateOf<SettingsPickerSpec?>(null) }
    var activeTextInput by remember { mutableStateOf<SettingsTextInputSpec?>(null) }
    var cacheFeedback by remember { mutableStateOf<String?>(null) }
    var metadataFeedback by remember { mutableStateOf<String?>(null) }
    var speedTestLabel by remember { mutableStateOf<String?>(null) }
    var backupFeedback by remember { mutableStateOf<String?>(null) }
    var updateFeedback by remember { mutableStateOf<String?>(null) }
    var checkingUpdates by remember { mutableStateOf(false) }
    var debridVerifyFeedback by remember { mutableStateOf<String?>(null) }
    var addBackendFeedback by remember { mutableStateOf<String?>(null) }
    var cwFeedback by remember { mutableStateOf<String?>(null) }
    var myListFeedback by remember { mutableStateOf<String?>(null) }
    var storageBreakdown by remember { mutableStateOf<StorageBreakdown?>(null) }
    var clearingCache by remember { mutableStateOf(false) }
    var testingSpeed by remember { mutableStateOf(false) }
    val pingResults = remember { mutableStateMapOf<String, String>() }
    val pingLatencyMs = remember { mutableStateMapOf<String, Int>() }
    val canvasBg = surfaceCanvasColor(settings.surfaceTheme)

    val categoryRequesters = remember {
        SettingsCategory.entries.associateWith { FocusRequester() }
    }
    val currentActiveCategory by rememberUpdatedState(activeCategory)
    val firstCategoryFocus = categoryRequesters.getValue(SettingsCategory.Playback)
    RegisterPrimaryContentFocus(firstCategoryFocus)
    val detailScrollState = rememberScrollState()
    val hasModalOpen = activePicker != null || activeTextInput != null

    LaunchedEffect(Unit) {
        withFrameNanos { }
        runCatching { firstCategoryFocus.requestFocus() }
    }

    LaunchedEffect(activeCategory) {
        detailScrollState.scrollTo(0)
        if (activeCategory == SettingsCategory.SystemCache && onGetStorageBreakdown != null) {
            storageBreakdown = runCatching { onGetStorageBreakdown() }.getOrNull()
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(canvasBg),
    ) {
        Row(
            modifier = Modifier
                .fillMaxSize()
                .velvetBlockFocusWhen(hasModalOpen)
                .padding(start = TvSafeMarginX, end = TvSafeMarginX, top = TvSafeMarginY),
            horizontalArrangement = Arrangement.spacedBy(24.dp),
        ) {
            // Left borderless Apple TV / Harbor category rail with gliding 9dp highlight (no Back button!)
            Column(
                modifier = Modifier
                    .width(204.dp)
                    .fillMaxHeight()
                    .padding(top = 6.dp, bottom = TvSafeMarginY),
            ) {
                Text(
                    text = s.settingsTitle,
                    color = VelvetFg,
                    fontSize = 22.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                )
                Text(
                    text = activeProfile.name,
                    color = VelvetMuted,
                    fontSize = 12.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )

                Spacer(Modifier.height(14.dp))

                VelvetGlidingFocusBox(
                    modifier = Modifier
                        .fillMaxWidth()
                        .focusProperties {
                            enter = {
                                categoryRequesters[currentActiveCategory] ?: firstCategoryFocus
                            }
                        }
                        .focusGroup(),
                    cornerRadius = FocusCornerRadius,
                ) {
                    Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                        SettingsCategory.entries.forEachIndexed { idx, category ->
                            val selected = category == activeCategory
                            val interactionSource = remember { MutableInteractionSource() }
                            val focused by interactionSource.collectIsFocusedAsState()
                            val itemShape = RoundedCornerShape(FocusCornerRadius)

                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .glidingFocusTarget(category)
                                    .focusRequester(categoryRequesters.getValue(category))
                                    .clampDpadUp(idx == 0)
                                    .onFocusChanged { focusState ->
                                        if (focusState.isFocused && activeCategory != category) {
                                            activeCategory = category
                                        }
                                    }
                                    .clip(itemShape)
                                    .background(if (selected && !focused) Color(0x14FFFFFF) else Color.Transparent)
                                    .clickable(interactionSource = interactionSource, indication = null) {
                                        activeCategory = category
                                    }
                                    .padding(horizontal = 12.dp, vertical = 10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(
                                    text = category.localizedLabel(s),
                                    color = if (selected || focused) VelvetFg else VelvetSecondaryText,
                                    fontSize = 13.5.sp,
                                    fontWeight = if (selected || focused) FontWeight.SemiBold else FontWeight.Medium,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }
                }
            }

            // Subtle hairline vertical separator (zero boxed frames)
            Box(
                modifier = Modifier
                    .fillMaxHeight()
                    .padding(vertical = 8.dp)
                    .width(1.dp)
                    .background(HairlineColor),
            )

            // Right scrollable single-focus Harbor settings pane with generous bottom padding
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .focusProperties {
                        left = categoryRequesters[currentActiveCategory] ?: firstCategoryFocus
                    }
                    .onPreviewKeyEvent { event ->
                        if (!hasModalOpen && event.nativeKeyEvent.keyCode == KeyEvent.KEYCODE_DPAD_LEFT) {
                            if (event.nativeKeyEvent.action == KeyEvent.ACTION_DOWN) {
                                val target = categoryRequesters[currentActiveCategory] ?: firstCategoryFocus
                                runCatching { target.requestFocus() }
                            }
                            true
                        } else {
                            false
                        }
                    },
            ) {
                AnimatedContent(
                    targetState = activeCategory,
                    transitionSpec = {
                        (fadeIn(tween(170, easing = VelvetEaseOut)) +
                            slideInVertically(tween(170, easing = VelvetEaseOut)) { it / 18 }) togetherWith
                            (fadeOut(tween(100)) + slideOutVertically(tween(100)) { -it / 24 })
                    },
                    label = "settingsCategoryPane",
                ) { category ->
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .verticalScroll(detailScrollState)
                            .padding(
                                top = 6.dp,
                                end = 6.dp,
                                bottom = if (category == SettingsCategory.Languages) 136.dp else 80.dp,
                            ),
                    ) {
                        Text(
                            text = category.localizedLabel(s),
                            color = VelvetFg,
                            fontSize = 24.sp,
                            fontWeight = FontWeight.Bold,
                            maxLines = 1,
                        )
                        Spacer(Modifier.height(3.dp))
                        Text(
                            text = category.subtitle,
                            color = VelvetSecondaryText,
                            fontSize = 12.5.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Spacer(Modifier.height(14.dp))

                        // Single gliding focus container for every setting row in this category
                        VelvetGlidingFocusBox(
                            modifier = Modifier
                                .fillMaxWidth()
                                .focusGroup(),
                            cornerRadius = FocusCornerRadius,
                        ) {
                            Column(modifier = Modifier.fillMaxWidth()) {
                                when (category) {
                                    SettingsCategory.Playback -> {
                                        SettingsPickerRow(
                                            key = "play_behavior",
                                            title = "Play behavior",
                                            subtitle = "Launch top source immediately or choose every time",
                                            valueLabel = optionLabel(PlayBehaviorOptions, settings.playBehavior, "Auto-play best source"),
                                            clampUp = true,
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Play behavior",
                                                    options = PlayBehaviorOptions,
                                                    selectedValue = settings.playBehavior,
                                                    restoreFocus = req,
                                                    onSelect = { onUpdateSettings(settings.copy(playBehavior = it)) },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "default_quality",
                                            title = "Default quality",
                                            subtitle = "Preferred resolution when ranking streams",
                                            valueLabel = optionLabel(QualityOptions, settings.defaultQuality, "Auto"),
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Default quality",
                                                    options = QualityOptions,
                                                    selectedValue = settings.defaultQuality,
                                                    restoreFocus = req,
                                                    onSelect = { onUpdateSettings(settings.copy(defaultQuality = it)) },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "cap_quality",
                                            title = "Cap quality to display",
                                            subtitle = "Avoid wasting bandwidth above this TV's resolution",
                                            checked = settings.autoCapQualityToScreen,
                                            onToggle = { onUpdateSettings(settings.copy(autoCapQualityToScreen = !settings.autoCapQualityToScreen)) },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "seek_step",
                                            title = "Seek step",
                                            subtitle = "Jump interval for D-pad Left / Right",
                                            valueLabel = "${settings.seekStepSecs}s",
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Seek step",
                                                    options = SeekStepOptions,
                                                    selectedValue = settings.seekStepSecs.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(seekStepSecs = it)) }
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "autoplay_next",
                                            title = "Auto-play next episode",
                                            subtitle = "Continue seamlessly when an episode finishes",
                                            checked = settings.autoPlayNext,
                                            onToggle = { onUpdateSettings(settings.copy(autoPlayNext = !settings.autoPlayNext)) },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "next_ep_countdown",
                                            title = "Next episode countdown",
                                            subtitle = "Delay before advancing automatically",
                                            valueLabel = if (settings.nextEpCountdownSecs == 0) "Instant" else "${settings.nextEpCountdownSecs}s",
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Next episode countdown",
                                                    options = CountdownOptions,
                                                    selectedValue = settings.nextEpCountdownSecs.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(nextEpCountdownSecs = it)) }
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "show_skip_button",
                                            title = "Show skip button",
                                            subtitle = "Display Skip Intro / Recap prompt during playback",
                                            checked = settings.showSkipButton,
                                            onToggle = { onUpdateSettings(settings.copy(showSkipButton = !settings.showSkipButton)) },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "auto_skip_intro",
                                            title = "Auto-skip intro",
                                            subtitle = "Skip opening title sequences automatically",
                                            checked = settings.autoSkipIntro,
                                            onToggle = { onUpdateSettings(settings.copy(autoSkipIntro = !settings.autoSkipIntro)) },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "auto_skip_recap",
                                            title = "Auto-skip recap",
                                            subtitle = "Skip previously-on recaps automatically",
                                            checked = settings.autoSkipRecap,
                                            onToggle = { onUpdateSettings(settings.copy(autoSkipRecap = !settings.autoSkipRecap)) },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "auto_skip_credits",
                                            title = "Auto-skip credits",
                                            subtitle = "Advance past end credits faster",
                                            checked = settings.autoSkipCredits,
                                            onToggle = { onUpdateSettings(settings.copy(autoSkipCredits = !settings.autoSkipCredits)) },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "auto_hide_skip",
                                            title = "Auto-hide skip button",
                                            subtitle = "Fade out skip prompt if ignored",
                                            valueLabel = if (settings.autoHideSkipSecs == 0) "Off" else "${settings.autoHideSkipSecs}s",
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Auto-hide skip button",
                                                    options = AutoHideSkipOptions,
                                                    selectedValue = settings.autoHideSkipSecs.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(autoHideSkipSecs = it)) }
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsActionRow(
                                            key = "theintrodb_key",
                                            title = "TheIntroDB API key",
                                            subtitle = "Optional community intro / recap segment timestamps",
                                            valueLabel = if (settings.theintrodbApiKey.isBlank()) "Not set" else "Configured",
                                            onClick = { req ->
                                                activeTextInput = SettingsTextInputSpec(
                                                    title = "TheIntroDB API key",
                                                    subtitle = "Enter your API key or clear to disable.",
                                                    initialValue = settings.theintrodbApiKey,
                                                    placeholder = "Paste TheIntroDB key",
                                                    restoreFocus = req,
                                                    onSave = { onUpdateSettings(settings.copy(theintrodbApiKey = it.trim())) },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "detail_trailer",
                                            title = "Detail trailer autoplay",
                                            subtitle = "Autoplay muted hero trailers on detail pages",
                                            checked = settings.detailTrailerAutoplay,
                                            onToggle = { onUpdateSettings(settings.copy(detailTrailerAutoplay = !settings.detailTrailerAutoplay)) },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "hover_dwell",
                                            title = "Trailer preview delay",
                                            subtitle = "Dwell duration before muted trailer starts",
                                            valueLabel = if (settings.hoverPreviewDwellMs == 0) "Off" else "${settings.hoverPreviewDwellMs} ms",
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Trailer preview delay",
                                                    options = HoverDwellOptions,
                                                    selectedValue = settings.hoverPreviewDwellMs.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(hoverPreviewDwellMs = it)) }
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "prefer_hdr",
                                            title = "Prefer HDR & Dolby Vision",
                                            subtitle = "Prioritize DV / HDR10+ releases over SDR",
                                            checked = settings.preferHdr,
                                            onToggle = { onUpdateSettings(settings.copy(preferHdr = !settings.preferHdr)) },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "hw_decode",
                                            title = "Hardware video decoding",
                                            subtitle = "Use MediaCodec hardware decoders for 4K HDR",
                                            checked = settings.hwDecode,
                                            onToggle = { onUpdateSettings(settings.copy(hwDecode = !settings.hwDecode)) },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "use_tunneling",
                                            title = "Hardware tunneling",
                                            subtitle = "Zero-copy display sync on TV hardware (auto-off on emulator)",
                                            checked = settings.useTunneling,
                                            onToggle = { onUpdateSettings(settings.copy(useTunneling = !settings.useTunneling)) },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "audio_passthrough",
                                            title = "HDMI audio passthrough",
                                            subtitle = "Bitstream Dolby Atmos / DTS to AVR or soundbar",
                                            checked = settings.audioPassthrough,
                                            onToggle = { onUpdateSettings(settings.copy(audioPassthrough = !settings.audioPassthrough)) },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "audio_night_mode",
                                            title = "Night mode audio (DRC)",
                                            subtitle = "Compress loud peaks and boost quiet dialogue",
                                            checked = settings.audioNightMode,
                                            onToggle = { onUpdateSettings(settings.copy(audioNightMode = !settings.audioNightMode)) },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "osd_hide_delay",
                                            title = "Player OSD auto-hide",
                                            subtitle = "Time before playback controls fade out",
                                            valueLabel = "${settings.osdHideDelayMs / 1000}s",
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Player OSD auto-hide",
                                                    options = OsdHideDelayOptions,
                                                    selectedValue = settings.osdHideDelayMs.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(osdHideDelayMs = it)) }
                                                    },
                                                )
                                            },
                                        )
                                    }

                                    SettingsCategory.Languages -> {
                                        SettingsPickerRow(
                                            key = "app_lang",
                                            title = s.settingsAppLanguage,
                                            subtitle = "Interface display language",
                                            valueLabel = optionLabel(AppLangOptions, settings.appLanguage, "English"),
                                            clampUp = true,
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = s.settingsAppLanguage,
                                                    options = AppLangOptions,
                                                    selectedValue = settings.appLanguage,
                                                    restoreFocus = req,
                                                    onSelect = { onUpdateSettings(settings.copy(appLanguage = it)) },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "audio_lang",
                                            title = s.settingsAudioLanguage,
                                            subtitle = "Selected automatically when present in stream",
                                            valueLabel = optionLabel(AudioLangOptions, settings.audioLang, "English"),
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = s.settingsAudioLanguage,
                                                    options = AudioLangOptions,
                                                    selectedValue = settings.audioLang,
                                                    restoreFocus = req,
                                                    onSelect = { onUpdateSettings(settings.copy(audioLang = it)) },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "sub_lang",
                                            title = s.settingsSubtitleLanguage,
                                            subtitle = "Default caption track during playback",
                                            valueLabel = optionLabel(SubLangOptions, settings.subtitleLang, "English"),
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = s.settingsSubtitleLanguage,
                                                    options = SubLangOptions,
                                                    selectedValue = settings.subtitleLang,
                                                    restoreFocus = req,
                                                    onSelect = { onUpdateSettings(settings.copy(subtitleLang = it)) },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "sub_menu_langs",
                                            title = "Subtitle menu languages",
                                            subtitle = "Filter languages shown inside player subtitle menu",
                                            valueLabel = if (settings.subtitleListLanguages.isEmpty()) {
                                                "All"
                                            } else {
                                                "${settings.subtitleListLanguages.size} selected"
                                            },
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Subtitle menu languages",
                                                    subtitle = "Press OK to toggle languages · Back when done",
                                                    options = SubMenuLangOptions,
                                                    selectedValue = null,
                                                    multiSelectedValues = settings.subtitleListLanguages.toSet(),
                                                    closeOnSelect = false,
                                                    restoreFocus = req,
                                                    onSelect = { code ->
                                                        val current = settings.subtitleListLanguages.toMutableSet()
                                                        if (!current.add(code)) current.remove(code)
                                                        val ordered = SubMenuLangOptions.map { it.value }.filter { it in current }
                                                        onUpdateSettings(settings.copy(subtitleListLanguages = ordered))
                                                        activePicker = activePicker?.copy(multiSelectedValues = ordered.toSet())
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "sub_priority",
                                            title = "Subtitle source priority",
                                            subtitle = "Order between embedded, OpenSubtitles, and local tracks",
                                            valueLabel = optionLabel(SubPriorityOptions, settings.subtitleSourcePriority, "Embedded first"),
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Subtitle source priority",
                                                    options = SubPriorityOptions,
                                                    selectedValue = settings.subtitleSourcePriority,
                                                    restoreFocus = req,
                                                    onSelect = { onUpdateSettings(settings.copy(subtitleSourcePriority = it)) },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "sub_offset",
                                            title = "Subtitle sync offset",
                                            subtitle = "Shift caption timing earlier or later",
                                            valueLabel = when {
                                                settings.subtitleOffsetMs > 0 -> "+${settings.subtitleOffsetMs} ms"
                                                else -> "${settings.subtitleOffsetMs} ms"
                                            },
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Subtitle sync offset",
                                                    options = SubOffsetOptions,
                                                    selectedValue = settings.subtitleOffsetMs.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(subtitleOffsetMs = it)) }
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "sub_size",
                                            title = "Subtitle font size",
                                            subtitle = "Caption text size for 10-foot viewing",
                                            valueLabel = "${settings.subtitleFontSize}px",
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Subtitle font size",
                                                    options = SubFontSizeOptions,
                                                    selectedValue = settings.subtitleFontSize.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(subtitleFontSize = it)) }
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "sub_style",
                                            title = "Subtitle font style",
                                            subtitle = "Typeface rendered for subtitles",
                                            valueLabel = optionLabel(SubFontStyleOptions, settings.subFontStyle, "Sans-serif"),
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Subtitle font style",
                                                    options = SubFontStyleOptions,
                                                    selectedValue = settings.subFontStyle,
                                                    restoreFocus = req,
                                                    onSelect = { onUpdateSettings(settings.copy(subFontStyle = it)) },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "sub_color",
                                            title = "Subtitle text color",
                                            subtitle = "Foreground color for captions",
                                            valueLabel = optionLabel(SubColorOptions, settings.subColor, "White"),
                                            swatchColor = parseHexOrWhite(settings.subColor),
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Subtitle text color",
                                                    options = SubColorOptions,
                                                    selectedValue = settings.subColor,
                                                    restoreFocus = req,
                                                    onSelect = { onUpdateSettings(settings.copy(subColor = it)) },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "sub_align",
                                            title = "Subtitle alignment",
                                            subtitle = "Horizontal caption placement",
                                            valueLabel = optionLabel(SubAlignmentOptions, settings.subAlignment, "Center"),
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Subtitle alignment",
                                                    options = SubAlignmentOptions,
                                                    selectedValue = settings.subAlignment,
                                                    restoreFocus = req,
                                                    onSelect = { onUpdateSettings(settings.copy(subAlignment = it)) },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "sub_edge",
                                            title = "Subtitle edge style",
                                            subtitle = "Drop shadow or outline treatment",
                                            valueLabel = optionLabel(SubEdgeStyleOptions, settings.subEdgeStyle, "Drop shadow"),
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Subtitle edge style",
                                                    options = SubEdgeStyleOptions,
                                                    selectedValue = settings.subEdgeStyle,
                                                    restoreFocus = req,
                                                    onSelect = { onUpdateSettings(settings.copy(subEdgeStyle = it)) },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "sub_bg_opacity",
                                            title = "Subtitle background opacity",
                                            subtitle = "Dimming box behind caption text",
                                            valueLabel = "${settings.subBgOpacity}%",
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Subtitle background opacity",
                                                    options = SubBgOpacityOptions,
                                                    selectedValue = settings.subBgOpacity.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(subBgOpacity = it)) }
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "sub_outline",
                                            title = "Subtitle outline thickness",
                                            subtitle = "Stroke width when outline edge is active",
                                            valueLabel = "${settings.subOutlineSize}px",
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Subtitle outline thickness",
                                                    options = SubOutlineSizeOptions,
                                                    selectedValue = settings.subOutlineSize.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(subOutlineSize = it)) }
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "sub_margin",
                                            title = "Subtitle bottom margin",
                                            subtitle = "Vertical offset from bottom safe edge",
                                            valueLabel = "${settings.subVerticalMargin}px",
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Subtitle bottom margin",
                                                    options = SubMarginOptions,
                                                    selectedValue = settings.subVerticalMargin.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(subVerticalMargin = it)) }
                                                    },
                                                )
                                            },
                                        )
                                    }

                                    SettingsCategory.SourcesCdn -> {
                                        SettingsToggleRow(
                                            key = "use_cdn_first",
                                            title = "Use CDN first",
                                            subtitle = "Start instant HTTP/CDN streams ahead of P2P magnets",
                                            checked = settings.useCdnFirst,
                                            clampUp = true,
                                            onToggle = { onUpdateSettings(settings.copy(useCdnFirst = !settings.useCdnFirst)) },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "http_streams",
                                            title = "Enable HTTP / CDN streams",
                                            subtitle = "Query built-in PlavioHD, HdHub, Hyper, 4KHDHub & more",
                                            checked = settings.httpStreamsEnabled,
                                            onToggle = { onUpdateSettings(settings.copy(httpStreamsEnabled = !settings.httpStreamsEnabled)) },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "http_auto_sort",
                                            title = "Auto-sort by latency",
                                            subtitle = "Rank responsive CDN backends higher automatically",
                                            checked = settings.httpAutoSortByLatency,
                                            onToggle = { onUpdateSettings(settings.copy(httpAutoSortByLatency = !settings.httpAutoSortByLatency)) },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "prefer_4k_debrid",
                                            title = "Prefer 4K Debrid over HTTP",
                                            subtitle = "Favor cached 4K HDR Debrid releases when configured",
                                            checked = settings.prefer4kDebridOverHttp,
                                            onToggle = { onUpdateSettings(settings.copy(prefer4kDebridOverHttp = !settings.prefer4kDebridOverHttp)) },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "debrid_provider",
                                            title = "Debrid provider",
                                            subtitle = "Optional cached torrent cloud service",
                                            valueLabel = optionLabel(DebridProviderOptions, settings.debridProvider, "None"),
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Debrid provider",
                                                    options = DebridProviderOptions,
                                                    selectedValue = settings.debridProvider,
                                                    restoreFocus = req,
                                                    onSelect = {
                                                        debridVerifyFeedback = null
                                                        onUpdateSettings(settings.copy(debridProvider = it))
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsActionRow(
                                            key = "debrid_key",
                                            title = "Debrid API key",
                                            subtitle = debridVerifyFeedback ?: "Stored locally on device for your selected provider",
                                            valueLabel = if (settings.debridApiKey.isBlank()) "Not set" else "Configured",
                                            onClick = { req ->
                                                activeTextInput = SettingsTextInputSpec(
                                                    title = "Debrid API key",
                                                    subtitle = "Paste your ${optionLabel(DebridProviderOptions, settings.debridProvider, "Debrid")} token.",
                                                    initialValue = settings.debridApiKey,
                                                    placeholder = "Paste API token",
                                                    restoreFocus = req,
                                                    onSave = { rawKey ->
                                                        val trimmed = rawKey.trim()
                                                        onUpdateSettings(settings.copy(debridApiKey = trimmed))
                                                        if (trimmed.isNotBlank() && settings.debridProvider != "none" && onVerifyDebrid != null) {
                                                            debridVerifyFeedback = "Verifying key…"
                                                            scope.launch {
                                                                val res = runCatching {
                                                                    onVerifyDebrid(settings.debridProvider, trimmed)
                                                                }.getOrElse { DebridVerifyResult(false, "Verification error") }
                                                                debridVerifyFeedback = if (res.ok) {
                                                                    "Debrid key verified."
                                                                } else {
                                                                    res.error.ifBlank { "Verification failed" }
                                                                }
                                                            }
                                                        } else {
                                                            debridVerifyFeedback = null
                                                        }
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "exclude_cam",
                                            title = "Exclude CAM / TS releases",
                                            subtitle = "Hide low-quality theatrical cam recordings",
                                            checked = settings.excludeCamTs,
                                            onToggle = { onUpdateSettings(settings.copy(excludeCamTs = !settings.excludeCamTs)) },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "max_stream_gb",
                                            title = "Max stream size",
                                            subtitle = "Cap file size for smoother playback on slower links",
                                            valueLabel = if (settings.maxStreamGb <= 0) "Unlimited" else "${settings.maxStreamGb} GB",
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Max stream size",
                                                    options = MaxGbOptions,
                                                    selectedValue = settings.maxStreamGb.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(maxStreamGb = it)) }
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "prefer_codec",
                                            title = "Preferred video codec",
                                            subtitle = "Bias source ranking toward a target codec",
                                            valueLabel = optionLabel(CodecOptions, settings.preferCodec, "Any (Auto)"),
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Preferred video codec",
                                                    options = CodecOptions,
                                                    selectedValue = settings.preferCodec,
                                                    restoreFocus = req,
                                                    onSelect = { onUpdateSettings(settings.copy(preferCodec = it)) },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "p2p_port",
                                            title = "P2P listen port",
                                            subtitle = "TCP/UDP port used by librqbit stream engine",
                                            valueLabel = if (settings.p2pPort <= 0) "Auto" else settings.p2pPort.toString(),
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "P2P listen port",
                                                    options = P2pPortOptions,
                                                    selectedValue = settings.p2pPort.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(p2pPort = it)) }
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "p2p_concurrent",
                                            title = "P2P max concurrent streams",
                                            subtitle = "Maximum parallel torrent sessions",
                                            valueLabel = "${settings.p2pMaxConcurrent} active",
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "P2P max concurrent streams",
                                                    options = P2pConcurrentOptions,
                                                    selectedValue = settings.p2pMaxConcurrent.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(p2pMaxConcurrent = it)) }
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "p2p_peers",
                                            title = "P2P peer limit",
                                            subtitle = "Maximum connected peers per torrent",
                                            valueLabel = "${settings.p2pPeerLimit} peers",
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "P2P peer limit",
                                                    options = P2pPeerLimitOptions,
                                                    selectedValue = settings.p2pPeerLimit.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(p2pPeerLimit = it)) }
                                                    },
                                                )
                                            },
                                        )

                                        Spacer(Modifier.height(18.dp))
                                        SectionSubheader("HTTP / CDN Backends")

                                        SettingsActionRow(
                                            key = "add_backend",
                                            title = "Add custom HTTP backend",
                                            subtitle = addBackendFeedback ?: "Register a custom Stremio / HTTP provider URL",
                                            valueLabel = "Add",
                                            onClick = { req ->
                                                activeTextInput = SettingsTextInputSpec(
                                                    title = "Add custom HTTP backend",
                                                    subtitle = "Enter the base URL (https://...)",
                                                    initialValue = "",
                                                    placeholder = "https://provider.example.com",
                                                    restoreFocus = req,
                                                    allowClear = false,
                                                    onSave = { raw ->
                                                        val url = raw.trim()
                                                        if (url.startsWith("http://") || url.startsWith("https://")) {
                                                            val hostName = runCatching { URL(url).host.removePrefix("www.") }
                                                                .getOrDefault("Custom Backend")
                                                            val displayName = hostName.ifBlank { "Custom Backend" }
                                                            val next = settings.httpBackends + HttpBackendItem(
                                                                name = displayName,
                                                                url = url,
                                                                enabled = true,
                                                                kind = "http",
                                                                builtin = false,
                                                            )
                                                            onUpdateSettings(settings.copy(httpBackends = next))
                                                            addBackendFeedback = "Added $displayName."
                                                        } else {
                                                            addBackendFeedback = "URL must start with http:// or https://"
                                                        }
                                                    },
                                                )
                                            },
                                        )

                                        val sortedBackends = settings.httpBackends
                                            .mapIndexed { originalIdx, backend -> originalIdx to backend }
                                            .sortedWith(
                                                compareBy<Pair<Int, HttpBackendItem>>(
                                                    { (_, b) ->
                                                        val liveHasResult = pingResults.containsKey(b.name)
                                                        val ms: Int? = if (liveHasResult) pingLatencyMs[b.name] else b.latencyMs?.toInt()
                                                        when {
                                                            ms != null && ms >= 0 -> 0
                                                            liveHasResult && pingResults[b.name] == "Testing…" -> 1
                                                            liveHasResult -> 2
                                                            else -> 3
                                                        }
                                                    },
                                                    { (_, b) ->
                                                        val liveHasResult = pingResults.containsKey(b.name)
                                                        val ms: Int? = if (liveHasResult) pingLatencyMs[b.name] else b.latencyMs?.toInt()
                                                        if (ms != null && ms >= 0) ms else Int.MAX_VALUE
                                                    },
                                                    { (originalIdx, _) -> originalIdx },
                                                ),
                                            )

                                        sortedBackends.forEach { (idx, backend) ->
                                            SettingsHairline()
                                            val statusSub = pingResults[backend.name]
                                                ?: backend.latencyMs?.let { "${backend.kind.uppercase()} · ${it} ms" }
                                                ?: backend.kind.replace('_', ' ').uppercase()
                                            SettingsActionRow(
                                                key = "backend_${backend.name}_$idx",
                                                title = backend.name,
                                                subtitle = statusSub,
                                                valueLabel = if (backend.enabled) s.settingsEnabled else s.settingsOff,
                                                onClick = { req ->
                                                    val actions = buildList {
                                                        add(
                                                            VelvetPickerOption(
                                                                "toggle",
                                                                if (backend.enabled) "Disable backend" else "Enable backend",
                                                            ),
                                                        )
                                                        if (onTestHttpBackend != null && backend.url.isNotBlank()) {
                                                            add(VelvetPickerOption("ping", "Ping / test latency"))
                                                        }
                                                        if (idx > 0) {
                                                            add(VelvetPickerOption("up", "Move priority up"))
                                                        }
                                                        if (idx < settings.httpBackends.lastIndex) {
                                                            add(VelvetPickerOption("down", "Move priority down"))
                                                        }
                                                        if (!backend.builtin) {
                                                            add(VelvetPickerOption("remove", "Remove custom backend"))
                                                        }
                                                    }
                                                    activePicker = SettingsPickerSpec(
                                                        title = backend.name,
                                                        subtitle = backend.url.ifBlank { statusSub },
                                                        options = actions,
                                                        selectedValue = null,
                                                        restoreFocus = req,
                                                        onSelect = { action ->
                                                            val list = settings.httpBackends.toMutableList()
                                                            when (action) {
                                                                "toggle" -> {
                                                                    list[idx] = backend.copy(enabled = !backend.enabled)
                                                                    onUpdateSettings(settings.copy(httpBackends = list))
                                                                }
                                                                "ping" -> {
                                                                    pingResults[backend.name] = "Testing…"
                                                                    pingLatencyMs.remove(backend.name)
                                                                    scope.launch {
                                                                        val raw = runCatching {
                                                                            onTestHttpBackend?.invoke(backend.url).orEmpty()
                                                                        }.getOrElse { "Error" }
                                                                        val ms = parsePingLatencyMs(raw)
                                                                        if (ms != null) {
                                                                            pingLatencyMs[backend.name] = ms
                                                                        } else {
                                                                            pingLatencyMs.remove(backend.name)
                                                                        }
                                                                        pingResults[backend.name] = formatPingSummary(raw)
                                                                    }
                                                                }
                                                                "up" -> if (idx > 0) {
                                                                    val item = list.removeAt(idx)
                                                                    list.add(idx - 1, item)
                                                                    onUpdateSettings(settings.copy(httpBackends = list))
                                                                }
                                                                "down" -> if (idx < list.lastIndex) {
                                                                    val item = list.removeAt(idx)
                                                                    list.add(idx + 1, item)
                                                                    onUpdateSettings(settings.copy(httpBackends = list))
                                                                }
                                                                "remove" -> if (!backend.builtin) {
                                                                    list.removeAt(idx)
                                                                    onUpdateSettings(settings.copy(httpBackends = list))
                                                                }
                                                            }
                                                        },
                                                    )
                                                },
                                            )
                                        }
                                    }

                                    SettingsCategory.LibraryDisplay -> {
                                        SettingsToggleRow(
                                            key = "show_imdb",
                                            title = "Show IMDb badge",
                                            subtitle = "Display gold IMDb rating on hero and detail pages",
                                            checked = settings.showImdbBadge,
                                            clampUp = true,
                                            onToggle = { onUpdateSettings(settings.copy(showImdbBadge = !settings.showImdbBadge)) },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "show_tmdb",
                                            title = "Show TMDB rating badge",
                                            subtitle = "Show TMDB score when IMDb rating is unavailable",
                                            checked = settings.showTmdbBadge,
                                            onToggle = { onUpdateSettings(settings.copy(showTmdbBadge = !settings.showTmdbBadge)) },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "show_top10",
                                            title = "Show Top 10 row",
                                            subtitle = "Display ranked Top 10 carousel on Home",
                                            checked = settings.showTop10Row,
                                            onToggle = { onUpdateSettings(settings.copy(showTop10Row = !settings.showTop10Row)) },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "show_sources_detail",
                                            title = "Show Sources button in Detail",
                                            subtitle = "Allow opening Source Chooser directly from detail pages",
                                            checked = settings.showSourcesInDetail,
                                            onToggle = { onUpdateSettings(settings.copy(showSourcesInDetail = !settings.showSourcesInDetail)) },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "country_auto",
                                            title = "Auto-detect country",
                                            subtitle = "Personalize regional Top 10 and trending carousels",
                                            checked = settings.countryAutoDetect,
                                            onToggle = { onUpdateSettings(settings.copy(countryAutoDetect = !settings.countryAutoDetect)) },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "country_override",
                                            title = "Country override",
                                            subtitle = "Force a specific country catalog region",
                                            valueLabel = optionLabel(CountryOverrideOptions, settings.countryOverride, "Auto"),
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Country override",
                                                    options = CountryOverrideOptions,
                                                    selectedValue = settings.countryOverride,
                                                    restoreFocus = req,
                                                    onSelect = { onUpdateSettings(settings.copy(countryOverride = it)) },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsActionRow(
                                            key = "tmdb_key",
                                            title = "Custom TMDB API key",
                                            subtitle = "Override built-in metadata API key (leave blank for default)",
                                            valueLabel = if (settings.tmdbApiKey.isBlank()) "Default" else "Custom",
                                            onClick = { req ->
                                                activeTextInput = SettingsTextInputSpec(
                                                    title = "Custom TMDB API key",
                                                    subtitle = "Enter a TMDB v3 API key or clear to restore default.",
                                                    initialValue = settings.tmdbApiKey,
                                                    placeholder = "TMDB v3 API key",
                                                    restoreFocus = req,
                                                    onSave = { onUpdateSettings(settings.copy(tmdbApiKey = it.trim())) },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsActionRow(
                                            key = "clear_cw",
                                            title = s.settingsClearContinueWatching,
                                            subtitle = cwFeedback ?: "Remove all in-progress titles for ${activeProfile.name}",
                                            valueLabel = if (continueWatchingCount > 0) "$continueWatchingCount items" else "Empty",
                                            onClick = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "${s.settingsClearContinueWatching}?",
                                                    subtitle = "This resets resume positions for ${activeProfile.name}.",
                                                    options = listOf(
                                                        VelvetPickerOption("confirm", s.settingsClearContinueWatching),
                                                        VelvetPickerOption("cancel", s.profilesCancel),
                                                    ),
                                                    selectedValue = null,
                                                    restoreFocus = req,
                                                    onSelect = { choice ->
                                                        if (choice == "confirm") {
                                                            onClearContinueWatching?.invoke()
                                                            cwFeedback = "Continue Watching cleared."
                                                        }
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsActionRow(
                                            key = "clear_mylist",
                                            title = s.settingsClearMyList,
                                            subtitle = myListFeedback ?: "Remove all saved titles for ${activeProfile.name}",
                                            valueLabel = if (myListCount > 0) "$myListCount items" else "Empty",
                                            onClick = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "${s.settingsClearMyList}?",
                                                    subtitle = "This removes every saved bookmark for ${activeProfile.name}.",
                                                    options = listOf(
                                                        VelvetPickerOption("confirm", s.settingsClearMyList),
                                                        VelvetPickerOption("cancel", s.profilesCancel),
                                                    ),
                                                    selectedValue = null,
                                                    restoreFocus = req,
                                                    onSelect = { choice ->
                                                        if (choice == "confirm") {
                                                            onClearMyList?.invoke()
                                                            myListFeedback = "My List cleared."
                                                        }
                                                    },
                                                )
                                            },
                                        )
                                    }

                                    SettingsCategory.Appearance -> {
                                        SettingsPickerRow(
                                            key = "surface_theme",
                                            title = s.settingsSurfaceTheme,
                                            subtitle = "Background canvas tone for OLED and LED panels",
                                            valueLabel = optionLabel(SurfaceThemeOptions, settings.surfaceTheme, "Pure Black (OLED)"),
                                            clampUp = true,
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = s.settingsSurfaceTheme,
                                                    options = SurfaceThemeOptions,
                                                    selectedValue = settings.surfaceTheme,
                                                    restoreFocus = req,
                                                    onSelect = { onUpdateSettings(settings.copy(surfaceTheme = it)) },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "accent_color",
                                            title = s.settingsAccentColor,
                                            subtitle = "Restrained monochrome default or subtle cinema highlight",
                                            valueLabel = optionLabel(AccentColorOptions, settings.accentColorHex, "Monochrome White"),
                                            swatchColor = parseHexOrWhite(settings.accentColorHex),
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = s.settingsAccentColor,
                                                    options = AccentColorOptions,
                                                    selectedValue = settings.accentColorHex,
                                                    restoreFocus = req,
                                                    onSelect = { hex ->
                                                        onUpdateSettings(
                                                            settings.copy(
                                                                accentColorHex = hex,
                                                                monochromeUi = hex.equals("#FFFFFF", ignoreCase = true),
                                                            ),
                                                        )
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "ui_scale",
                                            title = s.settingsUiScale,
                                            subtitle = "Adjust visual density for living-room distance",
                                            valueLabel = "${settings.uiScalePct}%",
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = s.settingsUiScale,
                                                    options = UiScaleOptions,
                                                    selectedValue = settings.uiScalePct.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(uiScalePct = it)) }
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "reduce_motion",
                                            title = s.settingsReduceMotion,
                                            subtitle = "Tone down hero crossfades and spring transitions",
                                            valueLabel = optionLabel(MotionOptions, settings.reduceMotionMode, s.settingsAuto),
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = s.settingsReduceMotion,
                                                    options = MotionOptions,
                                                    selectedValue = settings.reduceMotionMode,
                                                    restoreFocus = req,
                                                    onSelect = { onUpdateSettings(settings.copy(reduceMotionMode = it)) },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "show_anime_tab",
                                            title = s.settingsShowAnimeTab,
                                            subtitle = "Include Anime in the persistent navigation rail",
                                            checked = settings.showAnimeTab,
                                            onToggle = { onUpdateSettings(settings.copy(showAnimeTab = !settings.showAnimeTab)) },
                                        )
                                    }

                                    SettingsCategory.SystemCache -> {
                                        val effectiveCapMb = if (settings.lowStorageMode) {
                                            TvPreferences.LOW_STORAGE_CACHE_MB
                                        } else {
                                            settings.cacheLimitMb
                                        }
                                        StorageSummaryBar(
                                            effectiveCapMb = effectiveCapMb,
                                            lowStorageMode = settings.lowStorageMode,
                                            breakdown = storageBreakdown,
                                        )
                                        Spacer(Modifier.height(10.dp))

                                        SettingsPickerRow(
                                            key = "cache_limit",
                                            title = "Rolling stream cache",
                                            subtitle = if (settings.lowStorageMode) {
                                                "Capped at ${TvPreferences.LOW_STORAGE_CACHE_MB} MB while low-storage mode is ON"
                                            } else {
                                                "Oldest buffered pieces evict automatically while streaming"
                                            },
                                            clampUp = true,
                                            valueLabel = if (settings.cacheLimitMb >= 1024) {
                                                "${settings.cacheLimitMb / 1024} GB"
                                            } else {
                                                "${settings.cacheLimitMb} MB"
                                            },
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Rolling stream cache",
                                                    options = CacheLimitOptions,
                                                    selectedValue = settings.cacheLimitMb.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(cacheLimitMb = it)) }
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsPickerRow(
                                            key = "cache_ttl",
                                            title = "Cache retention (TTL)",
                                            subtitle = "Automatically expire stale stream cache segments",
                                            valueLabel = optionLabel(CacheTtlOptions, settings.cacheTtlHours.toString(), "24 hours"),
                                            onOpen = { req ->
                                                activePicker = SettingsPickerSpec(
                                                    title = "Cache retention (TTL)",
                                                    options = CacheTtlOptions,
                                                    selectedValue = settings.cacheTtlHours.toString(),
                                                    restoreFocus = req,
                                                    onSelect = { v ->
                                                        v.toIntOrNull()?.let { onUpdateSettings(settings.copy(cacheTtlHours = it)) }
                                                    },
                                                )
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "low_storage",
                                            title = "Low-storage mode (768 MB)",
                                            subtitle = "Tighter rolling buffer for 8–16 GB Android TV boxes",
                                            checked = settings.lowStorageMode,
                                            onToggle = { onUpdateSettings(settings.copy(lowStorageMode = !settings.lowStorageMode)) },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "delete_after_watch",
                                            title = "Delete cache after watching",
                                            subtitle = "Reclaim buffered stream segments as soon as playback exits",
                                            checked = settings.deleteAfterWatch,
                                            onToggle = { onUpdateSettings(settings.copy(deleteAfterWatch = !settings.deleteAfterWatch)) },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "clear_on_exit",
                                            title = "Clear cache on exit",
                                            subtitle = "Purge temporary buffers when leaving Velvet TV",
                                            checked = settings.clearCacheOnExit,
                                            onToggle = { onUpdateSettings(settings.copy(clearCacheOnExit = !settings.clearCacheOnExit)) },
                                        )
                                        SettingsHairline()

                                        SettingsActionRow(
                                            key = "purge_cache",
                                            title = s.settingsClearCacheNow,
                                            subtitle = cacheFeedback ?: "Deletes scratch buffers immediately",
                                            valueLabel = if (clearingCache) "Clearing…" else s.settingsClear,
                                            onClick = {
                                                if (!clearingCache) {
                                                    clearingCache = true
                                                    cacheFeedback = null
                                                    scope.launch {
                                                        val ok = runCatching { onClearCacheNow() }.getOrDefault(false)
                                                        cacheFeedback = if (ok) "Stream cache cleared." else "Unable to clear cache."
                                                        if (onGetStorageBreakdown != null) {
                                                            storageBreakdown = runCatching { onGetStorageBreakdown() }.getOrNull()
                                                        }
                                                        clearingCache = false
                                                    }
                                                }
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsActionRow(
                                            key = "clear_meta",
                                            title = s.settingsClearMetadataCache,
                                            subtitle = metadataFeedback ?: "Refresh TMDB artwork and episode metadata on next load",
                                            valueLabel = s.settingsReset,
                                            onClick = {
                                                scope.launch {
                                                    val ok = onClearMetadataCache?.let { runCatching { it() }.getOrDefault(false) } ?: true
                                                    metadataFeedback = if (ok) {
                                                        "Metadata cache cleared."
                                                    } else {
                                                        "Unable to clear metadata cache."
                                                    }
                                                    if (onGetStorageBreakdown != null) {
                                                        storageBreakdown = runCatching { onGetStorageBreakdown() }.getOrNull()
                                                    }
                                                }
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "perf_hud",
                                            title = "Stats for Nerds HUD",
                                            subtitle = "Show codec, bitrate, buffer, and frame drop telemetry in Player",
                                            checked = settings.perfHud,
                                            onToggle = { onUpdateSettings(settings.copy(perfHud = !settings.perfHud)) },
                                        )
                                        SettingsHairline()

                                        SettingsActionRow(
                                            key = "speed_test",
                                            title = s.settingsSpeedTest,
                                            subtitle = speedTestLabel ?: "Check real-time download throughput to CDN edge",
                                            valueLabel = if (testingSpeed) "Testing…" else s.settingsTest,
                                            onClick = {
                                                if (!testingSpeed) {
                                                    testingSpeed = true
                                                    speedTestLabel = "Measuring connection…"
                                                    scope.launch {
                                                        val nativeMbps = onRunSpeedTest?.let { runCatching { it() }.getOrNull() }
                                                        speedTestLabel = if (nativeMbps != null) {
                                                            "Measured %.1f Mbps down".format(nativeMbps)
                                                        } else {
                                                            runQuickBandwidthProbe()
                                                        }
                                                        testingSpeed = false
                                                    }
                                                }
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsInfoRow(
                                            title = "Engine bridge",
                                            subtitle = when (bridgeMode) {
                                                BridgeMode.NATIVE_JNI -> "In-process libvelvet_core.so active on device"
                                                BridgeMode.LAN_SERVER -> "Connected to LAN velvet-server bridge"
                                                BridgeMode.DIRECT_FALLBACK -> "Direct TMDB + Torrentio HTTP fallback"
                                            },
                                            badgeText = bridgeMode.label,
                                            badgeDotColor = when (bridgeMode) {
                                                BridgeMode.NATIVE_JNI -> VelvetLive
                                                BridgeMode.LAN_SERVER -> Color(0xFF60A5FA)
                                                BridgeMode.DIRECT_FALLBACK -> Color(0xFFFFC857)
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsToggleRow(
                                            key = "check_updates",
                                            title = "Auto-check for updates",
                                            subtitle = "Notify when a newer Velvet TV build is published",
                                            checked = settings.checkUpdatesOptIn,
                                            onToggle = { onUpdateSettings(settings.copy(checkUpdatesOptIn = !settings.checkUpdatesOptIn)) },
                                        )
                                        SettingsHairline()

                                        SettingsActionRow(
                                            key = "check_updates_now",
                                            title = s.settingsCheckUpdates,
                                            subtitle = updateFeedback ?: "Current version: Velvet TV v0.1.0",
                                            valueLabel = if (checkingUpdates) "Checking…" else s.settingsCheckUpdates,
                                            onClick = {
                                                if (!checkingUpdates) {
                                                    checkingUpdates = true
                                                    updateFeedback = "Checking GitHub releases…"
                                                    scope.launch {
                                                        updateFeedback = checkLatestGitHubRelease("0.1.0")
                                                        checkingUpdates = false
                                                    }
                                                }
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsActionRow(
                                            key = "backup_export",
                                            title = s.settingsExportBackup,
                                            subtitle = backupFeedback ?: "Velvet TV v0.1.0 · Profile and settings persisted on device",
                                            valueLabel = s.settingsExport,
                                            onClick = {
                                                val exportedLen = onExportBackup?.let { runCatching { it().length }.getOrNull() }
                                                backupFeedback = if (exportedLen != null) {
                                                    "Backup snapshot ready ($exportedLen bytes · ${settings.httpBackends.size} backends)."
                                                } else {
                                                    "All ${settings.httpBackends.size} backends & preferences synced locally."
                                                }
                                            },
                                        )
                                    }

                                    SettingsCategory.ProfilesControls -> {
                                        SettingsProfileRow(
                                            key = "active_profile",
                                            profile = activeProfile,
                                            clampUp = true,
                                            onClick = onSwitchProfiles,
                                        )
                                        SettingsHairline()

                                        SettingsActionRow(
                                            key = "parental_pin",
                                            title = "Parental controls & PIN",
                                            subtitle = when {
                                                activeProfile.isKids -> "Kids profile active · PG / family-friendly titles only"
                                                activeProfile.pinHash != null -> "4-digit profile PIN enabled"
                                                else -> "No PIN set · Manage maturity or add a 4-digit PIN"
                                            },
                                            valueLabel = if (activeProfile.pinHash != null) s.settingsLocked else s.settingsManage,
                                            onClick = {
                                                if (onEditActiveProfile != null) {
                                                    onEditActiveProfile()
                                                } else {
                                                    onSwitchProfiles()
                                                }
                                            },
                                        )
                                        SettingsHairline()

                                        SettingsActionRow(
                                            key = "remote_nav_map",
                                            title = "Remote Navigation Map",
                                            subtitle = "Review D-pad, OK, Hold OK, and Back shortcuts",
                                            valueLabel = "Open",
                                            onClick = { onOpenRemoteNavMap() },
                                        )
                                    }
                                }
                            }
                        }
                    }
                }

                // Pinned live subtitle preview docked outside scroll while in Languages & Subs
                androidx.compose.animation.AnimatedVisibility(
                    visible = activeCategory == SettingsCategory.Languages,
                    enter = fadeIn(tween(160, easing = VelvetEaseOut)) +
                        slideInVertically(tween(160, easing = VelvetEaseOut)) { it / 2 },
                    exit = fadeOut(tween(100)) +
                        slideOutVertically(tween(100)) { it / 2 },
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth(),
                ) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(
                                Brush.verticalGradient(
                                    colors = listOf(
                                        Color.Transparent,
                                        canvasBg.copy(alpha = 0.92f),
                                        canvasBg,
                                    ),
                                ),
                            )
                            .padding(top = 24.dp, end = 6.dp, bottom = 18.dp),
                    ) {
                        SubtitleLivePreviewBanner(
                            settings = settings,
                            previewLabel = s.settingsSubtitlePreview,
                        )
                    }
                }
            }
        }

        // Reusable translucent blurred-glass TV picker modal
        val picker = activePicker
        VelvetTvPickerModal(
            visible = picker != null,
            title = picker?.title.orEmpty(),
            subtitle = picker?.subtitle,
            options = picker?.options.orEmpty(),
            selectedValue = picker?.selectedValue,
            multiSelectedValues = picker?.multiSelectedValues,
            closeOnSelect = picker?.closeOnSelect ?: true,
            restoreFocusRequester = picker?.restoreFocus,
            onSelect = { value -> picker?.onSelect?.invoke(value) },
            onDismiss = { activePicker = null },
        )

        // Reusable TV text-input modal for API keys and custom HTTP backend URLs
        val textInput = activeTextInput
        if (textInput != null) {
            SettingsTextInputModal(
                spec = textInput,
                onTextInputFocusChanged = onTextInputFocusChanged,
                onDismiss = {
                    val restore = textInput.restoreFocus
                    activeTextInput = null
                    scope.launch {
                        withFrameNanos { }
                        runCatching { restore?.requestFocus() }
                    }
                },
            )
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun SectionSubheader(title: String) {
    Text(
        text = title.uppercase(),
        color = VelvetMuted,
        fontSize = 11.sp,
        fontWeight = FontWeight.SemiBold,
        letterSpacing = 1.2.sp,
        modifier = Modifier.padding(horizontal = 14.dp, vertical = 6.dp),
    )
}

@Composable
private fun SettingsHairline() {
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 14.dp)
            .height(1.dp)
            .background(HairlineColor),
    )
}

@OptIn(ExperimentalComposeUiApi::class)
private fun Modifier.clampDpadUp(enabled: Boolean): Modifier =
    if (!enabled) {
        this
    } else {
        this
            .focusProperties { up = FocusRequester.Cancel }
            .onPreviewKeyEvent { event ->
                event.nativeKeyEvent.action == KeyEvent.ACTION_DOWN &&
                    event.nativeKeyEvent.keyCode == KeyEvent.KEYCODE_DPAD_UP
            }
    }

@OptIn(ExperimentalTvMaterial3Api::class, ExperimentalComposeUiApi::class)
@Composable
private fun VelvetGlidingFocusScope.SettingsToggleRow(
    key: String,
    title: String,
    subtitle: String,
    checked: Boolean,
    clampUp: Boolean = false,
    onToggle: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val shape = RoundedCornerShape(FocusCornerRadius)

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .glidingFocusTarget(key)
            .clampDpadUp(clampUp)
            .clip(shape)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onToggle)
            .padding(horizontal = 14.dp, vertical = 12.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(
            modifier = Modifier
                .weight(1f)
                .padding(end = 16.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = title,
                color = if (focused) VelvetFg else VelvetFg.copy(alpha = 0.94f),
                fontSize = 14.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = subtitle,
                color = if (focused) VelvetSecondaryText else VelvetMuted,
                fontSize = 11.5.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        VelvetToggle(
            checked = checked,
            onToggle = onToggle,
            modifier = Modifier.focusProperties { canFocus = false },
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun VelvetGlidingFocusScope.SettingsPickerRow(
    key: String,
    title: String,
    subtitle: String,
    valueLabel: String,
    swatchColor: Color? = null,
    clampUp: Boolean = false,
    onOpen: (FocusRequester) -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val rowFocus = remember { FocusRequester() }
    val shape = RoundedCornerShape(FocusCornerRadius)

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .focusRequester(rowFocus)
            .glidingFocusTarget(key)
            .clampDpadUp(clampUp)
            .clip(shape)
            .clickable(interactionSource = interactionSource, indication = null) { onOpen(rowFocus) }
            .padding(horizontal = 14.dp, vertical = 12.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(
            modifier = Modifier
                .weight(1f)
                .padding(end = 16.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = title,
                color = if (focused) VelvetFg else VelvetFg.copy(alpha = 0.94f),
                fontSize = 14.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = subtitle,
                color = if (focused) VelvetSecondaryText else VelvetMuted,
                fontSize = 11.5.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (swatchColor != null) {
                Box(
                    modifier = Modifier
                        .size(12.dp)
                        .clip(CircleShape)
                        .background(swatchColor)
                        .border(1.dp, Color(0x66FFFFFF), CircleShape),
                )
            }
            Text(
                text = valueLabel,
                color = if (focused) VelvetFg else VelvetSecondaryText,
                fontSize = 13.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
            )
            Image(
                imageVector = VelvetIcons.ChevronRight,
                contentDescription = null,
                colorFilter = ColorFilter.tint(if (focused) VelvetFg else VelvetMuted),
                modifier = Modifier.size(15.dp),
            )
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun VelvetGlidingFocusScope.SettingsActionRow(
    key: String,
    title: String,
    subtitle: String,
    valueLabel: String,
    clampUp: Boolean = false,
    onClick: (FocusRequester) -> Unit,
) {
    SettingsPickerRow(
        key = key,
        title = title,
        subtitle = subtitle,
        valueLabel = valueLabel,
        clampUp = clampUp,
        onOpen = onClick,
    )
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun VelvetGlidingFocusScope.SettingsProfileRow(
    key: String,
    profile: TvProfile,
    clampUp: Boolean = false,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val shape = RoundedCornerShape(FocusCornerRadius)

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .glidingFocusTarget(key)
            .clampDpadUp(clampUp)
            .clip(shape)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 12.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            modifier = Modifier.weight(1f).padding(end = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            ProfileAvatarArtwork(
                avatarRes = profile.avatarRes,
                name = profile.name,
                bgHex = profile.avatarBgHex,
                modifier = Modifier
                    .size(40.dp)
                    .clip(RoundedCornerShape(FocusCornerRadius)),
            )
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = profile.name,
                    color = VelvetFg,
                    fontSize = 14.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = if (profile.isKids) "Kids profile · PG only" else "Active viewer profile",
                    color = if (focused) VelvetSecondaryText else VelvetMuted,
                    fontSize = 11.5.sp,
                    maxLines = 1,
                )
            }
        }
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text(
                text = "Switch / Manage",
                color = if (focused) VelvetFg else VelvetSecondaryText,
                fontSize = 13.sp,
                fontWeight = FontWeight.Medium,
            )
            Image(
                imageVector = VelvetIcons.ChevronRight,
                contentDescription = null,
                colorFilter = ColorFilter.tint(if (focused) VelvetFg else VelvetMuted),
                modifier = Modifier.size(15.dp),
            )
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun SettingsInfoRow(
    title: String,
    subtitle: String,
    badgeText: String,
    badgeDotColor: Color,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 14.dp, vertical = 12.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(
            modifier = Modifier.weight(1f).padding(end = 16.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = title,
                color = VelvetFg.copy(alpha = 0.90f),
                fontSize = 14.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
            )
            Text(
                text = subtitle,
                color = VelvetMuted,
                fontSize = 11.5.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(7.dp),
            modifier = Modifier
                .clip(RoundedCornerShape(FocusCornerRadius))
                .background(VelvetGlassChip)
                .padding(horizontal = 11.dp, vertical = 5.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(7.dp)
                    .clip(CircleShape)
                    .background(badgeDotColor),
            )
            Text(
                text = badgeText,
                color = VelvetFg,
                fontSize = 11.5.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
            )
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun SubtitleLivePreviewBanner(
    settings: TvSettings,
    previewLabel: String = "Subtitle Preview",
) {
    val fontFamily = when (settings.subFontStyle) {
        "serif" -> FontFamily.Serif
        "mono" -> FontFamily.Monospace
        else -> FontFamily.SansSerif
    }
    val fontWeight = when (settings.subFontStyle) {
        "bold_sans" -> FontWeight.Bold
        "rounded" -> FontWeight.Normal
        else -> FontWeight.Medium
    }
    val letterSpacing = if (settings.subFontStyle == "rounded") 0.35.sp else 0.sp
    val textColor = parseHexOrWhite(settings.subColor)
    val bgAlpha = (settings.subBgOpacity.coerceIn(0, 100) / 100f)
    val bottomAlignment = when (settings.subAlignment) {
        "left" -> Alignment.BottomStart
        "right" -> Alignment.BottomEnd
        else -> Alignment.BottomCenter
    }
    val textAlign = when (settings.subAlignment) {
        "left" -> TextAlign.Start
        "right" -> TextAlign.End
        else -> TextAlign.Center
    }
    val outlineBlur = (settings.subOutlineSize.coerceIn(0, 5) * 2.2f)
    val shadow = when (settings.subEdgeStyle) {
        "none" -> null
        "outline" -> if (outlineBlur > 0f) {
            Shadow(color = Color.Black, offset = Offset(0f, 0f), blurRadius = outlineBlur)
        } else {
            null
        }
        "raised" -> Shadow(color = Color(0xEE000000), offset = Offset(-1.5f, -1.5f), blurRadius = 2.5f)
        "depressed" -> Shadow(color = Color(0xCCFFFFFF), offset = Offset(1.2f, 1.2f), blurRadius = 2f)
        else -> Shadow(color = Color(0xDD000000), offset = Offset(1.5f, 2f), blurRadius = 4f)
    }
    val verticalMarginDp = (settings.subVerticalMargin.coerceIn(0, 90) * 0.32f).dp
    val syncLabel = when {
        settings.subtitleOffsetMs > 0 -> "Sync +${settings.subtitleOffsetMs} ms"
        settings.subtitleOffsetMs < 0 -> "Sync ${settings.subtitleOffsetMs} ms"
        else -> "Sync 0 ms"
    }

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(92.dp)
            .clip(RoundedCornerShape(FocusCornerRadius))
            .background(Color(0xFF0E0F14))
            .padding(horizontal = 18.dp, vertical = 10.dp),
    ) {
        Text(
            text = "${previewLabel.uppercase()} · $syncLabel",
            color = if (settings.subtitleOffsetMs == 0) VelvetMuted else VelvetFg,
            fontSize = 10.sp,
            fontWeight = FontWeight.SemiBold,
            letterSpacing = 0.8.sp,
            modifier = Modifier
                .align(Alignment.TopEnd)
                .clip(RoundedCornerShape(4.dp))
                .background(Color(0x44000000))
                .padding(horizontal = 6.dp, vertical = 2.dp),
        )
        Box(
            modifier = Modifier
                .align(bottomAlignment)
                .padding(bottom = verticalMarginDp)
                .clip(RoundedCornerShape(6.dp))
                .background(Color.Black.copy(alpha = bgAlpha))
                .padding(horizontal = 10.dp, vertical = 4.dp),
        ) {
            Text(
                text = "“Tonight’s feature is presented in 4K Dolby Vision.”",
                style = TextStyle(
                    color = textColor,
                    fontSize = (settings.subtitleFontSize.coerceIn(14, 36) * 0.72f).sp,
                    fontFamily = fontFamily,
                    fontWeight = fontWeight,
                    letterSpacing = letterSpacing,
                    textAlign = textAlign,
                    shadow = shadow,
                ),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun StorageSummaryBar(
    effectiveCapMb: Int,
    lowStorageMode: Boolean,
    breakdown: StorageBreakdown? = null,
) {
    val capLabel = if (effectiveCapMb >= 1024) "${effectiveCapMb / 1024} GB" else "$effectiveCapMb MB"
    val usedMb = breakdown?.let { (it.totalBytes / (1024.0 * 1024.0)) }
    val streamsMb = breakdown?.let { (it.streamsBytes / (1024.0 * 1024.0)) }
    val imagesMb = breakdown?.let { (it.imagesBytes / (1024.0 * 1024.0)) }
    val subtitleText = if (streamsMb != null && imagesMb != null) {
        "Streams %.1f MB · Images %.1f MB / %s".format(streamsMb, imagesMb, capLabel)
    } else if (lowStorageMode) {
        "$capLabel (Low-storage)"
    } else {
        "$capLabel cap"
    }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 14.dp, vertical = 6.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = "Rolling stream buffer",
                color = VelvetSecondaryText,
                fontSize = 12.sp,
                fontWeight = FontWeight.Medium,
            )
            Text(
                text = subtitleText,
                color = VelvetMuted,
                fontSize = 11.5.sp,
            )
        }
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(6.dp)
                .clip(RoundedCornerShape(999.dp))
                .background(VelvetGlassChip),
        ) {
            val fillFraction = if (usedMb != null) {
                (usedMb / effectiveCapMb.coerceAtLeast(1)).toFloat().coerceIn(0.04f, 1f)
            } else {
                (effectiveCapMb / 4096f).coerceIn(0.12f, 1f)
            }
            Box(
                modifier = Modifier
                    .fillMaxWidth(fillFraction)
                    .fillMaxHeight()
                    .clip(RoundedCornerShape(999.dp))
                    .background(Color(0xB8FFFFFF)),
            )
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class, ExperimentalComposeUiApi::class)
@Composable
private fun SettingsTextInputModal(
    spec: SettingsTextInputSpec,
    onTextInputFocusChanged: (Boolean) -> Unit,
    onDismiss: () -> Unit,
) {
    VelvetRegisterModalOverlay(visible = true)
    BackHandler { onDismiss() }

    var value by remember(spec) { mutableStateOf(spec.initialValue) }
    var fieldFocused by remember { mutableStateOf(false) }
    val saveFocus = remember { FocusRequester() }

    LaunchedEffect(spec) {
        withFrameNanos { }
        withFrameNanos { }
        runCatching { saveFocus.requestFocus() }
    }

    LaunchedEffect(fieldFocused) {
        onTextInputFocusChanged(fieldFocused)
    }

    DisposableEffect(Unit) {
        onDispose { onTextInputFocusChanged(false) }
    }

    Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier
            .fillMaxSize()
            .background(Color(0xB8000000))
            .padding(horizontal = TvSafeMarginX, vertical = TvSafeMarginY)
            .onPreviewKeyEvent { event ->
                val native = event.nativeKeyEvent
                if (native.action == KeyEvent.ACTION_DOWN) {
                    val isBack = native.keyCode == KeyEvent.KEYCODE_BACK ||
                        native.keyCode == KeyEvent.KEYCODE_ESCAPE ||
                        (native.keyCode == KeyEvent.KEYCODE_DEL && !fieldFocused)
                    if (isBack) {
                        onDismiss()
                        return@onPreviewKeyEvent true
                    }
                }
                false
            },
    ) {
        VelvetModalSurface(
            modifier = Modifier
                .width(500.dp)
                .focusGroup()
                .focusProperties { exit = { FocusRequester.Cancel } },
            shape = RoundedCornerShape(ModalRadius),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 24.dp, vertical = 20.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    Text(
                        text = spec.title,
                        color = VelvetFg,
                        fontSize = 18.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = spec.subtitle,
                        color = VelvetSecondaryText,
                        fontSize = 12.sp,
                    )
                }

                val fieldShape = RoundedCornerShape(FocusCornerRadius)
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(fieldShape)
                        .background(if (fieldFocused) VelvetFocusFill else VelvetGlassChip)
                        .then(
                            if (fieldFocused) {
                                Modifier.border(VelvetFocusBorderWidth, VelvetFocusRing, fieldShape)
                            } else {
                                Modifier
                            },
                        )
                        .padding(horizontal = 14.dp, vertical = 11.dp),
                ) {
                    BasicTextField(
                        value = value,
                        onValueChange = { value = it },
                        singleLine = true,
                        textStyle = TextStyle(color = VelvetFg, fontSize = 14.sp),
                        cursorBrush = SolidColor(VelvetFg),
                        modifier = Modifier
                            .fillMaxWidth()
                            .onFocusChanged { fieldFocused = it.isFocused },
                        decorationBox = { inner ->
                            if (value.isEmpty()) {
                                Text(spec.placeholder, color = VelvetFaint, fontSize = 14.sp)
                            }
                            inner()
                        },
                    )
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        val s = LocalTvStrings.current
                        VelvetSecondaryPill(label = s.profilesCancel, onClick = onDismiss)
                        if (spec.allowClear && value.isNotEmpty()) {
                            VelvetSecondaryPill(
                                label = s.settingsClear,
                                onClick = {
                                    spec.onSave("")
                                    onDismiss()
                                },
                            )
                        }
                    }
                    VelvetPrimaryPill(
                        label = LocalTvStrings.current.profilesSave,
                        modifier = Modifier.focusRequester(saveFocus),
                        onClick = {
                            spec.onSave(value)
                            onDismiss()
                        },
                    )
                }
            }
        }
    }
}

private fun optionLabel(
    options: List<VelvetPickerOption<String>>,
    value: String,
    fallback: String,
): String = options.firstOrNull { it.value.equals(value, ignoreCase = true) }?.label ?: fallback

private fun parseHexOrWhite(hex: String): Color = try {
    Color(android.graphics.Color.parseColor(hex))
} catch (_: Throwable) {
    VelvetFg
}

private fun parsePingLatencyMs(rawJson: String): Int? {
    val okMatch = Regex("\"ok\"\\s*:\\s*(true|false)", RegexOption.IGNORE_CASE).find(rawJson)
    if (okMatch?.groupValues?.getOrNull(1)?.equals("false", ignoreCase = true) == true) return null
    val msMatch = Regex("\"latency_?ms\"\\s*:\\s*(\\d+)", RegexOption.IGNORE_CASE).find(rawJson)
    return msMatch?.groupValues?.getOrNull(1)?.toIntOrNull()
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

private suspend fun checkLatestGitHubRelease(currentVersion: String): String = withContext(Dispatchers.IO) {
    runCatching {
        val conn = (URL("https://api.github.com/repos/vyrdez/velvet/releases/latest").openConnection() as HttpURLConnection).apply {
            connectTimeout = 5_000
            readTimeout = 6_000
            setRequestProperty("Accept", "application/vnd.github+json")
            setRequestProperty("User-Agent", "VelvetTV/$currentVersion")
        }
        val code = conn.responseCode
        val result = when {
            code == 404 -> "Up to date (v$currentVersion · no public release yet)."
            code !in 200..299 -> "Update check returned HTTP $code."
            else -> {
                val body = conn.inputStream.bufferedReader().use { it.readText() }
                val tag = Regex("\"tag_name\"\\s*:\\s*\"([^\"]+)\"").find(body)?.groupValues?.getOrNull(1)
                if (tag == null) {
                    "Up to date (v$currentVersion)."
                } else {
                    val normalized = tag.removePrefix("v").trim()
                    if (normalized == currentVersion) {
                        "Up to date (v$currentVersion)."
                    } else {
                        "Update available: $tag (current v$currentVersion)."
                    }
                }
            }
        }
        conn.disconnect()
        result
    }.getOrElse { "Update check unavailable offline." }
}

private suspend fun runQuickBandwidthProbe(): String = withContext(Dispatchers.IO) {
    runCatching {
        val start = System.nanoTime()
        val conn = (URL("https://speed.cloudflare.com/__down?bytes=524288").openConnection() as HttpURLConnection).apply {
            connectTimeout = 6_000
            readTimeout = 8_000
            instanceFollowRedirects = true
        }
        val bytes = conn.inputStream.use { it.readBytes().size }
        val elapsedSec = ((System.nanoTime() - start) / 1_000_000_000.0).coerceAtLeast(0.01)
        conn.disconnect()
        val mbps = (bytes * 8.0 / 1_000_000.0) / elapsedSec
        "Measured %.1f Mbps down".format(mbps)
    }.getOrElse { "Speed test unavailable offline" }
}
