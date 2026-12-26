//! Keys of the store. Every one begins with the number of the index it
//! belongs to, and then has the bytes of the index's columns, which sort as
//! the columns do.
//!
//! The number takes one byte below 240, two below 4,080 and five above, and
//! sorts as a number does. No number's bytes begin another's, so an index is
//! what lies under its prefix.

use std::borrow::Borrow;
use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::Deref;

const ONE: u32 = 0xf0;
const TWO: u32 = ONE + 15 * 256;

/// Put an index's number in front of what is to become a key.
pub fn push_index(id: u32, to: &mut Vec<u8>) {
    if id < ONE {
        to.push(id as u8);
    } else if id < TWO {
        let rest = id - ONE;
        to.extend_from_slice(&[ONE as u8 + (rest >> 8) as u8, rest as u8]);
    } else {
        to.push(0xff);
        to.extend_from_slice(&id.to_be_bytes());
    }
}

/// The number of the index a key belongs to, and the bytes that takes.
pub fn index_of(key: &[u8]) -> Option<(u32, usize)> {
    let first = u32::from(*key.first()?);
    if first < ONE {
        return Some((first, 1));
    }
    if first < 0xff {
        return Some((ONE + ((first - ONE) << 8) + u32::from(*key.get(1)?), 2));
    }
    Some((u32::from_be_bytes(key.get(1..5)?.try_into().ok()?), 5))
}

/// The least key above every key that begins with `prefix`, or none where
/// there is none.
pub fn past(prefix: &[u8]) -> Option<Vec<u8>> {
    let last = prefix.iter().rposition(|b| *b != 0xff)?;
    let mut key = prefix[..=last].to_vec();
    key[last] += 1;
    Some(key)
}

/// Bytes of a key that need no room of their own.
const SHORT: usize = 22;

/// A key held on to. A short one, as most are, lies where the `Key` does.
#[derive(Clone)]
pub struct Key(Form);

#[derive(Clone)]
enum Form {
    Short(u8, [u8; SHORT]),
    Long(Box<[u8]>),
}

impl Key {
    pub fn new(bytes: &[u8]) -> Key {
        Key::joined(bytes, &[])
    }

    /// The bytes of `a` and then those of `b`.
    pub fn joined(a: &[u8], b: &[u8]) -> Key {
        let len = a.len() + b.len();
        if len > SHORT {
            return Key(Form::Long([a, b].concat().into()));
        }
        let mut bytes = [0; SHORT];
        bytes[..a.len()].copy_from_slice(a);
        bytes[a.len()..len].copy_from_slice(b);
        Key(Form::Short(len as u8, bytes))
    }

    /// Bytes that lie elsewhere.
    pub fn heap(&self) -> usize {
        match &self.0 {
            Form::Short(..) => 0,
            Form::Long(bytes) => bytes.len(),
        }
    }
}

impl Deref for Key {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match &self.0 {
            Form::Short(len, bytes) => &bytes[..usize::from(*len)],
            Form::Long(bytes) => bytes,
        }
    }
}

impl Borrow<[u8]> for Key {
    fn borrow(&self) -> &[u8] {
        self
    }
}

impl PartialEq for Key {
    fn eq(&self, other: &Key) -> bool {
        **self == **other
    }
}

impl Eq for Key {}

impl PartialOrd for Key {
    fn partial_cmp(&self, other: &Key) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Key {
    fn cmp(&self, other: &Key) -> Ordering {
        (**self).cmp(&**other)
    }
}

impl Hash for Key {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (**self).hash(state);
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02x?}", &**self)
    }
}

/// A key's hash. Keys are counted up more often than not, so every bit of it
/// has to depend on every byte.
pub fn hash(key: &[u8]) -> u64 {
    let mut hasher = KeyHash::default();
    hasher.write(key);
    hasher.finish()
}

/// The same as a map's hasher.
#[derive(Default, Clone)]
pub struct KeyHash(u64);

/// Two odd numbers without a pattern.
const A: u64 = 0x9e37_79b9_7f4a_7c15;
const B: u64 = 0xe703_7ed1_a0b4_28db;

fn mix(a: u64, b: u64) -> u64 {
    let wide = u128::from(a) * u128::from(b);
    wide as u64 ^ (wide >> 64) as u64
}

impl Hasher for KeyHash {
    fn write(&mut self, bytes: &[u8]) {
        let mut state = self.0 ^ bytes.len() as u64;
        for part in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..part.len()].copy_from_slice(part);
            state = mix(state ^ u64::from_le_bytes(word) ^ B, A);
        }
        self.0 = state;
    }

    /// Of a slice's length, which a map hashes in front of its bytes: `write`
    /// has it already.
    fn write_usize(&mut self, _: usize) {}

    fn finish(&self) -> u64 {
        mix(self.0 ^ A, B)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, HashMap, HashSet};
    use std::hash::BuildHasherDefault;

    fn of(id: u32) -> Vec<u8> {
        let mut key = Vec::new();
        push_index(id, &mut key);
        key
    }

    #[test]
    fn index_numbers_sort_and_none_begins_another() {
        let mut ids: Vec<u32> = (0..10_000).collect();
        ids.extend([65_535, 65_536, 1 << 24, (1 << 24) + 1, u32::MAX - 1, u32::MAX]);
        for pair in ids.windows(2) {
            let (a, b) = (of(pair[0]), of(pair[1]));
            assert!(a < b && !b.starts_with(&a), "{pair:?}");
        }
        for id in ids {
            let mut key = of(id);
            let len = key.len();
            assert_eq!(index_of(&key[..len - 1]), None);
            key.push(7);
            assert_eq!(index_of(&key), Some((id, len)));
        }
        assert_eq!(
            [of(0), of(239), of(240), of(300)],
            [vec![0], vec![239], vec![240, 0], vec![240, 60]]
        );
        assert_eq!([of(4_079), of(4_080)], [vec![254, 255], vec![255, 0, 0, 15, 240]]);
    }

    #[test]
    fn the_key_past_a_prefix() {
        assert_eq!(past(&[1, 2]), Some(vec![1, 3]));
        assert_eq!(past(&[1, 0xff, 0xff]), Some(vec![2]));
        assert_eq!(past(&[0xff, 0xff]), None);
        assert_eq!(past(&[]), None);
        for id in [1u32, 239, 240, 4_079, 4_080, 1 << 30] {
            let (end, next) = (past(&of(id)).unwrap(), of(id + 1));
            assert!([of(id), vec![0xff; 40]].concat() < end && end <= next, "{id}");
        }
    }

    #[test]
    fn a_key_is_its_bytes() {
        assert_eq!(std::mem::size_of::<Key>(), 24);
        for len in 0..60 {
            let bytes: Vec<u8> = (0..len).collect();
            let key = Key::new(&bytes);
            assert_eq!(key[..], bytes);
            assert_eq!(key.heap(), if bytes.len() > SHORT { bytes.len() } else { 0 });
            for cut in 0..=bytes.len() {
                assert_eq!(Key::joined(&bytes[..cut], &bytes[cut..]), key);
            }
        }
    }

    #[test]
    fn keys_order_as_their_bytes_whatever_their_form() {
        let mut all: Vec<Vec<u8>> = Vec::new();
        for len in [0, 1, 21, 22, 23, 40] {
            for fill in [0, 1, 255] {
                for last in [0, 1, 255] {
                    let mut bytes = vec![fill; len];
                    if let Some(l) = bytes.last_mut() {
                        *l = last;
                    }
                    all.push(bytes);
                }
            }
        }
        for a in &all {
            for b in &all {
                assert_eq!(Key::new(a).cmp(&Key::new(b)), a.cmp(b));
                assert_eq!(Key::new(a) == Key::new(b), a == b);
            }
        }
    }

    #[test]
    fn a_map_answers_to_bytes() {
        let mut sorted = BTreeMap::new();
        let mut hashed: HashMap<Key, u32, BuildHasherDefault<KeyHash>> = HashMap::default();
        for i in 0..500u32 {
            let key = Key::new(&vec![(i % 251) as u8; 1 + (i / 13) as usize]);
            sorted.insert(key.clone(), i);
            hashed.insert(key, i);
        }
        for (key, i) in &sorted {
            assert_eq!((sorted.get(&key[..]), hashed.get(&key[..])), (Some(i), Some(i)));
        }
        assert_eq!(hashed.get(&[9u8; 200][..]), None);
    }

    #[test]
    fn hashes_of_neighbours_are_apart() {
        // Of keys that count up, both ends of the hash have to spread: one
        // picks a shard, the other a place in its map.
        for width in [4usize, 8, 12] {
            let (mut top, mut bottom) = (vec![0; 256], vec![0; 256]);
            let mut all = HashSet::new();
            for i in 0..65_536u64 {
                let mut key = of(9);
                key.extend_from_slice(&[0; 4][..width.saturating_sub(8)]);
                key.extend_from_slice(&i.to_be_bytes()[8 - width.min(8)..]);
                let h = hash(&key);
                all.insert(h);
                top[(h >> 56) as usize] += 1;
                bottom[(h & 255) as usize] += 1;
            }
            assert_eq!(all.len(), 65_536);
            for n in top.iter().chain(&bottom) {
                assert!((128..=400).contains(n), "{n} of 256 expected, width {width}");
            }
        }
        assert_ne!(hash(&[0]), hash(&[0, 0]));
    }
}
