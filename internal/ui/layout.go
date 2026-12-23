package ui

import (
	"strings"

	"github.com/charmbracelet/bubbles/key"
	"github.com/charmbracelet/lipgloss"
)

const (
	// Below this size nothing useful fits, so the app asks for a larger window.
	minW, minH = 34, 10
	// Pages stop growing here and are centered in larger windows.
	maxPageW, maxPageH = 144, 44
	// Shorter windows drop outer spacing and informational lines.
	tightH = 18
)

func (m Model) tooSmall() bool { return m.w < minW || m.h < minH }

func (m Model) tight() bool { return m.h < tightH }

func (m Model) sidePad() int {
	if m.w < 50 {
		return 1
	}
	return 2
}

// pageW is the width available to everything on a page.
func (m Model) pageW() int { return min(m.w, maxPageW) - 2*m.sidePad() }

// pageParts renders what surrounds the body: header with status, and help.
func (m Model) pageParts(keys []key.Binding) (top, bottom string) {
	w := m.pageW()
	head := []string{m.viewHeader(w)}
	for _, line := range m.statusLines() {
		if m.tight() {
			line = clip(line, w, 1)
		}
		head = append(head, wrap(line, w))
	}
	help := m.helpLines(keys, w)
	if !m.tight() {
		head = append([]string{""}, append(head, "")...)
		help = "\n" + help
	}
	return strings.Join(head, "\n"), help
}

// bodySize is the room a page leaves for its body.
func (m Model) bodySize(keys []key.Binding) (w, h int) {
	top, bottom := m.pageParts(keys)
	return m.pageW(), max(min(m.h, maxPageH)-lipgloss.Height(top)-lipgloss.Height(bottom), 1)
}

// page frames a screen: header, status lines, body and the key help. The body
// is told how much room it has.
func (m Model) page(body func(w, h int) string, keys ...key.Binding) string {
	return m.pageWithFooter(body, func(int, int) string { return "" }, keys...)
}

// pageWithFooter is a page that offers the rows left under the key help to
// footer. The body never shrinks for it.
func (m Model) pageWithFooter(body, footer func(w, h int) string, keys ...key.Binding) string {
	top, bottom := m.pageParts(keys)
	w, h := m.bodySize(keys)
	content := lipgloss.JoinVertical(lipgloss.Left, top, clip(body(w, h), w, h), bottom)
	if room := min(m.h, maxPageH) - lipgloss.Height(content) - 1; room > 0 {
		if f := footer(w, room); f != "" {
			content += "\n\n" + clip(f, w, room)
		}
	}
	out := lipgloss.NewStyle().Padding(0, m.sidePad()).Render(content)
	if m.w > maxPageW || m.h > maxPageH {
		// A frame of constant size keeps content still when screens change.
		out = lipgloss.Place(min(m.w, maxPageW), min(m.h, maxPageH), lipgloss.Left, lipgloss.Top, out)
		return m.place(out)
	}
	// Cover every row: terminals may shift old content on resize, and the
	// renderer does not erase rows it never drew.
	return lipgloss.NewStyle().Height(m.h).Render(out)
}

// place centers s in the window.
func (m Model) place(s string) string {
	return lipgloss.Place(m.w, m.h, lipgloss.Center, lipgloss.Center, clip(s, m.w, m.h))
}

func (m Model) viewTooSmall(text string) string {
	return m.place(wrap(sWarn.Render(text), max(m.w, 1)))
}

// helpLines renders key help, continuing on new lines instead of cutting it.
func (m Model) helpLines(keys []key.Binding, w int) string {
	sep := m.help.Styles.ShortSeparator.Render(m.help.ShortSeparator)
	var lines []string
	cur := ""
	for _, k := range keys {
		item := m.help.ShortHelpView([]key.Binding{k})
		switch {
		case cur == "":
			cur = item
		case lipgloss.Width(cur+sep+item) <= w:
			cur += sep + item
		default:
			lines = append(lines, cur)
			cur = item
		}
	}
	return strings.Join(append(lines, cur), "\n")
}

func fits(s string, w, h int) bool {
	return lipgloss.Width(s) <= w && lipgloss.Height(s) <= h
}

// firstFit returns the first variant that fits, or the last one. Order them
// from the richest to the most compact.
func firstFit(w, h int, variants ...string) string {
	for _, v := range variants {
		if fits(v, w, h) {
			return v
		}
	}
	return variants[len(variants)-1]
}

// wrap breaks lines only when s is wider than w.
func wrap(s string, w int) string {
	if lipgloss.Width(s) <= w {
		return s
	}
	return lipgloss.NewStyle().Width(w).Render(s)
}

func clip(s string, w, h int) string {
	return lipgloss.NewStyle().MaxWidth(max(w, 1)).MaxHeight(max(h, 1)).Render(s)
}

// window returns at most h lines, scrolled so that the cursor line is visible.
func window(lines []string, cursor, h int) []string {
	h = max(h, 1)
	if len(lines) <= h {
		return lines
	}
	start := min(max(cursor-h/2, 0), len(lines)-h)
	return lines[start : start+h]
}
