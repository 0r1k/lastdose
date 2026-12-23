package ui

import (
	"fmt"
	"strings"

	"github.com/charmbracelet/lipgloss"

	"lastdose/internal/achievements"
	"lastdose/internal/store"
)

// syncLog records the start and the earned badges of every running counter.
// Known events are skipped, so this also fills in badges earned while the app
// was closed and counters started before the log existed.
func (m *Model) syncLog() {
	var events []store.Event
	for _, h := range m.tracked() {
		hs, _ := m.habit(h)
		events = append(events, store.Event{Time: hs.StartedAt, Habit: h, Kind: store.EventStart})
		for _, a := range achievements.All[:achievements.Unlocked(hs.Elapsed(m.now))] {
			events = append(events, store.Event{
				Time: hs.StartedAt.Add(a.Threshold), Habit: h, Kind: store.EventBadge, Badge: a.Name})
		}
	}
	m.record(events...)
}

func (m *Model) record(events ...store.Event) {
	m.logErr = ""
	if err := m.st.Log().Record(events...); err != nil {
		m.logErr = err.Error()
	}
}

// viewLog lists the active habit's events, newest first, in at most h rows.
func (m Model) viewLog(w, h int) string {
	events := m.st.Log().Events(m.active)
	if len(events) == 0 || h < 2 {
		return ""
	}
	lines := []string{sLabel.Render("LOG")}
	for i := len(events) - 1; i >= 0; i-- {
		if len(lines) == h-1 && i > 0 {
			lines = append(lines, sMuted.Render(fmt.Sprintf("… %d earlier", i+1)))
			break
		}
		e := events[i]
		lines = append(lines, clip(sMuted.Render(e.Time.In(m.loc).Format(dateTimeLayout))+"  "+m.eventText(e), w, 1))
	}
	return strings.Join(lines, "\n")
}

func (m Model) eventText(e store.Event) string {
	switch e.Kind {
	case store.EventStart:
		return sGood.Render("▶ Counter started")
	case store.EventBadge:
		for _, a := range achievements.All {
			if a.Name == e.Badge {
				return lipgloss.NewStyle().Foreground(tierColor(a.Index, m.frame)).Render("★ ") +
					sText.Render("Badge earned: "+a.Name) + sMuted.Render(" · "+milestone(a.Threshold))
			}
		}
		return sText.Render("★ Badge earned: " + e.Badge)
	case store.EventRelapse:
		return sBad.Render("✗ Relapsed")
	case store.EventReset:
		return sWarn.Render("○ Counter reset to zero") + sMuted.Render(" · it ran for "+compact(e.Lasted))
	}
	return sText.Render(string(e.Kind))
}
