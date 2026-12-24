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
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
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
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.foundation.lazy.list.TvLazyColumn
import androidx.tv.foundation.lazy.list.items
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import coil.compose.AsyncImage
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.DiscoverGenre
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.CardRadius
import com.velvet.tv.theme.PillRadius
import com.velvet.tv.theme.VelvetElevated
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusBorderWidth
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.ui.components.VelvetRemoteHintBar
import java.util.Locale

private val DiscoverGenres = listOf(
    DiscoverGenre(28, "Action"),
    DiscoverGenre(18, "Drama"),
    DiscoverGenre(878, "Sci-Fi"),
    DiscoverGenre(53, "Thriller"),
    DiscoverGenre(35, "Comedy"),
    DiscoverGenre(27, "Horror"),
    DiscoverGenre(10749, "Romance"),
    DiscoverGenre(14, "Fantasy"),
)

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun DiscoverScreen(
    bridge: VelvetCoreBridge,
    activeProfile: TvProfile? = null,
    onSelectTab: (TvNavTab) -> Unit = {},
    onExpandNav: () -> Unit = {},
    onOpenDetail: (mediaType: String, id: Long) -> Unit,
    onContextMenu: (item: MediaItem, isContinueWatching: Boolean) -> Unit = { _, _ -> },
) {
    val localCountry = remember {
        val code = Locale.getDefault().country.uppercase(Locale.ROOT)
        val name = Locale.getDefault().displayCountry
        if (code.length == 2 && code !in setOf("KR", "JP") && name.isNotBlank()) {
            name to code
        } else {
            "Indonesian" to "ID"
        }
    }
    val regionTabs = remember(localCountry) {
        listOf(
            "All" to "all",
            "Korean" to "korean",
            "Japanese" to "japanese",
            "Asian" to "asian",
            localCountry.first to localCountry.second,
        )
    }

    var selectedRegionIdx by remember { mutableIntStateOf(0) }
    var selectedGenreId by remember { mutableStateOf<Int?>(null) }

    var filteredItems by remember { mutableStateOf<List<MediaItem>>(emptyList()) }
    var koreanItems by remember { mutableStateOf<List<MediaItem>>(emptyList()) }
    var japaneseItems by remember { mutableStateOf<List<MediaItem>>(emptyList()) }
    var asianItems by remember { mutableStateOf<List<MediaItem>>(emptyList()) }
    var isLoading by remember { mutableStateOf(true) }
    val firstTileRequester = remember { FocusRequester() }

    val activeRegion = regionTabs[selectedRegionIdx].second

    LaunchedEffect(activeRegion, selectedGenreId) {
        isLoading = true
        runCatching {
            val primary = bridge.getDiscoverFeed(genreId = selectedGenreId, region = activeRegion)
            val kr = bridge.getDiscoverFeed(genreId = selectedGenreId, region = "korean")
            val jp = bridge.getDiscoverFeed(genreId = selectedGenreId, region = "japanese")
            val asian = bridge.getDiscoverFeed(genreId = selectedGenreId, region = "asian")
            listOf(primary, kr, jp, asian)
        }.onSuccess { lists ->
            filteredItems = lists[0]
            koreanItems = lists[1]
            japaneseItems = lists[2]
            asianItems = lists[3]
        }
        isLoading = false
    }

    LaunchedEffect(Unit) {
        runCatching { firstTileRequester.requestFocus() }
    }

    val tileBackdrops = remember(filteredItems, koreanItems, japaneseItems, asianItems) {
        (filteredItems + koreanItems + japaneseItems + asianItems)
            .mapNotNull { it.backdropUrl ?: it.posterUrl }
            .distinct()
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack),
    ) {
        TvLazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(top = 30.dp, bottom = 52.dp),
            verticalArrangement = Arrangement.spacedBy(22.dp),
        ) {
            item(key = "discover_header") {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(start = 82.dp, end = 48.dp),
                ) {
                    Text(
                        text = "Discover",
                        color = VelvetFg,
                        fontSize = 30.sp,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = (-0.5).sp,
                    )
                    Spacer(Modifier.height(12.dp))
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(22.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        regionTabs.forEachIndexed { idx, (label, _) ->
                            val isSelected = idx == selectedRegionIdx
                            val interaction = remember { MutableInteractionSource() }
                            val focused by interaction.collectIsFocusedAsState()
                            Column(
                                horizontalAlignment = Alignment.CenterHorizontally,
                                modifier = Modifier
                                    .clip(RoundedCornerShape(4.dp))
                                    .then(
                                        if (focused) Modifier.border(1.5.dp, VelvetFg.copy(alpha = 0.85f), RoundedCornerShape(4.dp))
                                        else Modifier
                                    )
                                    .focusable(interactionSource = interaction)
                                    .clickable(interactionSource = interaction, indication = null) { selectedRegionIdx = idx }
                                    .padding(horizontal = 4.dp, vertical = 4.dp),
                            ) {
                                Text(
                                    text = label,
                                    color = if (isSelected || focused) VelvetFg else VelvetMuted,
                                    fontSize = 14.sp,
                                    fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Normal,
                                )
                                Spacer(Modifier.height(4.dp))
                                Box(
                                    modifier = Modifier
                                        .width(28.dp)
                                        .height(2.5.dp)
                                        .clip(RoundedCornerShape(PillRadius))
                                        .background(if (isSelected) VelvetRed else Color.Transparent),
                                )
                            }
                        }
                    }

                    Spacer(Modifier.height(18.dp))

                    // 2×4 genre tiles matching tv-discover.png
                    val rows = DiscoverGenres.chunked(4)
                    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        rows.forEachIndexed { rIdx, rowGenres ->
                            Row(
                                horizontalArrangement = Arrangement.spacedBy(12.dp),
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                rowGenres.forEachIndexed { cIdx, genre ->
                                    val globalIdx = rIdx * 4 + cIdx
                                    val img = tileBackdrops.getOrNull(globalIdx)
                                    val isSelected = selectedGenreId == genre.id
                                    GenreTileCard(
                                        genre = genre,
                                        imageUrl = img,
                                        isSelected = isSelected,
                                        onClick = {
                                            selectedGenreId = if (isSelected) null else genre.id
                                        },
                                        modifier = Modifier
                                            .weight(1f)
                                            .then(
                                                if (globalIdx == 0) Modifier.focusRequester(firstTileRequester)
                                                else Modifier
                                            ),
                                    )
                                }
                            }
                        }
                    }
                }
            }

            if (isLoading) {
                item(key = "discover_loading") {
                    Text(
                        text = "Loading curated rows...",
                        color = VelvetMuted,
                        fontSize = 13.sp,
                        modifier = Modifier.padding(start = 82.dp),
                    )
                }
            } else {
                val activeGenreName = DiscoverGenres.firstOrNull { it.id == selectedGenreId }?.name
                val contentRows = buildList {
                    if (activeGenreName != null && filteredItems.isNotEmpty()) {
                        add("${regionTabs[selectedRegionIdx].first} · $activeGenreName" to filteredItems)
                    } else if (activeRegion != "all" && filteredItems.isNotEmpty()) {
                        add("${regionTabs[selectedRegionIdx].first} Picks" to filteredItems)
                    }
                    if (koreanItems.isNotEmpty()) add("Korean Series" to koreanItems)
                    if (japaneseItems.isNotEmpty()) add("Japanese Series" to japaneseItems)
                    if (asianItems.isNotEmpty()) add("Asian Series" to asianItems)
                }

                items(contentRows, key = { it.first }) { (title, rowItems) ->
                    MediaPosterRail(
                        title = title,
                        items = rowItems,
                        onItemClick = { onOpenDetail(it.mediaType, it.id) },
                        onItemLongClick = { onContextMenu(it, false) },
                        onEdgeLeft = onExpandNav,
                    )
                }
            }
        }

        TvLeftRail(
            activeTab = TvNavTab.Discover,
            activeProfile = activeProfile,
            onSelectTab = onSelectTab,
            onExpandNav = onExpandNav,
            modifier = Modifier.align(Alignment.CenterStart),
        )

        Box(
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .padding(end = 34.dp, bottom = 8.dp),
        ) {
            VelvetRemoteHintBar(
                hints = VelvetRemoteHintDefaults,
                modifier = Modifier.width(340.dp),
            )
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun GenreTileCard(
    genre: DiscoverGenre,
    imageUrl: String?,
    isSelected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val shape = RoundedCornerShape(CardRadius + 2.dp)

    Box(
        modifier = modifier
            .height(94.dp)
            .clip(shape)
            .background(VelvetElevated)
            .then(
                when {
                    focused -> Modifier.border(VelvetFocusBorderWidth, VelvetFg, shape)
                    isSelected -> Modifier.border(1.5.dp, VelvetRed, shape)
                    else -> Modifier
                },
            )
            .focusable(interactionSource = interaction)
            .clickable(interactionSource = interaction, indication = null, onClick = onClick),
    ) {
        if (!imageUrl.isNullOrBlank()) {
            AsyncImage(
                model = imageUrl,
                contentDescription = genre.name,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        }
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        colorStops = arrayOf(
                            0.0f to Color.Black.copy(alpha = 0.25f),
                            1.0f to Color.Black.copy(alpha = 0.82f),
                        ),
                    ),
                ),
        )
        Text(
            text = genre.name,
            color = VelvetFg,
            fontSize = 15.sp,
            fontWeight = FontWeight.Bold,
            modifier = Modifier
                .align(Alignment.BottomStart)
                .padding(horizontal = 12.dp, vertical = 10.dp),
        )
    }
}
