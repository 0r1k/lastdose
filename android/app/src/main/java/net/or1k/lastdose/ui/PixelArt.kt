package net.or1k.lastdose.ui

import androidx.compose.ui.graphics.Color

// The pixel art of the terminal app (rust/tui/src/art.rs): Ray the owl, the
// badge medal and the big digits. Sprites are grids of palette letters; '.' is
// transparent.

typealias Sprite = List<String>

fun owlColor(letter: Char): Color? = when (letter) {
    'D' -> Color(0xFF4A2E16) // outline, ear tufts
    'B' -> Color(0xFF8B5E34) // feathers
    'b' -> Color(0xFF704A28) // wings
    'W' -> Color(0xFFF2DEB3) // facial disc
    'Y' -> Color(0xFFF5C242) // iris
    'P' -> Color(0xFF191412) // pupil
    'S' -> Color(0xFFFFFFFF) // eye shine
    'K' -> Color(0xFFE8892B) // beak and feet
    'L' -> Color(0xFFDEBE8C) // belly
    'l' -> Color(0xFFAA7D4B) // belly spots
    'T' -> Color(0xFF6B4423) // branch
    't' -> Color(0xFF50321A) // branch shadow
    'G' -> Color(0xFF6A9955) // leaf
    else -> null
}

/** Ray on the branch without eyes; eyes and wings are drawn on top. */
private val OWL = listOf(
    "....................",
    "....D..........D....",
    "....DD........DD....",
    "....DBDBBBBBBDBD....",
    "...DBBBBBBBBBBBBD...",
    "..DBWWWWWBBWWWWWBD..",
    "..DWWWWWWWWWWWWWWD..",
    "..DWWWWWWWWWWWWWWD..",
    "..DWWWWWWWWWWWWWWD..",
    "..DWWWWWWKKWWWWWWD..",
    "..DBWWWWWKKWWWWWBD..",
    "..DBBBBBBBKBBBBBBD..",
    "..DbBLLLLLLLLLLBbD..",
    "..DbLLlLLlLLlLLLbD..",
    "..DbLLLLLLLLLLLLbD..",
    "..DbLlLLlLLlLLlLbD..",
    "..DbBLLLLLLLLLLBbD..",
    "...DbBLLLLLLLLBbD...",
    "....DDBBBBBBBBDD....",
    ".......KK..KK.......",
    "TTTTTTTTTTTTTTGGTTTT",
    "tttttttttttttttGtttt",
)

/** How many top rows are the bird; the rest is the branch. */
const val OWL_ROWS = 20

private enum class Eyes { Left, Ahead, Right, Shut, Happy }

private enum class Wings { Folded, Out, Up }

private data class Pose(val eyes: Eyes, val wings: Wings = Wings.Folded, val hop: Boolean = false)

private val IDLE = Pose(Eyes.Ahead)
private val BLINK = Pose(Eyes.Shut)
private val GLAD = Pose(Eyes.Happy)
private val FLAP_OUT = Pose(Eyes.Happy, Wings.Out)
private val FLAP_UP = Pose(Eyes.Happy, Wings.Up)
private val HOP = Pose(Eyes.Happy, Wings.Up, hop = true)
private val HOP_OUT = Pose(Eyes.Happy, Wings.Out, hop = true)

/** Draws every pose once and repeats it for as many frames as it lasts. */
private fun animation(vararg poses: Pair<Pose, Int>): List<Sprite> {
    val drawn = poses.map { it.first }.distinct().associateWith(::draw)
    return poses.flatMap { (pose, frames) -> List(frames) { drawn.getValue(pose) } }
}

/** Ray looks around, blinks and stretches the wings now and then. */
private val IDLE_LOOP = animation(
    IDLE to 12, BLINK to 1, IDLE to 8, Pose(Eyes.Left) to 6, IDLE to 2, Pose(Eyes.Right) to 6, IDLE to 5,
    BLINK to 1, IDLE to 2, BLINK to 1, IDLE to 4, FLAP_OUT to 2, FLAP_UP to 2, FLAP_OUT to 2, GLAD to 4,
)

/** Ray takes off from the branch, flaps and lands. */
private val PARTY_LOOP = animation(
    FLAP_OUT to 2, HOP to 2, HOP_OUT to 2, HOP to 2, HOP_OUT to 2, FLAP_UP to 2, GLAD to 3, FLAP_OUT to 2,
    FLAP_UP to 2, GLAD to 3,
)

private val SLEEPING = draw(BLINK)

fun owl(frame: Int): Sprite = IDLE_LOOP[frame % IDLE_LOOP.size]

fun partyOwl(frame: Int): Sprite = PARTY_LOOP[frame % PARTY_LOOP.size]

fun sleepingOwl(): Sprite = SLEEPING

private fun draw(p: Pose): Sprite {
    val s = OWL.map { it.toCharArray() }.toMutableList()
    val iris = listOf(" YYY ", "YYYYY", "YYYYY", " YYY ")
    val open = p.eyes != Eyes.Shut && p.eyes != Eyes.Happy
    for (ex in listOf(4, 11)) {
        for (dy in 0..3) for (dx in 0..4) {
            val closed = when (p.eyes) {
                Eyes.Shut -> dy == 2 && dx in 1..3
                Eyes.Happy -> dy == 1 && dx == 2 || dy == 2 && (dx == 1 || dx == 3)
                else -> false
            }
            s[6 + dy][ex + dx] = if (closed) 'D' else if (open && iris[dy][dx] == 'Y') 'Y' else 'W'
        }
        if (open) {
            val x = ex + 1 + p.eyes.ordinal
            for (y in 7..8) for (dx in 0..1) s[y][x + dx] = 'P'
            s[7][x] = 'S'
        }
    }
    val wing = when (p.wings) {
        Wings.Folded -> emptyList()
        Wings.Out -> listOf(1 to 12, 2 to 12, 0 to 13, 1 to 13, 2 to 13, 0 to 14, 1 to 14, 1 to 15)
        Wings.Up -> listOf(0 to 7, 0 to 8, 1 to 8, 1 to 9, 2 to 9, 1 to 10, 2 to 10, 2 to 11)
    }
    for ((x, y) in wing) {
        s[y][x] = 'b'
        s[y][19 - x] = 'b'
    }
    if (p.hop) {
        // Lift the bird one row off the branch; the feet dangle.
        s.removeAt(0)
        s[OWL_ROWS - 2] = ".......K....K.......".toCharArray()
        s.add(OWL_ROWS - 1, CharArray(20) { '.' })
    }
    return s.map { it.concatToString() }
}

/** The badge medal: `M` metal, `m` rim, `S` star, `R`/`r` ribbon. */
val MEDAL: Sprite = listOf(
    "..RRR......rrr..",
    "...RRR....rrr...",
    "....RRR..rrr....",
    ".....RRRrrr.....",
    "......RRrr......",
    ".....mmmmmm.....",
    "...mmMMMMMMmm...",
    "..mMMMMMMMMMMm..",
    "..mMMMMSMMMMMm..",
    ".mMMMMSSSMMMMMm.",
    ".mMMSSSSSSSMMMm.",
    ".mMMMMSSSSMMMMm.",
    ".mMMMSSMSSMMMMm.",
    "..mMMSMMMSMMMm..",
    "..mMMMMMMMMMMm..",
    "...mmMMMMMMmm...",
    ".....mmmmmm.....",
)

fun medalColor(letter: Char, metal: Color): Color? = when (letter) {
    'M' -> metal
    'm' -> Color(metal.red * 0.65f, metal.green * 0.65f, metal.blue * 0.65f)
    'S' -> Color(0xFFFFF8E1)
    'R' -> Color(0xFFC83C3C)
    'r' -> Color(0xFF3C5AB4)
    else -> null
}

/** The grey medal of a badge not earned yet. */
fun lockedMedalColor(letter: Char): Color? = when (letter) {
    'M' -> Color(0xFF4B5058)
    'm' -> Color(0xFF383C42)
    'S' -> Color(0xFF5E646C)
    'R' -> Color(0xFF3E4248)
    'r' -> Color(0xFF33373C)
    else -> null
}

/** Pixel icons drawn in one color: `#`. */
val STAR: Sprite = listOf("...#...", "...#...", "#######", ".#####.", "..###..", ".##.##.", ".#...#.")
val ARROW_BACK: Sprite = listOf("...#...", "..##...", ".######", "#######", ".######", "..##...", "...#...")
val CLOUD: Sprite = listOf("...###....", "..#####...", ".########.", "##########", "##########", ".########.")

/** 3x5 pixel digits. */
private val DIGITS = listOf(
    listOf("###", "#.#", "#.#", "#.#", "###"),
    listOf(".#.", "##.", ".#.", ".#.", "###"),
    listOf("###", "..#", "###", "#..", "###"),
    listOf("###", "..#", "###", "..#", "###"),
    listOf("#.#", "#.#", "###", "..#", "..#"),
    listOf("###", "#..", "###", "..#", "###"),
    listOf("###", "#..", "###", "#.#", "###"),
    listOf("###", "..#", "..#", "..#", "..#"),
    listOf("###", "#.#", "###", "#.#", "###"),
    listOf("###", "#.#", "###", "..#", "###"),
)

/** Renders [text] with 3x5 digits, `|` as a divider and one empty column between symbols. */
fun digits(text: String): Sprite = List(5) { row ->
    text.map { c -> if (c == '|') "|" else DIGITS[c.digitToInt()][row] }.joinToString(".")
}
