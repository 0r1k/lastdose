package art

import (
	"testing"
	"unicode/utf8"
)

func checkSprite(t *testing.T, name string, s Sprite, pal Palette) {
	t.Helper()
	if len(s) != len(s.clone()) || len(s) == 0 {
		t.Fatalf("%s: empty sprite", name)
	}
	w := len(s[0])
	for y, row := range s {
		if len(row) != w {
			t.Fatalf("%s row %d: width %d, want %d", name, y, len(row), w)
		}
		for _, c := range []byte(row) {
			if _, ok := pal[c]; !ok && c != '.' {
				t.Fatalf("%s row %d: letter %q has no color", name, y, c)
			}
		}
	}
}

func TestOwlFramesStable(t *testing.T) {
	// Every frame must have the same size so the animation does not jump.
	for f := 0; f < len(idleSeq)+len(partySeq); f++ {
		for name, s := range map[string]Sprite{"idle": Owl(f), "party": Party(f), "sleep": Sleeping()} {
			checkSprite(t, name, s, OwlPalette)
			if len(s) != len(owlBase) {
				t.Fatalf("%s frame %d: %d rows, want %d", name, f, len(s), len(owlBase))
			}
		}
	}
}

func TestMedal(t *testing.T) {
	checkSprite(t, "medal", Medal, MedalPalette("#000000", "#000000"))
	checkSprite(t, "locked medal", Medal, LockedMedalPalette)
}

func TestBigDigits(t *testing.T) {
	rows := BigDigits("1234567890", 2)
	if len(rows) != 3 {
		t.Fatalf("rows = %d", len(rows))
	}
	// 10 digits * 3 pixels * scale 2 + 9 gaps.
	want := 10*3*2 + 9
	for _, r := range rows {
		if n := utf8.RuneCountInString(r); n != want {
			t.Fatalf("row width %d, want %d", n, want)
		}
	}
}
