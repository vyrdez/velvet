package com.velvet.tv.data

import androidx.annotation.DrawableRes
import com.velvet.tv.R

enum class AvatarCategory(val label: String) {
    ALL("All"),
    PEOPLE("People"),
    FACE("Face"),
    MISC("Misc"),
    ANIMALS("Animals"),
    SPACE("Space"),
    ELEMENTS("Elements"),
    MANGA("Manga"),
    KAWAII("Kawaii"),
    CATS("Cats");

    companion object {
        val ALL_TABS: List<AvatarCategory> = entries
        val GROUPS: List<AvatarCategory> = entries.filter { it != ALL }
    }
}

data class TvAvatarEntry(
    val id: String,
    val label: String,
    val category: AvatarCategory,
    val defaultBgHex: String,
    val drawableName: String,
    @DrawableRes val drawableRes: Int,
)

object TvAvatarCatalog {
    val entries: List<TvAvatarEntry> = listOf(
        // People (10)
        TvAvatarEntry("p-1", "Person 1", AvatarCategory.PEOPLE, "#f1f5f9", "av_p_1", R.drawable.av_p_1),
        TvAvatarEntry("p-2", "Person 2", AvatarCategory.PEOPLE, "#f1f5f9", "av_p_2", R.drawable.av_p_2),
        TvAvatarEntry("p-3", "Person 3", AvatarCategory.PEOPLE, "#f1f5f9", "av_p_3", R.drawable.av_p_3),
        TvAvatarEntry("p-4", "Person 4", AvatarCategory.PEOPLE, "#f1f5f9", "av_p_4", R.drawable.av_p_4),
        TvAvatarEntry("p-5", "Person 5", AvatarCategory.PEOPLE, "#f1f5f9", "av_p_5", R.drawable.av_p_5),
        TvAvatarEntry("p-6", "Person 6", AvatarCategory.PEOPLE, "#f1f5f9", "av_p_6", R.drawable.av_p_6),
        TvAvatarEntry("p-7", "Person 7", AvatarCategory.PEOPLE, "#f1f5f9", "av_p_7", R.drawable.av_p_7),
        TvAvatarEntry("p-8", "Person 8", AvatarCategory.PEOPLE, "#f1f5f9", "av_p_8", R.drawable.av_p_8),
        TvAvatarEntry("p-9", "Person 9", AvatarCategory.PEOPLE, "#f1f5f9", "av_p_9", R.drawable.av_p_9),
        TvAvatarEntry("p-10", "Person 10", AvatarCategory.PEOPLE, "#f1f5f9", "av_p_10", R.drawable.av_p_10),
        // Face (12)
        TvAvatarEntry("f-red", "Red", AvatarCategory.FACE, "#ef4444", "av_f_red", R.drawable.av_f_red),
        TvAvatarEntry("f-orange", "Orange", AvatarCategory.FACE, "#f97316", "av_f_orange", R.drawable.av_f_orange),
        TvAvatarEntry("f-gold", "Gold", AvatarCategory.FACE, "#f59e0b", "av_f_gold", R.drawable.av_f_gold),
        TvAvatarEntry("f-green", "Green", AvatarCategory.FACE, "#22c55e", "av_f_green", R.drawable.av_f_green),
        TvAvatarEntry("f-teal", "Teal", AvatarCategory.FACE, "#14b8a6", "av_f_teal", R.drawable.av_f_teal),
        TvAvatarEntry("f-blue", "Blue", AvatarCategory.FACE, "#3b82f6", "av_f_blue", R.drawable.av_f_blue),
        TvAvatarEntry("f-indigo", "Indigo", AvatarCategory.FACE, "#6366f1", "av_f_indigo", R.drawable.av_f_indigo),
        TvAvatarEntry("f-purple", "Purple", AvatarCategory.FACE, "#a855f7", "av_f_purple", R.drawable.av_f_purple),
        TvAvatarEntry("f-pink", "Pink", AvatarCategory.FACE, "#ec4899", "av_f_pink", R.drawable.av_f_pink),
        TvAvatarEntry("f-rose", "Rose", AvatarCategory.FACE, "#f43f5e", "av_f_rose", R.drawable.av_f_rose),
        TvAvatarEntry("f-slate", "Slate", AvatarCategory.FACE, "#1e3a4c", "av_f_slate", R.drawable.av_f_slate),
        TvAvatarEntry("f-graphite", "Graphite", AvatarCategory.FACE, "#3f3f46", "av_f_graphite", R.drawable.av_f_graphite),
        // Misc (7)
        TvAvatarEntry("m-dreamer", "Dreamer", AvatarCategory.MISC, "#6d28d9", "av_m_dreamer", R.drawable.av_m_dreamer),
        TvAvatarEntry("m-rebel", "Rebel", AvatarCategory.MISC, "#dc2626", "av_m_rebel", R.drawable.av_m_rebel),
        TvAvatarEntry("m-techie", "Techie", AvatarCategory.MISC, "#0d9488", "av_m_techie", R.drawable.av_m_techie),
        TvAvatarEntry("m-zen", "Zen Master", AvatarCategory.MISC, "#86efac", "av_m_zen", R.drawable.av_m_zen),
        TvAvatarEntry("m-ninja", "Ninja", AvatarCategory.MISC, "#1e3a8a", "av_m_ninja", R.drawable.av_m_ninja),
        TvAvatarEntry("m-robot", "Robot", AvatarCategory.MISC, "#0ea5e9", "av_m_robot", R.drawable.av_m_robot),
        TvAvatarEntry("m-wizard", "Wizard", AvatarCategory.MISC, "#581c87", "av_m_wizard", R.drawable.av_m_wizard),
        // Animals (7)
        TvAvatarEntry("a-lion", "Brave Lion", AvatarCategory.ANIMALS, "#f59e0b", "av_a_lion", R.drawable.av_a_lion),
        TvAvatarEntry("a-koala", "Cheerful Koala", AvatarCategory.ANIMALS, "#db2777", "av_a_koala", R.drawable.av_a_koala),
        TvAvatarEntry("a-raccoon", "Curious Raccoon", AvatarCategory.ANIMALS, "#334155", "av_a_raccoon", R.drawable.av_a_raccoon),
        TvAvatarEntry("a-bear", "Friendly Bear", AvatarCategory.ANIMALS, "#eab308", "av_a_bear", R.drawable.av_a_bear),
        TvAvatarEntry("a-panda", "Happy Panda", AvatarCategory.ANIMALS, "#10b981", "av_a_panda", R.drawable.av_a_panda),
        TvAvatarEntry("a-unicorn", "Magic Unicorn", AvatarCategory.ANIMALS, "#a855f7", "av_a_unicorn", R.drawable.av_a_unicorn),
        TvAvatarEntry("a-owl", "Mysterious Owl", AvatarCategory.ANIMALS, "#2563eb", "av_a_owl", R.drawable.av_a_owl),
        // Space (4)
        TvAvatarEntry("s-astro", "Astronaut", AvatarCategory.SPACE, "#0f172a", "av_s_astro", R.drawable.av_s_astro),
        TvAvatarEntry("s-alien", "Alien", AvatarCategory.SPACE, "#14532d", "av_s_alien", R.drawable.av_s_alien),
        TvAvatarEntry("s-saturn", "Saturn", AvatarCategory.SPACE, "#1e1b4b", "av_s_saturn", R.drawable.av_s_saturn),
        TvAvatarEntry("s-rocket", "Rocket", AvatarCategory.SPACE, "#172554", "av_s_rocket", R.drawable.av_s_rocket),
        // Elements (4)
        TvAvatarEntry("e-earth", "Earth", AvatarCategory.ELEMENTS, "#14532d", "av_e_earth", R.drawable.av_e_earth),
        TvAvatarEntry("e-fire", "Fire", AvatarCategory.ELEMENTS, "#7c2d12", "av_e_fire", R.drawable.av_e_fire),
        TvAvatarEntry("e-electric", "Electric", AvatarCategory.ELEMENTS, "#422006", "av_e_electric", R.drawable.av_e_electric),
        TvAvatarEntry("e-water", "Water", AvatarCategory.ELEMENTS, "#0c4a6e", "av_e_water", R.drawable.av_e_water),
        // Manga (2)
        TvAvatarEntry("mg-boy", "Manga Boy", AvatarCategory.MANGA, "#18181b", "av_mg_boy", R.drawable.av_mg_boy),
        TvAvatarEntry("mg-girl", "Manga Girl", AvatarCategory.MANGA, "#27272a", "av_mg_girl", R.drawable.av_mg_girl),
        // Kawaii (6)
        TvAvatarEntry("k-grumpy", "Grumpy", AvatarCategory.KAWAII, "#fb923c", "av_k_grumpy", R.drawable.av_k_grumpy),
        TvAvatarEntry("k-shocked", "Shocked", AvatarCategory.KAWAII, "#9d174d", "av_k_shocked", R.drawable.av_k_shocked),
        TvAvatarEntry("k-thinking", "Thinking", AvatarCategory.KAWAII, "#a3e635", "av_k_thinking", R.drawable.av_k_thinking),
        TvAvatarEntry("k-kiss", "Kiss", AvatarCategory.KAWAII, "#2dd4bf", "av_k_kiss", R.drawable.av_k_kiss),
        TvAvatarEntry("k-crying", "Crying", AvatarCategory.KAWAII, "#f87171", "av_k_crying", R.drawable.av_k_crying),
        TvAvatarEntry("k-shy", "Shy", AvatarCategory.KAWAII, "#60a5fa", "av_k_shy", R.drawable.av_k_shy),
        // Cats (4)
        TvAvatarEntry("c-tabby", "Plush Tabby", AvatarCategory.CATS, "#292524", "av_c_tabby", R.drawable.av_c_tabby),
        TvAvatarEntry("c-blep", "Midnight Blep", AvatarCategory.CATS, "#18181b", "av_c_blep", R.drawable.av_c_blep),
        TvAvatarEntry("c-cloud", "Cloud Grump", AvatarCategory.CATS, "#1f2937", "av_c_cloud", R.drawable.av_c_cloud),
        TvAvatarEntry("c-headset", "Silver Cat", AvatarCategory.CATS, "#27272a", "av_c_headset", R.drawable.av_c_headset),
    )

    private val byId: Map<String, TvAvatarEntry> = entries.associateBy { it.id }

    fun findById(key: String): TvAvatarEntry? {
        val norm = key.trim().lowercase()
        byId[norm]?.let { return it }
        legacyAlias(norm)?.let { return byId[it] }
        return null
    }

    fun filter(category: AvatarCategory): List<TvAvatarEntry> =
        if (category == AvatarCategory.ALL) entries else entries.filter { it.category == category }

    @DrawableRes
    fun drawableResFor(key: String): Int =
        findById(key)?.drawableRes ?: R.drawable.av_f_red

    private fun legacyAlias(id: String): String? = when (id) {
        "cinema_reel" -> "f-red"
        "cinema_clapper" -> "f-graphite"
        "cinema_camera" -> "m-techie"
        "cinema_popcorn" -> "f-gold"
        "cinema_ticket" -> "f-orange"
        "cinema_spotlight" -> "m-dreamer"
        "face_classic" -> "f-blue"
        "face_noir" -> "f-graphite"
        "face_neon" -> "f-pink"
        "face_visor" -> "m-techie"
        "face_minimal" -> "f-slate"
        "face_director" -> "m-rebel"
        "animal_fox" -> "a-raccoon"
        "animal_owl" -> "a-owl"
        "animal_wolf" -> "a-lion"
        "animal_bear" -> "a-bear"
        "animal_koala" -> "a-koala"
        "animal_raven" -> "a-owl"
        "cat_midnight" -> "c-blep"
        "cat_ginger" -> "c-tabby"
        "cat_siamese" -> "c-cloud"
        "cat_cyber" -> "c-headset"
        "cat_calico" -> "c-tabby"
        "space_astronaut" -> "s-astro"
        "space_saturn" -> "s-saturn"
        "space_nebula" -> "s-alien"
        "space_comet" -> "s-rocket"
        "space_moon" -> "s-saturn"
        else -> when {
            id.startsWith("cinema_") -> "f-red"
            id.startsWith("face_") -> "f-blue"
            id.startsWith("animal_") -> "a-bear"
            id.startsWith("cat_") -> "c-tabby"
            id.startsWith("space_") -> "s-astro"
            else -> null
        }
    }
}
