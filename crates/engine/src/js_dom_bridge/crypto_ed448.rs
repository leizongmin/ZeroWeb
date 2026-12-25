//! Pure-Rust RFC 8032 §5.2 Ed448 implementation (ZeroWeb MSRV 1.85 compatible,
//! zero external curve crate dependencies — reuses workspace `sha3::Shake256`).
//!
//! Specification references:
//! - RFC 8032 §5.2 (Ed448 / PureEdDSA): https://datatracker.ietf.org/doc/html/rfc8032#section-5.2
//! - WebCrypto Modern Algorithms (Ed448): https://wicg.github.io/webcrypto-modern-algos/#ed448
//! - Strict small-order rejection (WPT `eddsa_small_order_points`): rejects
//!   small-order public key `A` and small-order `R` (`[4]P == O`), while checking
//!   the cofactored verification equation `[4]([S]B) == [4](R + [k]A)`.

use shake::Shake256;
use shake::digest::{ExtendableOutput, Update, XofReader};

const MASK56: u64 = (1u64 << 56) - 1;

/// Field prime p = 2^448 - 2^224 - 1 in 8 radix-2^56 limbs.
const P_LIMBS: [u64; 8] = [MASK56, MASK56, MASK56, MASK56, MASK56 - 1, MASK56, MASK56, MASK56];

/// Curve constant d = -39081 mod p = p - 39081.
const D_FE: Fe = Fe([
    MASK56 - 39081,
    MASK56,
    MASK56,
    MASK56,
    MASK56 - 1,
    MASK56,
    MASK56,
    MASK56,
]);

/// Base point B = (Bx, By) from RFC 8032 §5.2.1.
const BASE_X: Fe = Fe([
    0x26a82bc70cc05e,
    0x80e18b00938e26,
    0xf72ab66511433b,
    0xa3d3a46412ae1a,
    0x0f1767ea6de324,
    0x36da9e14657047,
    0xed221d15a622bf,
    0x4f1970c66bed0d,
]);

const BASE_Y: Fe = Fe([
    0x08795bf230fa14,
    0x132c4ed7c8ad98,
    0x1ce67c39c4fdbd,
    0x05a0c2d73ad3ff,
    0xa3984087789c1e,
    0xc7624bea73736c,
    0x248876203756c9,
    0x693f46716eb6bc,
]);

/// Subgroup order L = 2^446 - 0x8335dc163bb124b65129c96fde933d8d723a70aadc873d6d54a7bb0d
/// as 56 little-endian bytes (MSB byte 56 is always 0).
const ORDER_L: [u8; 57] = [
    243, 68, 88, 171, 146, 194, 120, 35, 85, 143, 197, 141, 114, 194, 108, 33, 144, 54, 214, 174, 73, 219, 78, 196,
    233, 35, 202, 124, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 63, 0,
];

/// Element of GF(2^448 - 2^224 - 1) stored in 8 radix-2^56 limbs.
#[derive(Clone, Copy, Debug)]
struct Fe([u64; 8]);

impl Fe {
    const ZERO: Fe = Fe([0; 8]);
    const ONE: Fe = Fe([1, 0, 0, 0, 0, 0, 0, 0]);

    fn from_bytes_canonical(bytes: &[u8; 56]) -> Option<Fe> {
        let mut limbs = [0u64; 8];
        for i in 0..8 {
            let mut v = 0u64;
            for b in 0..7 {
                v |= (bytes[i * 7 + b] as u64) << (8 * b);
            }
            limbs[i] = v;
        }
        // Reject non-canonical y >= p.
        if !limbs_lt(&limbs, &P_LIMBS) {
            return None;
        }
        Some(Fe(limbs))
    }

    fn canonical(self) -> Fe {
        let mut a = [0u128; 8];
        for (i, cell) in a.iter_mut().enumerate() {
            *cell = self.0[i] as u128;
        }
        let mut out = reduce_u128(a);
        while !limbs_lt(&out, &P_LIMBS) {
            out = sub_limbs(&out, &P_LIMBS);
        }
        Fe(out)
    }

    fn to_bytes(self) -> [u8; 56] {
        let c = self.canonical().0;
        let mut out = [0u8; 56];
        for i in 0..8 {
            let v = c[i];
            for b in 0..7 {
                out[i * 7 + b] = ((v >> (8 * b)) & 0xff) as u8;
            }
        }
        out
    }

    fn is_zero(self) -> bool {
        self.canonical().0 == [0u64; 8]
    }

    fn is_odd(self) -> bool {
        (self.canonical().0[0] & 1) == 1
    }

    fn eq_fe(self, rhs: Fe) -> bool {
        self.canonical().0 == rhs.canonical().0
    }

    fn add(self, rhs: Fe) -> Fe {
        let mut a = [0u128; 8];
        for (i, cell) in a.iter_mut().enumerate() {
            *cell = (self.0[i] as u128) + (rhs.0[i] as u128);
        }
        Fe(reduce_u128(a))
    }

    fn sub(self, rhs: Fe) -> Fe {
        // Add 2*p to avoid underflow before reducing.
        let mut a = [0u128; 8];
        for i in 0..8 {
            a[i] = (self.0[i] as u128) + (2 * (P_LIMBS[i] as u128)) - (rhs.0[i] as u128);
        }
        Fe(reduce_u128(a))
    }

    fn neg(self) -> Fe {
        Fe::ZERO.sub(self)
    }

    fn mul(self, rhs: Fe) -> Fe {
        let mut t = [0u128; 16];
        for i in 0..8 {
            let ai = self.0[i] as u128;
            for j in 0..8 {
                t[i + j] += ai * (rhs.0[j] as u128);
            }
        }
        // Fold t[8..16] using 2^448 ≡ 2^224 + 1 (mod p).
        let mut u = [0u128; 8];
        u.copy_from_slice(&t[..8]);
        for i in 0..4 {
            let hi = t[i + 8];
            u[i] += hi;
            u[i + 4] += hi;
        }
        for i in 4..8 {
            let hi = t[i + 8];
            u[i] += hi + hi;
            u[i - 4] += hi;
        }
        Fe(reduce_u128(u))
    }

    fn sq(self) -> Fe {
        self.mul(self)
    }

    /// Compute self^(2^n) via repeated squaring.
    fn sq_n(mut self, n: usize) -> Fe {
        for _ in 0..n {
            self = self.sq();
        }
        self
    }

    /// Compute self^((p - 3) / 4) = self^(2^446 - 2^222 - 1).
    /// Addition chain for 2^446 - 2^222 - 1:
    ///   2^446 - 2^222 - 1 = (2^223 - 1) * 2^223 + (2^222 - 1).
    fn pow_p_minus_3_div_4(self) -> Fe {
        let x1 = self;
        let x2 = x1.sq().mul(x1); // 2^2 - 1
        let x3 = x2.sq().mul(x1); // 2^3 - 1
        let x6 = x3.sq_n(3).mul(x3); // 2^6 - 1
        let x12 = x6.sq_n(6).mul(x6); // 2^12 - 1
        let x24 = x12.sq_n(12).mul(x12); // 2^24 - 1
        let x27 = x24.sq_n(3).mul(x3); // 2^27 - 1
        let x54 = x27.sq_n(27).mul(x27); // 2^54 - 1
        let x55 = x54.sq().mul(x1); // 2^55 - 1
        let x110 = x55.sq_n(55).mul(x55); // 2^110 - 1
        let x111 = x110.sq().mul(x1); // 2^111 - 1
        let x222 = x111.sq_n(111).mul(x111); // 2^222 - 1
        let x223 = x222.sq().mul(x1); // 2^223 - 1
        x223.sq_n(223).mul(x222)
    }

    /// Compute multiplicative inverse self^(p - 2) = self^(4 * ((p - 3)/4) + 1).
    fn invert(self) -> Fe {
        let t = self.pow_p_minus_3_div_4();
        t.sq_n(2).mul(self)
    }
}

fn limbs_lt(a: &[u64; 8], b: &[u64; 8]) -> bool {
    for i in (0..8).rev() {
        if a[i] != b[i] {
            return a[i] < b[i];
        }
    }
    false
}

fn sub_limbs(a: &[u64; 8], b: &[u64; 8]) -> [u64; 8] {
    let mut out = [0u64; 8];
    let mut borrow = 0u64;
    for i in 0..8 {
        let sub = b[i] + borrow;
        if a[i] >= sub {
            out[i] = a[i] - sub;
            borrow = 0;
        } else {
            out[i] = (a[i] + (1u64 << 56)) - sub;
            borrow = 1;
        }
    }
    out
}

fn reduce_u128(mut a: [u128; 8]) -> [u64; 8] {
    for _ in 0..2 {
        let mut carry = 0u128;
        for limb in &mut a {
            let v = *limb + carry;
            *limb = v & (MASK56 as u128);
            carry = v >> 56;
        }
        a[0] += carry;
        a[4] += carry;
    }
    let mut carry = 0u128;
    let mut out = [0u64; 8];
    for i in 0..8 {
        let v = a[i] + carry;
        out[i] = (v & (MASK56 as u128)) as u64;
        carry = v >> 56;
    }
    if carry > 0 {
        let mut c0 = (out[0] as u128) + carry;
        out[0] = (c0 & (MASK56 as u128)) as u64;
        c0 >>= 56;
        for limb in out.iter_mut().take(4).skip(1) {
            c0 += *limb as u128;
            *limb = (c0 & (MASK56 as u128)) as u64;
            c0 >>= 56;
        }
        let mut c4 = (out[4] as u128) + carry + c0;
        out[4] = (c4 & (MASK56 as u128)) as u64;
        c4 >>= 56;
        for limb in out.iter_mut().skip(5) {
            c4 += *limb as u128;
            *limb = (c4 & (MASK56 as u128)) as u64;
            c4 >>= 56;
        }
    }
    out
}

/// Projective point (X : Y : Z) on untwisted Edwards curve x^2 + y^2 = 1 + d*x^2*y^2.
#[derive(Clone, Copy)]
struct Point {
    x: Fe,
    y: Fe,
    z: Fe,
}

impl Point {
    const IDENTITY: Point = Point {
        x: Fe::ZERO,
        y: Fe::ONE,
        z: Fe::ONE,
    };

    const BASE: Point = Point {
        x: BASE_X,
        y: BASE_Y,
        z: Fe::ONE,
    };

    /// RFC 8032 §5.2.4 complete projective addition (a = 1).
    fn add(self, rhs: Point) -> Point {
        let a = self.z.mul(rhs.z);
        let b = a.sq();
        let c = self.x.mul(rhs.x);
        let d = self.y.mul(rhs.y);
        let e = D_FE.mul(c).mul(d);
        let f = b.sub(e);
        let g = b.add(e);
        let h = self.x.add(self.y).mul(rhs.x.add(rhs.y));
        let x3 = a.mul(f).mul(h.sub(c).sub(d));
        let y3 = a.mul(g).mul(d.sub(c));
        let z3 = f.mul(g);
        Point { x: x3, y: y3, z: z3 }
    }

    /// RFC 8032 §5.2.4 projective doubling (a = 1).
    fn dbl(self) -> Point {
        let b = self.x.add(self.y).sq();
        let c = self.x.sq();
        let d = self.y.sq();
        let e = c.add(d);
        let h = self.z.sq();
        let j = e.sub(h.add(h));
        let x3 = b.sub(e).mul(j);
        let y3 = e.mul(c.sub(d));
        let z3 = e.mul(j);
        Point { x: x3, y: y3, z: z3 }
    }

    fn eq_point(self, rhs: Point) -> bool {
        self.x.mul(rhs.z).eq_fe(rhs.x.mul(self.z)) && self.y.mul(rhs.z).eq_fe(rhs.y.mul(self.z))
    }

    fn is_identity(self) -> bool {
        self.x.is_zero() && self.y.eq_fe(self.z)
    }

    /// Scalar multiplication by little-endian byte array.
    fn scalar_mul(self, scalar_le: &[u8]) -> Point {
        let mut acc = Point::IDENTITY;
        let mut base = self;
        for &byte in scalar_le {
            for bit in 0..8 {
                if ((byte >> bit) & 1) == 1 {
                    acc = acc.add(base);
                }
                base = base.dbl();
            }
        }
        acc
    }

    /// RFC 8032 §5.2.2 point encoding (57 bytes).
    fn encode(self) -> [u8; 57] {
        let z_inv = self.z.invert();
        let x = self.x.mul(z_inv);
        let y = self.y.mul(z_inv);
        let y_bytes = y.to_bytes();
        let mut out = [0u8; 57];
        out[..56].copy_from_slice(&y_bytes);
        if x.is_odd() {
            out[56] = 0x80;
        }
        out
    }

    /// RFC 8032 §5.2.3 strict point decoding (rejects y >= p, non-zero spare bits,
    /// non-residue, and x == 0 with sign bit 1).
    fn decode(bytes: &[u8; 57]) -> Option<Point> {
        if (bytes[56] & 0x7f) != 0 {
            return None;
        }
        let sign = (bytes[56] >> 7) == 1;
        let mut y_raw = [0u8; 56];
        y_raw.copy_from_slice(&bytes[..56]);
        let y = Fe::from_bytes_canonical(&y_raw)?;

        // Solve x^2 = (y^2 - 1) / (d*y^2 - 1) via RFC 8032 §5.2.3 formula:
        // u = y^2 - 1, v = d*y^2 - 1, x = (u^3 * v) * (u^5 * v^3)^((p - 3) / 4).
        let y2 = y.sq();
        let u = y2.sub(Fe::ONE);
        let v = D_FE.mul(y2).sub(Fe::ONE);
        let u2 = u.sq();
        let u3 = u2.mul(u);
        let u5 = u3.mul(u2);
        let v2 = v.sq();
        let v3 = v2.mul(v);
        let mut x = u3.mul(v).mul(u5.mul(v3).pow_p_minus_3_div_4());

        // Verify v * x^2 == u (mod p).
        if !v.mul(x.sq()).eq_fe(u) {
            return None;
        }
        if x.is_zero() {
            if sign {
                return None;
            }
        } else if x.is_odd() != sign {
            x = x.neg();
        }
        Some(Point { x, y, z: Fe::ONE })
    }
}

/// Compare two 57-byte little-endian unsigned integers: returns true if a >= b.
fn bytes_ge(a: &[u8; 57], b: &[u8; 57]) -> bool {
    for i in (0..57).rev() {
        if a[i] != b[i] {
            return a[i] > b[i];
        }
    }
    true
}

/// Subtract b from a (57-byte little-endian, assumes a >= b).
fn bytes_sub_assign(a: &mut [u8; 57], b: &[u8; 57]) {
    let mut borrow = 0i16;
    for i in 0..57 {
        let diff = (a[i] as i16) - (b[i] as i16) - borrow;
        if diff < 0 {
            a[i] = (diff + 256) as u8;
            borrow = 1;
        } else {
            a[i] = diff as u8;
            borrow = 0;
        }
    }
}

/// Add b into a (57-byte little-endian) and reduce mod ORDER_L.
fn scalar_add_mod_l(a: &[u8; 57], b: &[u8; 57]) -> [u8; 57] {
    let mut out = [0u8; 57];
    let mut carry = 0u16;
    for i in 0..57 {
        let sum = (a[i] as u16) + (b[i] as u16) + carry;
        out[i] = (sum & 0xff) as u8;
        carry = sum >> 8;
    }
    if carry > 0 || bytes_ge(&out, &ORDER_L) {
        bytes_sub_assign(&mut out, &ORDER_L);
    }
    out
}

/// Reduce an arbitrary little-endian byte slice modulo ORDER_L via MSB-first shift-and-sub.
fn scalar_mod_l(input_le: &[u8]) -> [u8; 57] {
    let mut rem = [0u8; 57];
    for &byte in input_le.iter().rev() {
        for bit in (0..8).rev() {
            // rem = (rem << 1) | bit
            let mut carry = (byte >> bit) & 1;
            for r in &mut rem {
                let next_carry = *r >> 7;
                *r = (*r << 1) | carry;
                carry = next_carry;
            }
            if carry != 0 || bytes_ge(&rem, &ORDER_L) {
                bytes_sub_assign(&mut rem, &ORDER_L);
            }
        }
    }
    rem
}

/// Compute (a * b) mod ORDER_L for two 57-byte little-endian scalars.
fn scalar_mul_mod_l(a: &[u8; 57], b: &[u8; 57]) -> [u8; 57] {
    let mut prod = [0u8; 114];
    for i in 0..57 {
        let ai = a[i] as u16;
        let mut carry = 0u16;
        for j in 0..57 {
            let v = (prod[i + j] as u16) + ai * (b[j] as u16) + carry;
            prod[i + j] = (v & 0xff) as u8;
            carry = v >> 8;
        }
        let mut k = i + 57;
        while carry > 0 && k < prod.len() {
            let v = (prod[k] as u16) + carry;
            prod[k] = (v & 0xff) as u8;
            carry = v >> 8;
            k += 1;
        }
    }
    scalar_mod_l(&prod)
}

fn shake256_114(parts: &[&[u8]]) -> [u8; 114] {
    let mut hasher = Shake256::default();
    for part in parts {
        hasher.update(part);
    }
    let mut reader = hasher.finalize_xof();
    let mut out = [0u8; 114];
    reader.read(&mut out);
    out
}

fn clamp_ed448_scalar(raw: &[u8]) -> [u8; 57] {
    let mut s = [0u8; 57];
    s.copy_from_slice(&raw[..57]);
    s[0] &= 0xfc;
    s[55] |= 0x80;
    s[56] = 0x00;
    s
}

/// RFC 8032 §5.2.5: derive 57-byte Ed448 public key from 57-byte private seed.
pub fn ed448_public_from_seed(seed: &[u8; 57]) -> [u8; 57] {
    let h = shake256_114(&[seed]);
    let s = clamp_ed448_scalar(&h[..57]);
    Point::BASE.scalar_mul(&s).encode()
}

/// RFC 8032 §5.2.6: sign message with 57-byte Ed448 seed and optional context (<= 255 bytes).
pub fn ed448_sign(seed: &[u8; 57], msg: &[u8], context: &[u8]) -> Option<[u8; 114]> {
    if context.len() > 255 {
        return None;
    }
    let h = shake256_114(&[seed]);
    let s = clamp_ed448_scalar(&h[..57]);
    let prefix = &h[57..114];
    let pk = Point::BASE.scalar_mul(&s).encode();

    let dom4_head: [u8; 10] = [
        b'S',
        b'i',
        b'g',
        b'E',
        b'd',
        b'4',
        b'4',
        b'8',
        0x00,
        context.len() as u8,
    ];
    let r_hash = shake256_114(&[&dom4_head, context, prefix, msg]);
    let r = scalar_mod_l(&r_hash);
    let r_enc = Point::BASE.scalar_mul(&r).encode();

    let k_hash = shake256_114(&[&dom4_head, context, &r_enc, &pk, msg]);
    let k = scalar_mod_l(&k_hash);

    let s_mod = scalar_mod_l(&s);
    let ks = scalar_mul_mod_l(&k, &s_mod);
    let big_s = scalar_add_mod_l(&r, &ks);

    let mut sig = [0u8; 114];
    sig[..57].copy_from_slice(&r_enc);
    sig[57..114].copy_from_slice(&big_s);
    Some(sig)
}

/// RFC 8032 §5.2.7 + strict small-order rejection (WPT `eddsa_small_order_points`):
/// verify 114-byte Ed448 signature against 57-byte public key, message, and context.
pub fn ed448_verify(pk: &[u8; 57], msg: &[u8], sig: &[u8], context: &[u8]) -> bool {
    if sig.len() != 114 || context.len() > 255 {
        return false;
    }
    let a = match Point::decode(pk) {
        Some(p) => p,
        None => return false,
    };
    let mut r_bytes = [0u8; 57];
    r_bytes.copy_from_slice(&sig[..57]);
    let r = match Point::decode(&r_bytes) {
        Some(p) => p,
        None => return false,
    };
    // Reject small-order public key A or small-order R ([4]P == O).
    if a.dbl().dbl().is_identity() || r.dbl().dbl().is_identity() {
        return false;
    }
    let mut big_s = [0u8; 57];
    big_s.copy_from_slice(&sig[57..114]);
    // Strict canonical S < L check.
    if bytes_ge(&big_s, &ORDER_L) {
        return false;
    }

    let dom4_head: [u8; 10] = [
        b'S',
        b'i',
        b'g',
        b'E',
        b'd',
        b'4',
        b'4',
        b'8',
        0x00,
        context.len() as u8,
    ];
    let k_hash = shake256_114(&[&dom4_head, context, &r_bytes, pk, msg]);
    let k = scalar_mod_l(&k_hash);

    let lhs = Point::BASE.scalar_mul(&big_s).dbl().dbl();
    let rhs = r.add(a.scalar_mul(&k)).dbl().dbl();
    lhs.eq_point(rhs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ed448_wpt_kat_vector_matches_bit_for_bit() {
        let seed: [u8; 57] = [
            14, 255, 3, 69, 140, 40, 224, 23, 156, 82, 29, 227, 18, 201, 105, 183, 131, 67, 72, 236, 171, 153, 26, 96,
            227, 178, 233, 167, 158, 76, 217, 228, 128, 239, 41, 23, 18, 210, 200, 61, 4, 114, 114, 213, 201, 244, 40,
            102, 79, 105, 109, 38, 112, 69, 143, 29, 46,
        ];
        let expected_pk: [u8; 57] = [
            171, 75, 184, 133, 253, 125, 44, 90, 242, 78, 131, 113, 12, 255, 160, 199, 74, 87, 226, 116, 128, 29, 178,
            5, 123, 11, 220, 94, 160, 50, 182, 254, 107, 199, 139, 128, 69, 54, 90, 235, 38, 232, 110, 31, 20, 253, 52,
            157, 7, 196, 132, 149, 245, 164, 106, 90, 128,
        ];
        let msg: [u8; 64] = [
            43, 126, 208, 188, 119, 149, 105, 74, 180, 172, 211, 89, 3, 254, 140, 215, 216, 15, 106, 28, 134, 136, 166,
            195, 65, 68, 9, 69, 117, 20, 161, 69, 120, 85, 187, 178, 25, 227, 10, 27, 238, 168, 254, 134, 144, 130,
            217, 159, 200, 40, 47, 144, 80, 208, 36, 229, 158, 175, 7, 48, 186, 157, 183, 10,
        ];
        let expected_sig: [u8; 114] = [
            118, 137, 126, 140, 80, 172, 107, 17, 50, 115, 92, 9, 197, 95, 80, 108, 1, 73, 210, 103, 124, 117, 102, 79,
            139, 193, 11, 130, 111, 189, 157, 240, 160, 60, 217, 134, 188, 232, 51, 158, 100, 199, 209, 114, 14, 169,
            54, 23, 132, 220, 115, 131, 119, 101, 172, 41, 128, 192, 218, 192, 129, 74, 139, 193, 135, 209, 201, 201,
            7, 197, 220, 192, 121, 86, 248, 91, 112, 147, 15, 228, 45, 231, 100, 23, 114, 23, 203, 45, 82, 186, 183,
            193, 222, 190, 12, 168, 156, 206, 203, 205, 99, 247, 2, 90, 42, 90, 87, 43, 157, 35, 176, 100, 47, 0,
        ];

        assert_eq!(ed448_public_from_seed(&seed), expected_pk);
        let sig = ed448_sign(&seed, &msg, &[]).expect("sign must succeed");
        assert_eq!(sig, expected_sig);
        assert!(ed448_verify(&expected_pk, &msg, &sig, &[]));
        // Context mismatch must fail verification.
        assert!(!ed448_verify(&expected_pk, &msg, &sig, b"ctx"));
        // Non-empty context round-trip.
        let ctx_sig = ed448_sign(&seed, &msg, b"foo").expect("context sign");
        assert!(ed448_verify(&expected_pk, &msg, &ctx_sig, b"foo"));
        assert!(!ed448_verify(&expected_pk, &msg, &ctx_sig, &[]));
        // Context > 255 bytes rejected.
        assert!(ed448_sign(&seed, &msg, &[0u8; 256]).is_none());
        assert!(!ed448_verify(&expected_pk, &msg, &sig, &[0u8; 256]));
    }

    #[test]
    fn ed448_rejects_small_order_points() {
        let mut identity_pk = [0u8; 57];
        identity_pk[0] = 1; // (0, 1)
        let mut sig = [0u8; 114];
        sig[0] = 1; // R = (0, 1), S = 0
        assert!(!ed448_verify(&identity_pk, b"hello", &sig, &[]));
    }
}
