use super::*;

    /// Tables we made: uniform models, identity ranks, a BC7 code per mode,
    /// empty dictionaries.
    fn tables() -> Vec<u8> {
        let mut t = Vec::new();
        for m in 0..MODELS {
            let g = m / 16;
            for b in 0..BUCKETS {
                let f: u16 = if b < g + 2 { 1 << (15 - g) } else { 0 };
                t.extend_from_slice(&f.to_le_bytes());
            }
        }
        t.extend((0..=255u8).map(|v| v & 0x77)); // rank1 (unused by the tests beyond 2-bit fields)
        t.extend(0..64u8); // rank3a
        t.extend(0..=255u8); // rank3c
        t.extend((0..64u8).map(|v| (v & 7) | (v >> 3) << 4)); // rank4: low 3 bits, next 3 bits
        t.extend(0..64u8); // rank5
        for code in 0..512u16 {
            // Code c: mode 6 (one subset), the only one the tests use.
            let ctrl: u16 = if code == 0 { 0x46 } else { 0 };
            t.extend_from_slice(&ctrl.to_le_bytes());
        }
        t.resize(TABLES_SIZE, 0);
        t
    }

    /// A lane's symbols as one fragment: uniform model, rANS from 2^24, no
    /// reset, so the lane keeps 2^24 when it ends.
    fn fragment(width: u8, symbols: &[u8]) -> Vec<u8> {
        let f = 1u32 << (15 - width);
        let mut x = LOW;
        let mut bytes = Vec::new();
        for &s in symbols.iter().rev() {
            let (freq, start) = if s == 0 {
                (f - 1, 1)
            } else {
                (f, u32::from(s) * f)
            };
            while x >= (freq << 16) {
                bytes.push(x as u8);
                x >>= 8;
            }
            x = ((x / freq) << 16) + x % freq + start;
        }
        bytes.extend_from_slice(&x.to_le_bytes());
        bytes.reverse();
        let mut out = vec![0];
        if bytes.len() > 256 {
            out[0] |= 0x20;
            let n = bytes.len() - 257;
            out.extend_from_slice(&[n as u8, (n >> 8) as u8]);
        } else {
            out.push((bytes.len() - 1) as u8);
        }
        out.extend(bytes);
        out
    }

    /// Interleaves per-lane fragments the way the decoder takes bytes. A lane
    /// that has finished still asks: a filler fragment (two payload bytes)
    /// brings its state to 2^24 with a byte latched, which parks it for good.
    fn stream(t: &Tables, widths: &[u8], per: usize, records: &[Vec<u8>]) -> Vec<u8> {
        let stride = widths.len() * per;
        let mut queues: Vec<std::collections::VecDeque<u8>> = (0..widths.len())
            .map(|j| {
                let syms: Vec<u8> = records
                    .iter()
                    .flat_map(|r| r[j * per..j * per + per].to_vec())
                    .collect();
                let mut bytes = fragment(widths[j], &syms);
                bytes.extend([0, 1, 0, 0]);
                bytes.into()
            })
            .collect();
        let mut out = Vec::new();
        let mut check = vec![0; records.len() * stride];
        let fetch = |j: usize| {
            let b = queues[j]
                .pop_front()
                .expect("a parked lane asked for input");
            out.push(b);
            Some(b)
        };
        lanes(t, widths, per, records.len(), fetch, &mut check).unwrap();
        assert_eq!(check, records.concat());
        out
    }

    /// One rANS decode as first written: scan for the bucket, divide for the
    /// symbol, rebuild its frequency and start from the symbol.
    fn reference_decode(t: &Tables, model: u8, x: u32) -> (u8, u32) {
        let (freq, start) = (&t.freq[usize::from(model)], &t.start[usize::from(model)]);
        let slot = x & 0xffff;
        let b = start[1..BUCKETS].iter().filter(|&&s| s <= slot).count();
        let sym = match b {
            0 => 0,
            1 => 1,
            _ => (1u32 << (b - 1)) + (slot - start[b]) / freq[b],
        } as u8;
        let (f, c) = if sym == 0 {
            (freq[0] - 1, 1)
        } else {
            let k = (8 - sym.leading_zeros()) as usize;
            let f = freq[k];
            (
                f,
                ((u32::from(sym) - (1 << (k - 1))) * f + start[k]) & 0xffff,
            )
        };
        (
            sym,
            (x >> 16).wrapping_mul(f).wrapping_sub(c).wrapping_add(slot),
        )
    }

    /// Pseudo-random records that fit each lane's alphabet; BC7 keeps control
    /// code 0 (mode 6), the only one the synthetic tables define.
    fn random_records(widths: &[u8], per: usize, blocks: usize, bc7: bool) -> Vec<Vec<u8>> {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        (0..blocks)
            .map(|_| {
                let mut r: Vec<u8> = (0..widths.len() * per)
                    .map(|k| {
                        seed ^= seed << 13;
                        seed ^= seed >> 7;
                        seed ^= seed << 17;
                        let alphabet = 1u32 << (widths[k / per] + 1);
                        (seed as u32 % alphabet) as u8
                    })
                    .collect();
                if bc7 {
                    r[30] = 0;
                    r[31] = 0;
                }
                r
            })
            .collect()
    }

    /// xorshift64.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    /// A payload in any model of `t`: rANS from 2^24 backwards, as
    /// [`fragment`] for the uniform one. The symbols decode from a lane
    /// state of 0 and leave it at 2^24.
    fn payload(t: &Tables, model: usize, symbols: &[u8]) -> Vec<u8> {
        let (freq, start) = (&t.freq[model], &t.start[model]);
        let mut x = LOW;
        let mut bytes = Vec::new();
        for &s in symbols.iter().rev() {
            let (f, c) = if s == 0 {
                (freq[0] - 1, 1)
            } else {
                let k = (8 - s.leading_zeros()) as usize;
                (
                    freq[k],
                    start[k] + (u32::from(s) - (1 << (k - 1))) * freq[k],
                )
            };
            while x >= (f << 16) {
                bytes.push(x as u8);
                x >>= 8;
            }
            x = ((x / f) << 16) + x % f + c;
        }
        bytes.extend_from_slice(&x.to_le_bytes());
        bytes.reverse();
        bytes
    }

    /// A symbol of `model` as often as the model codes it (a random slot's).
    fn sample(t: &Tables, model: u8, rng: &mut Rng) -> u8 {
        loop {
            let slot = rng.below(1 << 16) as u32;
            if slot != 0 {
                return reference_decode(t, model, 0x100 << 16 | slot).0;
            }
        }
    }

    /// A valid stream in the tables `t`: per lane, fragments of random models
    /// (alphabets shrunk by the header's top bits, all 16 shapes), short and
    /// long, each but the last ending with a reset, symbols drawn as each
    /// model codes them; BC7's control lane (`ctrl`) only draws pairs that
    /// name a control code. Returns the stream and its records.
    fn random_stream(
        t: &Tables,
        widths: &[u8],
        per: usize,
        blocks: usize,
        ctrl: bool,
        rng: &mut Rng,
    ) -> (Vec<u8>, Vec<u8>) {
        let stride = widths.len() * per;
        let mut records = vec![0u8; blocks * stride];
        let mut queues = Vec::new();
        for (j, &w) in widths.iter().enumerate() {
            let count = blocks * per;
            let (mut syms, mut bytes) = (Vec::with_capacity(count), Vec::new());
            while syms.len() < count {
                let most = if rng.below(4) == 0 { 2000 } else { 120 };
                let n = (per * (1 + rng.below(most) as usize)).min(count - syms.len());
                let shrink = rng.below(u64::from(w.min(3)) + 1) as u8;
                let shape = rng.below(16) as u8;
                let model = (w - shrink) * 16 + shape;
                let mut frag = Vec::with_capacity(n);
                while frag.len() < n {
                    let pair = [
                        sample(t, model, rng),
                        if per == 2 { sample(t, model, rng) } else { 0 },
                    ];
                    if ctrl
                        && j == 15
                        && t.ctrl7[usize::from(pair[1] & 15) << 5 | usize::from(pair[0] & 31)] == 0
                    {
                        continue;
                    }
                    frag.extend_from_slice(&pair[..per]);
                }
                let last = syms.len() + n == count;
                let body = payload(t, usize::from(model), &frag);
                let mut head = shrink << 6 | shape | if last { 0 } else { 0x10 };
                if body.len() > 256 {
                    head |= 0x20;
                    let k = body.len() - 257;
                    bytes.extend_from_slice(&[head, k as u8, (k >> 8) as u8]);
                } else {
                    bytes.extend_from_slice(&[head, (body.len() - 1) as u8]);
                }
                bytes.extend(body);
                syms.extend(frag);
            }
            // The filler that parks the lane (see `stream`).
            bytes.extend([0, 1, 0, 0]);
            for (i, &sym) in syms.iter().enumerate() {
                records[(i / per) * stride + j * per + i % per] = sym;
            }
            queues.push(std::collections::VecDeque::from(bytes));
        }
        let mut src = Vec::new();
        let mut check = vec![0; records.len()];
        let fetch = |j: usize| {
            let b = queues[j]
                .pop_front()
                .expect("a parked lane asked for input");
            src.push(b);
            Some(b)
        };
        lanes(t, widths, per, blocks, fetch, &mut check).unwrap();
        assert_eq!(check, records, "the reference lanes decode what was coded");
        (src, records)
    }

    const LAYOUTS: [(u8, &[u8], usize); 6] = [
        (1, &[7, 7, 4, 5, 4, 4, 5, 4, 7, 7, 7, 7], 1),
        (3, &[3, 3, 7, 5, 5, 5, 5, 4, 5, 4, 7, 7], 2),
        (4, &[7, 7, 7, 7, 5, 5, 5, 5, 5, 5, 5, 5], 1),
        (5, &[3, 3, 7, 7, 5, 5, 5, 5, 5, 5, 5, 5], 2),
        (6, &[3, 3, 7, 7, 7, 4, 4, 4, 5, 5, 5, 7, 7, 7, 7, 4], 2),
        (7, &[3, 3, 7, 7, 7, 7, 7, 6, 6, 4, 5, 7, 7, 7, 7, 4], 2),
    ];

    /// The AVX2 lanes give what the scalar lanes give, result and every
    /// record byte, on every layout in our tables and the shipped ones:
    /// valid streams (all model shapes, short and long fragments, resets),
    /// the uniform-model ones, and the same with flipped bits, cut short,
    /// or noise.
    #[test]
    fn avx2_lanes_are_the_scalar_lanes() {
        if !std::is_x86_feature_detected!("avx2") {
            return;
        }
        let mut rng = Rng(0x0dd5_eed5_a5a5_1234);
        let (mut runs, mut errors) = (0, 0);
        for (shipped, t) in [
            (false, Tables::parse(&tables()).unwrap()),
            (true, Tables::builtin().unwrap()),
        ] {
            for (bc, widths, per) in LAYOUTS {
                for blocks in [1, 2, 3, 17, 255, 256, 257, 1000, 3000] {
                    let (src, records) =
                        random_stream(&t, widths, per, blocks, shipped && bc == 7, &mut rng);
                    let mut inputs = vec![
                        src.clone(),
                        stream(&t, widths, per, &random_records(widths, per, blocks, false)),
                    ];
                    for _ in 0..6 {
                        let mut bad = src.clone();
                        for _ in 0..=rng.below(3) {
                            let k = rng.below(bad.len() as u64) as usize;
                            bad[k] ^= 1 << rng.below(8);
                        }
                        inputs.push(bad);
                    }
                    inputs.push(src[..rng.below(src.len() as u64) as usize].to_vec());
                    inputs.push((0..src.len()).map(|_| rng.next() as u8).collect());
                    for (n, input) in inputs.iter().enumerate() {
                        let (mut want, mut got) =
                            (vec![0x5au8; records.len()], vec![0xa5u8; records.len()]);
                        let mut next = input.iter().copied();
                        let w = lanes(&t, widths, per, blocks, |_| next.next(), &mut want);
                        let g = avx2::lanes(&t, widths, per, blocks, input, &mut got);
                        assert_eq!(g, w, "BC{bc}, {blocks} blocks, input {n}");
                        if w.is_ok() {
                            assert!(got == want, "BC{bc}, {blocks} blocks, input {n}");
                        } else {
                            errors += 1;
                        }
                        if n == 0 {
                            assert!(got == records, "BC{bc}, {blocks} blocks: the coded records");
                        }
                        runs += 1;
                    }
                }
            }
        }
        // Both outcomes were exercised.
        assert!(errors > 0 && errors < runs, "{errors} errors in {runs}");
    }

