package ui

import (
	"fmt"
	"strings"
	"sync"

	"github.com/charmbracelet/lipgloss"

	"lastdose/internal/achievements"
	"lastdose/internal/art"
)

var (
	colPrimary = lipgloss.Color("#8B7CF6")
	colTeal    = lipgloss.Color("#2DD4BF")
	colAccent  = lipgloss.Color("#F5C242")
	colOwl     = lipgloss.Color("#DEBE8C")
	colText    = lipgloss.Color("#E6EDF3")
	colMuted   = lipgloss.Color("#8B949E")
	colSubtle  = lipgloss.Color("#3D444D")
	colGood    = lipgloss.Color("#7EE787")
	colWarn    = lipgloss.Color("#E3B341")
	colBad     = lipgloss.Color("#FF7B72")
	colInk     = lipgloss.Color("#16161E")

	sLogo   = lipgloss.NewStyle().Bold(true).Foreground(colInk).Background(colPrimary).Padding(0, 1)
	sTitle  = lipgloss.NewStyle().Bold(true).Foreground(colText)
	sAccent = lipgloss.NewStyle().Bold(true).Foreground(colAccent)
	sText   = lipgloss.NewStyle().Foreground(colText)
	sMuted  = lipgloss.NewStyle().Foreground(colMuted)
	sLabel  = lipgloss.NewStyle().Bold(true).Foreground(colMuted)
	sGood   = lipgloss.NewStyle().Foreground(colGood)
	sWarn   = lipgloss.NewStyle().Foreground(colWarn)
	sBad    = lipgloss.NewStyle().Bold(true).Foreground(colBad)
	sOwl    = lipgloss.NewStyle().Bold(true).Foreground(colOwl)
	sDigits = lipgloss.NewStyle().Foreground(colTeal)
	sItalic = lipgloss.NewStyle().Italic(true).Foreground(colText)

	sCard     = lipgloss.NewStyle().Border(lipgloss.RoundedBorder()).BorderForeground(colSubtle).Padding(0, 2)
	sCardSel  = sCard.BorderForeground(colPrimary)
	sTabOn    = lipgloss.NewStyle().Bold(true).Foreground(colInk).Background(colPrimary).Padding(0, 2)
	sTabOff   = lipgloss.NewStyle().Foreground(colMuted).Background(lipgloss.Color("#262A33")).Padding(0, 2)
	sButton   = lipgloss.NewStyle().Foreground(colText).Background(lipgloss.Color("#30363D")).Padding(0, 3)
	sButtonOn = lipgloss.NewStyle().Bold(true).Foreground(colInk).Background(colAccent).Padding(0, 3)
	sDanger   = lipgloss.NewStyle().Bold(true).Foreground(colInk).Background(colBad).Padding(0, 3)
)

// rainbow cycles through the final badge's colors.
var rainbow = []lipgloss.Color{"#FF6B6B", "#FFA94D", "#FFD43B", "#69DB7C", "#4DABF7", "#9775FA", "#F783AC"}

// tierColor gives bronze, silver and gold tiers; the final badge shimmers.
func tierColor(idx, frame int) lipgloss.Color {
	switch {
	case idx == len(achievements.All)-1:
		return rainbow[(frame/2)%len(rainbow)]
	case idx >= 8:
		return "#FFD24A"
	case idx >= 4:
		return "#C9D1D9"
	}
	return "#D8894B"
}

// darken scales a #rrggbb color toward black.
func darken(c lipgloss.Color, f float64) string {
	var r, g, b int
	if _, err := fmt.Sscanf(string(c), "#%02x%02x%02x", &r, &g, &b); err != nil {
		return string(c)
	}
	return fmt.Sprintf("#%02X%02X%02X", int(float64(r)*f), int(float64(g)*f), int(float64(b)*f))
}

func medalPalette(idx, frame int) art.Palette {
	c := tierColor(idx, frame)
	return art.MedalPalette(string(c), darken(c, 0.65))
}

var (
	spriteMu    sync.Mutex
	spriteCache = map[string]string{}
)

// sprite renders pixel art with half blocks: each terminal cell shows two
// pixels, the upper one as foreground of "▀" and the lower one as background.
func sprite(s art.Sprite, pal art.Palette) string {
	key := strings.Join(s, "\n") + fmt.Sprint(pal)
	spriteMu.Lock()
	defer spriteMu.Unlock()
	if out, ok := spriteCache[key]; ok {
		return out
	}
	var b strings.Builder
	for y := 0; y < len(s); y += 2 {
		if y > 0 {
			b.WriteByte('\n')
		}
		for x := 0; x < len(s[y]); x++ {
			top, bottom := s[y][x], byte('.')
			if y+1 < len(s) {
				bottom = s[y+1][x]
			}
			ct, okT := pal[top]
			cb, okB := pal[bottom]
			switch {
			case okT && okB:
				b.WriteString(lipgloss.NewStyle().Foreground(lipgloss.Color(ct)).Background(lipgloss.Color(cb)).Render("▀"))
			case okT:
				b.WriteString(lipgloss.NewStyle().Foreground(lipgloss.Color(ct)).Render("▀"))
			case okB:
				b.WriteString(lipgloss.NewStyle().Foreground(lipgloss.Color(cb)).Render("▄"))
			default:
				b.WriteByte(' ')
			}
		}
	}
	out := b.String()
	if len(spriteCache) > 512 {
		spriteCache = map[string]string{}
	}
	spriteCache[key] = out
	return out
}
