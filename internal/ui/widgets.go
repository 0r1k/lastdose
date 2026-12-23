package ui

import (
	"fmt"
	"time"

	"github.com/charmbracelet/bubbles/help"
	"github.com/charmbracelet/bubbles/key"
	"github.com/charmbracelet/bubbles/list"
	"github.com/charmbracelet/bubbles/progress"
	"github.com/charmbracelet/bubbles/spinner"
	tea "github.com/charmbracelet/bubbletea"
	"github.com/charmbracelet/lipgloss"
)

// bindings is a flat help.KeyMap for one screen.
type bindings []key.Binding

func (b bindings) ShortHelp() []key.Binding  { return b }
func (b bindings) FullHelp() [][]key.Binding { return [][]key.Binding{b} }

func bind(keys, desc string) key.Binding {
	return key.NewBinding(key.WithKeys(keys), key.WithHelp(keys, desc))
}

func newHelp() help.Model {
	h := help.New()
	h.Styles.ShortKey = lipgloss.NewStyle().Bold(true).Foreground(colAccent)
	h.Styles.ShortDesc = lipgloss.NewStyle().Foreground(colMuted)
	h.Styles.ShortSeparator = lipgloss.NewStyle().Foreground(colSubtle)
	h.ShortSeparator = "  •  "
	return h
}

func newSpinner() spinner.Model {
	return spinner.New(
		spinner.WithSpinner(spinner.MiniDot),
		spinner.WithStyle(lipgloss.NewStyle().Foreground(colPrimary)),
	)
}

func newProgress() progress.Model {
	return progress.New(
		progress.WithGradient(string(colPrimary), string(colTeal)),
		progress.WithoutPercentage(),
	)
}

// ---------- time zone list ----------

type tzItem struct {
	zone   string
	tag    string // "detected online", "system", or empty
	offset string
}

func (i tzItem) Title() string {
	if i.zone == manualTZ {
		return "Enter manually…"
	}
	return i.zone
}

func (i tzItem) Description() string {
	if i.zone == manualTZ {
		return "type any IANA zone name"
	}
	if i.tag != "" {
		return i.offset + " · " + i.tag
	}
	return i.offset
}

func (i tzItem) FilterValue() string { return i.zone + " " + i.tag }

func utcOffset(loc *time.Location, now time.Time) string {
	_, off := now.In(loc).Zone()
	sign := '+'
	if off < 0 {
		sign, off = '-', -off
	}
	return fmt.Sprintf("UTC%c%02d:%02d", sign, off/3600, off%3600/60)
}

// tzDelegate draws zones on two lines, or on one in small windows.
func tzDelegate(roomy bool) list.DefaultDelegate {
	d := list.NewDefaultDelegate()
	d.Styles.SelectedTitle = d.Styles.SelectedTitle.Foreground(colPrimary).BorderForeground(colPrimary)
	d.Styles.SelectedDesc = d.Styles.SelectedDesc.Foreground(colMuted).BorderForeground(colPrimary)
	d.Styles.NormalTitle = d.Styles.NormalTitle.Foreground(colText)
	d.Styles.NormalDesc = d.Styles.NormalDesc.Foreground(colMuted)

	if !roomy {
		d.ShowDescription = false
		d.SetSpacing(0)
	}
	return d
}

func newTZList(items []list.Item) list.Model {
	l := list.New(items, tzDelegate(true), 60, 20)
	l.Title = "Choose your time zone"
	l.Styles.Title = sLogo
	l.Styles.FilterPrompt = l.Styles.FilterPrompt.Foreground(colPrimary)
	l.Styles.FilterCursor = l.Styles.FilterCursor.Foreground(colAccent)
	l.SetStatusBarItemName("zone", "zones")
	l.KeyMap.Quit.SetEnabled(false)
	l.KeyMap.ForceQuit.SetEnabled(false)
	l.SetShowHelp(false) // the page shows the keys
	return l
}

// ---------- small helpers ----------

// passList forwards a message to the zone list and returns its command.
func (m *Model) passList(msg tea.Msg) tea.Cmd {
	var cmd tea.Cmd
	m.tzList, cmd = m.tzList.Update(msg)
	return cmd
}
