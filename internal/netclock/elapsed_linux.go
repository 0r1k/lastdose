package netclock

import (
	"time"

	"golang.org/x/sys/unix"
)

// elapsed reads a clock that keeps running while the machine sleeps and that
// changing the system date does not affect. Only differences are meaningful.
func elapsed() time.Duration {
	var ts unix.Timespec
	if err := unix.ClockGettime(unix.CLOCK_BOOTTIME, &ts); err != nil {
		return time.Since(processStart)
	}
	return time.Duration(ts.Nano())
}
