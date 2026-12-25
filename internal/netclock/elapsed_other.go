//go:build !linux

package netclock

import "time"

// elapsed falls back to Go's monotonic clock. It may stop during sleep; the
// resync after waking up corrects that.
func elapsed() time.Duration { return time.Since(processStart) }
