//! Line index for converting UTF-8 offsets to and from LSP positions.

/// Lines delimited by CRLF, LF or a single CR.
#[derive(Clone, Debug)]
pub struct LineIndex {
    text: String,
    starts: Vec<usize>,
    ends: Vec<usize>,
}

impl LineIndex {
    /// Index the position after a final newline as the start of the next line.
    pub fn new(text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut starts = vec![0];
        let mut ends = Vec::new();
        let mut cursor = 0;
        while cursor < bytes.len() {
            match bytes[cursor] {
                b'\r' | b'\n' => {
                    ends.push(cursor);
                    cursor += if bytes[cursor] == b'\r' && bytes.get(cursor + 1) == Some(&b'\n') {
                        2
                    } else {
                        1
                    };
                    starts.push(cursor);
                }
                _ => cursor += 1,
            }
        }
        ends.push(text.len());
        Self {
            text: text.into(),
            starts,
            ends,
        }
    }

    /// Empty text has zero physical lines. A trailing newline adds no extra line.
    pub fn line_count(&self) -> usize {
        self.starts.len() - usize::from(self.starts.last() == Some(&self.text.len()))
    }

    /// One-based line and zero-based UTF-16 column. None inside a character or CRLF.
    pub fn position(&self, byte_offset: usize) -> Option<(u32, u32)> {
        if byte_offset > self.text.len() || !self.text.is_char_boundary(byte_offset) {
            return None;
        }
        let row = self.starts.partition_point(|start| *start <= byte_offset) - 1;
        if byte_offset > self.ends[row] {
            return None;
        }
        let col = self.text[self.starts[row]..byte_offset].encode_utf16().count();
        Some((u32::try_from(row + 1).ok()?, u32::try_from(col).ok()?))
    }

    /// Return the byte offset or None for invalid positions and split surrogate pairs.
    pub fn offset(&self, line: u32, col: u32) -> Option<usize> {
        let row = usize::try_from(line.checked_sub(1)?).ok()?;
        let start = *self.starts.get(row)?;
        let end = *self.ends.get(row)?;
        let mut units = 0;
        for (byte, character) in self.text[start..end].char_indices() {
            if units == col {
                return Some(start + byte);
            }
            units += u32::try_from(character.len_utf16()).ok()?;
            if units > col {
                return None;
            }
        }
        (units == col).then_some(end)
    }
}
