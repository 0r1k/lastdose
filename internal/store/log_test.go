package store

import (
	"os"
	"path/filepath"
	"testing"
	"time"
)

func TestLogKeepsEventsOnce(t *testing.T) {
	path := LogPath(filepath.Join(t.TempDir(), "sub", "state.json"))
	if filepath.Base(path) != "state.events.jsonl" {
		t.Fatal(path)
	}
	at := time.Date(2026, 1, 2, 3, 4, 5, 6, time.UTC)
	start := Event{Time: at, Habit: Smoking, Kind: EventStart}
	badge := Event{Time: at.Add(24 * time.Hour), Habit: Smoking, Kind: EventBadge, Badge: "Day One"}

	l, err := OpenLog(path)
	if err != nil {
		t.Fatal(err)
	}
	for range 2 {
		if err := l.Record(start, Event{Time: at, Habit: Alcohol, Kind: EventStart}); err != nil {
			t.Fatal(err)
		}
	}
	// A crash may leave half a line behind.
	f, _ := os.OpenFile(path, os.O_APPEND|os.O_WRONLY, 0)
	f.WriteString(`{"time":"2026-`)
	f.Close()

	if l, err = OpenLog(path); err != nil {
		t.Fatal(err)
	}
	if err := l.Record(start, badge); err != nil {
		t.Fatal(err)
	}
	if l, err = OpenLog(path); err != nil {
		t.Fatal(err)
	}
	got := l.Events(Smoking)
	if len(got) != 2 || got[0] != start || got[1] != badge {
		t.Fatalf("got %+v", got)
	}
}

func TestLogRetriesAfterError(t *testing.T) {
	dir := filepath.Join(t.TempDir(), "sub")
	os.WriteFile(dir, nil, 0o600) // a file where the directory should be
	l := &Log{path: filepath.Join(dir, "x.jsonl"), seen: map[string]bool{}}
	if l.Record(Event{Time: time.Unix(1, 0), Habit: Smoking, Kind: EventStart}) == nil {
		t.Fatal("expected an error")
	}
	os.Remove(dir)
	if err := l.Record(); err != nil {
		t.Fatal(err)
	}
	if l, _ = OpenLog(l.path); len(l.Events(Smoking)) != 1 {
		t.Fatal("event lost")
	}
}
