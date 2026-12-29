package ui

import (
	"fmt"
	"strings"
	"time"

	"github.com/charmbracelet/bubbles/key"
	"github.com/charmbracelet/bubbles/list"
	"github.com/charmbracelet/lipgloss"

	"lastdose/internal/achievements"
	"lastdose/internal/art"
	"lastdose/internal/store"
)

// View renders the current screen, with modal overlays taking precedence.
func (m Model) View() string {
	if m.finale != "" {
		v, ok := m.viewFinale()
		if !ok {
			return m.viewTooSmall("Your final message is here. Enlarge the window to read it.")
		}
		return m.place(v)
	}
	if m.tooSmall() {
		return m.viewTooSmall(fmt.Sprintf("Window too small. Need at least %d×%d.", minW, minH))
	}
	if m.overlaysAllowed() {
		if h, idx, ok := m.popup(); ok {
			return m.place(m.viewPopup(h, idx))
		}
	}
	switch m.screen {
	case scrSync:
		keys := []key.Binding{bind("q", "quit")}
		if !m.syncing {
			keys = append([]key.Binding{bind("r", "retry now")}, keys...)
		}
		return m.page(m.viewSync, keys...)
	case scrTZ:
		return m.page(m.viewTZ, m.tzKeys()...)
	case scrTZInput:
		return m.page(m.viewTZInput, bind("enter", "save"), bind("esc", "back"))
	case scrHabit:
		return m.page(m.viewHabit, m.habitKeys()...)
	case scrConfirmStart, scrConfirmRelapse:
		return m.page(m.viewConfirm, bind("←/→", "choose"), bind("enter", "confirm"), bind("y/n", "yes/no"), bind("esc", "cancel"))
	case scrDash:
		if _, ok := m.habit(m.active); !ok {
			return m.pageWithFooter(m.viewIdleTab, m.viewLog, bind("tab", "habit"), bind("enter", "start"), bind("t", "time zone"), bind("q", "quit"))
		}
		return m.pageWithFooter(m.viewDash, m.viewLog, bind("tab", "habit"), bind("a", "badges"), bind("t", "time zone"), bind("r", "relapsed"), bind("q", "quit"))
	case scrGallery:
		return m.page(m.viewGallery, galleryKeys...)
	}
	return ""
}

func (m Model) viewHeader(w int) string {
	dot, status := sGood.Render("● "), "network time"
	switch {
	case !m.synced:
		dot, status = sWarn.Render("● "), "syncing time"
	case m.offline:
		dot, status = sBad.Render("● "), "offline"
	}
	zone, loc := m.tzName, m.loc
	if zone == "" {
		zone, loc = "UTC", time.UTC
	}
	sep := sMuted.Render("  ·  ")
	logo, subtitle := sLogo.Render("LAST DOSE"), sMuted.Render("  freedom counter")

	// From the richest header to the most compact one that fits the width.
	type variant struct{ left, right string }
	variants := []variant{{logo + subtitle, dot + sMuted.Render(status)}, {logo, dot + sMuted.Render(status)}}
	if m.synced {
		full := sText.Render(m.now.In(loc).Format("Mon Jan 02  15:04:05"))
		clock := sText.Render(m.now.In(loc).Format("15:04:05"))
		variants = []variant{
			{logo + subtitle, dot + sMuted.Render(status) + sep + sMuted.Render(zone) + sep + full},
			{logo, dot + sMuted.Render(status) + sep + sMuted.Render(zone) + sep + full},
			{logo, dot + sMuted.Render(zone) + sep + clock},
			{logo, dot + clock},
		}
	}
	v := variants[len(variants)-1]
	for _, c := range variants {
		if lipgloss.Width(c.left)+lipgloss.Width(c.right)+2 <= w {
			v = c
			break
		}
	}
	gap := max(w-lipgloss.Width(v.left)-lipgloss.Width(v.right), 2)
	return v.left + strings.Repeat(" ", gap) + v.right
}

func (m Model) statusLines() []string {
	var out []string
	if m.synced {
		if st := m.opt.Clock.Status(); st.Offset.Abs() >= time.Minute && !m.tight() {
			out = append(out, sMuted.Render(fmt.Sprintf(
				"System clock is off by %s. Ignored: LastDose runs on network time.", short(st.Offset.Abs()))))
		}
	}
	if m.offline {
		out = append(out, sWarn.Render("Time servers unreachable. Counting on the internal clock until they are back."))
	}
	if m.warn != "" {
		out = append(out, sBad.Render("! "+m.warn))
	}
	if m.saveErr != "" {
		out = append(out, sBad.Render("! Could not save: "+m.saveErr))
	}
	if m.logErr != "" {
		out = append(out, sBad.Render("! Could not write the event log: "+m.logErr))
	}
	return out
}

// besideOwl puts Ray to the right of content.
func (m Model) besideOwl(content string, s art.Sprite) string {
	return lipgloss.JoinHorizontal(lipgloss.Center, content, "    ", m.owl(s))
}

// owl renders Ray with the name underneath.
func (m Model) owl(s art.Sprite) string {
	return lipgloss.JoinVertical(lipgloss.Center, sprite(s, art.OwlPalette), sOwl.Render(art.Name))
}

func star(idx, frame int, got bool) string {
	if !got {
		return sMuted.Render("☆")
	}
	return lipgloss.NewStyle().Bold(true).Foreground(tierColor(idx, frame)).Render("★")
}

// ---------- network sync ----------

func (m Model) viewSync(w, h int) string {
	var text []string
	if m.syncing {
		text = append(text,
			m.spin.View()+" "+sTitle.Render(art.Name+" is checking the time…"),
			"",
			sMuted.Render("Talking to network time servers."),
		)
	} else {
		wait := max(time.Until(m.retryAt).Round(time.Second), 0)
		text = append(text,
			sBad.Render("✗ "+art.Name+" could not reach any time server."),
			"",
			sText.Render("Check your internet connection."),
			sMuted.Render(fmt.Sprintf("Retrying in %s.", wait)),
		)
	}
	brief := wrap(strings.Join(text, "\n"), w)
	text = append(text, "", sMuted.Render("LastDose never trusts the computer clock:\ntime comes from NTP servers, so changing\nthe system date cannot fake progress."))
	full := lipgloss.JoinVertical(lipgloss.Left, text...)
	card := sCard.Padding(1, 3).Render(full)
	return firstFit(w, h,
		lipgloss.JoinHorizontal(lipgloss.Center, m.owl(art.Owl(m.frame)), "   ", card),
		card, wrap(full, w), brief)
}

// ---------- time zone ----------

func (m Model) tzKeys() []key.Binding {
	keys := []key.Binding{bind("↑/↓", "choose"), bind("/", "search"), bind("enter", "select")}
	if m.back != scrTZ || m.tzList.FilterState() != list.Unfiltered {
		keys = append(keys, bind("esc", "back"))
	}
	if m.tzList.FilterState() != list.Filtering {
		keys = append(keys, bind("q", "quit"))
	}
	return keys
}

// tzIntro is the text above the zone list; short windows only keep errors.
func (m Model) tzIntro(w, h int) string {
	var parts []string
	if h >= 14 {
		parts = append(parts, wrap(sMuted.Render("Time is counted in network time; the zone only changes how dates are shown."), w))
	}
	if m.tzErr != "" {
		parts = append(parts, wrap(sBad.Render(m.tzErr), w))
	}
	if len(parts) == 0 {
		return ""
	}
	return strings.Join(parts, "\n") + "\n\n"
}

func (m Model) viewTZ(w, h int) string {
	m.fitTZ() // status lines may have changed since the last resize
	return m.tzIntro(w, h) + m.tzList.View()
}

func (m Model) viewTZInput(w, h int) string {
	m.tzInput.Width = min(40, w-12)
	title := sTitle.Render("Enter an IANA time zone")
	hint := sMuted.Render("For example Europe/Berlin, Asia/Tokyo, America/New_York. Empty = " + m.tzDefault)
	tail := m.tzInput.View()
	if m.tzErr != "" {
		tail += "\n" + wrap(sBad.Render(m.tzErr), w-8)
	}
	card := func(textW int) string {
		return sCard.Padding(1, 3).Render(lipgloss.JoinVertical(lipgloss.Left, title, wrap(hint, textW), "", tail))
	}
	return firstFit(w, h, card(w-8),
		lipgloss.JoinVertical(lipgloss.Left, title, wrap(hint, w), "", tail),
		lipgloss.JoinVertical(lipgloss.Left, title, tail))
}

// ---------- habit choice & confirmations ----------

func (m Model) habitKeys() []key.Binding {
	keys := []key.Binding{bind("←↑↓→", "choose"), bind("enter", "select")}
	if len(m.tracked()) > 0 {
		keys = append(keys, bind("esc", "back"))
	}
	return append(keys, bind("t", "time zone"), bind("q", "quit"))
}

// habitCols is the number of card columns on the habit screen as shown now.
func (m Model) habitCols() int {
	_, cols := m.habitGrid(m.bodySize(m.habitKeys()))
	return cols
}

func (m Model) viewHabit(w, h int) string {
	v, _ := m.habitGrid(w, h)
	return v
}

// habitGrid renders the habit choice and reports how many columns it has.
func (m Model) habitGrid(w, h int) (string, int) {
	status := func(hab store.Habit) string {
		if hs, ok := m.habit(hab); ok {
			return sGood.Render("clean for " + compact(hs.Elapsed(m.now)))
		}
		return sMuted.Render("not tracked yet")
	}
	cards := func(padY int) []string {
		var out []string
		for i, hab := range store.Habits {
			style := sCard.Width(26).Padding(padY, 2)
			title := sText.Bold(true).Render(habitTitle(hab))
			if i == m.habitCursor {
				style = style.BorderForeground(colPrimary)
				title = lipgloss.NewStyle().Bold(true).Foreground(colPrimary).Render("› " + habitTitle(hab))
			}
			out = append(out, style.Render(title+"\n\n"+status(hab)))
		}
		return out
	}

	head := ""
	if m.flash != "" {
		head = wrap(sBad.Render(m.flash), w) + "\n"
		if !m.tight() {
			head += "\n"
		}
	}
	title := sTitle.Render("Which habit are you quitting?")
	with := func(choices string) string { return title + "\n\n" + choices }
	owl := art.Owl(m.frame)
	h -= strings.Count(head, "\n")
	for _, withOwl := range []bool{true, false} {
		for cols := 3; cols >= 1; cols-- {
			for padY := 1; padY >= 0; padY-- {
				all := cards(padY)
				var rows []string
				for i := 0; i < len(all); i += cols {
					rows = append(rows, lipgloss.JoinHorizontal(lipgloss.Top, all[i:min(i+cols, len(all))]...))
				}
				v := with(lipgloss.JoinVertical(lipgloss.Left, rows...))
				if withOwl {
					v = m.besideOwl(v, owl)
				}
				if fits(v, w, h) {
					return head + v, cols
				}
			}
		}
	}

	// The plain list scrolls, so it works for any number of habits.
	var lines []string
	for i, hab := range store.Habits {
		line := "  " + sText.Render(habitTitle(hab))
		if i == m.habitCursor {
			line = lipgloss.NewStyle().Bold(true).Foreground(colPrimary).Render("› " + habitTitle(hab))
		}
		lines = append(lines, clip(line+sMuted.Render(" · ")+status(hab), w, 1))
	}
	plain := title + "\n" + strings.Join(window(lines, m.habitCursor, h-1), "\n")
	return head + firstFit(w, h, m.besideOwl(plain, owl), plain), 1
}

func (m Model) buttons(yes, no string, danger bool) string {
	y, n := sButton, sButtonOn
	if m.yes {
		y, n = sButtonOn, sButton
		if danger {
			y = sDanger
		}
	}
	return y.Render(yes) + "  " + n.Render(no)
}

func (m Model) viewConfirm(w, h int) string {
	var title, text, brief, yes, no string
	border := colAccent
	owl := art.Owl(m.frame)
	switch m.screen {
	case scrConfirmStart:
		title = "Start the counter: " + habitTitle(m.pending)
		text = fmt.Sprintf("The timer starts this very second:\n%s  %s\n\nClosing the app never stops it: time is\nalways counted from this moment.",
			sAccent.Render(m.now.In(m.loc).Format(dateTimeLayout)), sMuted.Render(m.tzName))
		brief = "The timer starts now and never stops."
		yes, no = "Start", "Cancel"
	case scrConfirmRelapse:
		hs, _ := m.habit(m.active)
		unlocked := achievements.Unlocked(hs.Elapsed(m.now))
		title = "Relapsed? " + habitTitle(m.active)
		text = fmt.Sprintf("This wipes everything for this habit:\n\n  • the counter (%s) goes back to zero\n  • every badge is taken away (%d/%d earned)\n\nNothing is kept. You will have to start again.",
			sAccent.Render(compact(hs.Elapsed(m.now))), unlocked, len(achievements.All))
		brief = fmt.Sprintf("Wipes %s and %d/%d badges. Nothing is kept.",
			compact(hs.Elapsed(m.now)), unlocked, len(achievements.All))
		yes, no = "Yes, I relapsed", "No, go back"
		border = colBad
		owl = art.Sleeping()
	}
	danger := m.screen == scrConfirmRelapse
	buttons := m.buttons(yes, no, danger)
	if lipgloss.Width(buttons) > w-8 {
		buttons = m.buttons("Yes", "No", danger)
	}
	content := func(textW int) string {
		return lipgloss.JoinVertical(lipgloss.Left,
			wrap(sTitle.Render(title), textW), "", wrap(sText.Render(text), textW), "", buttons)
	}
	style := sCard.BorderForeground(border)
	card := style.Padding(1, 3).Render(content(w - 8))
	return firstFit(w, h,
		m.besideOwl(card, owl), card,
		style.Padding(0, 1).Render(content(w-4)),
		content(w),
		lipgloss.JoinVertical(lipgloss.Left, wrap(sTitle.Render(title), w), wrap(sText.Render(brief), w), buttons))
}

// ---------- dashboard ----------

// viewTabs shows every habit, or only the active one when they do not fit.
func (m Model) viewTabs(w int) string {
	var tabs, narrow []string
	active := ""
	for i, h := range store.Habits {
		dot := " ○"
		if _, ok := m.habit(h); ok {
			dot = " ●"
		}
		st := sTabOff
		if h == m.active {
			st = sTabOn
			active = "‹ " + st.Render(habitTitle(h)+dot) + sMuted.Render(fmt.Sprintf(" › %d/%d", i+1, len(store.Habits)))
		}
		tabs = append(tabs, st.Render(habitTitle(h)+dot))
		narrow = append(narrow, st.Padding(0, 1).Render(habitTitle(h)+dot))
	}
	return firstFit(w, 1, strings.Join(tabs, " "), strings.Join(narrow, " "), active)
}

// timerBlocks draws days, hours, minutes and seconds as big digits.
func (m Model) timerBlocks(d time.Duration, scale int) string {
	days, h, mi, s := split(d)
	dayLabel := "days"
	if days == 1 {
		dayLabel = "day"
	}
	parts := []struct {
		v     int64
		label string
	}{{days, dayLabel}, {h, "hours"}, {mi, "minutes"}, {s, "seconds"}}
	// Digits are two and a half rows tall, so the divider ends with a half
	// line. Four-digit days leave less room around it.
	divider := " │ "
	if scale == 1 && days >= 1000 {
		divider = "│"
	}
	bar := sMuted.Render(strings.Join([]string{divider, divider, strings.Replace(divider, "│", "╵", 1)}, "\n"))
	var blocks []string
	for i, p := range parts {
		num := fmt.Sprintf("%02d", p.v)
		if i == 0 {
			num = fmt.Sprint(p.v)
		}
		digits := sDigits.Render(strings.Join(art.BigDigits(num, scale), "\n"))
		if i > 0 {
			blocks = append(blocks, bar)
		}
		blocks = append(blocks, lipgloss.JoinVertical(lipgloss.Center, digits, sMuted.Render(p.label)))
	}
	return lipgloss.JoinHorizontal(lipgloss.Top, blocks...)
}

// dashLayout is one way to arrange the dashboard.
type dashLayout struct {
	scale int  // digit size
	owl   bool // Ray's card on the right
	side  bool // timer and next badge side by side
	air   int  // 0 no spacers, 1 around the cards, 2 also inside the timer
}

// dashLayouts go from the richest to the most compact.
var dashLayouts = []dashLayout{
	{scale: 2, owl: true, air: 2}, {scale: 2, owl: true, air: 1}, {scale: 2, owl: true},
	{scale: 1, owl: true, air: 2}, {scale: 1, owl: true, air: 1}, {scale: 1, owl: true},
	{scale: 2, air: 2}, {scale: 2, air: 1},
	{scale: 1, air: 2}, {scale: 1, air: 1},
	{scale: 2, side: true, air: 1}, {scale: 1, side: true, air: 1},
	{scale: 1},
	{scale: 2, side: true}, {scale: 1, side: true},
}

func (m Model) viewDash(w, h int) string {
	for _, l := range dashLayouts {
		if v := m.dashCards(l, w); fits(v, w, h) {
			return v
		}
	}
	return m.dashPlain(w, h)
}

func (m Model) dashCards(l dashLayout, w int) string {
	hs, _ := m.habit(m.active)
	elapsed := hs.Elapsed(m.now)

	var gap []string
	if l.air == 2 {
		gap = []string{""}
	}
	timerBody := []string{sLabel.Render(strings.ToUpper(habitFree(m.active)))}
	timerBody = append(timerBody, gap...)
	timerBody = append(timerBody, m.timerBlocks(elapsed, l.scale))
	timerBody = append(timerBody, gap...)
	timerBody = append(timerBody, sMuted.Render("since "+hs.StartedAt.In(m.loc).Format(dateHMLayout)))
	timerContent := lipgloss.JoinVertical(lipgloss.Left, timerBody...)

	const owlCardW, frame = 26, 6 // frame is a card's border and padding
	avail := w
	if l.owl {
		avail -= owlCardW + 1
	}
	timerW := lipgloss.Width(timerContent) + frame
	var row string
	if l.side {
		nextW := max(avail-timerW-1, 44)
		timer := sCard.Width(timerW - 2).Render(timerContent)
		next := sCard.Width(nextW - 2).Height(lipgloss.Height(timer) - 2).
			Render(strings.Join(m.nextBadge(hs, nextW-frame), "\n"))
		row = lipgloss.JoinHorizontal(lipgloss.Top, timer, " ", next)
	} else {
		width := max(timerW, avail)
		row = lipgloss.JoinVertical(lipgloss.Left,
			sCard.Width(width-2).Render(timerContent),
			sCard.Width(width-2).Render(strings.Join(m.nextBadge(hs, width-frame), "\n")))
	}
	if l.owl {
		owl := sCard.Width(owlCardW - 2).Height(lipgloss.Height(row) - 2).
			Align(lipgloss.Center).AlignVertical(lipgloss.Center).Render(m.owl(art.Owl(m.frame)))
		row = lipgloss.JoinHorizontal(lipgloss.Top, row, " ", owl)
	}

	parts := []string{m.viewTabs(w), row, m.badgeLine(elapsed, w)}
	if l.air > 0 {
		parts = []string{parts[0], "", parts[1], "", parts[2]}
	}
	if m.notice != "" {
		parts = append(parts, wrap(sMuted.Render(m.notice), w))
	}
	return lipgloss.JoinVertical(lipgloss.Left, parts...)
}

// nextBadge describes the next step in lines at most w wide: name, progress
// and time left.
func (m Model) nextBadge(hs store.HabitState, w int) []string {
	elapsed := hs.Elapsed(m.now)
	a, ok := achievements.Next(elapsed)
	if !ok {
		return []string{firstFit(w, 1,
			sAccent.Render("Every badge collected. You walked the whole road."),
			sAccent.Render("Every badge collected."))}
	}
	p := achievements.Progress(elapsed)
	bar := m.bar
	bar.Width = max(w-5, 5)
	at := hs.StartedAt.Add(a.Threshold).In(m.loc).Format("Jan 02 15:04")
	name := star(a.Index, m.frame, true) + " " + sTitle.Render(a.Name)
	left := sText.Render(compact(a.Threshold-elapsed)) + sMuted.Render(" to go")
	return []string{
		firstFit(w, 1,
			sLabel.Render("NEXT BADGE  ")+name+sMuted.Render(" · "+milestone(a.Threshold)),
			sLabel.Render("NEXT BADGE  ")+name,
			sLabel.Render("NEXT  ")+name),
		bar.ViewAs(p) + sText.Render(fmt.Sprintf(" %3.0f%%", p*100)),
		firstFit(w, 1, left+sMuted.Render(" · unlocks "+at), left),
	}
}

func (m Model) badgeLine(elapsed time.Duration, w int) string {
	unlocked := achievements.Unlocked(elapsed)
	var stars []string
	for i := range achievements.All {
		stars = append(stars, star(i, m.frame, i < unlocked))
	}
	label := sLabel.Render("BADGES ") + sText.Render(fmt.Sprintf("%d/%d  ", unlocked, len(achievements.All)))
	return firstFit(w, 1, label+strings.Join(stars, " "), label+strings.Join(stars, ""))
}

// dashPlain is the dashboard without cards, for the smallest windows.
func (m Model) dashPlain(w, h int) string {
	hs, _ := m.habit(m.active)
	elapsed := hs.Elapsed(m.now)
	next := m.nextBadge(hs, w)
	badges := m.badgeLine(elapsed, w)
	timer := []string{sLabel.Render(strings.ToUpper(habitFree(m.active))), sDigits.Bold(true).Render(clock(elapsed))}
	if big := m.timerBlocks(elapsed, 1); fits(big, w, h-8) {
		timer[1] = big
	}
	join := func(groups ...[]string) string {
		var lines []string
		for _, g := range groups {
			lines = append(lines, g...)
		}
		return strings.Join(lines, "\n")
	}
	tabs, blank := []string{m.viewTabs(w)}, []string{""}
	return firstFit(w, h,
		join(tabs, blank, timer, blank, next, blank, []string{badges}),
		join(tabs, timer, next, []string{badges}),
		join(tabs, timer, next),
		join(tabs, timer, next[:1]))
}

// viewIdleTab is the dashboard of a habit that is not tracked yet.
func (m Model) viewIdleTab(w, h int) string {
	title := sTitle.Render("Not tracking " + strings.ToLower(habitTitle(m.active)) + " yet")
	button := sButtonOn.Render("Start counter  ⏎")
	content := lipgloss.JoinVertical(lipgloss.Left, title, "",
		sText.Render("Start the counter whenever you are ready."),
		sMuted.Render("Time comes from the network, not from this computer."),
		"", button)
	card := sCard.Padding(1, 3).Render(content)
	owl := lipgloss.JoinVertical(lipgloss.Center, m.owl(art.Sleeping()), sMuted.Render("waiting on the branch"))
	tabs := m.viewTabs(w)
	return firstFit(w, h,
		tabs+"\n\n"+lipgloss.JoinHorizontal(lipgloss.Center, card, "    ", owl),
		tabs+"\n\n"+card,
		tabs+"\n\n"+wrap(content, w),
		tabs+"\n"+wrap(title, w)+"\n"+button)
}

// ---------- gallery ----------

const galleryCardW = 26

var galleryKeys = []key.Binding{bind("←↑↓→", "browse"), bind("esc", "back"), bind("q", "quit")}

// galleryCols is the number of card columns, or 1 in compact list mode.
func (m Model) galleryCols() int {
	w, h := m.bodySize(galleryKeys)
	if galleryCompact(w, h) {
		return 1
	}
	return cardCols(w)
}

func cardCols(w int) int { return min(max(w/(galleryCardW+1), 1), 4) }

// gridHeight is the height of the card grid with its title and detail text.
func gridHeight(w int) int {
	cols := cardCols(w)
	rows := (len(achievements.All) + cols - 1) / cols
	detail := 2
	if w < 56 { // both detail lines may wrap
		detail = 4
	}
	return rows*4 + 3 + detail
}

// galleryCompact reports whether the card grid would not fit.
func galleryCompact(w, h int) bool { return gridHeight(w) > h }

func shortMilestone(d time.Duration) string {
	if h := int64(d / time.Hour); h < 72 {
		return fmt.Sprintf("%dh", h)
	}
	return fmt.Sprintf("%dd", int64(d/time.Hour)/24)
}

func (m Model) viewGallery(w, h int) string {
	hs, _ := m.habit(m.active)
	elapsed := hs.Elapsed(m.now)
	unlocked := achievements.Unlocked(elapsed)

	if galleryCompact(w, h) {
		return m.viewGalleryList(hs, elapsed, unlocked, w, h)
	}
	var cards []string
	for _, a := range achievements.All {
		got := a.Index < unlocked
		name := sMuted.Render(a.Name)
		status := sMuted.Render("in " + short(a.Threshold-elapsed))
		border := colSubtle
		if got {
			name = sText.Bold(true).Render(a.Name)
			status = sGood.Render("✓ " + hs.StartedAt.Add(a.Threshold).In(m.loc).Format("Jan 02 2006"))
			border = tierColor(a.Index, m.frame)
		}
		style := sCard.Padding(0, 1).Width(galleryCardW - 2).BorderForeground(border)
		if a.Index == m.galleryCursor {
			style = style.Border(lipgloss.ThickBorder()).BorderForeground(colPrimary)
		}
		cards = append(cards, style.Render(
			star(a.Index, m.frame, got)+" "+name+"\n"+sMuted.Render(shortMilestone(a.Threshold)+" · ")+status))
	}
	cols := cardCols(w)
	var rows []string
	for i := 0; i < len(cards); i += cols {
		rows = append(rows, lipgloss.JoinHorizontal(lipgloss.Top, cards[i:min(i+cols, len(cards))]...))
	}

	a := achievements.All[m.galleryCursor]
	got := a.Index < unlocked
	detail := star(a.Index, m.frame, got) + " " + sTitle.Render(a.Name) +
		sMuted.Render(" · "+milestone(a.Threshold)) + "\n" + sItalic.Render("“"+a.Motto+"”")
	pal := art.LockedMedalPalette
	if got {
		pal = medalPalette(a.Index, m.frame)
	}
	medal := sprite(art.Medal, pal)
	if withMedal := lipgloss.JoinHorizontal(lipgloss.Center, medal, "   ", detail); fits(withMedal, w, h-gridHeight(w)+2) {
		detail = withMedal
	}

	return lipgloss.JoinVertical(lipgloss.Left,
		sTitle.Render("Badges · "+habitTitle(m.active))+sMuted.Render(fmt.Sprintf("  %d of %d earned", unlocked, len(achievements.All))),
		"",
		lipgloss.JoinVertical(lipgloss.Left, rows...),
		"",
		wrap(detail, w),
	)
}

// viewGalleryList is the gallery for small terminals: one line per badge,
// scrolled to the selected one when they do not all fit.
func (m Model) viewGalleryList(hs store.HabitState, elapsed time.Duration, unlocked, w, h int) string {
	var lines []string
	for _, a := range achievements.All {
		got := a.Index < unlocked
		name := sMuted.Render(fmt.Sprintf("%-19s", a.Name))
		status := sMuted.Render("in " + short(a.Threshold-elapsed))
		if got {
			name = sText.Render(fmt.Sprintf("%-19s", a.Name))
			status = sGood.Render("✓ " + hs.StartedAt.Add(a.Threshold).In(m.loc).Format("Jan 02 2006"))
		}
		cursor := "  "
		if a.Index == m.galleryCursor {
			cursor = lipgloss.NewStyle().Foreground(colPrimary).Bold(true).Render("› ")
			name = lipgloss.NewStyle().Foreground(colPrimary).Bold(true).Render(fmt.Sprintf("%-19s", a.Name))
		}
		line := cursor + star(a.Index, m.frame, got) + " " + name + sMuted.Render(fmt.Sprintf("%-6s", shortMilestone(a.Threshold)))
		lines = append(lines, firstFit(w, 1, line+status, line))
	}
	title := sTitle.Render("Badges · "+habitTitle(m.active)) + sMuted.Render(fmt.Sprintf("  %d of %d earned", unlocked, len(achievements.All)))
	motto := wrap(sItalic.Render("“"+achievements.All[m.galleryCursor].Motto+"”"), w)
	gap := "\n\n"
	if lipgloss.Height(motto)+len(lines)+3 > h {
		gap = "\n"
	}
	room := h - 1 - lipgloss.Height(motto) - 2*(len(gap)-1)
	return clip(title, w, 1) + gap + strings.Join(window(lines, m.galleryCursor, room), "\n") + gap + motto
}

// ---------- overlays ----------

func (m Model) viewPopup(h store.Habit, idx int) string {
	a := achievements.All[idx]
	hs, _ := m.habit(h)
	c := tierColor(idx, m.frame)
	banner := lipgloss.NewStyle().Bold(true).Foreground(colAccent)
	if m.frame/3%2 == 1 {
		banner = banner.Foreground(colPrimary)
	}
	keys := []key.Binding{bind("enter", "accept")}
	if rest := m.pendingCount() - 1; rest > 0 {
		keys = append(keys, bind("s", fmt.Sprintf("accept all (%d more)", rest)))
	}
	pictures := lipgloss.JoinHorizontal(lipgloss.Center,
		sprite(art.Medal, medalPalette(idx, m.frame)), "     ", sprite(art.Party(m.frame), art.OwlPalette))
	when := hs.StartedAt.Add(a.Threshold).In(m.loc).Format(dateHMLayout)
	head := banner.Render("✦  ACHIEVEMENT UNLOCKED  ✦")
	name := lipgloss.NewStyle().Bold(true).Foreground(c).Render(a.Name)
	info := sMuted.Render(milestone(a.Threshold) + " · " + habitTitle(h) + " · " + when)
	motto := sItalic.Render("“" + a.Motto + "”")
	help := m.helpLines(keys, m.w-4)
	center := func(parts ...string) string {
		for i, p := range parts {
			if lipgloss.Width(p) > m.w-4 {
				parts[i] = lipgloss.NewStyle().Width(m.w - 4).Align(lipgloss.Center).Render(p)
			}
		}
		return lipgloss.JoinVertical(lipgloss.Center, parts...)
	}
	card := lipgloss.NewStyle().Border(lipgloss.RoundedBorder()).BorderForeground(c)
	words := center(head, "", name, info, "", motto, "", help)
	return firstFit(m.w, m.h,
		card.Padding(0, 4).Render(center(head, "", pictures, "", name, info, "", motto, "", help)),
		card.Padding(1, 4).Render(words),
		card.Padding(0, 1).Render(words),
		center(head, name, motto, help))
}

// viewFinale reports false when the window cannot show the whole message.
func (m Model) viewFinale() (string, bool) {
	var elapsed time.Duration
	if hs, ok := m.habit(m.finale); ok {
		elapsed = hs.Elapsed(m.now)
	}
	color := rainbow[(m.frame/2)%len(rainbow)]
	last := len(achievements.All) - 1
	text := func(w int) string {
		msg := sText.Width(max(min(64, w), 1)).Align(lipgloss.Center).Render(m.finalText)
		return lipgloss.JoinVertical(lipgloss.Center,
			lipgloss.NewStyle().Bold(true).Foreground(color).Render("✦  L A S T   D O S E  ✦"),
			sMuted.Render(habitTitle(m.finale)+" · "+compact(elapsed)),
			"",
			msg,
			"",
			m.helpLines([]key.Binding{bind("enter", "close")}, w),
		)
	}
	pictures := lipgloss.JoinHorizontal(lipgloss.Center,
		sprite(art.Medal, medalPalette(last, m.frame)), "     ", sprite(art.Party(m.frame), art.OwlPalette))
	card := lipgloss.NewStyle().Border(lipgloss.DoubleBorder()).BorderForeground(color).Padding(1, 4)
	// The message matters more than the pictures on small terminals.
	v := firstFit(m.w, m.h,
		card.Render(lipgloss.JoinVertical(lipgloss.Center, pictures, "", text(m.w-10))),
		card.Render(text(m.w-10)),
		text(m.w))
	return v, fits(v, m.w, m.h)
}
