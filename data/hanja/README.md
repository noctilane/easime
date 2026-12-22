# Korean Hanja data

Source:
- `hanja.txt`: https://github.com/libhangul/libhangul/blob/23d2cd9d10d516d523d60c562dbcc7ea08139a09/data/hanja/hanja.txt
- `mssymbol.txt`: https://github.com/libhangul/libhangul/blob/23d2cd9d10d516d523d60c562dbcc7ea08139a09/data/hanja/mssymbol.txt

Pinned commit: `23d2cd9d10d516d523d60c562dbcc7ea08139a09`.

Upstream SHA-256:
- `hanja.txt`: `b1004034589f1357daaea3534a6136f6b5ef825afa8779886b20f0b7908bbe3b`
- `mssymbol.txt`: `4189b27cdf3dd802cba293b2e1abd0cff508585e3e9c31f59169815acdbd0fbb`

`single-syllable.txt` retains the upstream file header and, in original order, only rows whose reading is one precomposed Hangul syllable (U+AC00–U+D7A3) and whose value is one Unicode scalar. No readings, values, or annotations were rewritten.

`mssymbol.txt` is a verbatim copy of the upstream file covering 18 compatibility consonants (`ㄱ`–`ㅎ`, `ㄲ`, `ㄸ`, `ㅃ`, `ㅆ`, 988 BMP single-scalar symbol entries with empty annotations).

Format: `reading:value:annotation`.

The data files carry their own BSD-3-Clause notices (`Copyright (c) 2005,2006 Choe Hwanjin` for `hanja.txt`; `Copyright (c) 2005-2014 Choe Hwanjin` for `mssymbol.txt`); see [LICENSE](LICENSE). No libhangul code is included or linked. Binary packages reproduce this notice in `THIRD_PARTY_LICENSES.md`.
