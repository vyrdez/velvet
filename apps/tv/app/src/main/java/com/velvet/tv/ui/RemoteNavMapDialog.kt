package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.theme.ModalRadius
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetGlassChip
import com.velvet.tv.theme.VelvetGlassSubtle
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.ui.components.VelvetModalSurface
import com.velvet.tv.ui.components.VelvetPrimaryPill

private data class NavSection(
    val title: String,
    val mappings: List<Pair<String, String>>,
)

private val RemoteNavSections = listOf(
    NavSection(
        title = "Home & Discovery",
        mappings = listOf(
            "D-Pad" to "Move between cards & rails",
            "Left edge" to "Open navigation rail / sidebar",
            "OK" to "Open title detail",
            "Hold OK" to "Open context menu",
            "Back" to "Return to Home or exit",
        ),
    ),
    NavSection(
        title = "Detail",
        mappings = listOf(
            "D-Pad" to "Switch buttons, episodes & More Like This",
            "OK" to "Play, toggle My List, or select episode",
            "Hold OK" to "Episode / card context menu",
            "Back" to "Return to previous screen",
        ),
    ),
    NavSection(
        title = "Player",
        mappings = listOf(
            "Left / Right" to "Seek backward / forward",
            "Up / Down" to "Show or navigate OSD controls",
            "OK" to "Play / Pause or activate control",
            "Back" to "Close popover first, then exit player",
        ),
    ),
    NavSection(
        title = "Context Menu",
        mappings = listOf(
            "Up / Down" to "Move between menu actions",
            "OK" to "Run selected action",
            "Back" to "Cancel & close menu",
        ),
    ),
)

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun RemoteNavMapDialog(
    onDismiss: () -> Unit,
) {
    val closeFocus = remember { FocusRequester() }
    var visible by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) {
        visible = true
        runCatching { closeFocus.requestFocus() }
    }

    val scrimAlpha by animateFloatAsState(
        targetValue = if (visible) 1f else 0f,
        animationSpec = tween(180, easing = VelvetEaseOut),
        label = "navMapScrim",
    )
    val panelScale by animateFloatAsState(
        targetValue = if (visible) 1f else 0.95f,
        animationSpec = tween(200, easing = VelvetEaseOut),
        label = "navMapScale",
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
                .width(860.dp)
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
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column {
                        Text(
                            text = "Remote Navigation Map",
                            color = VelvetFg,
                            fontSize = 24.sp,
                            fontWeight = FontWeight.Bold,
                        )
                        Spacer(Modifier.height(2.dp))
                        Text(
                            text = "D-pad, OK, Hold OK, and Back controls across Velvet TV.",
                            color = VelvetMuted,
                            fontSize = 13.sp,
                        )
                    }
                    VelvetPrimaryPill(
                        label = "Done",
                        onClick = onDismiss,
                        modifier = Modifier.focusRequester(closeFocus),
                    )
                }

                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    RemoteNavSections.chunked(2).forEach { pair ->
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            pair.forEach { section ->
                                NavMapCard(
                                    section = section,
                                    modifier = Modifier.weight(1f),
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
private fun NavMapCard(
    section: NavSection,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(14.dp))
            .background(VelvetGlassSubtle)
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            text = section.title,
            color = VelvetFg,
            fontSize = 15.sp,
            fontWeight = FontWeight.SemiBold,
        )
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(1.dp)
                .background(Color(0x0FFFFFFF)),
        )
        section.mappings.forEach { (key, desc) ->
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    modifier = Modifier
                        .width(92.dp)
                        .clip(RoundedCornerShape(6.dp))
                        .background(VelvetGlassChip)
                        .padding(horizontal = 8.dp, vertical = 4.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = key,
                        color = VelvetFg,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                    )
                }
                Text(
                    text = desc,
                    color = VelvetMuted,
                    fontSize = 12.sp,
                    modifier = Modifier.weight(1f),
                )
            }
        }
    }
}
