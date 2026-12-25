package com.velvet.tv.data

import android.content.Context
import android.content.SharedPreferences
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvProfile
import com.velvet.tv.model.TvSettings
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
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

    private fun watchedEntryId(mediaType: String, id: Long, season: Int?, episode: Int?): String =
        if (season != null && episode != null) "$mediaType:$id:s${season}e$episode" else "$mediaType:$id"

    private fun normalizeSettings(settings: TvSettings): TvSettings = settings.copy(
        cacheLimitMb = normalizeCacheLimit(settings.cacheLimitMb),
        seekStepSecs = if (settings.seekStepSecs in SEEK_STEP_OPTIONS) settings.seekStepSecs else 10,
        subtitleFontSize = settings.subtitleFontSize.coerceIn(14, 36),
        maxStreamGb = settings.maxStreamGb.coerceAtLeast(0),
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
        val SEEK_STEP_OPTIONS = listOf(5, 10, 15, 30)
        private const val WATCHED_THRESHOLD = 0.95
    }
}
