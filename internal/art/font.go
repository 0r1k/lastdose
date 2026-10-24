package art

// digitBits are 3x5 pixel digits, one string per pixel row.
var digitBits = [10][5]string{
	{"###", "#.#", "#.#", "#.#", "###"},
	{".#.", "##.", ".#.", ".#.", "###"},
	{"###", "..#", "###", "#..", "###"},
	{"###", "..#", "###", "..#", "###"},
	{"#.#", "#.#", "###", "..#", "..#"},
	{"###", "#..", "###", "..#", "###"},
	{"###", "#..", "###", "#.#", "###"},
	{"###", "..#", "..#", "..#", "..#"},
	{"###", "#.#", "###", "#.#", "###"},
	{"###", "#.#", "###", "..#", "###"},
}

// BigDigits renders a string of digits as three rows of half blocks. Each
// pixel is scale columns wide; non-digits are skipped.
func BigDigits(s string, scale int) []string {
	if scale < 1 {
		scale = 1
	}
	rows := make([]string, 3)
	first := true
	for _, r := range s {
		if r < '0' || r > '9' {
			continue
		}
		if !first {
			for i := range rows {
				rows[i] += " "
			}
		}
		first = false
		bits := digitBits[r-'0']
		for i := range rows {
			top := bits[i*2]
			bottom := "..."
			if i*2+1 < len(bits) {
				bottom = bits[i*2+1]
			}
			for x := 0; x < 3; x++ {
				var ch string
				switch {
				case top[x] == '#' && bottom[x] == '#':
					ch = "█"
				case top[x] == '#':
					ch = "▀"
				case bottom[x] == '#':
					ch = "▄"
				default:
					ch = " "
				}
				for k := 0; k < scale; k++ {
					rows[i] += ch
				}
			}
		}
	}
	return rows
}
