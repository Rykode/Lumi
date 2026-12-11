//! A QR code encoder, enough for a short address: byte mode, error correction level M, versions 1 to 10.

/// How many blocks there are of one size, and how many data codewords each has.
type Blocks = (usize, usize);

/// Per version (1 to 10): data codewords, error correction codewords per block, and the blocks as
/// (how many, data codewords each) for the first and the second group.
const VERSIONS: [(usize, usize, Blocks, Blocks); 10] = [
    (16, 10, (1, 16), (0, 0)),
    (28, 16, (1, 28), (0, 0)),
    (44, 26, (1, 44), (0, 0)),
    (64, 18, (2, 32), (0, 0)),
    (86, 24, (2, 43), (0, 0)),
    (108, 16, (4, 27), (0, 0)),
    (124, 18, (4, 31), (0, 0)),
    (154, 22, (2, 38), (2, 39)),
    (182, 22, (3, 36), (2, 37)),
    (216, 26, (4, 43), (1, 44)),
];

/// Where the alignment patterns are centred, per version.
const ALIGNMENT: [&[usize]; 10] = [&[], &[6, 18], &[6, 22], &[6, 26], &[6, 30], &[6, 34], &[6, 22, 38], &[6, 24, 42], &[6, 26, 46], &[6, 28, 50]];

fn size_of(version: usize) -> usize {
    17 + 4 * version
}

// ---- Reed-Solomon over GF(256) ---------------------------------------------------------------

struct Field {
    exp: [u8; 512],
    log: [usize; 256],
}

fn field() -> Field {
    let (mut exp, mut log) = ([0u8; 512], [0usize; 256]);
    let mut x: u16 = 1;
    for (i, e) in exp.iter_mut().enumerate().take(255) {
        *e = x as u8;
        log[x as usize] = i;
        x <<= 1;
        if x & 0x100 != 0 {
            x ^= 0x11D;
        }
    }
    for i in 255..512 {
        exp[i] = exp[i - 255];
    }
    Field { exp, log }
}

impl Field {
    fn mul(&self, a: u8, b: u8) -> u8 {
        if a == 0 || b == 0 { 0 } else { self.exp[self.log[a as usize] + self.log[b as usize]] }
    }

    /// The error correction codewords of `data`.
    fn remainder(&self, data: &[u8], count: usize) -> Vec<u8> {
        // The generator polynomial: (x - a^0)(x - a^1)...(x - a^(count-1)).
        let mut generator = vec![1u8];
        for i in 0..count {
            let mut next = vec![0u8; generator.len() + 1];
            for (j, &g) in generator.iter().enumerate() {
                next[j] ^= g;
                next[j + 1] ^= self.mul(g, self.exp[i]);
            }
            generator = next;
        }
        let mut rem = vec![0u8; count];
        for &d in data {
            let lead = rem[0] ^ d;
            rem.rotate_left(1);
            rem[count - 1] = 0;
            for (j, r) in rem.iter_mut().enumerate() {
                *r ^= self.mul(generator[j + 1], lead);
            }
        }
        rem
    }
}

// ---- The matrix -------------------------------------------------------------------------------

struct Matrix {
    n: usize,
    dark: Vec<bool>,
    /// Modules that are part of the patterns and so not for data.
    fixed: Vec<bool>,
}

impl Matrix {
    fn new(n: usize) -> Matrix {
        Matrix { n, dark: vec![false; n * n], fixed: vec![false; n * n] }
    }

    fn set(&mut self, x: usize, y: usize, dark: bool) {
        self.dark[y * self.n + x] = dark;
        self.fixed[y * self.n + x] = true;
    }

    fn get(&self, x: usize, y: usize) -> bool {
        self.dark[y * self.n + x]
    }

    fn finder(&mut self, cx: isize, cy: isize) {
        for dy in -4..=4isize {
            for dx in -4..=4isize {
                let (x, y) = (cx + dx, cy + dy);
                if x < 0 || y < 0 || x >= self.n as isize || y >= self.n as isize {
                    continue;
                }
                let d = dx.abs().max(dy.abs());
                self.set(x as usize, y as usize, d != 4 && d != 2);
            }
        }
    }

    fn alignment(&mut self, cx: usize, cy: usize) {
        for dy in -2..=2isize {
            for dx in -2..=2isize {
                let d = dx.abs().max(dy.abs());
                self.set((cx as isize + dx) as usize, (cy as isize + dy) as usize, d != 1);
            }
        }
    }

    fn patterns(&mut self, version: usize) {
        let n = self.n;
        self.finder(3, 3);
        self.finder(n as isize - 4, 3);
        self.finder(3, n as isize - 4);
        let spots = ALIGNMENT[version - 1];
        for &cy in spots {
            for &cx in spots {
                let corner = (cx == 6 && cy == 6) || (cx == 6 && cy == n - 7) || (cx == n - 7 && cy == 6);
                if !corner {
                    self.alignment(cx, cy);
                }
            }
        }
        for i in 8..n - 8 {
            self.set(i, 6, i % 2 == 0);
            self.set(6, i, i % 2 == 0);
        }
        // The always-dark module, and room for the format and version information.
        self.set(8, n - 8, true);
        for i in 0..9 {
            if !self.fixed[8 * n + i] {
                self.set(i, 8, false);
            }
            if !self.fixed[i * n + 8] {
                self.set(8, i, false);
            }
        }
        for i in 0..8 {
            if !self.fixed[8 * n + n - 1 - i] {
                self.set(n - 1 - i, 8, false);
            }
            if !self.fixed[(n - 1 - i) * n + 8] {
                self.set(8, n - 1 - i, false);
            }
        }
        if version >= 7 {
            for i in 0..6 {
                for j in 0..3 {
                    self.set(n - 11 + j, i, false);
                    self.set(i, n - 11 + j, false);
                }
            }
        }
    }

    /// Lays the codeword bits in the zigzag of two-module columns, from the bottom right.
    fn place(&mut self, bits: &[bool]) {
        let n = self.n;
        let (mut at, mut up) = (0, true);
        let mut x = n as isize - 1;
        while x > 0 {
            if x == 6 {
                x -= 1;
            }
            for step in 0..n {
                let y = if up { n - 1 - step } else { step };
                for dx in 0..2 {
                    let col = (x - dx) as usize;
                    if !self.fixed[y * n + col] {
                        self.dark[y * n + col] = bits.get(at).copied().unwrap_or(false);
                        at += 1;
                    }
                }
            }
            up = !up;
            x -= 2;
        }
    }

    fn masked(&self, mask: usize) -> Matrix {
        let mut m = Matrix { n: self.n, dark: self.dark.clone(), fixed: self.fixed.clone() };
        for y in 0..self.n {
            for x in 0..self.n {
                if self.fixed[y * self.n + x] {
                    continue;
                }
                let flip = match mask {
                    0 => (x + y) % 2 == 0,
                    1 => y % 2 == 0,
                    2 => x % 3 == 0,
                    3 => (x + y) % 3 == 0,
                    4 => (y / 2 + x / 3) % 2 == 0,
                    5 => (x * y) % 2 + (x * y) % 3 == 0,
                    6 => ((x * y) % 2 + (x * y) % 3) % 2 == 0,
                    _ => ((x + y) % 2 + (x * y) % 3) % 2 == 0,
                };
                if flip {
                    m.dark[y * self.n + x] = !m.dark[y * self.n + x];
                }
            }
        }
        m
    }

    fn format(&mut self, mask: usize) {
        // Level M is 00; the five bits get ten bits of BCH and a fixed mask.
        let data = mask as u32;
        let mut rem = data << 10;
        for i in (0..5).rev() {
            if rem & (1 << (i + 10)) != 0 {
                rem ^= 0x537 << i;
            }
        }
        let bits = ((data << 10) | rem) ^ 0x5412;
        let n = self.n;
        let bit = |i: usize| bits >> i & 1 == 1;
        // The first copy, round the top left finder.
        for i in 0..6 {
            self.set(8, i, bit(i));
        }
        self.set(8, 7, bit(6));
        self.set(8, 8, bit(7));
        self.set(7, 8, bit(8));
        for i in 9..15 {
            self.set(14 - i, 8, bit(i));
        }
        // The second copy, split between the other two finders.
        for i in 0..8 {
            self.set(n - 1 - i, 8, bit(i));
        }
        for i in 8..15 {
            self.set(8, n - 15 + i, bit(i));
        }
        self.set(8, n - 8, true);
    }

    fn version_info(&mut self, version: usize) {
        if version < 7 {
            return;
        }
        let mut rem = (version as u32) << 12;
        for i in (0..6).rev() {
            if rem & (1 << (i + 12)) != 0 {
                rem ^= 0x1F25 << i;
            }
        }
        let bits = ((version as u32) << 12) | rem;
        let n = self.n;
        for i in 0..18 {
            let dark = bits >> i & 1 == 1;
            self.set(i / 3, n - 11 + i % 3, dark);
            self.set(n - 11 + i % 3, i / 3, dark);
        }
    }

    /// How badly the pattern would confuse a reader; the mask with the least is used.
    fn penalty(&self) -> u32 {
        let n = self.n;
        let mut score = 0;
        for horizontal in [true, false] {
            for a in 0..n {
                let line: Vec<bool> = (0..n).map(|b| if horizontal { self.get(b, a) } else { self.get(a, b) }).collect();
                let mut run = 1;
                for i in 1..n {
                    if line[i] == line[i - 1] {
                        run += 1;
                        if i == n - 1 && run >= 5 {
                            score += 3 + run - 5;
                        }
                    } else {
                        if run >= 5 {
                            score += 3 + run - 5;
                        }
                        run = 1;
                    }
                }
                // 1 0 1 1 1 0 1 with four light modules on a side.
                let pattern = [true, false, true, true, true, false, true];
                for i in 0..n.saturating_sub(6) {
                    if line[i..i + 7] == pattern {
                        let before = i >= 4 && line[i - 4..i].iter().all(|d| !d);
                        let after = i + 11 <= n && line[i + 7..i + 11].iter().all(|d| !d);
                        if before || after {
                            score += 40;
                        }
                    }
                }
            }
        }
        for y in 0..n - 1 {
            for x in 0..n - 1 {
                let c = self.get(x, y);
                if c == self.get(x + 1, y) && c == self.get(x, y + 1) && c == self.get(x + 1, y + 1) {
                    score += 3;
                }
            }
        }
        let dark = self.dark.iter().filter(|d| **d).count() * 100 / (n * n);
        score += (dark.abs_diff(50) / 5) as u32 * 10;
        score
    }
}

/// The code for `text` as rows of modules (true is dark), without the quiet zone. None if it does not fit.
pub fn encode(text: &str) -> Option<Vec<Vec<bool>>> {
    encode_with(text, None)
}

/// The same, with the mask chosen (for tests) instead of the best one.
fn encode_with(text: &str, force: Option<usize>) -> Option<Vec<Vec<bool>>> {
    let bytes = text.as_bytes();
    let version = (1..=10).find(|v| {
        let count_bits = if *v < 10 { 8 } else { 16 };
        4 + count_bits + 8 * bytes.len() <= 8 * VERSIONS[v - 1].0
    })?;
    let (data_cw, ec_per_block, g1, g2) = VERSIONS[version - 1];

    // The bits: mode, count, the bytes, a terminator, padding to whole codewords and then the two pad bytes.
    let mut bits: Vec<bool> = Vec::new();
    let push = |bits: &mut Vec<bool>, value: u32, count: usize| {
        for i in (0..count).rev() {
            bits.push(value >> i & 1 == 1);
        }
    };
    push(&mut bits, 0b0100, 4);
    push(&mut bits, bytes.len() as u32, if version < 10 { 8 } else { 16 });
    for &b in bytes {
        push(&mut bits, u32::from(b), 8);
    }
    let room = 8 * data_cw - bits.len();
    push(&mut bits, 0, 4.min(room));
    while !bits.len().is_multiple_of(8) {
        bits.push(false);
    }
    let mut data: Vec<u8> = bits.chunks(8).map(|c| c.iter().fold(0u8, |a, &b| a << 1 | u8::from(b))).collect();
    for pad in [0xEC, 0x11].iter().cycle() {
        if data.len() >= data_cw {
            break;
        }
        data.push(*pad);
    }

    // Split into blocks, work out each one's error correction, then interleave.
    let gf = field();
    let mut blocks: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    let mut at = 0;
    for (count, size) in [g1, g2] {
        for _ in 0..count {
            let block = data[at..at + size].to_vec();
            at += size;
            let ec = gf.remainder(&block, ec_per_block);
            blocks.push((block, ec));
        }
    }
    let mut words: Vec<u8> = Vec::new();
    for i in 0..blocks.iter().map(|b| b.0.len()).max().unwrap_or(0) {
        words.extend(blocks.iter().filter_map(|b| b.0.get(i)));
    }
    for i in 0..ec_per_block {
        words.extend(blocks.iter().map(|b| b.1[i]));
    }
    let mut stream: Vec<bool> = words.iter().flat_map(|w| (0..8).rev().map(move |i| w >> i & 1 == 1)).collect();
    // Remainder bits some versions have.
    stream.extend(std::iter::repeat_n(false, if (2..=6).contains(&version) { 7 } else { 0 }));

    let mut base = Matrix::new(size_of(version));
    base.patterns(version);
    base.place(&stream);
    let best = (0..8)
        .filter(|m| force.is_none_or(|f| f == *m))
        .map(|mask| {
            let mut m = base.masked(mask);
            m.format(mask);
            m.version_info(version);
            (m.penalty(), mask, m)
        })
        .min_by_key(|(penalty, mask, _)| (*penalty, *mask))?;
    let m = best.2;
    Some((0..m.n).map(|y| (0..m.n).map(|x| m.get(x, y)).collect()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_follows_the_text() {
        assert_eq!(encode("hi").map(|m| m.len()), Some(21), "version 1");
        assert_eq!(encode(&"a".repeat(14)).map(|m| m.len()), Some(21));
        assert_eq!(encode(&"a".repeat(15)).map(|m| m.len()), Some(25), "version 2");
        let url = "http://192.168.100.100:47821/?t=0123456789abcdef0123456789abcdef";
        assert_eq!(encode(url).map(|m| m.len()), Some(37), "version 5 holds an address like this");
        assert_eq!(encode(&"a".repeat(300)), None);
    }

    #[test]
    fn the_fixed_patterns_are_where_they_belong() {
        let m = encode("hello").unwrap();
        // The finder patterns' corners and their dark centres.
        for (x, y) in [(0, 0), (6, 0), (0, 6), (14, 0), (20, 0), (0, 14), (0, 20)] {
            assert!(m[y][x], "{x},{y}");
        }
        assert!(m[3][3] && m[3][17] && m[17][3]);
        assert!(!m[1][1] && !m[7][7], "the light ring and separator");
        assert!(m[13][8], "the one dark module by the bottom left finder");
        // The timing pattern alternates.
        assert!((8..13).all(|i| m[6][i] == (i % 2 == 0)));
    }

    #[test]
    fn error_correction_codewords_match_a_known_example() {
        // The "HELLO WORLD" example in the standard's tutorials: 16 data codewords, 10 for correction.
        let data = [32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17];
        let ec = field().remainder(&data, 10);
        assert_eq!(ec, [196, 35, 39, 119, 235, 215, 231, 226, 93, 23]);
    }

    /// Writes samples for a decoder to read: `LUMI_PREVIEW_DIR=... cargo test dump_qr -- --ignored`.
    #[test]
    #[ignore]
    fn dump_qr_samples() {
        let Some(dir) = std::env::var_os("LUMI_PREVIEW_DIR") else { return };
        let mut out = String::new();
        let more: Vec<String> = (1..=30).map(|n| format!("t{}", "q7".repeat(n))).collect();
        let (abc, xs) = ("abc".repeat(40), "x".repeat(150));
        let by_mask: Vec<String> = (0..8).map(|m| format!("MASK{m}")).collect();
        for (m, label) in by_mask.iter().enumerate() {
            let matrix = encode_with(&format!("t{}", "q7".repeat(24)), Some(m)).expect("fits");
            out.push_str(&format!("{label}\n"));
            for row in matrix {
                out.push_str(&row.iter().map(|d| if *d { '1' } else { '0' }).collect::<String>());
                out.push('\n');
            }
            out.push_str("--\n");
        }
        let samples = more.iter().map(String::as_str).chain(["hi", "HELLO WORLD", "http://192.168.1.20:47821/?t=0123456789abcdef0123456789abcdef", "http://10.0.0.5:8080/", &abc, &xs, "Lumi \u{e9}\u{4e2d}"]);
        for text in samples {
            let m = encode(text).expect("fits");
            out.push_str(&format!("{}\n", text.replace('\n', " ")));
            for row in m {
                out.push_str(&row.iter().map(|d| if *d { '1' } else { '0' }).collect::<String>());
                out.push('\n');
            }
            out.push_str("--\n");
        }
        std::fs::write(std::path::Path::new(&dir).join("qr_samples.txt"), out).unwrap();
    }
}
