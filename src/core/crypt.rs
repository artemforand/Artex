//! Шифрование/дешифрование ресурсов и скриптов standalone-сборки (ChaCha20).

const KEY: [u8; 32] = [
    0x41, 0x52, 0x54, 0x45, 0x58, 0x2d, 0x50, 0x4f, 0x43, 0x4b, 0x45, 0x54, 0x2d, 0x4e, 0x4f, 0x44,
    0x45, 0x53, 0x2d, 0x53, 0x45, 0x43, 0x55, 0x52, 0x45, 0x2d, 0x32, 0x30, 0x32, 0x36, 0x21, 0x2a,
];

#[inline]
fn qr(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(7);
}

#[inline]
fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

pub fn xor_chacha20(data: &[u8], nonce: &[u8; 12]) -> Vec<u8> {
    let mut base = [0u32; 16];
    base[0] = 0x6170_7865;
    base[1] = 0x3320_646e;
    base[2] = 0x7962_2d32;
    base[3] = 0x6b20_6574;
    for i in 0..8 {
        base[4 + i] = le32(&KEY[i * 4..i * 4 + 4]);
    }
    base[13] = le32(&nonce[0..4]);
    base[14] = le32(&nonce[4..8]);
    base[15] = le32(&nonce[8..12]);

    let mut out = Vec::with_capacity(data.len());
    let mut ctr = 0u32;
    for chunk in data.chunks(64) {
        base[12] = ctr;
        let mut st = base;
        for _ in 0..10 {
            qr(&mut st, 0, 4, 8, 12);
            qr(&mut st, 1, 5, 9, 13);
            qr(&mut st, 2, 6, 10, 14);
            qr(&mut st, 3, 7, 11, 15);
            qr(&mut st, 0, 5, 10, 15);
            qr(&mut st, 1, 6, 11, 12);
            qr(&mut st, 2, 7, 8, 13);
            qr(&mut st, 3, 4, 9, 14);
        }
        let mut block = [0u8; 64];
        for i in 0..16 {
            let w = st[i].wrapping_add(base[i]).to_le_bytes();
            block[i * 4..i * 4 + 4].copy_from_slice(&w);
        }
        for (i, &b) in chunk.iter().enumerate() {
            out.push(b ^ block[i]);
        }
        ctr = ctr.wrapping_add(1);
    }
    out
}

pub fn decrypt_if_needed(data: &[u8]) -> Vec<u8> {
    if data.len() >= 17 && &data[..5] == b"ARTX1" {
        let mut nonce = [0u8; 12];
        nonce.copy_from_slice(&data[5..17]);
        xor_chacha20(&data[17..], &nonce)
    } else {
        data.to_vec()
    }
}
