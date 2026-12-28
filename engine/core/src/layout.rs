//! Rows from before their table was altered. An ALTER that adds, drops or moves
//! columns changes none of them. Each says in which commit it was written, and
//! here is, for each form that the table's rows once had, up to which commit they
//! had it and how one of them is made into a row of today.

use std::iter;

use crate::trans::Stop;

/// Bytes of a row that is made into one of another form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub from: u32,
    pub to: u32,
    pub len: u32,
}

/// One of the bits that say which columns are NULL: the byte that has it, and
/// the bit alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bit {
    pub from: (u16, u8),
    pub to: (u16, u8),
}

/// How a row of one form is made into one of another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recast {
    /// How long the row is.
    pub length: u32,
    /// What it becomes, but for what it brings along.
    pub base: Vec<u8>,
    pub moves: Vec<Move>,
    /// What an integer has more of when it gets wider: `len` bytes, full of the
    /// highest bit of the byte `from`.
    pub signs: Vec<Move>,
    pub bits: Vec<Bit>,
}

fn overlap(a: (u32, u32), b: (u32, u32)) -> Option<(u32, u32)> {
    let (from, to) = (a.0.max(b.0), (a.0 + a.1).min(b.0 + b.1));
    (from < to).then_some((from, to))
}

/// Whether byte `at` is one of these.
fn has(bytes: (u32, u32), at: u16) -> bool {
    overlap(bytes, (at.into(), 1)).is_some()
}

impl Recast {
    /// Whether everything is within the rows, and no byte is both moved and one
    /// of bits.
    fn sound(&self) -> bool {
        let new = self.base.len() as u32;
        let within = |at: u32, len: u32, of: u32| at.checked_add(len).is_some_and(|end| end <= of);
        // What is read, and what is written.
        let moves = self.moves.iter().map(|m| ((m.from, m.len), (m.to, m.len)));
        let signs = self.signs.iter().map(|m| ((m.from, 1), (m.to, m.len)));
        let mut all = moves.chain(signs);
        let mut bits = self.bits.iter();
        bits.all(|b| {
            let one = b.from.1.is_power_of_two() && b.to.1.is_power_of_two();
            one && u32::from(b.from.0) < self.length && u32::from(b.to.0) < new
        }) && all.all(|(from, to)| {
            within(from.0, from.1, self.length)
                && within(to.0, to.1, new)
                && !self.bits.iter().any(|b| has(from, b.from.0) || has(to, b.to.0))
        })
    }

    fn recast(&self, row: &[u8], out: &mut [u8]) {
        out.copy_from_slice(&self.base);
        for m in &self.moves {
            let (from, to, len) = (m.from as usize, m.to as usize, m.len as usize);
            out[to..to + len].copy_from_slice(&row[from..from + len]);
        }
        for m in &self.signs {
            let full = if row[m.from as usize] < 0x80 { 0 } else { 0xff };
            out[m.to as usize..(m.to + m.len) as usize].fill(full);
        }
        for b in &self.bits {
            let byte = &mut out[usize::from(b.to.0)];
            *byte &= !b.to.1;
            if row[usize::from(b.from.0)] & b.from.1 != 0 {
                *byte |= b.to.1;
            }
        }
    }

    /// Both in one: this one, and then `next`.
    fn then(&self, next: &Recast) -> Option<Recast> {
        if self.base.len() != next.length as usize {
            return None;
        }
        let mut base = vec![0; next.base.len()];
        next.recast(&self.base, &mut base);
        let (mut moves, mut signs) = (Vec::new(), Vec::new());
        for b in &next.moves {
            // What a row has in bits is nothing that another moves.
            if self.bits.iter().any(|bit| has((b.from, b.len), bit.to.0)) {
                return None;
            }
            for (all, sign, to) in
                [(&self.moves, false, &mut moves), (&self.signs, true, &mut signs)]
            {
                for a in all {
                    if let Some((begin, end)) = overlap((a.to, a.len), (b.from, b.len)) {
                        let from = if sign { a.from } else { a.from + begin - a.to };
                        to.push(Move { from, to: b.to + begin - b.from, len: end - begin });
                    }
                }
            }
        }
        for b in &next.signs {
            if self.bits.iter().any(|bit| has((b.from, 1), bit.to.0)) {
                return None;
            }
            let of = |a: &&Move| overlap((a.to, a.len), (b.from, 1)).is_some();
            if let Some(a) = self.moves.iter().find(of) {
                signs.push(Move { from: a.from + b.from - a.to, ..*b });
            } else if let Some(a) = self.signs.iter().find(of) {
                signs.push(Move { from: a.from, ..*b });
            }
        }
        let mut bits = Vec::new();
        for b in &next.bits {
            if self.moves.iter().chain(&self.signs).any(|m| has((m.to, m.len), b.from.0)) {
                return None;
            }
            if let Some(a) = self.bits.iter().find(|a| a.to == b.from) {
                bits.push(Bit { from: a.from, to: b.to });
            }
        }
        Some(Recast { length: self.length, base, moves, signs, bits }.tidy())
    }

    /// With as few moves as do the same.
    fn tidy(mut self) -> Recast {
        self.moves.retain(|m| m.len > 0);
        self.signs.retain(|m| m.len > 0);
        self.moves.sort_by_key(|m| m.to);
        self.moves.dedup_by(|b, a| {
            let follows = a.from + a.len == b.from && a.to + a.len == b.to;
            a.len += if follows { b.len } else { 0 };
            follows
        });
        self
    }

    fn encode(&self, to: &mut Vec<u8>) {
        let counts = [self.base.len(), self.moves.len(), self.signs.len(), self.bits.len()];
        for n in iter::once(self.length).chain(counts.map(|n| n as u32)) {
            to.extend_from_slice(&n.to_le_bytes());
        }
        to.extend_from_slice(&self.base);
        for n in self.moves.iter().chain(&self.signs).flat_map(|m| [m.from, m.to, m.len]) {
            to.extend_from_slice(&n.to_le_bytes());
        }
        for (at, mask) in self.bits.iter().flat_map(|b| [b.from, b.to]) {
            to.extend_from_slice(&at.to_le_bytes());
            to.push(mask);
        }
    }

    fn decode(from: &mut &[u8]) -> Option<Recast> {
        fn take<'a>(from: &mut &'a [u8], n: usize, of: usize) -> Option<&'a [u8]> {
            let (taken, rest) = from.split_at_checked(n.checked_mul(of)?)?;
            *from = rest;
            Some(taken)
        }
        let word = |b: &[u8; 4]| u32::from_le_bytes(*b);
        let head = take(from, 5, 4)?.as_chunks::<4>().0;
        let n = |i: usize| word(&head[i]) as usize;
        let base = take(from, n(1), 1)?.to_vec();
        let mut moves = |n: usize| {
            let words = take(from, n, 12)?.as_chunks::<4>().0.as_chunks::<3>().0;
            let one = |[from, to, len]: &[[u8; 4]; 3]| Move {
                from: word(from),
                to: word(to),
                len: word(len),
            };
            Some(words.iter().map(one).collect::<Vec<_>>())
        };
        let (moves, signs) = (moves(n(2))?, moves(n(3))?);
        let bit = |b: &[u8]| (u16::from_le_bytes([b[0], b[1]]), b[2]);
        let bits = take(from, n(4), 6)?.as_chunks::<6>().0.iter();
        let bits = bits.map(|b| Bit { from: bit(&b[..3]), to: bit(&b[3..]) }).collect();
        let recast = Recast { length: word(&head[0]), base, moves, signs, bits };
        recast.sound().then_some(recast)
    }
}

/// A form that rows once had.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Past {
    /// Rows of this commit and of those before it, back to the form before.
    until: u64,
    /// To a row of today.
    recast: Recast,
}

/// All of them, the oldest first.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Layout(Vec<Past>);

/// More than any commit's number: of a row that is not committed.
pub const OWN: u64 = u64::MAX;

impl Layout {
    /// The table with rows of another form, once `until` is committed. None where
    /// `recast` is not of what its rows are today.
    pub fn with(&self, recast: Recast, until: u64) -> Option<Layout> {
        if !recast.sound() || self.0.last().is_some_and(|last| last.until > until) {
            return None;
        }
        let mut all = Vec::with_capacity(self.0.len() + 1);
        for past in &self.0 {
            all.push(Past { until: past.until, recast: past.recast.then(&recast)? });
        }
        all.push(Past { until, recast: recast.tidy() });
        Some(Layout(all))
    }

    /// The forms rows once had.
    pub fn forms(&self) -> usize {
        self.0.len()
    }

    /// The commit that the last of them ends with is known only as it is made.
    pub fn set_until(&mut self, until: u64) {
        if let Some(last) = self.0.last_mut() {
            last.until = until;
        }
    }

    /// The image of a row that commit `number` wrote, to where the caller wants it,
    /// which has just the room for a row of today.
    pub fn give(&self, number: u64, image: &[u8], out: &mut [u8]) -> Result<(), Stop> {
        let recast = match self.0.last() {
            Some(last) if number <= last.until => {
                self.0.iter().find(|p| number <= p.until).map(|p| &p.recast)
            }
            _ => None,
        };
        let (length, today) =
            recast.map_or((out.len(), out.len()), |r| (r.length as usize, r.base.len()));
        for (is, wants) in [(image.len(), length), (today, out.len())] {
            if is != wants {
                let why = format!("a row is {is} bytes long and not {wants}");
                return Err(Stop::Damaged(why));
            }
        }
        match recast {
            Some(recast) => recast.recast(image, out),
            None => out.copy_from_slice(image),
        }
        Ok(())
    }

    /// Ends with the commit that the last of them ends with, where there is one.
    pub fn encode(&self, to: &mut Vec<u8>) {
        for past in &self.0 {
            past.recast.encode(to);
            to.extend_from_slice(&past.until.to_le_bytes());
        }
    }

    pub fn decode(mut from: &[u8]) -> Option<Layout> {
        let mut all: Vec<Past> = Vec::new();
        while !from.is_empty() {
            let recast = Recast::decode(&mut from)?;
            let (until, rest) = from.split_first_chunk::<8>()?;
            let until = u64::from_le_bytes(*until);
            from = rest;
            let follows =
                |last: &Past| last.until <= until && last.recast.base.len() == recast.base.len();
            if !all.last().is_none_or(follows) {
                return None;
            }
            all.push(Past { until, recast });
        }
        Some(Layout(all))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Dice;

    /// Rows of columns, as a server would have them: a byte of bits at the front, a
    /// bit for each column, and then the columns.
    #[derive(Clone)]
    struct Form {
        /// Each column's name and width.
        columns: Vec<(usize, u32)>,
        /// Where the bits begin.
        shift: u32,
    }

    impl Form {
        fn front(&self) -> u32 {
            (self.columns.len() as u32 + self.shift).div_ceil(8)
        }

        fn bit(&self, i: usize) -> (u16, u8) {
            let at = i as u32 + self.shift;
            ((at / 8) as u16, 1 << (at % 8))
        }

        fn at(&self, i: usize) -> u32 {
            self.front() + self.columns[..i].iter().map(|c| c.1).sum::<u32>()
        }

        fn length(&self) -> u32 {
            self.at(self.columns.len())
        }

        /// The byte column `name` is full of, and its bit, in a row of `seed`.
        fn row(&self, value: impl Fn(usize) -> (u8, bool)) -> Vec<u8> {
            let mut row = vec![0; self.length() as usize];
            for (i, (name, width)) in self.columns.iter().enumerate() {
                let (byte, bit) = value(*name);
                let at = self.at(i) as usize;
                row[at..at + *width as usize].fill(byte);
                let (byte, mask) = self.bit(i);
                row[usize::from(byte)] |= if bit { mask } else { 0 };
            }
            row
        }

        /// Columns that are new are full of 200 and more, by their names.
        fn to(&self, new: &Form) -> Recast {
            let base = new.row(|name| (200 + name as u8, name % 2 == 1));
            let (mut moves, mut signs, mut bits) = (Vec::new(), Vec::new(), Vec::new());
            for (i, column) in new.columns.iter().enumerate() {
                if let Some(old) = self.columns.iter().position(|c| c.0 == column.0) {
                    let (from, to, len) = (self.at(old), new.at(i), self.columns[old].1);
                    moves.push(Move { from, to, len });
                    if len > 0 {
                        // Its last byte has the sign.
                        let from = from + len - 1;
                        signs.push(Move { from, to: to + len, len: column.1 - len });
                    }
                    bits.push(Bit { from: self.bit(old), to: new.bit(i) });
                }
            }
            Recast { length: self.length(), base, moves, signs, bits }
        }

        fn altered(&self, dice: &mut Dice, next: &mut usize) -> Form {
            let mut new = self.clone();
            for _ in 0..1 + dice.roll(3) {
                let n = new.columns.len() as u64;
                match dice.roll(7) {
                    0 | 1 => {
                        *next += 1;
                        let at = dice.roll(n + 1) as usize;
                        new.columns.insert(at, (*next, dice.roll(5) as u32));
                    }
                    2 if n > 1 => {
                        new.columns.remove(dice.roll(n) as usize);
                    }
                    3 => new.columns.swap(dice.roll(n) as usize, dice.roll(n) as usize),
                    4 => new.shift ^= 1,
                    _ => new.columns[dice.roll(n) as usize].1 += 1 + dice.roll(4) as u32,
                }
            }
            new
        }
    }

    #[test]
    fn a_row_of_any_form_is_given_as_one_of_today() {
        let mut dice = Dice::new(1);
        let mut kept = 0;
        for _ in 0..300 {
            let mut next = 4;
            let columns = (0..4).map(|name| (name, 1 + dice.roll(4) as u32)).collect();
            let mut form = Form { columns, shift: dice.roll(2) as u32 };
            let mut layout = Layout::default();
            // A row of each form, as it was written and as it is by now.
            let mut rows: Vec<(u64, Vec<u8>, Vec<u8>)> = Vec::new();
            let mut number = 0;
            for _ in 0..6 {
                for _ in 0..2 {
                    number += 1;
                    let row = form.row(|name| (dice_of(number, name), number % 2 == 0));
                    rows.push((number, row.clone(), row));
                }
                let new = form.altered(&mut dice, &mut next);
                let recast = form.to(&new);
                for (_, _, now) in &mut rows {
                    let mut out = vec![0xee; new.length() as usize];
                    recast.recast(now, &mut out);
                    *now = out;
                }
                layout = layout.with(recast, OWN).unwrap();
                layout.set_until(number);
                form = new;
                let mut bytes = Vec::new();
                layout.encode(&mut bytes);
                assert_eq!(bytes[bytes.len() - 8..], number.to_le_bytes());
                assert_eq!(Layout::decode(&bytes).as_ref(), Some(&layout));
                for (number, written, now) in &rows {
                    let mut out = vec![0xee; form.length() as usize];
                    layout.give(*number, written, &mut out).unwrap();
                    assert_eq!(&out, now);
                    kept += 1;
                }
            }
            // One of today, committed or not.
            let row = form.row(|name| (name as u8, true));
            for number in [number + 1, OWN] {
                let mut out = vec![0xee; row.len()];
                layout.give(number, &row, &mut out).unwrap();
                assert_eq!(out, row);
            }
            assert_eq!(layout.forms(), 6);
        }
        assert!(kept > 10_000);
    }

    /// What a column of a row is full of.
    fn dice_of(number: u64, name: usize) -> u8 {
        (number * 31 + name as u64 * 7) as u8 % 200
    }

    fn simple() -> Recast {
        let moves = vec![Move { from: 1, to: 1, len: 3 }];
        let bits = vec![Bit { from: (0, 2), to: (0, 1) }];
        Recast { length: 4, base: vec![4, 0, 0, 0, 9], moves, signs: Vec::new(), bits }
    }

    #[test]
    fn an_integer_gets_wider() {
        let i32_to_i64 = Recast {
            length: 5,
            base: vec![7; 9],
            moves: vec![Move { from: 1, to: 0, len: 4 }],
            signs: vec![Move { from: 4, to: 4, len: 4 }],
            bits: Vec::new(),
        };
        // Then behind another byte, and twice as wide.
        let i64_to_i128 = Recast {
            length: 9,
            base: vec![3; 17],
            moves: vec![Move { from: 0, to: 1, len: 8 }],
            signs: vec![Move { from: 7, to: 9, len: 8 }],
            bits: Vec::new(),
        };
        let layout = Layout::default().with(i32_to_i64, 1).unwrap();
        let both = layout.with(i64_to_i128, 2).unwrap();
        let top = Recast {
            length: 9,
            base: vec![3; 2],
            moves: vec![Move { from: 6, to: 0, len: 2 }],
            signs: Vec::new(),
            bits: Vec::new(),
        };
        let top = layout.with(top, 2).unwrap();
        for n in [0, 1, -1, i32::MAX, i32::MIN, 0x80, 0x8000, -0x81] {
            let mut row = vec![0x55];
            row.extend(n.to_le_bytes());
            let mut out = [0xee; 9];
            layout.give(1, &row, &mut out).unwrap();
            assert_eq!(out[..8], i64::from(n).to_le_bytes());
            assert_eq!(out[8], 7);
            let mut wide = [0xee; 17];
            both.give(1, &row, &mut wide).unwrap();
            assert_eq!(wide[1..], i128::from(n).to_le_bytes());
            assert_eq!(wide[0], 3);
            let mut again = [0xee; 17];
            both.give(2, &out, &mut again).unwrap();
            assert_eq!(again, wide);
            // Two bytes of what it had got wider by.
            let mut some = [0xee; 2];
            top.give(1, &row, &mut some).unwrap();
            assert_eq!(some, [if n < 0 { 0xff } else { 0 }; 2]);
        }
    }

    #[test]
    fn a_row_of_another_length_is_damaged() {
        let layout = Layout::default().with(simple(), 10).unwrap();
        for (number, image, len, is, wants) in [
            (10, &[0; 5][..], 5, 5, 4),
            (11, &[0; 4], 5, 4, 5),
            (11, &[0; 6], 5, 6, 5),
            (10, &[0; 4], 4, 5, 4),
            (11, &[0; 4], 6, 4, 6),
            (1, &[], 5, 0, 4),
        ] {
            let why = format!("a row is {is} bytes long and not {wants}");
            assert_eq!(layout.give(number, image, &mut vec![0; len]), Err(Stop::Damaged(why)));
        }
        assert!(Layout::default().give(1, &[1, 2], &mut [0; 3]).is_err());
        let mut out = [0; 5];
        layout.give(10, &[2, 1, 2, 3], &mut out).unwrap();
        assert_eq!(out, [5, 1, 2, 3, 9]);
        layout.give(10, &[0xfd, 1, 2, 3], &mut out).unwrap();
        assert_eq!(out, [4, 1, 2, 3, 9]);
        // Whatever the defaults have in the bit's place.
        let mut set = simple();
        set.base[0] |= set.bits[0].to.1;
        let layout = Layout::default().with(set, 10).unwrap();
        for (byte, wants) in [(2, 5), (0xfd, 4)] {
            layout.give(10, &[byte, 1, 2, 3], &mut out).unwrap();
            assert_eq!(out, [wants, 1, 2, 3, 9]);
        }
    }

    #[test]
    fn what_cannot_be_is_refused() {
        let layout = Layout::default().with(simple(), 10).unwrap();
        type Wrong = fn(&mut Recast);
        let wrong: [Wrong; 12] = [
            |r| r.moves[0].from = 2,
            |r| r.moves[0].to = 3,
            |r| r.moves[0].from = u32::MAX,
            |r| r.moves[0].to = 0,
            |r| r.bits[0].from.0 = 1,
            |r| r.bits[0].to.0 = 5,
            |r| r.bits[0].to.1 = 3,
            |r| r.bits[0].from.1 = 0,
            |r| r.signs.push(Move { from: 4, to: 4, len: 1 }),
            |r| r.signs.push(Move { from: 3, to: 4, len: 2 }),
            |r| r.signs.push(Move { from: 0, to: 4, len: 1 }),
            |r| r.signs.push(Move { from: 3, to: 0, len: 1 }),
        ];
        for (i, wrong) in wrong.iter().enumerate() {
            let mut recast = simple();
            wrong(&mut recast);
            assert_eq!(Layout::default().with(recast.clone(), 1), None, "{i}");
            let mut bytes = Vec::new();
            Layout(vec![Past { until: 1, recast }]).encode(&mut bytes);
            assert_eq!(Layout::decode(&bytes), None, "{i}");
        }
        // Not of what rows are today, and of a time before the last.
        assert_eq!(layout.with(simple(), 11), None);
        let mut next = simple();
        next.length = 5;
        assert!(layout.with(next.clone(), 10).is_some());
        assert_eq!(layout.with(next, 9), None);
        // Bits where another form has a column.
        let mut next = simple();
        (next.length, next.bits[0].from, next.moves[0].from) = (5, (3, 1), 0);
        assert!(next.sound());
        assert_eq!(layout.with(next.clone(), 11), None);
        let only_bits = Recast { moves: Vec::new(), ..next.clone() };
        assert!(only_bits.sound());
        assert_eq!(layout.with(only_bits, 11), None);
        (next.bits, next.moves[0]) = (Vec::new(), Move { from: 0, to: 0, len: 1 });
        assert_eq!(layout.with(next.clone(), 11), None);
        (next.signs, next.moves) = (next.moves, Vec::new());
        assert!(next.sound());
        assert_eq!(layout.with(next, 11), None);
        // Forms in no order, and one that does not lead to today's.
        let past = |until, long| {
            let recast = Recast { base: vec![4; long], ..simple() };
            Past { until, recast }
        };
        for (all, sound) in [([1, 2], [5, 5]), ([2, 2], [5, 5]), ([2, 1], [5, 5]), ([1, 2], [5, 6])]
            .map(|(until, long)| {
                (
                    [0, 1].map(|i| past(until[i], long[i])),
                    until[0] <= until[1] && long[0] == long[1],
                )
            })
        {
            let mut bytes = Vec::new();
            Layout(all.to_vec()).encode(&mut bytes);
            assert_eq!(Layout::decode(&bytes).is_some(), sound, "{all:?}");
        }
        let mut bytes = Vec::new();
        layout.encode(&mut bytes);
        assert_eq!(Layout::decode(&[]), Some(Layout::default()));
        for n in 1..bytes.len() {
            assert_eq!(Layout::decode(&bytes[..n]), None, "{n}");
        }
    }
}
