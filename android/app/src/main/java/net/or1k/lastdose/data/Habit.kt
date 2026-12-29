package net.or1k.lastdose.data

import androidx.annotation.StringRes
import net.or1k.lastdose.R

/** Supported habits in display order. [id] is shared with other devices and must never change. */
enum class Habit(val id: String, @StringRes val title: Int, @StringRes val free: Int) {
    Smoking("smoking", R.string.habit_smoking, R.string.free_smoking),
    Alcohol("alcohol", R.string.habit_alcohol, R.string.free_alcohol),
    BadFood("bad_food", R.string.habit_bad_food, R.string.free_bad_food),
    Detox("detox", R.string.habit_detox, R.string.free_detox),
    Drugs("drugs", R.string.habit_drugs, R.string.free_drugs),
    ShortVideos("short_videos", R.string.habit_short_videos, R.string.free_short_videos),
}
