package com.velvet.tv

import com.velvet.tv.model.EpisodeItem
import com.velvet.tv.model.MediaDetail
import com.velvet.tv.ui.TvBrowseFeedCache
import com.velvet.tv.ui.applyAnimeSeasonSelection
import com.velvet.tv.ui.applyAnimeYearSelection
import com.velvet.tv.ui.buildAnimeYearOptions
import com.velvet.tv.ui.currentAnimeYear
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class M116UnitTests {

    @After
    fun tearDown() {
        TvBrowseFeedCache.clear()
    }

    @Test
    fun isFullBleedHeroRoute_matchesExpectedRoutes() {
        assertTrue(TvRoutes.isFullBleedHeroRoute(TvRoutes.HOME))
        assertTrue(TvRoutes.isFullBleedHeroRoute(TvRoutes.DISCOVER))
        assertTrue(TvRoutes.isFullBleedHeroRoute(TvRoutes.NEW_POPULAR))
        assertTrue(TvRoutes.isFullBleedHeroRoute(TvRoutes.TV_SHOWS))
        assertTrue(TvRoutes.isFullBleedHeroRoute(TvRoutes.MOVIES))
        assertTrue(TvRoutes.isFullBleedHeroRoute(TvRoutes.ANIME))
        assertTrue(TvRoutes.isFullBleedHeroRoute(TvRoutes.DETAIL))
        assertTrue(TvRoutes.isFullBleedHeroRoute(TvRoutes.detail("tv", 12345L)))
        assertTrue(TvRoutes.isFullBleedHeroRoute(TvRoutes.detail("movie", 67890L)))

        assertFalse(TvRoutes.isFullBleedHeroRoute(TvRoutes.MY_LIST))
        assertFalse(TvRoutes.isFullBleedHeroRoute(TvRoutes.SEARCH))
        assertFalse(TvRoutes.isFullBleedHeroRoute(TvRoutes.SETTINGS))
        assertFalse(TvRoutes.isFullBleedHeroRoute(TvRoutes.PLAYER))
        assertFalse(TvRoutes.isFullBleedHeroRoute(TvRoutes.SOURCE_CHOOSER))
        assertFalse(TvRoutes.isFullBleedHeroRoute(TvRoutes.PROFILES))
        assertFalse(TvRoutes.isFullBleedHeroRoute(TvRoutes.CHOOSE_AVATAR))
        assertFalse(TvRoutes.isFullBleedHeroRoute(null))
    }

    @Test
    fun currentAnimeYear_advancesInOctober() {
        assertEquals(2027, currentAnimeYear(year = 2027, month1Based = 1))
        assertEquals(2027, currentAnimeYear(year = 2027, month1Based = 9))
        assertEquals(2028, currentAnimeYear(year = 2027, month1Based = 10))
        assertEquals(2028, currentAnimeYear(year = 2027, month1Based = 12))
    }

    @Test
    fun buildAnimeYearOptions_listsAllYearsThenDescendingRange() {
        val options = buildAnimeYearOptions(maxYear = 2027, minYear = 2000)
        assertEquals(29, options.size)
        assertNull(options.first().value)
        assertEquals("All Years", options.first().label)
        assertEquals(2027, options[1].value)
        assertEquals("2027", options[1].label)
        assertEquals(2000, options.last().value)
        assertEquals("2000", options.last().label)
    }

    @Test
    fun applyAnimeSeasonSelection_autoSelectsLatestYearWhenNull() {
        assertEquals("winter" to 2027, applyAnimeSeasonSelection("winter", currentYear = null, latestYear = 2027))
        assertEquals("fall" to 2024, applyAnimeSeasonSelection("fall", currentYear = 2024, latestYear = 2027))
        assertEquals("all" to null, applyAnimeSeasonSelection("all", currentYear = null, latestYear = 2027))
        assertEquals("all" to 2025, applyAnimeSeasonSelection("all", currentYear = 2025, latestYear = 2027))
    }

    @Test
    fun applyAnimeYearSelection_resetsSeasonWhenYearCleared() {
        assertEquals("all" to null, applyAnimeYearSelection(year = null, currentSeason = "winter"))
        assertEquals("spring" to 2026, applyAnimeYearSelection(year = 2026, currentSeason = "spring"))
        assertEquals("all" to 2027, applyAnimeYearSelection(year = 2027, currentSeason = "all"))
    }

    @Test
    fun feedCache_detailLruEvictsOldestAt32AndTouchesOnGet() {
        TvBrowseFeedCache.clear()
        for (i in 1..32) {
            TvBrowseFeedCache.putDetail("movie:$i", fakeDetail(i.toLong()))
        }
        // Touch movie:1 so movie:2 becomes the least recently used entry.
        assertNotNull(TvBrowseFeedCache.getDetail("movie:1"))

        TvBrowseFeedCache.putDetail("movie:33", fakeDetail(33L))
        assertNotNull(TvBrowseFeedCache.getDetail("movie:1"))
        assertNull(TvBrowseFeedCache.getDetail("movie:2"))
        assertNotNull(TvBrowseFeedCache.getDetail("movie:33"))

        TvBrowseFeedCache.clear()
        assertNull(TvBrowseFeedCache.getDetail("movie:1"))
        assertNull(TvBrowseFeedCache.getDetail("movie:33"))
    }

    @Test
    fun feedCache_episodesLruEvictsOldestAt48AndTouchesOnGet() {
        TvBrowseFeedCache.clear()
        for (i in 1..48) {
            TvBrowseFeedCache.putEpisodes("tv:$i:1", fakeEpisodes(i))
        }
        // Touch tv:1:1 so tv:2:1 becomes the least recently used entry.
        assertNotNull(TvBrowseFeedCache.getEpisodes("tv:1:1"))

        TvBrowseFeedCache.putEpisodes("tv:49:1", fakeEpisodes(49))
        assertNotNull(TvBrowseFeedCache.getEpisodes("tv:1:1"))
        assertNull(TvBrowseFeedCache.getEpisodes("tv:2:1"))
        assertNotNull(TvBrowseFeedCache.getEpisodes("tv:49:1"))

        TvBrowseFeedCache.clear()
        assertNull(TvBrowseFeedCache.getEpisodes("tv:1:1"))
        assertNull(TvBrowseFeedCache.getEpisodes("tv:49:1"))
    }

    private fun fakeDetail(id: Long): MediaDetail = MediaDetail(
        id = id,
        mediaType = "movie",
        title = "Title $id",
    )

    private fun fakeEpisodes(showIdx: Int): List<EpisodeItem> = listOf(
        EpisodeItem(episodeNumber = 1, seasonNumber = 1, name = "Ep 1 of $showIdx"),
    )
}
