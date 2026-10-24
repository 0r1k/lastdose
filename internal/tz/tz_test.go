package tz

import (
	"testing"
	"time"
)

func TestAllZonesLoad(t *testing.T) {
	zones := All()
	if len(zones) < len(Common) {
		t.Fatalf("only %d zones", len(zones))
	}
	for _, z := range zones {
		if _, err := time.LoadLocation(z); err != nil {
			t.Errorf("%s: %v", z, err)
		}
	}
}

func TestProviderParsers(t *testing.T) {
	bodies := map[string]string{
		"https://ipinfo.io/timezone":          "Europe/Bucharest\n",
		"https://ipwho.is/?fields=timezone":   `{"timezone":{"id":"Europe/Bucharest","utc":"+03:00"}}`,
		"https://api.ipapi.is/":               `{"ip":"1.2.3.4","timezone":"Europe/Bucharest"}`,
		"https://get.geojs.io/v1/ip/geo.json": `{"timezone":"Europe\/Bucharest"}`,
		"https://ipapi.co/timezone":           "Europe/Bucharest",
	}
	for _, p := range providers {
		body, ok := bodies[p.url]
		if !ok {
			t.Fatalf("no sample body for %s", p.url)
		}
		if got := p.parse([]byte(body)); got != "Europe/Bucharest" {
			t.Errorf("%s: parsed %q", p.url, got)
		}
	}
	// Rate-limit pages must not be mistaken for a zone.
	for _, p := range providers {
		if got := p.parse([]byte(`{"status":429,"error":"Rate limit hit"}`)); got != "" {
			if _, err := time.LoadLocation(got); err == nil {
				t.Errorf("%s: rate-limit body parsed as zone %q", p.url, got)
			}
		}
	}
}
