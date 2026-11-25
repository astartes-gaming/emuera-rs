use crate::error::EmueraError;

const MEXP: usize = 19937;
const POS1: usize = 122;
const SL1: u32 = 18;
const SR1: u32 = 11;
const MSK1: u32 = 0xdfff_ffef;
const MSK2: u32 = 0xddfe_cb7f;
const MSK3: u32 = 0xbffa_ffff;
const MSK4: u32 = 0xbfff_fff6;
const PARITY1: u32 = 0x0000_0001;
const PARITY2: u32 = 0x0000_0000;
const PARITY3: u32 = 0x0000_0000;
const PARITY4: u32 = 0x13c9_e684;
const N: usize = MEXP / 128 + 1; // 156
const N32: usize = N * 4; // 624

/// Exact port of `MinorShift._Library.MTRandom` (SFMT-19937).
#[derive(Debug, Clone)]
pub struct Sfmt19937 {
    sfmt: [u32; N32],
    idx: usize,
}

impl Sfmt19937 {
    /// Initialize from a 64-bit seed (truncated to low 32 bits, matching `SFMT.cs`).
    pub fn from_seed(seed: i64) -> Self {
        let mut rng = Self {
            sfmt: [0; N32],
            idx: N32,
        };
        rng.init_gen_rand(seed as u32);
        rng
    }

    fn init_gen_rand(&mut self, seed: u32) {
        self.sfmt[0] = seed;
        for i in 1..N32 {
            let prev = self.sfmt[i - 1];
            self.sfmt[i] = 1_812_433_253u32
                .wrapping_mul(prev ^ (prev >> 30))
                .wrapping_add(i as u32);
        }
        self.period_certification();
        self.idx = N32;
    }

    fn period_certification(&mut self) {
        const PARITY: [u32; 4] = [PARITY1, PARITY2, PARITY3, PARITY4];
        let mut inner: u32 = 0;
        for (s, &p) in self.sfmt[..4].iter().zip(&PARITY) {
            inner ^= *s & p;
        }
        let mut shift = 16;
        while shift > 0 {
            inner ^= inner >> shift;
            shift >>= 1;
        }
        inner &= 1;
        if inner == 1 {
            return;
        }
        for (s, &p) in self.sfmt[..4].iter_mut().zip(&PARITY) {
            let mut work: u32 = 1;
            for _ in 0..32 {
                if (work & p) != 0 {
                    *s ^= work;
                    return;
                }
                work <<= 1;
            }
        }
    }

    fn gen_rand_all_19937(&mut self) {
        let p = &mut self.sfmt;
        let mut a: usize = 0;
        let mut b: usize = POS1 * 4;
        let mut c: usize = (N - 2) * 4;
        let mut d: usize = (N - 1) * 4;
        while a < N32 {
            // Descending index order (a+3 .. a+0) matches SFMT.cs:401-404.
            p[a + 3] = p[a + 3]
                ^ (p[a + 3] << 8)
                ^ (p[a + 2] >> 24)
                ^ (p[c + 3] >> 8)
                ^ ((p[b + 3] >> SR1) & MSK4)
                ^ (p[d + 3] << SL1);
            p[a + 2] = p[a + 2]
                ^ (p[a + 2] << 8)
                ^ (p[a + 1] >> 24)
                ^ (p[c + 3] << 24)
                ^ (p[c + 2] >> 8)
                ^ ((p[b + 2] >> SR1) & MSK3)
                ^ (p[d + 2] << SL1);
            p[a + 1] = p[a + 1]
                ^ (p[a + 1] << 8)
                ^ (p[a] >> 24)
                ^ (p[c + 2] << 24)
                ^ (p[c + 1] >> 8)
                ^ ((p[b + 1] >> SR1) & MSK2)
                ^ (p[d + 1] << SL1);
            p[a] = p[a]
                ^ (p[a] << 8)
                ^ (p[c + 1] << 24)
                ^ (p[c] >> 8)
                ^ ((p[b] >> SR1) & MSK1)
                ^ (p[d] << SL1);
            c = d;
            d = a;
            a += 4;
            b += 4;
            if b >= N32 {
                b = 0;
            }
        }
    }

    pub fn next_u32(&mut self) -> u32 {
        if self.idx >= N32 {
            self.gen_rand_all_19937();
            self.idx = 0;
        }
        let val = self.sfmt[self.idx];
        self.idx += 1;
        val
    }

    pub fn next_u64(&mut self) -> u64 {
        let hi = self.next_u32() as u64;
        let lo = self.next_u32() as u64;
        (hi << 32).wrapping_add(lo)
    }

    pub fn next_i64(&mut self) -> i64 {
        self.next_u64() as i64
    }

    pub fn next_i64_max(&mut self, max: i64) -> Result<i64, EmueraError> {
        if max <= 0 {
            return Err(EmueraError::code("RAND上限に0以下の値が指定されました"));
        }
        Ok((self.next_u64() % (max as u64)) as i64)
    }

    pub fn next_f64(&mut self) -> f64 {
        (self.next_u32() as f64) * (1.0f64 / 4_294_967_296.0f64)
    }

    pub fn get_rand(&self) -> [i64; N32 + 1] {
        let mut out = [0i64; N32 + 1];
        for (dst, &src) in out[..N32].iter_mut().zip(&self.sfmt) {
            *dst = src as i64;
        }
        out[N32] = self.idx as i64;
        out
    }

    pub fn set_rand(&mut self, array: &[i64]) -> Result<(), EmueraError> {
        if array.len() != N32 + 1 {
            return Err(EmueraError::code("RANDDATAの配列長が不正です"));
        }
        for (dst, &src) in self.sfmt.iter_mut().zip(&array[..N32]) {
            *dst = src as u32;
        }
        self.idx = array[N32] as usize;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify_seed(
        seed: i64,
        expected_i64: &[i64; 10],
        expected_max1000: &[i64; 10],
        expected_dbl_bits: &[u64; 10],
    ) {
        let mut r1 = Sfmt19937::from_seed(seed);
        for &exp in expected_i64 {
            assert_eq!(r1.next_i64(), exp, "next_i64 mismatch for seed {seed}");
        }

        let mut r2 = Sfmt19937::from_seed(seed);
        for &exp in expected_max1000 {
            assert_eq!(
                r2.next_i64_max(1000).unwrap(),
                exp,
                "next_i64_max mismatch for seed {seed}"
            );
        }

        let mut r3 = Sfmt19937::from_seed(seed);
        for &exp_bits in expected_dbl_bits {
            assert_eq!(
                r3.next_f64().to_bits(),
                exp_bits,
                "next_f64 mismatch for seed {seed}"
            );
        }
    }

    #[test]
    fn golden_vectors_match_csharp_sfmt() {
        verify_seed(
            0,
            &[
                3318214320664290314,
                4501737683340578342,
                -3955803358832819529,
                -4658677297699127391,
                -4507347453989299419,
                5665800534852009657,
                -216729978786936889,
                -9010468945750034615,
                8503424240446553816,
                -5804469878794049986,
            ],
            &[314, 342, 87, 225, 197, 657, 727, 1, 816, 630],
            &[
                0x3FC706552C000000,
                0x3FAF9E4814000000,
                0x3FCF3CB149000000,
                0x3FD7E05389800000,
                0x3FE9234539A00000,
                0x3FE96F2056E00000,
                0x3FE7EB21B5C00000,
                0x3FC9BBBFD0800000,
                0x3FE82E55EBE00000,
                0x3FBDB4DB25000000,
            ],
        );

        verify_seed(
            1,
            &[
                6242264668397331407,
                -2760786831809552591,
                4721977821747359370,
                -95980195211022675,
                3550263830477334540,
                -2299778183625677400,
                5316936872987770075,
                5449777824387654458,
                1695074196701855014,
                4035860497949824648,
            ],
            &[407, 25, 370, 941, 540, 216, 75, 458, 14, 648],
            &[
                0x3FD5A83EA9000000,
                0x3FE3396C79E00000,
                0x3FEB35F6E0000000,
                0x3FEEAD4BE6200000,
                0x3FD061F573C00000,
                0x3FE1D0C5D1400000,
                0x3FEFD56050A00000,
                0x3FD7BE5BAB400000,
                0x3FC8A28912000000,
                0x3FE9509D01800000,
            ],
        );

        verify_seed(
            42,
            &[
                4919665531756740917,
                -6544617722182831733,
                7661129382168891153,
                3967147945882874678,
                -3825606821496519044,
                -7979850320549679029,
                571005262491216860,
                2160642791538411481,
                5424652274572592207,
                -2630878476371870256,
            ],
            &[917, 883, 153, 678, 572, 587, 860, 481, 207, 360],
            &[
                0x3FD1118A6F000000,
                0x3FD486004D400000,
                0x3FE4A59B1B600000,
                0x3FD1A43C62C00000,
                0x3FDA947325400000,
                0x3FC53E0788800000,
                0x3FCB871204800000,
                0x3FE6B89E66C00000,
                0x3FE95D16DBA00000,
                0x3FD898E19F000000,
            ],
        );

        verify_seed(
            123456789,
            &[
                3007006940397582526,
                7394199128101653464,
                476307696114426694,
                2216721209341690633,
                1940141337683021891,
                -1987376930041223897,
                -8444681915455416212,
                2207032689849073671,
                2254502711610967484,
                -4052667562815539130,
            ],
            &[526, 464, 694, 633, 891, 719, 404, 671, 484, 486],
            &[
                0x3FC4DD8470800000,
                0x3FD9E20E2F800000,
                0x3FD9A75E3B800000,
                0x3FD34022F6000000,
                0x3F9A70BD4C000000,
                0x3FDDABD8D1800000,
                0x3FBEC36031000000,
                0x3FEF1C5861200000,
                0x3FBAECC444000000,
                0x3FDBA97410C00000,
            ],
        );
    }

    #[test]
    fn get_and_set_rand_roundtrip() {
        let mut rng = Sfmt19937::from_seed(42);
        let _ = rng.next_i64();
        let state = rng.get_rand();
        assert_eq!(state[624], 2);
        assert_eq!(state[0], 1145448892);
        assert_eq!(state[1], 1377304885);
        assert_eq!(state[623], 556078798);

        let mut restored = Sfmt19937::from_seed(0);
        restored.set_rand(&state).unwrap();
        assert_eq!(restored.next_i64(), -6544617722182831733);
        assert_eq!(rng.next_i64(), -6544617722182831733);
        assert_eq!(restored.next_i64(), rng.next_i64());
    }

    #[test]
    fn max_le_zero_returns_error() {
        let mut rng = Sfmt19937::from_seed(1);
        assert!(rng.next_i64_max(0).is_err());
        assert!(rng.next_i64_max(-5).is_err());
    }
}
