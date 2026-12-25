//! SHA-256 as FIPS 180-4 describes it.

/// The first 32 bits after the point of the cube root (`power` 3) or square root (`power` 2) of `prime`.
fn root(prime: u128, power: u32) -> u32 {
    let wanted = prime << (32 * power);
    let (mut low, mut high) = (0u128, 1u128 << 40);
    while high - low > 1 {
        let middle = (low + high) / 2;
        if middle.pow(power) <= wanted { low = middle } else { high = middle }
    }
    low as u32
}

fn block(state: &mut [u32; 8], rounds: &[u32], bytes: &[u8]) {
    let mut w = [0u32; 64];
    for (word, four) in w.iter_mut().zip(bytes.chunks_exact(4)) {
        *word = u32::from_be_bytes([four[0], four[1], four[2], four[3]]);
    }
    for i in 16..64 {
        let (x, y) = (w[i - 15], w[i - 2]);
        let x = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
        let y = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
        w[i] = w[i - 16].wrapping_add(x).wrapping_add(w[i - 7]).wrapping_add(y);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (word, round) in w.iter().zip(rounds) {
        let x = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let one = h.wrapping_add(x).wrapping_add((e & f) ^ (!e & g)).wrapping_add(*round).wrapping_add(*word);
        let y = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let two = y.wrapping_add((a & b) ^ (a & c) ^ (b & c));
        (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(one), c, b, a, one.wrapping_add(two));
    }
    for (old, new) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *old = old.wrapping_add(new);
    }
}

pub fn sha256(bytes: &[u8]) -> String {
    let primes = (2u128..).filter(|n| (2..*n).take_while(|d| d * d <= *n).all(|d| n % d != 0));
    let primes: Vec<u128> = primes.take(64).collect();
    let rounds: Vec<u32> = primes.iter().map(|prime| root(*prime, 3)).collect();
    let mut state: [u32; 8] = std::array::from_fn(|i| root(primes[i], 2));
    let whole = bytes.chunks_exact(64);
    let mut end = whole.remainder().to_vec();
    whole.for_each(|part| block(&mut state, &rounds, part));
    end.push(0x80);
    while end.len() % 64 != 56 {
        end.push(0);
    }
    end.extend((bytes.len() as u64 * 8).to_be_bytes());
    end.chunks_exact(64).for_each(|part| block(&mut state, &rounds, part));
    state.iter().map(|word| format!("{word:08x}")).collect()
}
