// Package art holds the pixel art of Ray the owl, the badge medal and the
// big timer digits. Sprites are grids of palette letters; the ui package
// turns every two rows into one terminal row of half blocks.
package art

import "strings"

// Name is the mascot's name.
const Name = "Ray"

// Sprite is a grid of palette letters; '.' is transparent.
type Sprite []string

// Palette maps sprite letters to hex colors.
type Palette map[byte]string

// OwlPalette colors Ray.
var OwlPalette = Palette{
	'D': "#4A2E16", // outline, ear tufts
	'B': "#8B5E34", // feathers
	'b': "#704A28", // wings
	'W': "#F2DEB3", // facial disc
	'Y': "#F5C242", // iris
	'P': "#191412", // pupil
	'S': "#FFFFFF", // eye shine
	'K': "#E8892B", // beak and feet
	'L': "#DEBE8C", // belly
	'l': "#AA7D4B", // belly spots
	'T': "#6B4423", // branch
	't': "#50321A", // branch shadow
	'G': "#6A9955", // leaf
}

// owlBase is Ray on the branch without eyes; eyes and wings are drawn on top.
var owlBase = Sprite{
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
}

// owlRows is how many top rows are the bird (the rest is the branch).
const owlRows = 20

type eyeMode int

const (
	eyesOpen eyeMode = iota
	eyesShut
	eyesHappy
)

type wingMode int

const (
	wingsFolded wingMode = iota
	wingsOut
	wingsUp
)

type pose struct {
	eyes  eyeMode
	look  int // -1 left, 0 ahead, 1 right
	wings wingMode
	hop   bool
}

func (s Sprite) clone() Sprite {
	out := make(Sprite, len(s))
	copy(out, s)
	return out
}

func (s Sprite) set(x, y int, c byte) {
	row := []byte(s[y])
	row[x] = c
	s[y] = string(row)
}

var irisShape = [4]string{" YYY ", "YYYYY", "YYYYY", " YYY "}

func drawEyes(s Sprite, mode eyeMode, look int) {
	for _, ex := range []int{4, 11} {
		for dy := 0; dy < 4; dy++ {
			for dx := 0; dx < 5; dx++ {
				c := byte('W')
				switch {
				case mode == eyesOpen && irisShape[dy][dx] == 'Y':
					c = 'Y'
				case mode == eyesShut && dy == 2 && dx > 0 && dx < 4:
					c = 'D'
				case mode == eyesHappy && (dy == 1 && dx == 2 || dy == 2 && (dx == 1 || dx == 3)):
					c = 'D'
				}
				s.set(ex+dx, 6+dy, c)
			}
		}
		if mode == eyesOpen {
			px := ex + 2 + look
			for _, p := range [][2]int{{0, 7}, {1, 7}, {0, 8}, {1, 8}} {
				s.set(px+p[0], p[1], 'P')
			}
			s.set(px, 7, 'S')
		}
	}
}

func drawWings(s Sprite, mode wingMode) {
	var px [][2]int
	switch mode {
	case wingsOut:
		px = [][2]int{{1, 12}, {2, 12}, {0, 13}, {1, 13}, {2, 13}, {0, 14}, {1, 14}, {1, 15}}
	case wingsUp:
		px = [][2]int{{0, 7}, {0, 8}, {1, 8}, {1, 9}, {2, 9}, {1, 10}, {2, 10}, {2, 11}}
	}
	for _, p := range px {
		s.set(p[0], p[1], 'b')
		s.set(19-p[0], p[1], 'b')
	}
}

func owl(p pose) Sprite {
	s := owlBase.clone()
	drawEyes(s, p.eyes, p.look)
	drawWings(s, p.wings)
	if p.hop {
		// Lift the bird one row off the branch; the feet dangle.
		bird := append(Sprite{}, s[1:owlRows]...)
		bird[len(bird)-1] = ".......K....K......."
		s = append(append(bird, strings.Repeat(".", 20)), s[owlRows:]...)
	}
	return s
}

func rep(p pose, n int) []pose {
	out := make([]pose, n)
	for i := range out {
		out[i] = p
	}
	return out
}

func seq(parts ...[]pose) []Sprite {
	var out []Sprite
	for _, ps := range parts {
		for _, p := range ps {
			out = append(out, owl(p))
		}
	}
	return out
}

var (
	idle    = pose{}
	blink   = pose{eyes: eyesShut}
	left    = pose{look: -1}
	right   = pose{look: 1}
	flapOut = pose{eyes: eyesHappy, wings: wingsOut}
	flapUp  = pose{eyes: eyesHappy, wings: wingsUp}
	hop     = pose{eyes: eyesHappy, wings: wingsUp, hop: true}
	hopOut  = pose{eyes: eyesHappy, wings: wingsOut, hop: true}
	glad    = pose{eyes: eyesHappy}
)

// Idle loop: Ray looks around, blinks and stretches the wings now and then.
var idleSeq = seq(
	rep(idle, 12), rep(blink, 1), rep(idle, 8),
	rep(left, 6), rep(idle, 2), rep(right, 6), rep(idle, 5),
	rep(blink, 1), rep(idle, 2), rep(blink, 1), rep(idle, 4),
	rep(flapOut, 2), rep(flapUp, 2), rep(flapOut, 2), rep(glad, 4),
)

// Party loop: Ray takes off from the branch, flaps and lands.
var partySeq = seq(
	rep(flapOut, 2), rep(hop, 2), rep(hopOut, 2), rep(hop, 2), rep(hopOut, 2),
	rep(flapUp, 2), rep(glad, 3), rep(flapOut, 2), rep(flapUp, 2), rep(glad, 3),
)

var sleepSprite = owl(blink)

// Owl returns a frame of the idle animation.
func Owl(frame int) Sprite { return idleSeq[mod(frame, len(idleSeq))] }

// Party returns a frame of the celebration animation.
func Party(frame int) Sprite { return partySeq[mod(frame, len(partySeq))] }

// Sleeping returns Ray with closed eyes.
func Sleeping() Sprite { return sleepSprite }

func mod(a, n int) int { return ((a % n) + n) % n }

// Medal is the badge medal: 'M' metal, 'm' rim, 'S' star, 'R'/'r' ribbon.
var Medal = Sprite{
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
}

// MedalPalette colors the medal in the given metal color.
func MedalPalette(metal, rim string) Palette {
	return Palette{'M': metal, 'm': rim, 'S': "#FFF8E1", 'R': "#C83C3C", 'r': "#3C5AB4"}
}

// LockedMedalPalette is the grey medal of a badge not earned yet.
var LockedMedalPalette = Palette{'M': "#4B5058", 'm': "#383C42", 'S': "#5E646C", 'R': "#3E4248", 'r': "#33373C"}
