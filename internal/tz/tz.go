// Package tz resolves IANA time zone names: detected online from the public
// IP address, configured on the local machine, or entered by hand.
package tz

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"time"
)

// LocalName is the sentinel for "whatever the machine uses" when the IANA
// name cannot be detected.
const LocalName = "Local"

// Common is a short list of zones offered in the picker besides the local one.
var Common = []string{
	"UTC",
	"Europe/Moscow",
	"Europe/Kyiv",
	"Europe/Minsk",
	"Europe/Bucharest",
	"Europe/Berlin",
	"Europe/London",
	"Asia/Almaty",
	"Asia/Tbilisi",
	"Asia/Yekaterinburg",
	"Asia/Novosibirsk",
	"Asia/Vladivostok",
	"America/New_York",
	"America/Los_Angeles",
}

// Detect returns the IANA name of the machine's zone, or LocalName.
func Detect() string {
	if env := strings.TrimPrefix(os.Getenv("TZ"), ":"); env != "" {
		if _, err := time.LoadLocation(env); err == nil {
			return env
		}
	}
	if p, err := filepath.EvalSymlinks("/etc/localtime"); err == nil {
		if i := strings.Index(p, "zoneinfo/"); i >= 0 {
			name := strings.TrimPrefix(p[i+len("zoneinfo/"):], "posix/")
			if _, err := time.LoadLocation(name); err == nil {
				return name
			}
		}
	}
	if b, err := os.ReadFile("/etc/timezone"); err == nil {
		name := strings.TrimSpace(string(b))
		if _, err := time.LoadLocation(name); err == nil {
			return name
		}
	}
	return LocalName
}

// provider is a geolocation service that reports the caller's IANA zone,
// guessed from the public IP. Free tiers rate-limit, hence several of them.
type provider struct {
	url   string
	parse func(body []byte) string
}

func plainText(b []byte) string { return strings.TrimSpace(string(b)) }

func jsonField(get func(map[string]any) any) func([]byte) string {
	return func(b []byte) string {
		var v map[string]any
		if json.Unmarshal(b, &v) != nil {
			return ""
		}
		s, _ := get(v).(string)
		return s
	}
}

var providers = []provider{
	{"https://ipinfo.io/timezone", plainText},
	{"https://ipwho.is/?fields=timezone", jsonField(func(v map[string]any) any {
		tz, _ := v["timezone"].(map[string]any)
		return tz["id"]
	})},
	{"https://api.ipapi.is/", jsonField(func(v map[string]any) any { return v["timezone"] })},
	{"https://get.geojs.io/v1/ip/geo.json", jsonField(func(v map[string]any) any { return v["timezone"] })},
	{"https://ipapi.co/timezone", plainText},
}

// Online detects the zone from the public IP address via geolocation services.
func Online(ctx context.Context) (string, error) {
	var errs []error
	for _, p := range providers {
		name, err := fetchZone(ctx, p)
		if err == nil {
			return name, nil
		}
		errs = append(errs, err)
	}
	return "", errors.Join(errs...)
}

func fetchZone(ctx context.Context, p provider) (string, error) {
	ctx, cancel := context.WithTimeout(ctx, 4*time.Second)
	defer cancel()
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, p.url, nil)
	if err != nil {
		return "", err
	}
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		return "", err
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return "", fmt.Errorf("%s: %s", p.url, resp.Status)
	}
	b, err := io.ReadAll(io.LimitReader(resp.Body, 4096))
	if err != nil {
		return "", err
	}
	name := p.parse(b)
	if _, err := time.LoadLocation(name); err != nil || name == "" || name == LocalName {
		return "", fmt.Errorf("%s: unexpected answer %q", p.url, name)
	}
	return name, nil
}

// Load resolves a stored name; empty and LocalName map to time.Local.
func Load(name string) (*time.Location, error) {
	if name == "" || name == LocalName {
		return time.Local, nil
	}
	return time.LoadLocation(name)
}

// zoneLists are system files naming every zone, tried in order.
var zoneLists = []struct {
	path  string
	parse func(line string) string
}{
	// tzdata.zi: "Z Europe/Berlin ..." lines define zones.
	{"/usr/share/zoneinfo/tzdata.zi", func(l string) string {
		if f := strings.Fields(l); len(f) > 1 && f[0] == "Z" {
			return f[1]
		}
		return ""
	}},
	// zone1970.tab: "DE<TAB>+5230+01322<TAB>Europe/Berlin".
	{"/usr/share/zoneinfo/zone1970.tab", func(l string) string {
		if f := strings.Split(l, "\t"); len(f) > 2 && !strings.HasPrefix(l, "#") {
			return f[2]
		}
		return ""
	}},
}

// All returns every known zone name, sorted, or Common if the system has no
// zone list (e.g. Windows).
func All() []string {
	for _, src := range zoneLists {
		b, err := os.ReadFile(src.path)
		if err != nil {
			continue
		}
		seen := map[string]bool{}
		var out []string
		for _, line := range strings.Split(string(b), "\n") {
			name := src.parse(line)
			if name == "" || seen[name] || !strings.Contains(name, "/") || strings.HasPrefix(name, "Etc/") {
				continue
			}
			seen[name] = true
			out = append(out, name)
		}
		if len(out) > 0 {
			sort.Strings(out)
			return append([]string{"UTC"}, out...)
		}
	}
	return append([]string(nil), Common...)
}
