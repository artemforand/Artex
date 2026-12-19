//! Минимальный PNG-энкодер и полный PNG-декодер (RFC 1951 DEFLATE + фильтры 0..4).

fn crc32(data: &[u8], mut crc: u32) -> u32 {
    crc = !crc;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB88320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(tag);
    out.extend(data);
    let c = crc32(data, crc32(tag, 0));
    out.extend(c.to_be_bytes());
}

/// `px` — пиксели RGBA (u32 little-endian: R | G<<8 | B<<16 | A<<24).
pub fn encode(px: &[u32], w: usize, h: usize) -> Vec<u8> {
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            let v = px[y * w + x];
            raw.extend([v as u8, (v >> 8) as u8, (v >> 16) as u8]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let mut chunks = raw.chunks(65535).peekable();
    while let Some(c) = chunks.next() {
        z.push(if chunks.peek().is_none() { 1 } else { 0 });
        z.extend((c.len() as u16).to_le_bytes());
        z.extend((!(c.len() as u16)).to_le_bytes());
        z.extend(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &v in &raw {
        a = (a + v as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend((w as u32).to_be_bytes());
    ihdr.extend((h as u32).to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

pub fn save(path: &str, px: &[u32], w: usize, h: usize) -> std::io::Result<()> {
    std::fs::write(path, encode(px, w, h))
}

// ---------------- PNG-декодер ----------------

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
    buf: u32,
    cnt: u8,
}

impl<'a> Bits<'a> {
    fn new(d: &'a [u8]) -> Self {
        Self {
            d,
            pos: 0,
            buf: 0,
            cnt: 0,
        }
    }
    fn need(&mut self, n: u8) -> Option<()> {
        while self.cnt < n {
            let b = *self.d.get(self.pos)? as u32;
            self.pos += 1;
            self.buf |= b << self.cnt;
            self.cnt += 8;
        }
        Some(())
    }
    fn read(&mut self, n: u8) -> Option<u32> {
        if n == 0 {
            return Some(0);
        }
        self.need(n)?;
        let v = self.buf & ((1u32 << n) - 1);
        self.buf >>= n;
        self.cnt -= n;
        Some(v)
    }
    fn align(&mut self) {
        let drop = self.cnt & 7;
        self.buf >>= drop;
        self.cnt -= drop;
    }
    fn read_bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        self.align();
        let back = (self.cnt / 8) as usize;
        self.pos = self.pos.checked_sub(back)?;
        self.buf = 0;
        self.cnt = 0;
        let end = self.pos.checked_add(n)?;
        let s = self.d.get(self.pos..end)?;
        self.pos = end;
        Some(s)
    }
}

struct Huff {
    counts: [u16; 16],
    syms: Vec<u16>,
}

impl Huff {
    fn build(lens: &[u8]) -> Option<Self> {
        let mut counts = [0u16; 16];
        for &l in lens {
            if (l as usize) < 16 {
                counts[l as usize] += 1;
            }
        }
        counts[0] = 0;
        let mut offs = [0u16; 16];
        let mut total = 0u16;
        for bits in 1..16 {
            offs[bits] = total;
            total += counts[bits];
        }
        let mut syms = vec![0u16; total as usize];
        for (sym, &l) in lens.iter().enumerate() {
            if l > 0 {
                let idx = offs[l as usize] as usize;
                offs[l as usize] += 1;
                syms[idx] = sym as u16;
            }
        }
        Some(Self { counts, syms })
    }
    fn decode(&self, b: &mut Bits<'_>) -> Option<u16> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..16 {
            code |= b.read(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                return self.syms.get((index + (code - first)) as usize).copied();
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        None
    }
}

fn inflate_zlib(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 2 {
        return None;
    }
    let cmf = data[0];
    let flg = data[1];
    if (cmf & 0x0F) != 8 || (((cmf as u16) * 256 + flg as u16) % 31) != 0 {
        return None;
    }
    let mut start = 2usize;
    if (flg & 0x20) != 0 {
        start += 4;
    }
    let mut br = Bits::new(data.get(start..)?);
    let mut out = Vec::new();
    const LBASE: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEXT: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DBASE: [u16; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DEXT: [u8; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];
    const CLORD: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];

    loop {
        let bfinal = br.read(1)?;
        let btype = br.read(2)?;
        if btype == 0 {
            let hdr = br.read_bytes(4)?;
            let len = u16::from_le_bytes([hdr[0], hdr[1]]) as usize;
            let nlen = u16::from_le_bytes([hdr[2], hdr[3]]) as usize;
            if len != (!nlen & 0xFFFF) {
                return None;
            }
            out.extend_from_slice(br.read_bytes(len)?);
        } else if btype == 1 || btype == 2 {
            let (lit_h, dist_h) = if btype == 1 {
                let mut ll = [0u8; 288];
                ll[0..144].fill(8);
                ll[144..256].fill(9);
                ll[256..280].fill(7);
                ll[280..288].fill(8);
                let dl = [5u8; 32];
                (Huff::build(&ll)?, Huff::build(&dl)?)
            } else {
                let hlit = br.read(5)? as usize + 257;
                let hdist = br.read(5)? as usize + 1;
                let hclen = br.read(4)? as usize + 4;
                let mut cl = [0u8; 19];
                for i in 0..hclen {
                    cl[CLORD[i]] = br.read(3)? as u8;
                }
                let cl_h = Huff::build(&cl)?;
                let mut lens = Vec::with_capacity(hlit + hdist);
                while lens.len() < hlit + hdist {
                    let s = cl_h.decode(&mut br)?;
                    match s {
                        0..=15 => lens.push(s as u8),
                        16 => {
                            let prev = *lens.last()?;
                            let rep = br.read(2)? as usize + 3;
                            lens.resize(lens.len() + rep, prev);
                        }
                        17 => {
                            let rep = br.read(3)? as usize + 3;
                            lens.resize(lens.len() + rep, 0);
                        }
                        18 => {
                            let rep = br.read(7)? as usize + 11;
                            lens.resize(lens.len() + rep, 0);
                        }
                        _ => return None,
                    }
                }
                (
                    Huff::build(&lens[..hlit])?,
                    Huff::build(&lens[hlit..hlit + hdist])?,
                )
            };
            loop {
                let sym = lit_h.decode(&mut br)? as usize;
                if sym == 256 {
                    break;
                }
                if sym < 256 {
                    out.push(sym as u8);
                } else {
                    let li = sym - 257;
                    let len = *LBASE.get(li)? as usize + br.read(*LEXT.get(li)?)? as usize;
                    let di = dist_h.decode(&mut br)? as usize;
                    let dist = *DBASE.get(di)? as usize + br.read(*DEXT.get(di)?)? as usize;
                    if dist == 0 || dist > out.len() {
                        return None;
                    }
                    for _ in 0..len {
                        let v = out[out.len() - dist];
                        out.push(v);
                    }
                }
            }
        } else {
            return None;
        }
        if bfinal == 1 {
            break;
        }
    }
    Some(out)
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (a, b, c) = (a as i32, b as i32, c as i32);
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

fn unfilter(raw: &[u8], w: usize, h: usize, bpp_bits: usize) -> Option<Vec<u8>> {
    let stride = (w * bpp_bits).div_ceil(8);
    let bpp = (bpp_bits / 8).max(1);
    if raw.len() < h * (stride + 1) {
        return None;
    }
    let mut out = vec![0u8; h * stride];
    // для первой строки «предыдущая» — нули, так не нужны проверки `y > 0` в цикле по байтам
    let zero_row = vec![0u8; stride];
    for y in 0..h {
        let line = &raw[y * (stride + 1)..(y + 1) * (stride + 1)];
        let (f, src) = (line[0], &line[1..]);
        let (prev_rows, cur_rows) = out.split_at_mut(y * stride);
        let cur = &mut cur_rows[..stride];
        let prev = if y > 0 {
            &prev_rows[(y - 1) * stride..]
        } else {
            &zero_row[..]
        };
        let head = bpp.min(stride);
        match f {
            0 => cur.copy_from_slice(src),
            1 => {
                cur[..head].copy_from_slice(&src[..head]);
                for i in head..stride {
                    cur[i] = src[i].wrapping_add(cur[i - bpp]);
                }
            }
            2 => {
                for ((c, s), b) in cur.iter_mut().zip(src).zip(prev) {
                    *c = s.wrapping_add(*b);
                }
            }
            3 => {
                for i in 0..head {
                    cur[i] = src[i].wrapping_add(prev[i] >> 1);
                }
                for i in head..stride {
                    let avg = ((cur[i - bpp] as u16 + prev[i] as u16) >> 1) as u8;
                    cur[i] = src[i].wrapping_add(avg);
                }
            }
            4 => {
                for i in 0..head {
                    cur[i] = src[i].wrapping_add(paeth(0, prev[i], 0));
                }
                for i in head..stride {
                    cur[i] = src[i].wrapping_add(paeth(cur[i - bpp], prev[i], prev[i - bpp]));
                }
            }
            _ => return None,
        }
    }
    Some(out)
}

#[inline]
fn premul(r: u8, g: u8, b: u8, a: u8) -> u32 {
    if a == 255 {
        return (r as u32) | ((g as u32) << 8) | ((b as u32) << 16) | 0xFF00_0000;
    }
    if a == 0 {
        return 0;
    }
    let au = a as u32;
    let rp = ((r as u32 * au + 127) / 255).min(255);
    let gp = ((g as u32 * au + 127) / 255).min(255);
    let bp = ((b as u32 * au + 127) / 255).min(255);
    rp | (gp << 8) | (bp << 16) | (au << 24)
}

pub fn decode(data: &[u8]) -> Option<(i32, i32, Vec<u32>, bool)> {
    const SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if data.len() < 33 || data[..8] != SIG {
        return None;
    }
    let mut pos = 8usize;
    let (mut w, mut h, mut depth, mut ctype, mut interlace) = (0usize, 0usize, 0u8, 0u8, 0u8);
    let mut plte: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();
    while pos + 12 <= data.len() {
        let len =
            u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        let tag = &data[pos + 4..pos + 8];
        let body = data.get(pos + 8..pos + 8 + len)?;
        pos += 12 + len;
        match tag {
            b"IHDR" => {
                if body.len() < 13 {
                    return None;
                }
                w = u32::from_be_bytes([body[0], body[1], body[2], body[3]]) as usize;
                h = u32::from_be_bytes([body[4], body[5], body[6], body[7]]) as usize;
                depth = body[8];
                ctype = body[9];
                interlace = body[12];
                if w == 0 || h == 0 || w > 4096 || h > 4096 {
                    return None;
                }
            }
            b"PLTE" => {
                for c in body.chunks_exact(3) {
                    plte.push([c[0], c[1], c[2]]);
                }
            }
            b"tRNS" => trns = body.to_vec(),
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
    }
    let raw = inflate_zlib(&idat)?;
    let ch = match ctype {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return None,
    };
    let bpp_bits = ch * (depth as usize);
    let mut px = vec![0u32; w * h];
    let mut opaque = true;

    let mut emit_row = |y: usize, x0: usize, dx: usize, pw: usize, row: &[u8]| {
        // быстрые пути для самых частых форматов: без выбора формата на каждый пиксель
        if dx == 1 {
            let dst = &mut px[y * w + x0..y * w + x0 + pw];
            match (ctype, depth) {
                (6, 8) => {
                    for (d, p) in dst.iter_mut().zip(row.chunks_exact(4)) {
                        opaque &= p[3] == 255;
                        *d = premul(p[0], p[1], p[2], p[3]);
                    }
                    return;
                }
                (2, 8) => {
                    for (d, p) in dst.iter_mut().zip(row.chunks_exact(3)) {
                        *d = premul(p[0], p[1], p[2], 255);
                    }
                    return;
                }
                _ => {}
            }
        }
        for i in 0..pw {
            let x = x0 + i * dx;
            let (r, g, b, a) = match (ctype, depth) {
                (6, 8) => (row[i * 4], row[i * 4 + 1], row[i * 4 + 2], row[i * 4 + 3]),
                (6, 16) => (row[i * 8], row[i * 8 + 2], row[i * 8 + 4], row[i * 8 + 6]),
                (2, 8) => (row[i * 3], row[i * 3 + 1], row[i * 3 + 2], 255),
                (2, 16) => (row[i * 6], row[i * 6 + 2], row[i * 6 + 4], 255),
                (4, 8) => {
                    let v = row[i * 2];
                    (v, v, v, row[i * 2 + 1])
                }
                (4, 16) => {
                    let v = row[i * 4];
                    (v, v, v, row[i * 4 + 2])
                }
                (0, 8) => {
                    let v = row[i];
                    (v, v, v, 255)
                }
                (0, 16) => {
                    let v = row[i * 2];
                    (v, v, v, 255)
                }
                (3, 8) => {
                    let idx = row[i] as usize;
                    let rgb = plte.get(idx).copied().unwrap_or([0, 0, 0]);
                    let a = trns.get(idx).copied().unwrap_or(255);
                    (rgb[0], rgb[1], rgb[2], a)
                }
                (3, 1 | 2 | 4) => {
                    let ppb = 8 / depth as usize;
                    let byte = row[i / ppb];
                    let shift = (ppb - 1 - (i % ppb)) * depth as usize;
                    let idx = ((byte >> shift) & ((1 << depth) - 1)) as usize;
                    let rgb = plte.get(idx).copied().unwrap_or([0, 0, 0]);
                    let a = trns.get(idx).copied().unwrap_or(255);
                    (rgb[0], rgb[1], rgb[2], a)
                }
                _ => (0, 0, 0, 255),
            };
            if a != 255 {
                opaque = false;
            }
            px[y * w + x] = premul(r, g, b, a);
        }
    };

    if interlace == 0 {
        let unf = unfilter(&raw, w, h, bpp_bits)?;
        let stride = (w * bpp_bits + 7) / 8;
        for y in 0..h {
            emit_row(y, 0, 1, w, &unf[y * stride..(y + 1) * stride]);
        }
    } else if interlace == 1 {
        const X0: [usize; 7] = [0, 4, 0, 2, 0, 1, 0];
        const Y0: [usize; 7] = [0, 0, 4, 0, 2, 0, 1];
        const DX: [usize; 7] = [8, 8, 4, 4, 2, 2, 1];
        const DY: [usize; 7] = [8, 8, 8, 4, 4, 2, 2];
        let mut off = 0usize;
        for pass in 0..7 {
            let pw = if w > X0[pass] {
                (w - X0[pass] + DX[pass] - 1) / DX[pass]
            } else {
                0
            };
            let ph = if h > Y0[pass] {
                (h - Y0[pass] + DY[pass] - 1) / DY[pass]
            } else {
                0
            };
            if pw == 0 || ph == 0 {
                continue;
            }
            let stride = (pw * bpp_bits + 7) / 8;
            let bytes = ph * (stride + 1);
            let unf = unfilter(raw.get(off..off + bytes)?, pw, ph, bpp_bits)?;
            off += bytes;
            for py in 0..ph {
                emit_row(
                    Y0[pass] + py * DY[pass],
                    X0[pass],
                    DX[pass],
                    pw,
                    &unf[py * stride..(py + 1) * stride],
                );
            }
        }
    } else {
        return None;
    }

    Some((w as i32, h as i32, px, opaque))
}
