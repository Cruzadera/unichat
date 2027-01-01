//! What a Vorbis header asks for before any sound: its codebooks. Each is held
//! to a size by the decoder, but not all of them together, and a few kilobytes
//! can ask for gigabytes. A failed allocation ends the program, so they are
//! added up before the decoder is made.

/// The most entries of all the codebooks. Encoders use some thousands.
const ENTRIES: u64 = 1 << 17;

/// The most numbers their vectors hold.
const VALUES: u64 = 1 << 20;

/// The identification header comes first, and is always this long.
const IDENT: usize = 30;

/// Bits from the lowest of each byte up, as Vorbis packs them.
struct Bits<'a> {
    bytes: &'a [u8],
    at: u64,
}

impl Bits<'_> {
    fn read(&mut self, count: u32) -> Option<u32> {
        let mut value = 0;
        for bit in 0..count {
            let byte = self.bytes.get(usize::try_from(self.at / 8).ok()?)?;
            value |= u32::from((byte >> (self.at % 8)) & 1) << bit;
            self.at += 1;
        }
        Some(value)
    }

    fn skip(&mut self, count: u64) -> Option<()> {
        self.at = self.at.checked_add(count)?;
        (self.at <= self.bytes.len() as u64 * 8).then_some(())
    }
}

/// Whether the headers, one after the other, ask for no more than is given.
/// `false` too for what cannot be followed.
pub(crate) fn fits(headers: &[u8]) -> bool {
    headers
        .get(IDENT..)
        .and_then(|setup| setup.strip_prefix(b"\x05vorbis"))
        .and_then(|bytes| codebooks(Bits { bytes, at: 0 }))
        .is_some()
}

/// `None` as soon as the codebooks are too large or make no sense.
fn codebooks(mut bits: Bits<'_>) -> Option<()> {
    let (mut all_entries, mut all_values) = (0, 0);
    for _ in 0..=bits.read(8)? {
        if bits.read(24)? != 0x56_4342 {
            return None;
        }
        let dimensions = bits.read(16)?;
        let entries = bits.read(24)?;
        all_entries += u64::from(entries);
        all_values += u64::from(entries) * u64::from(dimensions);
        if dimensions == 0 || all_entries > ENTRIES || all_values > VALUES {
            return None;
        }
        lengths(&mut bits, entries)?;
        lookup(&mut bits, entries, dimensions)?;
    }
    Some(())
}

/// Goes past the lengths of the codewords.
fn lengths(bits: &mut Bits<'_>, entries: u32) -> Option<()> {
    let ordered = bits.read(1)? == 1;
    if ordered {
        bits.skip(5)?;
        let mut done = 0;
        while done < entries {
            let width = u32::BITS - (entries - done).leading_zeros();
            done = done.checked_add(bits.read(width)?)?;
        }
        return (done == entries).then_some(());
    }
    if bits.read(1)? == 0 {
        return bits.skip(u64::from(entries) * 5);
    }
    for _ in 0..entries {
        if bits.read(1)? == 1 {
            bits.skip(5)?;
        }
    }
    Some(())
}

/// Goes past the vectors the codewords stand for.
fn lookup(bits: &mut Bits<'_>, entries: u32, dimensions: u32) -> Option<()> {
    let values = match bits.read(4)? {
        0 => return Some(()),
        // The largest whose power of `dimensions` is within `entries`.
        1 => {
            let within = |v: u32| v.checked_pow(dimensions).is_some_and(|p| p <= entries);
            let mut most = 0;
            while most < entries && within(most + 1) {
                most += 1;
            }
            u64::from(most)
        }
        2 => u64::from(entries) * u64::from(dimensions),
        _ => return None,
    };
    // The smallest value and the step between two.
    bits.skip(64)?;
    let width = u64::from(bits.read(4)?) + 1;
    bits.skip(1 + values * width)
}
