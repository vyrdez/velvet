package com.velvet.tv.ui.components

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.unit.dp

/**
 * Crisp 20x20 vector icons matching Velvet M11 OLED Cinema Design System.
 */
object VelvetIcons {

    private fun stroked(name: String, block: androidx.compose.ui.graphics.vector.ImageVector.Builder.() -> Unit): ImageVector =
        ImageVector.Builder(
            name = name,
            defaultWidth = 20.dp,
            defaultHeight = 20.dp,
            viewportWidth = 24f,
            viewportHeight = 24f,
        ).apply(block).build()

    // --- Left Rail Icons ---

    val Search: ImageVector by lazy {
        stroked("VelvetSearch") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 2f,
                strokeLineCap = StrokeCap.Round,
            ) {
                moveTo(11f, 4f)
                arcTo(7f, 7f, 0f, isMoreThanHalf = true, isPositiveArc = false, 11f, 18f)
                arcTo(7f, 7f, 0f, isMoreThanHalf = true, isPositiveArc = false, 11f, 4f)
                moveTo(16.2f, 16.2f)
                lineTo(20.5f, 20.5f)
            }
        }
    }

    val Home: ImageVector by lazy {
        stroked("VelvetHome") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 2f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(3f, 10.5f)
                lineTo(12f, 3f)
                lineTo(21f, 10.5f)
                moveTo(5.5f, 9.5f)
                lineTo(5.5f, 20f)
                lineTo(18.5f, 20f)
                lineTo(18.5f, 9.5f)
            }
        }
    }

    val Discover: ImageVector by lazy {
        stroked("VelvetDiscover") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(12f, 3f)
                arcTo(9f, 9f, 0f, isMoreThanHalf = true, isPositiveArc = false, 12f, 21f)
                arcTo(9f, 9f, 0f, isMoreThanHalf = true, isPositiveArc = false, 12f, 3f)
                moveTo(16.2f, 7.8f)
                lineTo(14f, 14f)
                lineTo(7.8f, 16.2f)
                lineTo(10f, 10f)
                close()
            }
        }
    }

    val NewPopular: ImageVector by lazy {
        stroked("VelvetNewPopular") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 2f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(13f, 2.5f)
                lineTo(5f, 13.5f)
                lineTo(11.5f, 13.5f)
                lineTo(10.5f, 21.5f)
                lineTo(19f, 10.5f)
                lineTo(12.5f, 10.5f)
                close()
            }
        }
    }

    val TvShows: ImageVector by lazy {
        stroked("VelvetTvShows") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(3.5f, 6f)
                lineTo(20.5f, 6f)
                lineTo(20.5f, 17f)
                lineTo(3.5f, 17f)
                close()
                moveTo(8f, 20.5f)
                lineTo(16f, 20.5f)
            }
        }
    }

    val Movies: ImageVector by lazy {
        stroked("VelvetMovies") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(3.5f, 5f)
                lineTo(20.5f, 5f)
                lineTo(20.5f, 19f)
                lineTo(3.5f, 19f)
                close()
                moveTo(8f, 5f)
                lineTo(8f, 19f)
                moveTo(16f, 5f)
                lineTo(16f, 19f)
                moveTo(3.5f, 10f)
                lineTo(8f, 10f)
                moveTo(3.5f, 14f)
                lineTo(8f, 14f)
                moveTo(16f, 10f)
                lineTo(20.5f, 10f)
                moveTo(16f, 14f)
                lineTo(20.5f, 14f)
            }
        }
    }

    /**
     * Minimal 3-piece cut stylized "A" vector for Anime.
     */
    val Anime: ImageVector by lazy {
        stroked("VelvetAnime") {
            // Left slanted leg
            path(fill = SolidColor(Color.White), pathFillType = PathFillType.NonZero) {
                moveTo(11.1f, 3.5f)
                lineTo(4.2f, 20.5f)
                lineTo(7.4f, 20.5f)
                lineTo(12.2f, 8.2f)
                close()
            }
            // Right slanted leg
            path(fill = SolidColor(Color.White), pathFillType = PathFillType.NonZero) {
                moveTo(12.9f, 3.5f)
                lineTo(11.8f, 8.2f)
                lineTo(16.6f, 20.5f)
                lineTo(19.8f, 20.5f)
                close()
            }
            // Diagonal cut crossbar
            path(fill = SolidColor(Color.White), pathFillType = PathFillType.NonZero) {
                moveTo(9.4f, 14.3f)
                lineTo(15.2f, 12.6f)
                lineTo(15.8f, 15.1f)
                lineTo(8.8f, 16.8f)
                close()
            }
        }
    }

    val MyList: ImageVector by lazy {
        stroked("VelvetMyList") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 2.2f,
                strokeLineCap = StrokeCap.Round,
            ) {
                moveTo(12f, 5f)
                lineTo(12f, 19f)
                moveTo(5f, 12f)
                lineTo(19f, 12f)
            }
        }
    }

    val Settings: ImageVector by lazy {
        stroked("VelvetSettings") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.8f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                // Center hole
                moveTo(12f, 9f)
                arcTo(3f, 3f, 0f, isMoreThanHalf = true, isPositiveArc = false, 12f, 15f)
                arcTo(3f, 3f, 0f, isMoreThanHalf = true, isPositiveArc = false, 12f, 9f)
                // 8-tooth rounded gear/cog outer profile
                moveTo(10.35f, 5.40f)
                lineTo(10.50f, 2.52f)
                lineTo(13.50f, 2.52f)
                lineTo(13.65f, 5.40f)
                lineTo(15.50f, 6.17f)
                lineTo(17.64f, 4.23f)
                lineTo(19.77f, 6.36f)
                lineTo(17.83f, 8.50f)
                lineTo(18.60f, 10.35f)
                lineTo(21.48f, 10.50f)
                lineTo(21.48f, 13.50f)
                lineTo(18.60f, 13.65f)
                lineTo(17.83f, 15.50f)
                lineTo(19.77f, 17.64f)
                lineTo(17.64f, 19.77f)
                lineTo(15.50f, 17.83f)
                lineTo(13.65f, 18.60f)
                lineTo(13.50f, 21.48f)
                lineTo(10.50f, 21.48f)
                lineTo(10.35f, 18.60f)
                lineTo(8.50f, 17.83f)
                lineTo(6.36f, 19.77f)
                lineTo(4.23f, 17.64f)
                lineTo(6.17f, 15.50f)
                lineTo(5.40f, 13.65f)
                lineTo(2.52f, 13.50f)
                lineTo(2.52f, 10.50f)
                lineTo(5.40f, 10.35f)
                lineTo(6.17f, 8.50f)
                lineTo(4.23f, 6.36f)
                lineTo(6.36f, 4.23f)
                lineTo(8.50f, 6.17f)
                close()
            }
        }
    }

    val Profile: ImageVector by lazy {
        stroked("VelvetProfile") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
            ) {
                moveTo(12f, 4.5f)
                arcTo(3.5f, 3.5f, 0f, isMoreThanHalf = true, isPositiveArc = false, 12f, 11.5f)
                arcTo(3.5f, 3.5f, 0f, isMoreThanHalf = true, isPositiveArc = false, 12f, 4.5f)
                moveTo(5f, 19.5f)
                quadTo(5f, 14f, 12f, 14f)
                quadTo(19f, 14f, 19f, 19.5f)
            }
        }
    }

    // --- Player & UI Icons ---

    val Play: ImageVector by lazy {
        stroked("VelvetPlay") {
            path(fill = SolidColor(Color.White)) {
                moveTo(7f, 4.5f)
                lineTo(19.5f, 12f)
                lineTo(7f, 19.5f)
                close()
            }
        }
    }

    val Pause: ImageVector by lazy {
        stroked("VelvetPause") {
            path(fill = SolidColor(Color.White)) {
                moveTo(6.5f, 4.5f)
                lineTo(10.5f, 4.5f)
                lineTo(10.5f, 19.5f)
                lineTo(6.5f, 19.5f)
                close()
                moveTo(13.5f, 4.5f)
                lineTo(17.5f, 4.5f)
                lineTo(17.5f, 19.5f)
                lineTo(13.5f, 19.5f)
                close()
            }
        }
    }

    val Check: ImageVector by lazy {
        stroked("VelvetCheck") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 2.2f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(4.5f, 12.5f)
                lineTo(9.5f, 17.5f)
                lineTo(19.5f, 7f)
            }
        }
    }

    val ArrowRight: ImageVector by lazy {
        stroked("VelvetArrowRight") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 2f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(5f, 12f)
                lineTo(19f, 12f)
                moveTo(13f, 6f)
                lineTo(19f, 12f)
                lineTo(13f, 18f)
            }
        }
    }

    val ArrowLeft: ImageVector by lazy {
        stroked("VelvetArrowLeft") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 2f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(19f, 12f)
                lineTo(5f, 12f)
                moveTo(11f, 6f)
                lineTo(5f, 12f)
                lineTo(11f, 18f)
            }
        }
    }

    val ChevronDown: ImageVector by lazy {
        stroked("VelvetChevronDown") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 2f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(6f, 9f)
                lineTo(12f, 15f)
                lineTo(18f, 9f)
            }
        }
    }

    val Subtitles: ImageVector by lazy {
        stroked("VelvetSubtitles") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(3.5f, 6f)
                lineTo(20.5f, 6f)
                lineTo(20.5f, 18f)
                lineTo(3.5f, 18f)
                close()
                moveTo(7f, 12f)
                lineTo(11f, 12f)
                moveTo(13.5f, 12f)
                lineTo(17f, 12f)
                moveTo(7f, 15f)
                lineTo(14f, 15f)
            }
        }
    }

    val Speed: ImageVector by lazy {
        stroked("VelvetSpeed") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
            ) {
                moveTo(4.5f, 17f)
                arcTo(8.5f, 8.5f, 0f, isMoreThanHalf = true, isPositiveArc = true, 19.5f, 17f)
                moveTo(12f, 14f)
                lineTo(16.2f, 9.8f)
            }
        }
    }

    val Quality: ImageVector by lazy {
        stroked("VelvetQuality") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
            ) {
                moveTo(4f, 7f)
                lineTo(20f, 7f)
                moveTo(4f, 12f)
                lineTo(20f, 12f)
                moveTo(4f, 17f)
                lineTo(20f, 17f)
            }
        }
    }

    val Volume: ImageVector by lazy {
        stroked("VelvetVolume") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(4f, 9.5f)
                lineTo(8.5f, 9.5f)
                lineTo(13.5f, 5.5f)
                lineTo(13.5f, 18.5f)
                lineTo(8.5f, 14.5f)
                lineTo(4f, 14.5f)
                close()
                moveTo(16.8f, 9f)
                quadTo(19f, 12f, 16.8f, 15f)
            }
        }
    }

    val Info: ImageVector by lazy {
        stroked("VelvetInfo") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
            ) {
                moveTo(12f, 3f)
                arcTo(9f, 9f, 0f, isMoreThanHalf = true, isPositiveArc = false, 12f, 21f)
                arcTo(9f, 9f, 0f, isMoreThanHalf = true, isPositiveArc = false, 12f, 3f)
                moveTo(12f, 11f)
                lineTo(12f, 16.5f)
                moveTo(12f, 7.5f)
                lineTo(12f, 8f)
            }
        }
    }

    val Close: ImageVector by lazy {
        stroked("VelvetClose") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 2.1f,
                strokeLineCap = StrokeCap.Round,
            ) {
                moveTo(6f, 6f)
                lineTo(18f, 18f)
                moveTo(18f, 6f)
                lineTo(6f, 18f)
            }
        }
    }

    val More: ImageVector by lazy {
        stroked("VelvetMore") {
            path(fill = SolidColor(Color.White)) {
                moveTo(6f, 12f)
                arcTo(1.6f, 1.6f, 0f, isMoreThanHalf = true, isPositiveArc = false, 6.01f, 12f)
                moveTo(12f, 12f)
                arcTo(1.6f, 1.6f, 0f, isMoreThanHalf = true, isPositiveArc = false, 12.01f, 12f)
                moveTo(18f, 12f)
                arcTo(1.6f, 1.6f, 0f, isMoreThanHalf = true, isPositiveArc = false, 18.01f, 12f)
            }
        }
    }

    val Star: ImageVector by lazy {
        stroked("VelvetStar") {
            path(fill = SolidColor(Color.White)) {
                moveTo(12f, 2.8f)
                lineTo(14.8f, 8.6f)
                lineTo(21.2f, 9.5f)
                lineTo(16.6f, 14f)
                lineTo(17.7f, 20.4f)
                lineTo(12f, 17.4f)
                lineTo(6.3f, 20.4f)
                lineTo(7.4f, 14f)
                lineTo(2.8f, 9.5f)
                lineTo(9.2f, 8.6f)
                close()
            }
        }
    }

    val Replay10: ImageVector by lazy {
        stroked("VelvetReplay10") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(12f, 5f)
                arcTo(7f, 7f, 0f, isMoreThanHalf = true, isPositiveArc = true, 5.4f, 14.3f)
                moveTo(12f, 5f)
                lineTo(8.5f, 5f)
                moveTo(12f, 5f)
                lineTo(9.8f, 2.4f)
                moveTo(12f, 5f)
                lineTo(9.8f, 7.6f)
            }
        }
    }

    val Forward10: ImageVector by lazy {
        stroked("VelvetForward10") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(12f, 5f)
                arcTo(7f, 7f, 0f, isMoreThanHalf = true, isPositiveArc = false, 18.6f, 14.3f)
                moveTo(12f, 5f)
                lineTo(15.5f, 5f)
                moveTo(12f, 5f)
                lineTo(14.2f, 2.4f)
                moveTo(12f, 5f)
                lineTo(14.2f, 7.6f)
            }
        }
    }

    val Sources: ImageVector by lazy {
        stroked("VelvetSources") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(12f, 3.5f)
                lineTo(20.5f, 8f)
                lineTo(12f, 12.5f)
                lineTo(3.5f, 8f)
                close()
                moveTo(3.5f, 12f)
                lineTo(12f, 16.5f)
                lineTo(20.5f, 12f)
                moveTo(3.5f, 16f)
                lineTo(12f, 20.5f)
                lineTo(20.5f, 16f)
            }
        }
    }

    val VolumeMute: ImageVector by lazy {
        stroked("VelvetVolumeMute") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(4f, 9.5f)
                lineTo(8.5f, 9.5f)
                lineTo(13.5f, 5.5f)
                lineTo(13.5f, 18.5f)
                lineTo(8.5f, 14.5f)
                lineTo(4f, 14.5f)
                close()
                moveTo(16.5f, 9.5f)
                lineTo(21f, 14f)
                moveTo(21f, 9.5f)
                lineTo(16.5f, 14f)
            }
        }
    }

    val SkipNext: ImageVector by lazy {
        stroked("VelvetSkipNext") {
            path(fill = SolidColor(Color.White)) {
                moveTo(5.5f, 5.5f)
                lineTo(14.5f, 12f)
                lineTo(5.5f, 18.5f)
                close()
            }
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 2.2f,
                strokeLineCap = StrokeCap.Round,
            ) {
                moveTo(17.5f, 6f)
                lineTo(17.5f, 18f)
            }
        }
    }

    val ChevronRight: ImageVector by lazy {
        stroked("VelvetChevronRight") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 2f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(9f, 6f)
                lineTo(15f, 12f)
                lineTo(9f, 18f)
            }
        }
    }

    val ThumbUp: ImageVector by lazy {
        stroked("VelvetThumbUp") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(7f, 10.5f)
                lineTo(11f, 3.8f)
                quadTo(12.2f, 3.8f, 12.6f, 5.2f)
                lineTo(12.2f, 9.5f)
                lineTo(18.2f, 9.5f)
                quadTo(20f, 9.5f, 19.7f, 11.4f)
                lineTo(18.5f, 18.2f)
                quadTo(18.2f, 19.8f, 16.5f, 19.8f)
                lineTo(7f, 19.8f)
                close()
                moveTo(4f, 10.5f)
                lineTo(7f, 10.5f)
                lineTo(7f, 19.8f)
                lineTo(4f, 19.8f)
                close()
            }
        }
    }

    val ThumbDown: ImageVector by lazy {
        stroked("VelvetThumbDown") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(7f, 13.5f)
                lineTo(11f, 20.2f)
                quadTo(12.2f, 20.2f, 12.6f, 18.8f)
                lineTo(12.2f, 14.5f)
                lineTo(18.2f, 14.5f)
                quadTo(20f, 14.5f, 19.7f, 12.6f)
                lineTo(18.5f, 5.8f)
                quadTo(18.2f, 4.2f, 16.5f, 4.2f)
                lineTo(7f, 4.2f)
                close()
                moveTo(4f, 4.2f)
                lineTo(7f, 4.2f)
                lineTo(7f, 13.5f)
                lineTo(4f, 13.5f)
                close()
            }
        }
    }

    val Heart: ImageVector by lazy {
        stroked("VelvetHeart") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(12f, 20f)
                lineTo(4.6f, 12.8f)
                arcTo(4.6f, 4.6f, 0f, isMoreThanHalf = false, isPositiveArc = true, 11.2f, 6.4f)
                lineTo(12f, 7.3f)
                lineTo(12.8f, 6.4f)
                arcTo(4.6f, 4.6f, 0f, isMoreThanHalf = false, isPositiveArc = true, 19.4f, 12.8f)
                close()
            }
        }
    }

    val Refresh: ImageVector by lazy {
        stroked("VelvetRefresh") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(19.5f, 12f)
                arcTo(7.5f, 7.5f, 0f, isMoreThanHalf = true, isPositiveArc = true, 17.3f, 6.7f)
                moveTo(17.5f, 3.5f)
                lineTo(17.5f, 7f)
                lineTo(14f, 7f)
            }
        }
    }

    val Trash: ImageVector by lazy {
        stroked("VelvetTrash") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(4.5f, 6.5f)
                lineTo(19.5f, 6.5f)
                moveTo(9f, 6.5f)
                lineTo(9.8f, 4.2f)
                lineTo(14.2f, 4.2f)
                lineTo(15f, 6.5f)
                moveTo(6.5f, 6.5f)
                lineTo(7.5f, 19.8f)
                lineTo(16.5f, 19.8f)
                lineTo(17.5f, 6.5f)
                moveTo(10.2f, 10.2f)
                lineTo(10.2f, 16.5f)
                moveTo(13.8f, 10.2f)
                lineTo(13.8f, 16.5f)
            }
        }
    }

    val Lock: ImageVector by lazy {
        stroked("VelvetLock") {
            path(
                fill = null,
                stroke = SolidColor(Color.White),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(6f, 10.5f)
                lineTo(18f, 10.5f)
                lineTo(18f, 19.5f)
                lineTo(6f, 19.5f)
                close()
                moveTo(8.5f, 10.5f)
                lineTo(8.5f, 7.5f)
                arcTo(3.5f, 3.5f, 0f, isMoreThanHalf = false, isPositiveArc = true, 15.5f, 7.5f)
                lineTo(15.5f, 10.5f)
            }
        }
    }
}
