//! Reads the lines of the stream, each up to a limit.

use std::io::{self, BufRead};

/// What reading a line gave.
#[derive(Debug, PartialEq)]
pub enum Read {
    /// A line without its end, in the buffer.
    Line,
    /// Longer than the limit. The rest of it is not read.
    TooLong,
    /// The output is closed.
    End,
}

/// Reads up to the next newline, but never more than `limit` bytes, so that a line without end cannot take all
/// memory. A last line without a newline still counts.
pub fn read_line(
    reader: &mut impl BufRead,
    buffer: &mut Vec<u8>,
    limit: usize,
) -> io::Result<Read> {
    buffer.clear();
    loop {
        let available = match reader.fill_buf() {
            Ok(available) => available,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if available.is_empty() {
            return Ok(if buffer.is_empty() {
                Read::End
            } else {
                Read::Line
            });
        }
        let (taken, done) = match available.iter().position(|&b| b == b'\n') {
            Some(at) => (at + 1, true),
            None => (available.len(), false),
        };
        let line_part = &available[..if done { taken - 1 } else { taken }];
        if buffer.len() + line_part.len() > limit {
            reader.consume(taken);
            return Ok(Read::TooLong);
        }
        buffer.extend_from_slice(line_part);
        reader.consume(taken);
        if done {
            return Ok(Read::Line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_read_up_to_a_limit() {
        let input = b"short\nmuch too long for it\nlast".to_vec();
        let mut reader = io::BufReader::with_capacity(4, &input[..]);
        let mut buffer = Vec::new();
        assert_eq!(read_line(&mut reader, &mut buffer, 10).unwrap(), Read::Line);
        assert_eq!(buffer, b"short");
        assert_eq!(
            read_line(&mut reader, &mut buffer, 10).unwrap(),
            Read::TooLong
        );
        // The app ends the stream there. Read on, the rest of that line would come next.
        assert_eq!(read_line(&mut reader, &mut buffer, 10).unwrap(), Read::Line);
        assert!(b"much too long for it".ends_with(&buffer));
        assert_eq!(read_line(&mut reader, &mut buffer, 10).unwrap(), Read::Line);
        assert_eq!(buffer, b"last");
        assert_eq!(read_line(&mut reader, &mut buffer, 10).unwrap(), Read::End);
    }
}
