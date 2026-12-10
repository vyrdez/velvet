package com.velvet.tv.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Search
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
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.foundation.lazy.grid.TvGridCells
import androidx.tv.foundation.lazy.grid.TvLazyVerticalGrid
import androidx.tv.foundation.lazy.grid.items
import androidx.tv.foundation.lazy.list.TvLazyRow
import androidx.tv.foundation.lazy.list.items
import androidx.tv.material3.Border
import androidx.tv.material3.Button
import androidx.tv.material3.ButtonDefaults
import androidx.tv.material3.ClickableSurfaceDefaults
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Icon
import androidx.tv.material3.MaterialTheme
import androidx.tv.material3.OutlinedButton
import androidx.tv.material3.Surface
import androidx.tv.material3.Text
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.MediaItem
import com.velvet.tv.theme.VelvetAccent
import com.velvet.tv.theme.VelvetCanvas
import com.velvet.tv.theme.VelvetElevated
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusBorderWidth
import com.velvet.tv.theme.VelvetGlassBorder
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetSurface
import kotlinx.coroutines.launch

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun SearchScreen(
    bridge: VelvetCoreBridge,
    onBack: () -> Unit,
    onOpenDetail: (mediaType: String, id: Long) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var query by remember { mutableStateOf("") }
    var results by remember { mutableStateOf<List<MediaItem>>(emptyList()) }
    var isSearching by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val searchInputRequester = remember { FocusRequester() }

    fun executeSearch(term: String) {
        val trimmed = term.trim()
        if (trimmed.isEmpty()) return
        query = trimmed
        scope.launch {
            isSearching = true
            error = null
            runCatching { bridge.searchMedia(trimmed) }
                .onSuccess { results = it }
                .onFailure { error = it.message ?: "Search failed" }
            isSearching = false
        }
    }

    LaunchedEffect(Unit) {
        runCatching { searchInputRequester.requestFocus() }
    }

    val quickTerms = listOf("Dune", "Interstellar", "Blade Runner", "Severance", "The Bear", "Oppenheimer")

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetCanvas)
            .padding(horizontal = 48.dp, vertical = 28.dp),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(16.dp),
            modifier = Modifier.fillMaxWidth(),
        ) {
            OutlinedButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = "Back")
                Spacer(Modifier.width(6.dp))
                Text("Back")
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .weight(1f)
                    .clip(RoundedCornerShape(12.dp))
                    .background(VelvetSurface)
                    .border(1.dp, VelvetGlassBorder, RoundedCornerShape(12.dp))
                    .padding(horizontal = 16.dp, vertical = 12.dp),
            ) {
                Icon(Icons.Rounded.Search, contentDescription = null, tint = VelvetMuted)
                Spacer(Modifier.width(10.dp))
                Box(modifier = Modifier.weight(1f)) {
                    if (query.isEmpty()) {
                        Text("Search 4K HDR movies & series...", color = VelvetFaint)
                    }
                    BasicTextField(
                        value = query,
                        onValueChange = { query = it },
                        singleLine = true,
                        cursorBrush = SolidColor(VelvetAccent),
                        textStyle = TextStyle(color = VelvetFg, fontSize = 16.sp),
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                        keyboardActions = KeyboardActions(onSearch = { executeSearch(query) }),
                        modifier = Modifier
                            .fillMaxWidth()
                            .focusRequester(searchInputRequester),
                    )
                }
            }

            Button(
                onClick = { executeSearch(query) },
                colors = ButtonDefaults.colors(
                    containerColor = VelvetAccent,
                    contentColor = VelvetCanvas,
                ),
            ) {
                Text("Search")
            }
        }

        Spacer(Modifier.height(16.dp))

        TvLazyRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            items(quickTerms) { chip ->
                Surface(
                    onClick = { executeSearch(chip) },
                    shape = ClickableSurfaceDefaults.shape(RoundedCornerShape(999.dp)),
                    colors = ClickableSurfaceDefaults.colors(
                        containerColor = VelvetSurface,
                        focusedContainerColor = VelvetElevated,
                    ),
                    border = ClickableSurfaceDefaults.border(
                        border = Border(BorderStroke(1.dp, VelvetGlassBorder), shape = RoundedCornerShape(999.dp)),
                        focusedBorder = Border(
                            BorderStroke(VelvetFocusBorderWidth, VelvetAccent),
                            shape = RoundedCornerShape(999.dp),
                        ),
                    ),
                ) {
                    Text(
                        text = chip,
                        style = MaterialTheme.typography.labelMedium,
                        color = VelvetFg,
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
                    )
                }
            }
        }

        Spacer(Modifier.height(22.dp))

        when {
            isSearching -> Text("Searching Velvet Core...", color = VelvetMuted)
            error != null -> Text(error.orEmpty(), color = VelvetMuted)
            results.isEmpty() -> Text("Use your remote or quick picks above to search.", color = VelvetFaint)
            else -> {
                TvLazyVerticalGrid(
                    columns = TvGridCells.Adaptive(minSize = 158.dp),
                    contentPadding = PaddingValues(bottom = 36.dp),
                    horizontalArrangement = Arrangement.spacedBy(18.dp),
                    verticalArrangement = Arrangement.spacedBy(22.dp),
                    modifier = Modifier.fillMaxSize(),
                ) {
                    items(results, key = { "${it.mediaType}_${it.id}" }) { item ->
                        PosterCard(
                            item = item,
                            onClick = { onOpenDetail(item.mediaType, item.id) },
                        )
                    }
                }
            }
        }
    }
}
