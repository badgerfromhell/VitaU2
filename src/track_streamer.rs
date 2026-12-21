const TRACKSTREAMER_CHUNK: u32 = 0x0003_4110;

pub const RECORD_SIZE: usize = 0x50;

#[derive(Clone, Debug)]
pub struct TrackStreamerRecord {
    pub index: usize,
    pub record_offset: usize,

    pub name: String,
    pub section_number: u32,

    pub raw_0c: u32,
    pub raw_10: u32,

    pub stream_offset: u32,
    pub stream_span: u32,

    pub raw_1c: u32,
    pub raw_20: u32,
}

impl TrackStreamerRecord {
    /// Whether this record names a slice of the stream file at all.
    ///
    /// The first entry of every `L4R?.BUN` directory is a sentinel, not a
    /// payload: its name is `--`, its section number is 0, and `raw_10` is 0
    /// where all 938 payload records across all eight bundles read 1. Its
    /// offset/size pair does not describe a slice - in L4RA it starts at 0,
    /// the same offset as X0, and stops mid-mesh inside X0's first solid list;
    /// in L4RH the same pair spans X0, crosses Z0 and stops inside Y0. Reading
    /// it yields 184 KB that parses as nothing, and every solid it appears to
    /// cover belongs to X0, whose own range walks cleanly.
    ///
    /// The size field itself is read correctly: a top-level chunk walk from
    /// `stream_offset` terminates exactly at `stream_offset + stream_span` for
    /// every one of those 938 records.
    pub fn is_payload(&self) -> bool {
        self.raw_10 != 0
    }

    pub fn stream_slice<'a>(&self, stream: &'a [u8]) -> Result<&'a [u8], String> {
        if !self.is_payload() {
            return Err(format!(
                "record {} {:?} is a directory sentinel, not a stream slice",
                self.index, self.name,
            ));
        }
        let start = self.stream_offset as usize;

        let size = self.stream_span as usize;

        let end = start
            .checked_add(size)
            .ok_or_else(|| format!("{} stream range overflow", self.name))?;

        stream.get(start..end).ok_or_else(|| {
            format!(
                "{} range 0x{:08X}..0x{:08X} outside STREAM file",
                self.name, start, end,
            )
        })
    }
}

#[derive(Clone, Debug)]
pub struct TrackStreamer {
    pub payload_offset: usize,
    pub payload_size: usize,
    pub records: Vec<TrackStreamerRecord>,
}

impl TrackStreamer {
    pub fn find_name(&self, name: &str) -> Option<&TrackStreamerRecord> {
        self.records.iter().find(|r| r.name == name)
    }

    pub fn record(&self, index: usize) -> Option<&TrackStreamerRecord> {
        self.records.get(index)
    }

    /// Every record that names real stream bytes, in directory order.
    ///
    /// Indices are unchanged: the sentinel keeps its place in `records` because
    /// residency, the cooked-region fingerprint and the E26 regression check
    /// are all keyed by index. Only its use is suppressed.
    pub fn payload_records(&self) -> impl Iterator<Item = &TrackStreamerRecord> {
        self.records.iter().filter(|record| record.is_payload())
    }
}

fn u32le(data: &[u8], offset: usize) -> Result<u32, String> {
    let b = data
        .get(offset..offset + 4)
        .ok_or_else(|| format!("u32 read outside file @ 0x{offset:X}"))?;

    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn record_name(data: &[u8], offset: usize) -> Result<String, String> {
    let b = data
        .get(offset..offset + 8)
        .ok_or_else(|| format!("name read outside file @ 0x{offset:X}"))?;

    let end = b.iter().position(|&x| x == 0).unwrap_or(b.len());

    Ok(String::from_utf8_lossy(&b[..end]).into_owned())
}

fn find_top_level_chunk(data: &[u8], wanted: u32) -> Result<(usize, usize), String> {
    let mut p = 0usize;

    while p < data.len() {
        if data.len() - p < 8 {
            return Err(format!("trailing bytes @ 0x{p:X}"));
        }

        let id = u32le(data, p)?;

        let size = u32le(data, p + 4)? as usize;

        let payload = p + 8;

        let end = payload
            .checked_add(size)
            .ok_or_else(|| "chunk overflow".to_string())?;

        if end > data.len() {
            return Err(format!("chunk 0x{id:08X} @ 0x{p:X} overruns file"));
        }

        if id == wanted {
            return Ok((payload, size));
        }

        p = end;
    }

    Err(format!("chunk 0x{wanted:08X} not found"))
}

pub fn parse_track_streamer(data: &[u8]) -> Result<TrackStreamer, String> {
    let (payload, size) = find_top_level_chunk(data, TRACKSTREAMER_CHUNK)
        .map_err(|e| format!("TrackStreamer: {e}"))?;

    if size % RECORD_SIZE != 0 {
        return Err(format!(
            "34110 payload 0x{size:X} is not divisible by 0x{RECORD_SIZE:X}"
        ));
    }

    let count = size / RECORD_SIZE;

    let mut records = Vec::with_capacity(count);

    for index in 0..count {
        let p = payload + index * RECORD_SIZE;

        records.push(TrackStreamerRecord {
            index,
            record_offset: p,

            name: record_name(data, p)?,

            section_number: u32le(data, p + 0x08)?,

            raw_0c: u32le(data, p + 0x0C)?,

            raw_10: u32le(data, p + 0x10)?,

            stream_offset: u32le(data, p + 0x14)?,

            stream_span: u32le(data, p + 0x18)?,

            raw_1c: u32le(data, p + 0x1C)?,

            raw_20: u32le(data, p + 0x20)?,
        });
    }

    Ok(TrackStreamer {
        payload_offset: payload,

        payload_size: size,

        records,
    })
}

#[cfg(test)]
mod sentinel_tests {
    use super::{TrackStreamerRecord, RECORD_SIZE};

    fn record(index: usize, name: &str, raw_10: u32) -> TrackStreamerRecord {
        TrackStreamerRecord {
            index,
            record_offset: index * RECORD_SIZE,
            name: name.to_string(),
            section_number: 0,
            raw_0c: 0,
            raw_10,
            stream_offset: 0,
            stream_span: 16,
            raw_1c: 0,
            raw_20: 0,
        }
    }

    #[test]
    fn the_leading_sentinel_is_not_a_payload_record() {
        assert!(!record(0, "--", 0).is_payload());
    }

    #[test]
    fn an_ordinary_record_is() {
        assert!(record(1, "X0", 1).is_payload());
    }

    /// Reading the sentinel used to hand back 184 KB that parsed as nothing and
    /// failed deep inside the solid walker, which read as a truncated record.
    /// It refuses at the door now.
    #[test]
    fn slicing_the_sentinel_is_refused_rather_than_silently_wrong() {
        let stream = vec![0u8; 64];
        let error = record(0, "--", 0).stream_slice(&stream).unwrap_err();
        assert!(error.contains("sentinel"), "{error}");
    }

    #[test]
    fn slicing_an_ordinary_record_still_works() {
        let stream = vec![7u8; 64];
        let slice = record(1, "X0", 1).stream_slice(&stream).unwrap();
        assert_eq!(slice.len(), 16);
    }
}
