// Package ui is the Bubble Tea interface of the tracker.
package ui

import (
	"context"
	"fmt"
	"strings"
	"sync"
	"time"

	"github.com/charmbracelet/bubbles/help"
	"github.com/charmbracelet/bubbles/list"
	"github.com/charmbracelet/bubbles/progress"
	"github.com/charmbracelet/bubbles/spinner"
	"github.com/charmbracelet/bubbles/textinput"
	tea "github.com/charmbracelet/bubbletea"

	"lastdose/internal/achievements"
	"lastdose/internal/netclock"
	"lastdose/internal/store"
	"lastdose/internal/tz"
)

// Options configures the UI.
type Options struct {
	Store *store.Store
	// Clock is the only source of time; the system clock is never trusted.
	Clock *netclock.Clock
	// LookupTZ detects the time zone online; nil skips online detection.
	LookupTZ func(ctx context.Context) (string, error)
	// FinalMessage unseals the congratulation shown after the last badge. It
	// is called only at that moment, never earlier.
	FinalMessage func() (string, error)
	// Demo marks a throwaway state: the real final message is never shown.
	Demo bool
}

type screen int

const (
	scrSync screen = iota
	scrTZ
	scrTZInput
	scrHabit
	scrConfirmStart
	scrDash
	scrGallery
	scrConfirmRelapse
)

const (
	frameEvery = 125 * time.Millisecond
	// saveEvery bounds how stale last_seen can get if the process is killed
	// with SIGKILL. The timer itself never depends on it: elapsed time is
	// always now - started_at.
	saveEvery = 10 * time.Second
	// retryEvery is the pause between failed attempts to reach time servers.
	retryEvery = 10 * time.Second
	// resyncEvery corrects drift; resyncMin throttles resyncs triggered by
	// clock jumps, suspend or a failed attempt. It is short because the network
	// usually comes back a few seconds after waking up.
	resyncEvery = 10 * time.Minute
	resyncMin   = 10 * time.Second
	syncTimeout = 10 * time.Second
)

type tickMsg struct{}

func tick() tea.Cmd {
	return tea.Tick(frameEvery, func(time.Time) tea.Msg { return tickMsg{} })
}

type syncMsg struct {
	err     error
	zone    string
	zoneErr error
}

// manualTZ marks the "enter by hand" row of the zone picker.
const manualTZ = "\x00manual"

// Model is the root Bubble Tea model.
type Model struct {
	opt   Options
	st    *store.Store
	now   time.Time
	frame int
	w, h  int

	screen screen
	// back is where the time zone picker returns to; scrTZ means first run.
	back screen

	// Network time state.
	synced      bool
	syncing     bool
	offline     bool
	retryAt     time.Time
	lastSyncTry time.Time

	tzName    string
	loc       *time.Location
	netTZ     string
	tzList    list.Model
	tzDefault string
	tzInput   textinput.Model
	tzErr     string

	spin spinner.Model
	bar  progress.Model
	help help.Model

	habitCursor int
	pending     store.Habit
	// startFrom is where cancelling the start dialog returns to.
	startFrom     screen
	active        store.Habit
	yes           bool
	galleryCursor int

	// finale is the habit whose final modal is open, if any.
	finale    store.Habit
	finalText string

	notice   string
	flash    string
	warn     string
	saveErr  string
	logErr   string
	lastSave time.Time
}

// New builds the model. Nothing is shown or saved until the network clock
// syncs, because there is no trusted time before that.
func New(opt Options) Model {
	m := Model{
		opt:     opt,
		st:      opt.Store,
		w:       80,
		h:       24,
		screen:  scrSync,
		back:    scrTZ,
		loc:     time.Local,
		syncing: true,
		spin:    newSpinner(),
		bar:     newProgress(),
		help:    newHelp(),
	}
	m.tzInput = textinput.New()
	m.tzInput.CharLimit = 64
	m.tzInput.Width = 40
	return m
}

// Init starts the animation clock and the first network sync.
func (m Model) Init() tea.Cmd { return tea.Batch(tick(), m.syncCmd(), m.spin.Tick) }

// syncCmd syncs the clock; before the first success it also looks up the
// time zone online, in parallel.
func (m Model) syncCmd() tea.Cmd {
	clock, lookup := m.opt.Clock, m.opt.LookupTZ
	if m.synced {
		lookup = nil
	}
	return func() tea.Msg {
		ctx, cancel := context.WithTimeout(context.Background(), syncTimeout)
		defer cancel()
		var msg syncMsg
		var wg sync.WaitGroup
		if lookup != nil {
			wg.Add(1)
			go func() {
				defer wg.Done()
				msg.zone, msg.zoneErr = lookup(ctx)
			}()
		}
		msg.err = clock.Sync(ctx)
		wg.Wait()
		return msg
	}
}

func (m *Model) trustedNow() time.Time {
	if t, ok := m.opt.Clock.Now(); ok {
		return t
	}
	return m.now
}

// begin runs once, after the first network sync succeeded.
func (m *Model) begin(msg syncMsg) {
	m.synced = true
	m.now = m.trustedNow()
	m.lastSave = m.now

	if msg.zoneErr == nil {
		m.netTZ = msg.zone
	}
	m.buildTZList()

	var lastSeen time.Time
	m.st.View(func(s *store.State) {
		m.tzName = s.Timezone
		lastSeen = s.LastSeen
	})
	if m.tzName != "" {
		if loc, err := tz.Load(m.tzName); err == nil {
			m.loc = loc
		} else {
			m.warn = fmt.Sprintf("Saved time zone %q is unknown, please pick one again.", m.tzName)
			m.tzName = ""
		}
	}
	if !lastSeen.IsZero() {
		if away := m.now.Sub(lastSeen); away >= time.Minute {
			m.notice = fmt.Sprintf("Last opened %s, %s ago. Every second of it counts.",
				lastSeen.In(m.loc).Format(dateHMLayout), short(away))
		}
	}
	if dropped := m.st.Tampered(); len(dropped) > 0 {
		var names []string
		for _, h := range dropped {
			names = append(names, habitTitle(h))
		}
		m.warn = fmt.Sprintf("state.json was edited by hand. Discarded: %s. Start the counter again.", strings.Join(names, ", "))
	}
	m.touch()

	switch tracked := m.tracked(); {
	case m.tzName == "":
		m.screen = scrTZ
	case len(tracked) == 0:
		m.screen = scrHabit
	default:
		m.screen = scrDash
		m.active = tracked[0]
	}
}

// buildTZList fills the zone picker: the zone detected online first (the
// default), then the system zone, then every known zone, then manual entry.
func (m *Model) buildTZList() {
	var items []list.Item
	seen := map[string]bool{}
	add := func(zone, tag string) {
		if zone == "" || seen[zone] {
			return
		}
		loc, err := tz.Load(zone)
		if err != nil {
			return
		}
		seen[zone] = true
		items = append(items, tzItem{zone: zone, tag: tag, offset: utcOffset(loc, m.now)})
	}
	system := tz.Detect()
	if m.netTZ != "" && m.netTZ == system {
		add(m.netTZ, "detected online, same as system")
	}
	add(m.netTZ, "detected online")
	add(system, "system")
	for _, z := range tz.All() {
		add(z, "")
	}
	m.tzDefault = items[0].(tzItem).zone
	m.tzInput.Placeholder = m.tzDefault
	items = append(items, tzItem{zone: manualTZ})
	m.tzList = newTZList(items)
	m.fitTZ()
}

// fitTZ sizes the zone list to the room its page has. Small windows get
// one-line items and no list chrome.
func (m *Model) fitTZ() {
	if m.tzList.Items() == nil { // the list exists only after the first sync
		return
	}
	w, h := m.bodySize(m.tzKeys())
	h -= strings.Count(m.tzIntro(w, h), "\n")
	roomy := h >= 12
	m.tzList.SetDelegate(tzDelegate(roomy))
	m.tzList.SetShowStatusBar(roomy)
	m.tzList.SetShowPagination(roomy)
	m.tzList.SetSize(min(w, 100), h)
}

func (m *Model) touch() {
	if !m.synced {
		return
	}
	m.lastSave = m.now
	if err := m.st.Touch(m.now); err != nil {
		m.saveErr = err.Error()
	} else {
		m.saveErr = ""
	}
}

func (m *Model) update(f func(s *store.State)) {
	if err := m.st.Update(f); err != nil {
		m.saveErr = err.Error()
	} else {
		m.saveErr = ""
	}
}

func (m Model) quit() (tea.Model, tea.Cmd) {
	m.now = m.trustedNow()
	m.touch()
	return m, tea.Quit
}

// tracked lists habits currently being tracked, in display order.
func (m *Model) tracked() []store.Habit {
	var out []store.Habit
	m.st.View(func(s *store.State) {
		for _, h := range store.Habits {
			if s.Habits[h] != nil {
				out = append(out, h)
			}
		}
	})
	return out
}

// habit returns a copy of the habit state, or false if it is not tracked.
func (m *Model) habit(h store.Habit) (store.HabitState, bool) {
	var hs store.HabitState
	var ok bool
	m.st.View(func(s *store.State) {
		if p := s.Habits[h]; p != nil {
			hs, ok = *p, true
		}
	})
	return hs, ok
}

// popup returns the oldest unlocked achievement the user has not seen yet.
func (m *Model) popup() (store.Habit, int, bool) {
	for _, h := range m.tracked() {
		hs, _ := m.habit(h)
		if n := achievements.Unlocked(hs.Elapsed(m.now)); hs.Acknowledged < n {
			return h, hs.Acknowledged, true
		}
	}
	return "", 0, false
}

func (m *Model) pendingCount() int {
	total := 0
	for _, h := range m.tracked() {
		hs, _ := m.habit(h)
		if n := achievements.Unlocked(hs.Elapsed(m.now)) - hs.Acknowledged; n > 0 {
			total += n
		}
	}
	return total
}

// checkFinale opens the final modal for a habit that really reached the last
// achievement (by network time, not by counters in the file) and has not
// seen the congratulation yet. Only then is the message unsealed.
func (m *Model) checkFinale() {
	if m.finale != "" {
		return
	}
	last := len(achievements.All)
	for _, h := range m.tracked() {
		hs, _ := m.habit(h)
		if hs.FinalShown || hs.Acknowledged < last || achievements.Unlocked(hs.Elapsed(m.now)) < last {
			continue
		}
		m.finale = h
		m.finalText = m.unsealFinal()
		return
	}
}

func (m *Model) unsealFinal() string {
	if m.opt.Demo {
		return "This is a demo, so the real message stays sealed.\nIt opens only at the end of a real 2048-day journey."
	}
	if m.opt.FinalMessage == nil {
		return ""
	}
	text, err := m.opt.FinalMessage()
	if err != nil {
		return "This build cannot open the sealed message (" + err.Error() + ").\nOfficial releases reveal it."
	}
	return text
}

func (m *Model) overlaysAllowed() bool {
	return m.screen == scrDash || m.screen == scrGallery
}

// Update handles messages.
func (m Model) Update(msg tea.Msg) (tea.Model, tea.Cmd) {
	switch msg := msg.(type) {
	case tea.WindowSizeMsg:
		m.w, m.h = msg.Width, msg.Height
		m.fitTZ()
		return m, nil

	case spinner.TickMsg:
		if m.synced {
			return m, nil // the spinner is only shown while syncing
		}
		var cmd tea.Cmd
		m.spin, cmd = m.spin.Update(msg)
		return m, cmd

	case syncMsg:
		m.syncing = false
		m.lastSyncTry = time.Now()
		if msg.err != nil {
			if m.synced {
				// Keep counting on the internal clock until the network is back.
				m.offline = true
			} else {
				m.retryAt = time.Now().Add(retryEvery)
			}
			return m, nil
		}
		m.offline = false
		if !m.synced {
			m.begin(msg)
		}
		m.now = m.trustedNow()
		m.syncLog()
		return m, nil

	case tickMsg:
		m.frame++
		if !m.synced {
			if !m.syncing && !time.Now().Before(m.retryAt) {
				m.syncing = true
				return m, tea.Batch(tick(), m.syncCmd())
			}
			return m, tick()
		}
		m.now = m.trustedNow()
		if m.now.Sub(m.lastSave) >= saveEvery {
			m.touch()
			m.syncLog()
		}
		if m.overlaysAllowed() {
			m.checkFinale()
		}
		since := time.Since(m.lastSyncTry)
		if !m.syncing && since >= resyncMin && (since >= resyncEvery || m.offline || m.opt.Clock.NeedsResync()) {
			m.syncing = true
			return m, tea.Batch(tick(), m.syncCmd())
		}
		return m, tick()

	case tea.KeyMsg:
		if msg.String() == "ctrl+c" {
			return m.quit()
		}
		if m.finale != "" {
			return m.keyFinale(msg)
		}
		if m.overlaysAllowed() {
			if h, idx, ok := m.popup(); ok {
				return m.keyPopup(msg, h, idx)
			}
		}
		switch m.screen {
		case scrSync:
			return m.keySync(msg)
		case scrTZ:
			return m.keyTZ(msg)
		case scrTZInput:
			return m.keyTZInput(msg)
		case scrHabit:
			return m.keyHabit(msg)
		case scrConfirmStart, scrConfirmRelapse:
			return m.keyConfirm(msg)
		case scrDash:
			return m.keyDash(msg)
		case scrGallery:
			return m.keyGallery(msg)
		}
	}
	// Widgets that run their own commands (list filtering, cursor blink).
	switch m.screen {
	case scrTZ:
		return m, m.passList(msg)
	case scrTZInput:
		var cmd tea.Cmd
		m.tzInput, cmd = m.tzInput.Update(msg)
		return m, cmd
	}
	return m, nil
}

func (m Model) keySync(msg tea.KeyMsg) (tea.Model, tea.Cmd) {
	switch msg.String() {
	case "r":
		if !m.syncing {
			m.syncing = true
			return m, m.syncCmd()
		}
	case "q", "esc":
		return m.quit()
	}
	return m, nil
}

func (m Model) keyFinale(msg tea.KeyMsg) (tea.Model, tea.Cmd) {
	switch msg.String() {
	case "enter", "esc", " ":
		if _, ok := m.viewFinale(); !ok {
			return m, nil // not readable yet, so it must not count as seen
		}
		h := m.finale
		m.update(func(s *store.State) {
			if hs := s.Habits[h]; hs != nil {
				hs.FinalShown = true
			}
		})
		m.finale, m.finalText = "", ""
	case "q":
		return m.quit()
	}
	return m, nil
}

func (m Model) keyPopup(msg tea.KeyMsg, h store.Habit, idx int) (tea.Model, tea.Cmd) {
	switch msg.String() {
	case "enter", " ":
		m.update(func(s *store.State) {
			if hs := s.Habits[h]; hs != nil && hs.Acknowledged == idx {
				hs.Acknowledged++
			}
		})
	case "s":
		// Accept every pending badge at once, e.g. after a long absence.
		now := m.now
		m.update(func(s *store.State) {
			for _, hs := range s.Habits {
				if n := achievements.Unlocked(hs.Elapsed(now)); hs.Acknowledged < n {
					hs.Acknowledged = n
				}
			}
		})
	case "q":
		return m.quit()
	default:
		return m, nil
	}
	m.active = h
	m.checkFinale()
	return m, nil
}

func (m Model) keyTZ(msg tea.KeyMsg) (tea.Model, tea.Cmd) {
	m.fitTZ() // page the list exactly as it is shown
	// While the user types a filter, every key belongs to the list.
	if m.tzList.FilterState() != list.Filtering {
		switch msg.String() {
		case "enter":
			it, ok := m.tzList.SelectedItem().(tzItem)
			if !ok {
				return m, nil
			}
			if it.zone != manualTZ {
				m.setTZ(it.zone)
				return m, nil
			}
			m.screen = scrTZInput
			m.tzErr = ""
			m.tzInput.SetValue("")
			return m, m.tzInput.Focus()
		case "esc":
			if m.tzList.FilterState() == list.Unfiltered {
				if m.back != scrTZ {
					m.screen = m.back
				}
				return m, nil
			}
		case "q":
			return m.quit()
		}
	}
	return m, m.passList(msg)
}

func (m Model) keyTZInput(msg tea.KeyMsg) (tea.Model, tea.Cmd) {
	switch msg.String() {
	case "enter":
		name := strings.TrimSpace(m.tzInput.Value())
		if name == "" {
			name = m.tzInput.Placeholder
		}
		if _, err := tz.Load(name); err != nil {
			m.tzErr = fmt.Sprintf("Unknown time zone %q", name)
			return m, nil
		}
		m.tzInput.Blur()
		m.setTZ(name)
		return m, nil
	case "esc":
		m.tzInput.Blur()
		m.screen = scrTZ
		return m, nil
	}
	var cmd tea.Cmd
	m.tzInput, cmd = m.tzInput.Update(msg)
	m.tzErr = ""
	return m, cmd
}

func (m *Model) setTZ(name string) {
	loc, err := tz.Load(name)
	if err != nil {
		m.tzErr = err.Error()
		return
	}
	m.loc, m.tzName = loc, name
	m.update(func(s *store.State) { s.Timezone = name })
	if m.back != scrTZ {
		m.screen = m.back
		return
	}
	if tracked := m.tracked(); len(tracked) > 0 {
		m.active = tracked[0]
		m.screen = scrDash
	} else {
		m.screen = scrHabit
	}
}

func (m *Model) openTZ() {
	m.back = m.screen
	m.tzList.ResetFilter()
	for i, it := range m.tzList.Items() {
		if it.(tzItem).zone == m.tzName {
			m.tzList.Select(i)
			break
		}
	}
	m.screen = scrTZ
}

func (m Model) keyHabit(msg tea.KeyMsg) (tea.Model, tea.Cmd) {
	n, cols := len(store.Habits), m.habitCols()
	switch msg.String() {
	case "left", "h", "shift+tab":
		m.habitCursor = (m.habitCursor - 1 + n) % n
	case "right", "l", "tab":
		m.habitCursor = (m.habitCursor + 1) % n
	case "up", "k":
		if cols == 1 {
			m.habitCursor = (m.habitCursor - 1 + n) % n
		} else if m.habitCursor >= cols {
			m.habitCursor -= cols
		}
	case "down", "j":
		if cols == 1 {
			m.habitCursor = (m.habitCursor + 1) % n
		} else if m.habitCursor+cols < n {
			m.habitCursor += cols
		}
	case "enter":
		h := store.Habits[m.habitCursor]
		if _, ok := m.habit(h); ok {
			m.active = h
			m.screen = scrDash
		} else {
			m.askStart(h)
		}
		m.flash = ""
	case "esc":
		if len(m.tracked()) > 0 {
			m.flash = ""
			m.screen = scrDash
		}
	case "t":
		m.openTZ()
	case "q":
		return m.quit()
	}
	return m, nil
}

func (m Model) keyConfirm(msg tea.KeyMsg) (tea.Model, tea.Cmd) {
	switch msg.String() {
	case "left", "right", "h", "l", "tab", "shift+tab":
		m.yes = !m.yes
		return m, nil
	case "y":
		m.yes = true
	case "n", "esc":
		m.yes = false
	case "enter":
	case "q":
		return m.quit()
	default:
		return m, nil
	}
	// "y", "n", "esc" and "enter" all resolve the dialog.
	switch m.screen {
	case scrConfirmStart:
		if !m.yes {
			m.screen = m.startFrom
			return m, nil
		}
		h, now := m.pending, m.now
		m.update(func(s *store.State) {
			s.Habits[h] = &store.HabitState{StartedAt: now.UTC()}
		})
		m.syncLog()
		m.active = h
		m.notice = ""
	case scrConfirmRelapse:
		if m.yes {
			m.relapse()
			return m, nil
		}
	}
	m.screen = scrDash
	return m, nil
}

// relapse wipes the habit completely: timer, badges, everything. Nothing is
// carried over except the event log; the user has to start the counter again
// from scratch.
func (m *Model) relapse() {
	h := m.active
	m.syncLog() // badges earned in the last seconds belong before the relapse
	hs, _ := m.habit(h)
	m.update(func(s *store.State) { delete(s.Habits, h) })
	m.record(
		store.Event{Time: m.now, Habit: h, Kind: store.EventRelapse},
		store.Event{Time: m.now, Habit: h, Kind: store.EventReset, Lasted: hs.Elapsed(m.now)})
	for i, x := range store.Habits {
		if x == h {
			m.habitCursor = i
		}
	}
	m.notice = ""
	m.flash = fmt.Sprintf("%s counter wiped: zero time, zero badges. Start again when you're ready.", habitTitle(h))
	m.screen = scrHabit
}

func (m *Model) askStart(h store.Habit) {
	m.pending = h
	m.yes = true
	m.startFrom = m.screen
	m.screen = scrConfirmStart
}

// keyDash handles the dashboard. Tabs cover every habit, tracked or not; an
// untracked tab offers to start its counter.
func (m Model) keyDash(msg tea.KeyMsg) (tea.Model, tea.Cmd) {
	n := len(store.Habits)
	cur := 0
	for i, h := range store.Habits {
		if h == m.active {
			cur = i
		}
	}
	_, tracked := m.habit(m.active)
	switch msg.String() {
	case "tab", "right", "l":
		m.active = store.Habits[(cur+1)%n]
	case "shift+tab", "left", "h":
		m.active = store.Habits[(cur-1+n)%n]
	case "enter":
		if !tracked {
			m.askStart(m.active)
		}
	case "a", "g":
		if tracked {
			hs, _ := m.habit(m.active)
			m.galleryCursor = min(achievements.Unlocked(hs.Elapsed(m.now)), len(achievements.All)-1)
			m.screen = scrGallery
		}
	case "t":
		m.openTZ()
	case "r":
		if tracked {
			m.yes = false
			m.screen = scrConfirmRelapse
		}
	case "q", "esc":
		return m.quit()
	}
	return m, nil
}

func (m Model) keyGallery(msg tea.KeyMsg) (tea.Model, tea.Cmd) {
	n, cols := len(achievements.All), m.galleryCols()
	switch msg.String() {
	case "left", "h", "shift+tab":
		m.galleryCursor = (m.galleryCursor - 1 + n) % n
	case "right", "l", "tab":
		m.galleryCursor = (m.galleryCursor + 1) % n
	case "up", "k":
		if m.galleryCursor >= cols {
			m.galleryCursor -= cols
		}
	case "down", "j":
		if m.galleryCursor+cols < n {
			m.galleryCursor += cols
		}
	case "home":
		m.galleryCursor = 0
	case "end":
		m.galleryCursor = n - 1
	case "esc", "a", "g", "backspace":
		m.screen = scrDash
	case "q":
		return m.quit()
	}
	return m, nil
}
