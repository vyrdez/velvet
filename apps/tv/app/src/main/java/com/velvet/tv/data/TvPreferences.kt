package com.velvet.tv.data

import android.content.Context
import android.content.SharedPreferences
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvProfile
import com.velvet.tv.model.TvSettings
import com.velvet.tv.model.UserReaction
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.security.MessageDigest
import java.util.UUID

@Serializable
data class ContinueWatchingEntry(
    val item: MediaItem,
    val positionMs: Long = 0L,
    val durationMs: Long = 0L,
    val season: Int? = null,
    val episode: Int? = null,
    val updatedAtMs: Long = System.currentTimeMillis(),
) {
    val progressFraction: Float
        get() = if (durationMs > 0L) (positionMs.toFloat() / durationMs.toFloat()).coerceIn(0f, 1f) else 0f
}

/**
 * Local SharedPreferences JSON store for Android TV profiles, My List,
 * Continue Watching history, watched flags, and cache/playback settings.
 * No offline downloads on TV.
 */
class TvPreferences(context: Context) {
    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    private val json = Json {
        ignoreUnknownKeys = true
        isLenient = true
        coerceInputValues = true
    }

    // --- Profiles (max 5) ---

    @Synchronized
    fun getProfiles(): List<TvProfile> {
        val raw = prefs.getString(KEY_PROFILES, null)
        val parsed = raw?.let { runCatching { json.decodeFromString<List<TvProfile>>(it) }.getOrNull() }
        if (!parsed.isNullOrEmpty()) return parsed.take(MAX_PROFILES)
        val default = listOf(defaultProfile())
        saveProfiles(default)
        return default
    }

    @Synchronized
    fun getActiveProfileId(): String {
        val profiles = getProfiles()
        val stored = prefs.getString(KEY_ACTIVE_PROFILE_ID, null)
        if (stored != null && profiles.any { it.id == stored }) return stored
        val fallback = profiles.first().id
        prefs.edit().putString(KEY_ACTIVE_PROFILE_ID, fallback).apply()
        return fallback
    }

    @Synchronized
    fun getActiveProfile(): TvProfile {
        val profiles = getProfiles()
        val activeId = getActiveProfileId()
        return profiles.firstOrNull { it.id == activeId } ?: profiles.first()
    }

    @Synchronized
    fun setActiveProfile(profileId: String): Boolean {
        if (getProfiles().none { it.id == profileId }) return false
        prefs.edit().putString(KEY_ACTIVE_PROFILE_ID, profileId).apply()
        return true
    }

    @Synchronized
    fun addProfile(
        name: String,
        avatarRes: String = "avatar_1",
        avatarBgHex: Long = 0xFF1F2937L,
        isKids: Boolean = false,
        pinHash: String? = null,
    ): TvProfile? {
        val current = getProfiles().toMutableList()
        if (current.size >= MAX_PROFILES) return null
        val profile = TvProfile(
            id = UUID.randomUUID().toString(),
            name = name.trim().ifBlank { "Profile ${current.size + 1}" },
            avatarRes = avatarRes,
            avatarBgHex = avatarBgHex,
            isKids = isKids,
            pinHash = pinHash,
        )
        current.add(profile)
        saveProfiles(current)
        return profile
    }

    @Synchronized
    fun updateProfile(profile: TvProfile): Boolean {
        val current = getProfiles().toMutableList()
        val idx = current.indexOfFirst { it.id == profile.id }
        if (idx < 0) return false
        current[idx] = profile.copy(name = profile.name.trim().ifBlank { current[idx].name })
        saveProfiles(current)
        return true
    }

    @Synchronized
    fun deleteProfile(profileId: String): Boolean {
        val current = getProfiles().toMutableList()
        if (current.size <= 1) return false
        val removed = current.removeAll { it.id == profileId }
        if (!removed) return false
        saveProfiles(current)
        val editor = prefs.edit()
            .remove(myListKey(profileId))
            .remove(continueWatchingKey(profileId))
            .remove(watchedKey(profileId))
            .remove(ratingsKey(profileId))
        if (prefs.getString(KEY_ACTIVE_PROFILE_ID, null) == profileId) {
            editor.putString(KEY_ACTIVE_PROFILE_ID, current.first().id)
        }
        editor.apply()
        return true
    }

    // --- My List (per profile) ---

    @Synchronized
    fun getMyList(profileId: String = getActiveProfileId()): List<MediaItem> =
        readJsonList(myListKey(profileId))

    @Synchronized
    fun isInMyList(
        mediaType: String,
        id: Long,
        profileId: String = getActiveProfileId(),
    ): Boolean = getMyList(profileId).any { it.mediaType == mediaType && it.id == id }

    /**
     * Toggles [item] in the profile's My List.
     * Returns true if the item is now IN My List, false if removed.
     */
    @Synchronized
    fun toggleMyList(
        item: MediaItem,
        profileId: String = getActiveProfileId(),
    ): Boolean {
        val list = getMyList(profileId).toMutableList()
        val existingIdx = list.indexOfFirst { it.mediaType == item.mediaType && it.id == item.id }
        val added = if (existingIdx >= 0) {
            list.removeAt(existingIdx)
            false
        } else {
            list.add(0, item)
            true
        }
        writeJson(myListKey(profileId), list)
        return added
    }

    @Synchronized
    fun clearMyList(profileId: String = getActiveProfileId()): Int {
        val count = getMyList(profileId).size
        prefs.edit().remove(myListKey(profileId)).apply()
        return count
    }

    // --- Ratings (Love / Like / Dislike per profile) ---

    @Synchronized
    fun getRating(
        mediaType: String,
        id: Long,
        profileId: String = getActiveProfileId(),
    ): UserReaction {
        val map = readRatingsMap(profileId)
        val raw = map[ratingEntryKey(mediaType, id)] ?: return UserReaction.NONE
        return runCatching { UserReaction.valueOf(raw) }.getOrDefault(UserReaction.NONE)
    }

    @Synchronized
    fun setRating(
        mediaType: String,
        id: Long,
        reaction: UserReaction,
        profileId: String = getActiveProfileId(),
    ): UserReaction {
        val map = readRatingsMap(profileId).toMutableMap()
        val key = ratingEntryKey(mediaType, id)
        if (reaction == UserReaction.NONE) {
            map.remove(key)
        } else {
            map[key] = reaction.name
        }
        writeJson(ratingsKey(profileId), map)
        return reaction
    }

    @Synchronized
    fun getAllRatings(profileId: String = getActiveProfileId()): Map<String, UserReaction> =
        readRatingsMap(profileId).mapValues { (_, v) ->
            runCatching { UserReaction.valueOf(v) }.getOrDefault(UserReaction.NONE)
        }

    // --- Continue Watching & Watched Flags (per profile) ---

    @Synchronized
    fun getContinueWatching(profileId: String = getActiveProfileId()): List<ContinueWatchingEntry> =
        readJsonList<ContinueWatchingEntry>(continueWatchingKey(profileId))
            .sortedByDescending { it.updatedAtMs }

    @Synchronized
    fun recordProgress(
        item: MediaItem,
        positionMs: Long,
        durationMs: Long,
        season: Int? = null,
        episode: Int? = null,
        profileId: String = getActiveProfileId(),
    ) {
        if (durationMs > 0L && positionMs.toDouble() / durationMs.toDouble() >= WATCHED_THRESHOLD) {
            markWatched(item.mediaType, item.id, season, episode, profileId)
            return
        }
        val list = getContinueWatching(profileId).toMutableList()
        list.removeAll { it.item.mediaType == item.mediaType && it.item.id == item.id }
        list.add(
            0,
            ContinueWatchingEntry(
                item = item,
                positionMs = positionMs.coerceAtLeast(0L),
                durationMs = durationMs.coerceAtLeast(0L),
                season = season,
                episode = episode,
                updatedAtMs = System.currentTimeMillis(),
            ),
        )
        writeJson(continueWatchingKey(profileId), list.take(MAX_CONTINUE_WATCHING))
    }

    @Synchronized
    fun markWatched(
        mediaType: String,
        id: Long,
        season: Int? = null,
        episode: Int? = null,
        profileId: String = getActiveProfileId(),
    ) {
        val watched = readWatchedSet(profileId).toMutableSet()
        watched.add(watchedEntryId(mediaType, id, season, episode))
        writeJson(watchedKey(profileId), watched.toList())
        removeFromContinueWatching(mediaType, id, profileId)
    }

    @Synchronized
    fun isWatched(
        mediaType: String,
        id: Long,
        season: Int? = null,
        episode: Int? = null,
        profileId: String = getActiveProfileId(),
    ): Boolean = readWatchedSet(profileId).contains(watchedEntryId(mediaType, id, season, episode))

    @Synchronized
    fun removeFromContinueWatching(
        mediaType: String,
        id: Long,
        profileId: String = getActiveProfileId(),
    ) {
        val list = getContinueWatching(profileId).toMutableList()
        if (list.removeAll { it.item.mediaType == mediaType && it.item.id == id }) {
            writeJson(continueWatchingKey(profileId), list)
        }
    }

    @Synchronized
    fun clearContinueWatching(profileId: String = getActiveProfileId()): Int {
        val count = getContinueWatching(profileId).size
        prefs.edit().remove(continueWatchingKey(profileId)).apply()
        return count
    }

    // --- Backup / Restore (.velvet-backup JSON) ---

    @Synchronized
    fun exportBackupJson(): String {
        val profiles = getProfiles()
        val profileData = profiles.associate { p ->
            p.id to TvProfileBackup(
                myList = getMyList(p.id),
                continueWatching = getContinueWatching(p.id),
                watched = readWatchedSet(p.id).toList(),
                ratings = readRatingsMap(p.id),
            )
        }
        val payload = TvPreferencesBackup(
            activeProfileId = getActiveProfileId(),
            profiles = profiles,
            settings = getSettings(),
            profileData = profileData,
        )
        return json.encodeToString(payload)
    }

    @Synchronized
    fun importBackupJson(raw: String): Boolean = runCatching {
        val backup = json.decodeFromString<TvPreferencesBackup>(raw)
        if (backup.profiles.isNotEmpty()) {
            saveProfiles(backup.profiles)
            val activeId = backup.activeProfileId.takeIf { id -> backup.profiles.any { it.id == id } }
                ?: backup.profiles.first().id
            prefs.edit().putString(KEY_ACTIVE_PROFILE_ID, activeId).apply()
        }
        updateSettings(backup.settings)
        backup.profileData.forEach { (pid, data) ->
            writeJson(myListKey(pid), data.myList)
            writeJson(continueWatchingKey(pid), data.continueWatching.take(MAX_CONTINUE_WATCHING))
            writeJson(watchedKey(pid), data.watched)
            writeJson(ratingsKey(pid), data.ratings)
        }
        true
    }.getOrDefault(false)

    // --- Settings (rolling cache only; NO offline downloads) ---

    @Synchronized
    fun getSettings(): TvSettings {
        val raw = prefs.getString(KEY_SETTINGS, null) ?: return TvSettings()
        val parsed = runCatching { json.decodeFromString<TvSettings>(raw) }.getOrNull() ?: return TvSettings()
        return normalizeSettings(parsed)
    }

    @Synchronized
    fun updateSettings(settings: TvSettings): TvSettings {
        val normalized = normalizeSettings(settings)
        writeJson(KEY_SETTINGS, normalized)
        return normalized
    }

    suspend fun ensureBuiltinBackendsSeeded(bridge: VelvetCoreBridge): TvSettings {
        val current = getSettings()
        if (current.httpBackends.isNotEmpty()) return current
        val builtins = bridge.getBuiltinBackends()
        if (builtins.isEmpty()) return current
        val updated = updateSettings(current.copy(httpBackends = builtins))
        bridge.applySettings(updated)
        return updated
    }

    fun effectiveCacheLimitMb(settings: TvSettings = getSettings()): Int =
        if (settings.lowStorageMode) LOW_STORAGE_CACHE_MB else normalizeCacheLimit(settings.cacheLimitMb)

    // --- Internals ---

    private fun defaultProfile() = TvProfile(
        id = DEFAULT_PROFILE_ID,
        name = "Profile 1",
        avatarRes = "avatar_1",
        avatarBgHex = 0xFF1F2937L,
        isKids = false,
        pinHash = null,
    )

    private fun saveProfiles(profiles: List<TvProfile>) {
        writeJson(KEY_PROFILES, profiles.take(MAX_PROFILES))
    }

    private fun readWatchedSet(profileId: String): Set<String> =
        readJsonList<String>(watchedKey(profileId)).toSet()

    private fun readRatingsMap(profileId: String): Map<String, String> {
        val raw = prefs.getString(ratingsKey(profileId), null) ?: return emptyMap()
        return runCatching { json.decodeFromString<Map<String, String>>(raw) }.getOrDefault(emptyMap())
    }

    private fun ratingEntryKey(mediaType: String, id: Long): String = "$mediaType:$id"

    private fun watchedEntryId(mediaType: String, id: Long, season: Int?, episode: Int?): String =
        if (season != null && episode != null) "$mediaType:$id:s${season}e$episode" else "$mediaType:$id"

    private fun normalizeSettings(settings: TvSettings): TvSettings = settings.copy(
        cacheLimitMb = normalizeCacheLimit(settings.cacheLimitMb),
        cacheTtlHours = if (settings.cacheTtlHours in CACHE_TTL_OPTIONS_HOURS) settings.cacheTtlHours else 24,
        seekStepSecs = if (settings.seekStepSecs in SEEK_STEP_OPTIONS) settings.seekStepSecs else 10,
        nextEpCountdownSecs = if (settings.nextEpCountdownSecs in NEXT_EP_COUNTDOWN_OPTIONS) settings.nextEpCountdownSecs else 10,
        autoHideSkipSecs = if (settings.autoHideSkipSecs in AUTO_HIDE_SKIP_OPTIONS) settings.autoHideSkipSecs else 10,
        hoverPreviewDwellMs = if (settings.hoverPreviewDwellMs in HOVER_DWELL_OPTIONS_MS) settings.hoverPreviewDwellMs else 800,
        osdHideDelayMs = if (settings.osdHideDelayMs in OSD_HIDE_DELAY_OPTIONS_MS) settings.osdHideDelayMs else 4000,
        subtitleFontSize = settings.subtitleFontSize.coerceIn(14, 36),
        subtitleOffsetMs = settings.subtitleOffsetMs.coerceIn(-5000, 5000),
        subBgOpacity = settings.subBgOpacity.coerceIn(0, 100),
        subOutlineSize = settings.subOutlineSize.coerceIn(0, 5),
        subVerticalMargin = settings.subVerticalMargin.coerceIn(8, 120),
        maxStreamGb = settings.maxStreamGb.coerceAtLeast(0),
        p2pPort = settings.p2pPort.coerceIn(0, 65535),
        p2pMaxConcurrent = settings.p2pMaxConcurrent.coerceIn(1, 8),
        p2pPeerLimit = settings.p2pPeerLimit.coerceIn(16, 256),
        uiScalePct = if (settings.uiScalePct in UI_SCALE_OPTIONS_PCT) settings.uiScalePct else 100,
    )

    private fun normalizeCacheLimit(mb: Int): Int =
        if (mb in CACHE_LIMIT_OPTIONS_MB) mb else DEFAULT_CACHE_MB

    private inline fun <reified T> readJsonList(key: String): List<T> {
        val raw = prefs.getString(key, null) ?: return emptyList()
        return runCatching { json.decodeFromString<List<T>>(raw) }.getOrDefault(emptyList())
    }

    private inline fun <reified T> writeJson(key: String, value: T) {
        prefs.edit().putString(key, json.encodeToString(value)).apply()
    }

    private fun myListKey(profileId: String) = "my_list_$profileId"
    private fun continueWatchingKey(profileId: String) = "continue_watching_$profileId"
    private fun watchedKey(profileId: String) = "watched_$profileId"
    private fun ratingsKey(profileId: String) = "ratings_$profileId"

    companion object {
        private const val PREFS_NAME = "velvet_tv_prefs"
        private const val KEY_PROFILES = "profiles"
        private const val KEY_ACTIVE_PROFILE_ID = "active_profile_id"
        private const val KEY_SETTINGS = "settings"
        private const val DEFAULT_PROFILE_ID = "profile_default"

        const val MAX_PROFILES = 5
        const val MAX_CONTINUE_WATCHING = 40
        const val DEFAULT_CACHE_MB = 1024
        const val LOW_STORAGE_CACHE_MB = 768
        val CACHE_LIMIT_OPTIONS_MB = listOf(512, 1024, 2048, 4096)
        val CACHE_TTL_OPTIONS_HOURS = listOf(0, 12, 24, 168)
        val SEEK_STEP_OPTIONS = listOf(5, 10, 15, 30)
        val NEXT_EP_COUNTDOWN_OPTIONS = listOf(0, 5, 10, 15, 20, 30)
        val AUTO_HIDE_SKIP_OPTIONS = listOf(0, 5, 10, 15, 30)
        val HOVER_DWELL_OPTIONS_MS = listOf(0, 400, 600, 800, 1000, 1500)
        val OSD_HIDE_DELAY_OPTIONS_MS = listOf(2000, 3000, 4000, 5000, 8000)
        val UI_SCALE_OPTIONS_PCT = listOf(90, 100, 110, 120)
        private const val WATCHED_THRESHOLD = 0.95

        /**
         * Verifies a 4-digit PIN candidate against [TvProfile.pinHash].
         * Supports both plain 4-digit values and SHA-256 hex digests.
         */
        fun verifyPin(profile: TvProfile, inputPin: String): Boolean {
            val expected = profile.pinHash?.trim().orEmpty()
            if (expected.isEmpty()) return true
            val candidate = inputPin.trim()
            if (candidate.isEmpty()) return false
            return expected == candidate || expected.equals(sha256Hex(candidate), ignoreCase = true)
        }

        private fun sha256Hex(value: String): String {
            val digest = MessageDigest.getInstance("SHA-256").digest(value.toByteArray(Charsets.UTF_8))
            return digest.joinToString("") { "%02x".format(it) }
        }
    }
}

@Serializable
private data class TvProfileBackup(
    val myList: List<MediaItem> = emptyList(),
    val continueWatching: List<ContinueWatchingEntry> = emptyList(),
    val watched: List<String> = emptyList(),
    val ratings: Map<String, String> = emptyMap(),
)

@Serializable
private data class TvPreferencesBackup(
    val version: Int = 1,
    val activeProfileId: String = "",
    val profiles: List<TvProfile> = emptyList(),
    val settings: TvSettings = TvSettings(),
    val profileData: Map<String, TvProfileBackup> = emptyMap(),
)
