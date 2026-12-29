package ui

import (
	"context"
	"errors"
	"fmt"
	"path/filepath"
	"strings"
	"testing"
	"time"

	tea "github.com/charmbracelet/bubbletea"
	"github.com/charmbracelet/lipgloss"

	"lastdose/internal/achievements"
	"lastdose/internal/netclock"
	"lastdose/internal/secret"
	"lastdose/internal/store"
)

// fakeNet stands in for the network time servers.
type fakeNet struct {
	t    time.Time
	down bool
}

func (f *fakeNet) source(context.Context) (netclock.Sample, error) {
	if f.down {
		return netclock.Sample{}, errors.New("offline")
	}
	return netclock.Sample{Net: f.t, Local: time.Now(), Precise: true, Source: "fake"}, nil
}

type env struct {
	t     *testing.T
	path  string
	net   *fakeNet
	clock *netclock.Clock
	key   []byte
}

func newEnv(t *testing.T) *env {
	f := &fakeNet{t: time.Date(2026, 10, 4, 12, 0, 0, 0, time.UTC)}
	key, _ := secret.NewKey()
	return &env{t: t, path: filepath.Join(t.TempDir(), "state.json"), net: f, clock: netclock.New(f.source), key: key}
}

// open starts the app like a fresh launch and feeds it the sync result.
func (e *env) open() Model {
	e.t.Helper()
	st, err := store.Open(e.path, e.key)
	if err != nil {
		e.t.Fatal(err)
	}
	m := New(Options{
		Store:        st,
		Clock:        e.clock,
		LookupTZ:     func(context.Context) (string, error) { return "Europe/Berlin", nil },
		FinalMessage: func() (string, error) { return "MY OWN TEXT", nil },
	})
	return e.sync(m)
}

// sync advances the network clock to e.net.t and delivers the result.
func (e *env) sync(m Model) Model {
	e.t.Helper()
	err := e.clock.Sync(context.Background())
	msg := syncMsg{err: err}
	if !m.synced && err == nil {
		msg.zone = "Europe/Berlin"
	}
	next, _ := m.Update(msg)
	next, _ = next.(Model).Update(tickMsg{})
	return next.(Model)
}

func press(t *testing.T, m Model, keys ...string) Model {
	t.Helper()
	for _, k := range keys {
		var msg tea.KeyMsg
		switch k {
		case "enter":
			msg = tea.KeyMsg{Type: tea.KeyEnter}
		case "esc":
			msg = tea.KeyMsg{Type: tea.KeyEsc}
		case "tab":
			msg = tea.KeyMsg{Type: tea.KeyTab}
		default:
			msg = tea.KeyMsg{Type: tea.KeyRunes, Runes: []rune(k)}
		}
		next, _ := m.Update(msg)
		m = next.(Model)
	}
	return m
}

func TestResizeBeforeSync(t *testing.T) {
	e := newEnv(t)
	e.net.down = true
	m := e.open()
	next, _ := m.Update(tea.WindowSizeMsg{Width: 100, Height: 30})
	_ = next.(Model).View()
}

func TestOfflineBlocksStart(t *testing.T) {
	e := newEnv(t)
	e.net.down = true
	m := e.open()
	if m.synced || m.screen != scrSync {
		t.Fatalf("must wait for network time, screen %v", m.screen)
	}
	if !strings.Contains(m.View(), "could not reach any time server") {
		t.Fatal("offline screen not shown")
	}
	e.net.down = false
	m = e.sync(m)
	if !m.synced || m.screen != scrTZ {
		t.Fatalf("after network is back expected tz screen, got %v", m.screen)
	}
	first, _ := m.tzList.SelectedItem().(tzItem)
	if first.zone != "Europe/Berlin" || !strings.HasPrefix(first.tag, "detected online") {
		t.Fatalf("online zone must be the preselected default: %+v", first)
	}
	if len(m.tzList.Items()) < 100 {
		t.Fatalf("picker should list every zone, has %d", len(m.tzList.Items()))
	}
}

func TestFullJourney(t *testing.T) {
	e := newEnv(t)
	m := e.open()

	// Default (online) zone, then smoking, then confirm start.
	m = press(t, m, "enter")
	if m.screen != scrHabit || m.tzName != "Europe/Berlin" {
		t.Fatalf("after tz: screen %v zone %q", m.screen, m.tzName)
	}
	m = press(t, m, "enter", "enter")
	if m.screen != scrDash || m.active != store.Smoking {
		t.Fatalf("tracking did not start: screen %v active %q", m.screen, m.active)
	}
	hs, _ := m.habit(store.Smoking)
	if d := hs.StartedAt.Sub(e.net.t); d < 0 || d > time.Second {
		t.Fatalf("start must use network time: %v vs %v", hs.StartedAt, e.net.t)
	}

	// Close the app; reopen 3 days later by network time.
	e.net.t = e.net.t.Add(3*24*time.Hour + time.Minute)
	m = e.open()
	if m.screen != scrDash || !strings.Contains(m.notice, "3d 0h ago") {
		t.Fatalf("reopen: screen %v notice %q", m.screen, m.notice)
	}
	if h, idx, ok := m.popup(); !ok || h != store.Smoking || idx != 0 {
		t.Fatalf("expected Day One popup, got %v %v %v", h, idx, ok)
	}
	m = press(t, m, "enter", "enter")
	if _, _, ok := m.popup(); ok {
		t.Fatal("no popups expected after acknowledging both")
	}

	// Jump past the last milestone: accept all, then the custom finale shows.
	e.net.t = e.net.t.Add(achievements.All[len(achievements.All)-1].Threshold)
	m = e.sync(m)
	m = press(t, m, "s")
	next, _ := m.Update(tickMsg{})
	m = next.(Model)
	if m.finale != store.Smoking || !strings.Contains(m.View(), "MY OWN TEXT") {
		t.Fatal("final modal with the configured text should open after the last badge")
	}
	m = press(t, m, "enter")
	if next, _ := m.Update(tickMsg{}); next.(Model).finale != "" {
		t.Fatal("final modal must not reopen once shown")
	}
}

func TestRelapseWipesEverything(t *testing.T) {
	e := newEnv(t)
	m := press(t, e.open(), "enter", "enter", "enter")
	e.net.t = e.net.t.Add(10 * 24 * time.Hour)
	m = press(t, e.sync(m), "s")

	// Default answer is "no": a stray enter must not wipe anything.
	m = press(t, m, "r", "enter")
	if _, ok := m.habit(store.Smoking); !ok || m.screen != scrDash {
		t.Fatal("enter on the default button must cancel the relapse")
	}

	m = press(t, m, "r", "y")
	if _, ok := m.habit(store.Smoking); ok {
		t.Fatal("relapse must delete the habit entirely")
	}
	if m.screen != scrHabit || !strings.Contains(m.View(), "zero badges") {
		t.Fatalf("relapse must send the user back to start, screen %v", m.screen)
	}

	// Reopening keeps nothing; starting again begins from zero with no badges.
	m = press(t, e.open(), "enter", "enter")
	hs, _ := m.habit(store.Smoking)
	if hs.Elapsed(e.net.t) > time.Second || hs.Acknowledged != 0 {
		t.Fatalf("restart must begin from scratch: %+v", hs)
	}
	if _, _, ok := m.popup(); ok {
		t.Fatal("no badges after a relapse")
	}
}

func TestTabReachesUntrackedHabit(t *testing.T) {
	e := newEnv(t)
	m := press(t, e.open(), "enter", "enter", "enter") // tz, smoking, start
	if m.active != store.Smoking {
		t.Fatalf("active %q", m.active)
	}

	m = press(t, m, "tab")
	if m.active != store.Alcohol || !strings.Contains(m.View(), "Not tracking alcohol yet") {
		t.Fatalf("tab must switch to the untracked habit, active %q", m.active)
	}
	// Cancelling the start dialog comes back to the dashboard, not elsewhere.
	m = press(t, m, "enter", "n")
	if m.screen != scrDash {
		t.Fatalf("cancel must return to dashboard, got %v", m.screen)
	}
	m = press(t, m, "enter", "enter")
	if _, ok := m.habit(store.Alcohol); !ok || m.screen != scrDash {
		t.Fatal("enter on an untracked tab must start its counter")
	}
	// From alcohol, tab through the remaining habits and back to the first.
	for range len(store.Habits) - 1 {
		m = press(t, m, "tab")
	}
	if m.active != store.Smoking {
		t.Fatalf("tab must wrap around, active %q", m.active)
	}
}

func TestFinaleCannotBeForced(t *testing.T) {
	e := newEnv(t)
	m := press(t, e.open(), "enter", "enter", "enter")

	unsealed := 0
	m.opt.FinalMessage = func() (string, error) { unsealed++; return "SECRET", nil }

	// Pretend every badge was seen, without the time actually passing.
	m.st.Update(func(s *store.State) { s.Habits[store.Smoking].Acknowledged = len(achievements.All) })
	next, _ := m.Update(tickMsg{})
	m = next.(Model)
	if m.finale != "" || unsealed != 0 || strings.Contains(m.View(), "SECRET") {
		t.Fatal("final message must not open before 2048 real days")
	}
}

func TestDemoNeverRevealsMessage(t *testing.T) {
	e := newEnv(t)
	m := press(t, e.open(), "enter", "enter", "enter")
	m.opt.Demo = true
	m.opt.FinalMessage = func() (string, error) { return "SECRET", nil }

	e.net.t = e.net.t.Add(achievements.All[len(achievements.All)-1].Threshold + time.Hour)
	m = press(t, e.sync(m), "s")
	next, _ := m.Update(tickMsg{})
	m = next.(Model)
	if m.finale == "" {
		t.Fatal("demo should still show the final modal")
	}
	if v := m.View(); strings.Contains(v, "SECRET") || !strings.Contains(v, "stays sealed") {
		t.Fatal("demo must show the placeholder, not the real message")
	}
}

// settle runs the commands a widget returned, feeding back the messages that
// arrive quickly (filter results) and dropping slow ones (timers, blinks).
func settle(m Model, cmd tea.Cmd) Model {
	if cmd == nil {
		return m
	}
	ch := make(chan tea.Msg, 1)
	go func() { ch <- cmd() }()
	select {
	case msg := <-ch:
		if batch, ok := msg.(tea.BatchMsg); ok {
			for _, c := range batch {
				m = settle(m, c)
			}
			return m
		}
		if msg == nil {
			return m
		}
		next, cmd := m.Update(msg)
		return settle(next.(Model), cmd)
	case <-time.After(50 * time.Millisecond):
		return m
	}
}

func TestTZSearch(t *testing.T) {
	e := newEnv(t)
	m := e.open()
	for _, k := range []string{"/", "T", "o", "k", "y", "o"} {
		next, cmd := m.Update(tea.KeyMsg{Type: tea.KeyRunes, Runes: []rune(k)})
		m = settle(next.(Model), cmd)
	}
	m = press(t, m, "enter") // accept the filter
	m = press(t, m, "enter") // pick the top match
	if m.tzName != "Asia/Tokyo" {
		t.Fatalf("search picked %q", m.tzName)
	}
}

func TestLayoutFitsSmallTerminal(t *testing.T) {
	e := newEnv(t)
	m := press(t, e.open(), "enter", "enter", "enter")
	for _, size := range [][2]int{{80, 24}, {100, 30}, {140, 40}} {
		next, _ := m.Update(tea.WindowSizeMsg{Width: size[0], Height: size[1]})
		mm := next.(Model)
		for _, scr := range []screen{scrDash, scrGallery, scrHabit, scrConfirmRelapse} {
			mm.screen = scr
			v := mm.View()
			if h := lipgloss.Height(v); h > size[1] {
				t.Errorf("%dx%d screen %v: %d rows", size[0], size[1], scr, h)
			}
			if w := lipgloss.Width(v); w > size[0] {
				t.Errorf("%dx%d screen %v: %d columns", size[0], size[1], scr, w)
			}
		}
	}
}

func TestModalsFitSmallTerminal(t *testing.T) {
	e := newEnv(t)
	m := press(t, e.open(), "enter", "enter", "enter")
	m.opt.FinalMessage = func() (string, error) {
		return strings.Repeat("A long and heartfelt line of congratulations for you.\n", 12), nil
	}
	check := func(what string) {
		t.Helper()
		for _, size := range [][2]int{{80, 24}, {120, 40}} {
			next, _ := m.Update(tea.WindowSizeMsg{Width: size[0], Height: size[1]})
			v := next.(Model).View()
			if h, w := lipgloss.Height(v), lipgloss.Width(v); h > size[1] || w > size[0] {
				t.Errorf("%s at %dx%d is %dx%d", what, size[0], size[1], w, h)
			}
		}
	}

	e.net.t = e.net.t.Add(30 * time.Hour)
	m = e.sync(m)
	if _, _, ok := m.popup(); !ok {
		t.Fatal("expected a popup")
	}
	check("achievement popup")

	e.net.t = e.net.t.Add(achievements.All[len(achievements.All)-1].Threshold)
	m = press(t, e.sync(m), "s")
	next, _ := m.Update(tickMsg{})
	m = next.(Model)
	if m.finale == "" {
		t.Fatal("expected the final modal")
	}
	check("final modal")
}

// layoutHeights is dense where layouts switch and sparse above.
var layoutHeights = func() []int {
	var hs []int
	for h := minH; h <= 32; h++ {
		hs = append(hs, h)
	}
	return append(hs, 36, 40, 44, 45, 60)
}()

// Every screen must fit every window and keep its essential content.
func TestLayoutAdapts(t *testing.T) {
	for part := range 4 {
		t.Run(fmt.Sprint("part ", part), func(t *testing.T) {
			t.Parallel()
			checkScreens(t, minW+7*part, 28)
		})
	}
}

func checkScreens(t *testing.T, fromW, stepW int) {
	e := newEnv(t)
	m := press(t, e.open(), "enter", "enter", "enter")
	m.notice = "Last opened Oct 01, 2026 10:00, 3d 2h ago. Every second of it counts."
	m.flash = "Smoking counter wiped: zero time, zero badges. Start again when you're ready."
	m.pending = store.Smoking
	last := len(store.Habits) - 1
	m.habitCursor = last
	m.galleryCursor = len(achievements.All) - 1

	for w := fromW; w <= 220; w += stepW {
		for _, h := range layoutHeights {
			next, _ := m.Update(tea.WindowSizeMsg{Width: w, Height: h})
			check := func(name string, mm Model, want ...string) {
				t.Helper()
				v := mm.View()
				if gw, gh := lipgloss.Width(v), lipgloss.Height(v); gw > w || gh != h {
					// Fewer rows than the window would leave stale ones after a resize.
					t.Errorf("%s at %dx%d is %dx%d", name, w, h, gw, gh)
				}
				for _, s := range want {
					if !strings.Contains(v, s) {
						t.Errorf("%s at %dx%d lost %q:\n%s", name, w, h, s, v)
					}
				}
			}
			mm := next.(Model)
			for _, s := range []struct {
				scr  screen
				want []string
			}{
				{scrDash, []string{"Smoking", "SMOKE-FREE FOR", "NEXT", "quit"}},
				{scrGallery, []string{"Badges", "› ", "quit"}},
				{scrHabit, []string{"› " + habitTitle(store.Habits[last]), "quit"}},
				{scrConfirmStart, []string{"Start", "cancel"}},
				{scrConfirmRelapse, []string{"Relapsed?", "Yes", "No", "cancel"}},
				{scrTZ, []string{"Europe/Berlin", "quit"}},
				{scrTZInput, []string{"IANA", "> ", "save"}},
			} {
				mm.screen = s.scr
				if s.scr == scrGallery {
					bw, bh := mm.bodySize(galleryKeys)
					if !galleryCompact(bw, bh) {
						s.want[1] = "Last Dose"
					}
				}
				check(fmt.Sprint("screen ", s.scr), mm, s.want...)
			}
			mm.screen, mm.active = scrDash, store.Alcohol
			check("idle tab", mm, "Not tracking", "Start counter", "quit")
			mm.synced, mm.syncing, mm.screen = false, false, scrSync
			check("sync", mm, "could not reach", "retry", "quit")
			if t.Failed() {
				return
			}
		}
	}

}

// Tiny windows must not panic or overflow.
func TestTinyWindow(t *testing.T) {
	t.Parallel()
	m := press(t, newEnv(t).open(), "enter", "enter", "enter")
	for w := 1; w < minW; w++ {
		for h := 1; h < minH; h++ {
			next, _ := m.Update(tea.WindowSizeMsg{Width: w, Height: h})
			if v := next.(Model).View(); !fits(v, w, h) {
				t.Fatalf("overflow at %dx%d", w, h)
			}
		}
	}

}

func TestPopupAdapts(t *testing.T) {
	t.Parallel()
	e := newEnv(t)
	m := press(t, e.open(), "enter", "enter", "enter")
	e.net.t = e.net.t.Add(100 * time.Hour)
	m = e.sync(m)
	for w := minW; w <= 160; w += 7 {
		for _, h := range layoutHeights {
			next, _ := m.Update(tea.WindowSizeMsg{Width: w, Height: h})
			v := next.(Model).View()
			if !fits(v, w, h) || !strings.Contains(v, "Day One") || !strings.Contains(v, "accept all") {
				t.Fatalf("popup broken at %dx%d:\n%s", w, h, v)
			}
		}
	}
}

// The message is shown once, so closing it unread must be impossible.
func TestFinaleWaitsForReadableWindow(t *testing.T) {
	e := newEnv(t)
	m := press(t, e.open(), "enter", "enter", "enter")
	m.finale = store.Smoking
	m.finalText = strings.Repeat("A long line of congratulations for you.\n", 12)

	next, _ := m.Update(tea.WindowSizeMsg{Width: 40, Height: 12})
	m = press(t, next.(Model), "enter")
	if m.finale == "" || !strings.Contains(m.View(), "Enlarge") {
		t.Fatal("an unreadable message must stay open")
	}
	next, _ = m.Update(tea.WindowSizeMsg{Width: 80, Height: 24})
	if m = press(t, next.(Model), "enter"); m.finale != "" {
		t.Fatal("a readable message must close")
	}
}

func TestEventLog(t *testing.T) {
	e := newEnv(t)
	start := e.net.t
	m := press(t, e.open(), "enter", "enter", "enter")

	// Two badges are reached while the app is closed.
	e.net.t = start.Add(50 * time.Hour)
	m = press(t, e.open(), "s")
	m = press(t, m, "r", "y")
	m = e.open() // the log survives a relapse and a restart

	var got []string
	for _, ev := range m.st.Log().Events(store.Smoking) {
		got = append(got, fmt.Sprintf("%s %s %s", ev.Time.Sub(start).Round(time.Minute), ev.Kind, ev.Badge))
	}
	want := []string{"0s start ", "24h0m0s badge Day One", "48h0m0s badge Second Wind", "50h0m0s relapse ", "50h0m0s reset "}
	if strings.Join(got, ";") != strings.Join(want, ";") {
		t.Fatalf("got %q", got)
	}

	m = press(t, m, "enter", "enter") // start again
	view := func(w, h int) string {
		next, _ := m.Update(tea.WindowSizeMsg{Width: w, Height: h})
		return next.(Model).View()
	}
	v := view(117, 50)
	last := -1
	for _, s := range []string{"quit", "LOG", "Counter started", "Counter reset", "Relapsed", "Second Wind", "Oct 05, 2026 14:00:0", "Day One · 24 hours", "Counter started"} {
		i := strings.Index(v[last+1:], s)
		if i < 0 {
			t.Fatalf("%q missing or out of order:\n%s", s, v)
		}
		last += 1 + i
	}
	if v := view(117, 31); !strings.Contains(v, "earlier") || lipgloss.Height(v) != 31 {
		t.Fatalf("a long log must be cut to the window:\n%s", v)
	}
	if v := view(80, 24); strings.Contains(v, "LOG") || !strings.Contains(v, "quit") {
		t.Fatalf("no room for the log here:\n%s", v)
	}
	if v := press(t, m, "tab").View(); strings.Contains(v, "Relapsed") {
		t.Fatal("events of another habit shown")
	}
}

func TestHabitGridKeys(t *testing.T) {
	m := press(t, newEnv(t).open(), "enter")
	for _, c := range []struct{ w, h, cols int }{{140, 40, 3}, {80, 24, 2}, {40, 20, 1}} {
		next, _ := m.Update(tea.WindowSizeMsg{Width: c.w, Height: c.h})
		mm := next.(Model)
		if got := mm.habitCols(); got != c.cols {
			t.Fatalf("%dx%d has %d columns, want %d", c.w, c.h, got, c.cols)
		}
		if mm = press(t, mm, "j"); mm.habitCursor != c.cols {
			t.Fatalf("down moved to %d, want %d", mm.habitCursor, c.cols)
		}
		if mm = press(t, mm, "k"); mm.habitCursor != 0 {
			t.Fatalf("up moved to %d", mm.habitCursor)
		}
	}
	for _, h := range store.Habits {
		if habitTitle(h) == string(h) || habitFree(h) == "Clean for" {
			t.Errorf("%s has no title or phrase", h)
		}
	}
}
