package store

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"time"
)

// EventKind is what happened to a habit.
type EventKind string

const (
	EventStart   EventKind = "start"   // the counter was started
	EventBadge   EventKind = "badge"   // a badge was earned
	EventRelapse EventKind = "relapse" // the user reported a relapse
	EventReset   EventKind = "reset"   // the counter and badges were wiped
)

// Event is one line of the event log.
type Event struct {
	Time  time.Time `json:"time"`
	Habit Habit     `json:"habit"`
	Kind  EventKind `json:"kind"`
	// Badge is the badge name, for EventBadge.
	Badge string `json:"badge,omitempty"`
	// Lasted is how long the wiped counter ran, for EventReset.
	Lasted time.Duration `json:"lasted_ns,omitempty"`
}

func (e Event) key() string {
	return fmt.Sprintf("%d|%s|%s|%s", e.Time.UnixNano(), e.Habit, e.Kind, e.Badge)
}

// Log is an append-only event history, one JSON object per line. Unlike the
// counters it survives a relapse.
type Log struct {
	mu     sync.Mutex
	path   string
	events []Event
	seen   map[string]bool
	saved  int // events[:saved] are on disk
}

// LogPath is the event log that belongs to a state file:
// state.json has state.events.jsonl.
func LogPath(statePath string) string {
	return strings.TrimSuffix(statePath, filepath.Ext(statePath)) + ".events.jsonl"
}

// OpenLog reads the log at path; a missing file is an empty log. Damaged lines,
// such as one cut short by a crash, are skipped.
func OpenLog(path string) (*Log, error) {
	l := &Log{path: path, seen: map[string]bool{}}
	b, err := os.ReadFile(path)
	if err != nil && !errors.Is(err, os.ErrNotExist) {
		return nil, err
	}
	for _, line := range bytes.Split(b, []byte("\n")) {
		var e Event
		if json.Unmarshal(line, &e) == nil && e.Kind != "" {
			l.add(e)
		}
	}
	l.saved = len(l.events)
	return l, nil
}

func (l *Log) add(e Event) {
	if k := e.key(); !l.seen[k] {
		l.seen[k] = true
		l.events = append(l.events, e)
	}
}

// Record adds the events that are not in the log yet and saves them. After an
// error they stay in memory and the next call retries.
func (l *Log) Record(events ...Event) error {
	l.mu.Lock()
	defer l.mu.Unlock()
	for _, e := range events {
		e.Time = e.Time.UTC()
		l.add(e)
	}
	if l.saved == len(l.events) {
		return nil
	}
	return l.flush()
}

func (l *Log) flush() error {
	var buf bytes.Buffer
	for _, e := range l.events[l.saved:] {
		b, err := json.Marshal(e)
		if err != nil {
			return err
		}
		buf.Write(append(b, '\n'))
	}
	if err := os.MkdirAll(filepath.Dir(l.path), 0o755); err != nil {
		return err
	}
	f, err := os.OpenFile(l.path, os.O_CREATE|os.O_RDWR|os.O_APPEND, 0o600)
	if err != nil {
		return err
	}
	out := buf.Bytes()
	// Do not glue new events to a line that was cut short.
	if st, err := f.Stat(); err == nil && st.Size() > 0 {
		last := make([]byte, 1)
		if _, err := f.ReadAt(last, st.Size()-1); err == nil && last[0] != '\n' {
			out = append([]byte("\n"), out...)
		}
	}
	_, err = f.Write(out)
	if err = errors.Join(err, f.Close()); err != nil {
		return err
	}
	l.saved = len(l.events)
	return nil
}

// Events returns the history of one habit, oldest first.
func (l *Log) Events(h Habit) []Event {
	l.mu.Lock()
	defer l.mu.Unlock()
	var out []Event
	for _, e := range l.events {
		if e.Habit == h {
			out = append(out, e)
		}
	}
	return out
}
