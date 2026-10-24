package ui

import (
	"fmt"
	"strings"
	"time"

	"github.com/charmbracelet/bubbles/key"
	"github.com/charmbracelet/lipgloss"

	"lastdose/internal/achievements"
	"lastdose/internal/art"
	"lastdose/internal/store"
)

// View renders the current screen, with modal overlays taking precedence.
func (m Model) View() string {
	if m.finale != "" {
		return m.place(m.viewFinale())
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
		return m.page(m.viewSync(), keys...)
	case scrTZ:
		return m.page(m.viewTZ())
	case scrTZInput:
		return m.page(m.viewTZInput(), bind("enter", "save"), bind("esc", "back"))
	case scrHabit:
		keys := []key.Binding{bind("←/→", "choose"), bind("enter", "select")}
		if len(m.tracked()) > 0 {
			keys = append(keys, bind("esc", "back"))
		}
		return m.page(m.viewHabit(), append(keys, bind("t", "time zone"), bind("q", "quit"))...)
	case scrConfirmStart, scrConfirmRelapse:
		return m.page(m.viewConfirm(), bind("←/→", "choose"), bind("enter", "confirm"), bind("y/n", "yes/no"), bind("esc", "cancel"))
	case scrDash:
		if _, ok := m.habit(m.active); !ok {
			return m.page(m.viewIdleTab(), bind("tab", "habit"), bind("enter", "start"), bind("t", "time zone"), bind("q", "quit"))
		}
		return m.page(m.viewDash(), bind("tab", "habit"), bind("a", "badges"), bind("t", "time zone"), bind("r", "relapsed"), bind("q", "quit"))
	case scrGallery:
		return m.page(m.viewGallery(), bind("←↑↓→", "browse"), bind("esc", "back"), bind("q", "quit"))
	}
	return ""
}

// page frames a screen: header, status lines, body and the key help.
func (m Model) page(body string, keys ...key.Binding) string {
	parts := []string{m.viewHeader()}
	parts = append(parts, m.statusLines()...)
	parts = append(parts, "", body)
	if len(keys) > 0 {
		parts = append(parts, "", m.help.ShortHelpView(keys))
	}
	return lipgloss.NewStyle().Padding(1, 2, 0, 2).Render(lipgloss.JoinVertical(lipgloss.Left, parts...))
}

func (m Model) place(s string) string {
	return lipgloss.Place(m.w, m.h, lipgloss.Center, lipgloss.Center, s)
}

func (m Model) viewHeader() string {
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
	variants := []variant{{logo + subtitle, dot + sMuted.Render(status)}}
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
		if lipgloss.Width(c.left)+lipgloss.Width(c.right)+2 <= m.w-4 {
			v = c
			break
		}
	}
	gap := max(m.w-4-lipgloss.Width(v.left)-lipgloss.Width(v.right), 2)
	return v.left + strings.Repeat(" ", gap) + v.right
}

func (m Model) statusLines() []string {
	var out []string
	if m.synced {
		if st := m.opt.Clock.Status(); st.Offset.Abs() >= time.Minute {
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
	return out
}

// besideOwl puts Ray to the right of content when the window is wide enough.
func (m Model) besideOwl(content string, s art.Sprite) string {
	owl := m.owl(s)
	if lipgloss.Width(content)+4+lipgloss.Width(owl) > m.w-4 {
		return content
	}
	return lipgloss.JoinHorizontal(lipgloss.Center, content, "    ", owl)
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

func (m Model) viewSync() string {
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
	text = append(text, "", sMuted.Render("LastDose never trusts the computer clock:\ntime comes from NTP servers, so changing\nthe system date cannot fake progress."))
	card := sCard.Padding(1, 3).Render(lipgloss.JoinVertical(lipgloss.Left, text...))
	return lipgloss.JoinHorizontal(lipgloss.Center, m.owl(art.Owl(m.frame)), "   ", card)
}

// ---------- time zone ----------

func (m Model) viewTZ() string {
	parts := []string{sMuted.Render("Time is counted in network time; the zone only changes how dates are shown. Press / to search.")}
	if m.tzErr != "" {
		parts = append(parts, sBad.Render(m.tzErr))
	}
	return lipgloss.JoinVertical(lipgloss.Left, append(parts, "", m.tzList.View())...)
}

func (m Model) viewTZInput() string {
	parts := []string{
		sTitle.Render("Enter an IANA time zone"),
		sMuted.Render("For example Europe/Berlin, Asia/Tokyo, America/New_York. Empty = " + m.tzDefault),
		"",
		m.tzInput.View(),
	}
	if m.tzErr != "" {
		parts = append(parts, "", sBad.Render(m.tzErr))
	}
	return sCard.Padding(1, 3).Render(lipgloss.JoinVertical(lipgloss.Left, parts...))
}

// ---------- habit choice & confirmations ----------

func (m Model) viewHabit() string {
	var cards []string
	for i, h := range store.Habits {
		status := sMuted.Render("not tracked yet")
		if hs, ok := m.habit(h); ok {
			status = sGood.Render("clean for " + compact(hs.Elapsed(m.now)))
		}
		style := sCard.Width(26).Padding(1, 2)
		title := sText.Bold(true).Render(habitTitle(h))
		if i == m.habitCursor {
			style = style.BorderForeground(colPrimary)
			title = lipgloss.NewStyle().Bold(true).Foreground(colPrimary).Render("› " + habitTitle(h))
		}
		cards = append(cards, style.Render(title+"\n\n"+status))
	}
	left := []string{}
	if m.flash != "" {
		left = append(left, sBad.Render(m.flash), "")
	}
	left = append(left,
		sTitle.Render("Which habit are you quitting?"),
		"",
		lipgloss.JoinHorizontal(lipgloss.Top, cards[0], "  ", cards[1]),
	)
	return m.besideOwl(lipgloss.JoinVertical(lipgloss.Left, left...), art.Owl(m.frame))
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

func (m Model) viewConfirm() string {
	var title, text, yes, no string
	border := colAccent
	owl := art.Owl(m.frame)
	switch m.screen {
	case scrConfirmStart:
		title = "Start the counter: " + habitTitle(m.pending)
		text = fmt.Sprintf("The timer starts this very second:\n%s  %s\n\nClosing the app never stops it: time is\nalways counted from this moment.",
			sAccent.Render(m.now.In(m.loc).Format(dateTimeLayout)), sMuted.Render(m.tzName))
		yes, no = "Start", "Cancel"
	case scrConfirmRelapse:
		hs, _ := m.habit(m.active)
		unlocked := achievements.Unlocked(hs.Elapsed(m.now))
		title = "Relapsed? " + habitTitle(m.active)
		text = fmt.Sprintf("This wipes everything for this habit:\n\n  • the counter (%s) goes back to zero\n  • every badge is taken away (%d/%d earned)\n\nNothing is kept. You will have to start again.",
			sAccent.Render(compact(hs.Elapsed(m.now))), unlocked, len(achievements.All))
		yes, no = "Yes, I relapsed", "No, go back"
		border = colBad
		owl = art.Sleeping()
	}
	card := sCard.BorderForeground(border).Padding(1, 3).Render(lipgloss.JoinVertical(lipgloss.Left,
		sTitle.Render(title), "", sText.Render(text), "", m.buttons(yes, no, m.screen == scrConfirmRelapse)))
	return m.besideOwl(card, owl)
}

// ---------- dashboard ----------

func (m Model) viewTabs() string {
	var tabs []string
	for _, h := range store.Habits {
		dot := " ○"
		if _, ok := m.habit(h); ok {
			dot = " ●"
		}
		st := sTabOff
		if h == m.active {
			st = sTabOn
		}
		tabs = append(tabs, st.Render(habitTitle(h)+dot))
	}
	return strings.Join(tabs, " ")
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
	var blocks []string
	for i, p := range parts {
		num := fmt.Sprintf("%02d", p.v)
		if i == 0 {
			num = fmt.Sprint(p.v)
		}
		digits := sDigits.Render(strings.Join(art.BigDigits(num, scale), "\n"))
		if i > 0 {
			blocks = append(blocks, strings.Repeat(" ", 1+scale))
		}
		blocks = append(blocks, lipgloss.JoinVertical(lipgloss.Center, digits, sMuted.Render(p.label)))
	}
	return lipgloss.JoinHorizontal(lipgloss.Top, blocks...)
}

func (m Model) viewDash() string {
	hs, _ := m.habit(m.active)
	elapsed := hs.Elapsed(m.now)
	unlocked := achievements.Unlocked(elapsed)

	scale := 1
	if m.w >= 104 {
		scale = 2
	}
	// Short terminals drop the spacer lines so everything fits in 24 rows.
	gap := []string{""}
	if m.h < 28 {
		gap = nil
	}
	timerBody := []string{sLabel.Render(strings.ToUpper(habitFree(m.active)))}
	timerBody = append(timerBody, gap...)
	timerBody = append(timerBody, m.timerBlocks(elapsed, scale))
	timerBody = append(timerBody, gap...)
	timerBody = append(timerBody, sMuted.Render("since "+hs.StartedAt.In(m.loc).Format(dateHMLayout)))
	timerContent := lipgloss.JoinVertical(lipgloss.Left, timerBody...)

	// The left column takes the room the owl leaves, within limits.
	const owlCardW = 26
	avail := m.w - 4
	showOwl := avail-owlCardW-1 >= 44
	if showOwl {
		avail -= owlCardW + 1
	}
	width := max(lipgloss.Width(timerContent)+6, min(avail, 72))
	timer := sCard.Width(width - 2).Render(timerContent)
	inner := width - 6 // border and padding

	var next string
	if a, ok := achievements.Next(elapsed); ok {
		p := achievements.Progress(elapsed)
		bar := m.bar
		bar.Width = inner - 5
		at := hs.StartedAt.Add(a.Threshold).In(m.loc).Format("Jan 02 15:04")
		next = lipgloss.JoinVertical(lipgloss.Left,
			sLabel.Render("NEXT BADGE  ")+star(a.Index, m.frame, true)+" "+sTitle.Render(a.Name)+sMuted.Render(" · "+milestone(a.Threshold)),
			bar.ViewAs(p)+sText.Render(fmt.Sprintf(" %3.0f%%", p*100)),
			sText.Render(compact(a.Threshold-elapsed))+sMuted.Render(" to go · unlocks "+at),
		)
	} else {
		next = sAccent.Render("Every badge collected. You walked the whole road.")
	}
	left := lipgloss.JoinVertical(lipgloss.Left, timer, sCard.Width(width-2).Render(next))

	var stars []string
	for i := range achievements.All {
		stars = append(stars, star(i, m.frame, i < unlocked))
	}
	badges := sLabel.Render("BADGES ") + sText.Render(fmt.Sprintf("%d/%d  ", unlocked, len(achievements.All))) + strings.Join(stars, " ")

	row := left
	if showOwl {
		owl := sCard.Width(owlCardW - 2).Height(lipgloss.Height(left) - 2).
			Align(lipgloss.Center).AlignVertical(lipgloss.Center).Render(m.owl(art.Owl(m.frame)))
		row = lipgloss.JoinHorizontal(lipgloss.Top, left, " ", owl)
	}

	parts := []string{m.viewTabs(), "", row, "", badges}
	if m.notice != "" {
		parts = append(parts, sMuted.Render(m.notice))
	}
	return lipgloss.JoinVertical(lipgloss.Left, parts...)
}

// viewIdleTab is the dashboard of a habit that is not tracked yet.
func (m Model) viewIdleTab() string {
	card := sCard.Padding(1, 3).Render(lipgloss.JoinVertical(lipgloss.Left,
		sTitle.Render("Not tracking "+strings.ToLower(habitTitle(m.active))+" yet"),
		"",
		sText.Render("Start the counter whenever you are ready."),
		sMuted.Render("Time comes from the network, not from this computer."),
		"",
		sButtonOn.Render("Start counter  ⏎"),
	))
	owl := lipgloss.JoinVertical(lipgloss.Center, m.owl(art.Sleeping()), sMuted.Render("waiting on the branch"))
	return lipgloss.JoinVertical(lipgloss.Left,
		m.viewTabs(), "",
		lipgloss.JoinHorizontal(lipgloss.Center, card, "    ", owl),
	)
}

// ---------- gallery ----------

const galleryCardW = 26

// galleryCols is the number of card columns, or 1 in compact list mode.
func (m Model) galleryCols() int {
	if m.galleryCompact() {
		return 1
	}
	return m.cardCols()
}

func (m Model) cardCols() int { return min(max((m.w-4)/(galleryCardW+1), 1), 4) }

// galleryCompact reports whether the card grid would not fit vertically.
func (m Model) galleryCompact() bool {
	n := len(achievements.All)
	rows := (n + m.cardCols() - 1) / m.cardCols()
	return rows*4+12 > m.h
}

func shortMilestone(d time.Duration) string {
	if h := int64(d / time.Hour); h < 72 {
		return fmt.Sprintf("%dh", h)
	}
	return fmt.Sprintf("%dd", int64(d/time.Hour)/24)
}

func (m Model) viewGallery() string {
	hs, _ := m.habit(m.active)
	elapsed := hs.Elapsed(m.now)
	unlocked := achievements.Unlocked(elapsed)

	if m.galleryCompact() {
		return m.viewGalleryList(hs, elapsed, unlocked)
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
	cols := m.galleryCols()
	var rows []string
	for i := 0; i < len(cards); i += cols {
		rows = append(rows, lipgloss.JoinHorizontal(lipgloss.Top, cards[i:min(i+cols, len(cards))]...))
	}

	a := achievements.All[m.galleryCursor]
	got := a.Index < unlocked
	detail := star(a.Index, m.frame, got) + " " + sTitle.Render(a.Name) +
		sMuted.Render(" · "+milestone(a.Threshold)) + "\n" + sItalic.Render("“"+a.Motto+"”")
	if m.h >= 34 {
		pal := art.LockedMedalPalette
		if got {
			pal = medalPalette(a.Index, m.frame)
		}
		detail = lipgloss.JoinHorizontal(lipgloss.Center, sprite(art.Medal, pal), "   ", detail)
	}

	return lipgloss.JoinVertical(lipgloss.Left,
		sTitle.Render("Badges · "+habitTitle(m.active))+sMuted.Render(fmt.Sprintf("  %d of %d earned", unlocked, len(achievements.All))),
		"",
		lipgloss.JoinVertical(lipgloss.Left, rows...),
		"",
		detail,
	)
}

// viewGalleryList is the gallery for small terminals: one line per badge.
func (m Model) viewGalleryList(hs store.HabitState, elapsed time.Duration, unlocked int) string {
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
		lines = append(lines, cursor+star(a.Index, m.frame, got)+" "+name+sMuted.Render(fmt.Sprintf("%-6s", shortMilestone(a.Threshold)))+status)
	}
	a := achievements.All[m.galleryCursor]
	return lipgloss.JoinVertical(lipgloss.Left,
		sTitle.Render("Badges · "+habitTitle(m.active))+sMuted.Render(fmt.Sprintf("  %d of %d earned", unlocked, len(achievements.All))),
		"",
		lipgloss.JoinVertical(lipgloss.Left, lines...),
		"",
		sItalic.Render("“"+a.Motto+"”"),
	)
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
	content := lipgloss.JoinVertical(lipgloss.Center,
		banner.Render("✦  ACHIEVEMENT UNLOCKED  ✦"),
		"",
		pictures,
		"",
		lipgloss.NewStyle().Bold(true).Foreground(c).Render(a.Name),
		sMuted.Render(milestone(a.Threshold)+" · "+habitTitle(h)+" · "+when),
		"",
		sItalic.Render("“"+a.Motto+"”"),
		"",
		m.help.ShortHelpView(keys),
	)
	return lipgloss.NewStyle().Border(lipgloss.RoundedBorder()).BorderForeground(c).Padding(0, 4).Render(content)
}

func (m Model) viewFinale() string {
	var elapsed time.Duration
	if hs, ok := m.habit(m.finale); ok {
		elapsed = hs.Elapsed(m.now)
	}
	color := rainbow[(m.frame/2)%len(rainbow)]
	last := len(achievements.All) - 1
	msg := sText.Width(min(64, m.w-14)).Align(lipgloss.Center).Render(m.finalText)
	tail := []string{
		lipgloss.NewStyle().Bold(true).Foreground(color).Render("✦  L A S T   D O S E  ✦"),
		sMuted.Render(habitTitle(m.finale) + " · " + compact(elapsed)),
		"",
		msg,
		"",
		m.help.ShortHelpView([]key.Binding{bind("enter", "close")}),
	}
	pictures := lipgloss.JoinHorizontal(lipgloss.Center,
		sprite(art.Medal, medalPalette(last, m.frame)), "     ", sprite(art.Party(m.frame), art.OwlPalette))
	content := lipgloss.JoinVertical(lipgloss.Center, append([]string{pictures, ""}, tail...)...)
	if lipgloss.Height(content)+4 > m.h {
		// The message matters more than the pictures on short terminals.
		content = lipgloss.JoinVertical(lipgloss.Center, tail...)
	}
	return lipgloss.NewStyle().Border(lipgloss.DoubleBorder()).BorderForeground(color).Padding(1, 4).Render(content)
}
