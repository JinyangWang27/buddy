//! The graphics protocol of kitty, which Ghostty, iTerm2 and other terminals speak too.
//!
//! What is written here keeps to what all of them understand alike. iTerm2 3.6 knows one place of a number for all
//! images together, and forgets an image whose places are removed without their number.

use std::fmt::Write;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;

use crate::appearance::sprite::Picture;
use crate::images::{Part, Protocol};

/// The number of the question, and of the first image. Other programs may have shown images in the same terminal
/// before, mostly with small numbers.
const FIRST: u32 = 0x6275_6400;
/// The most characters of a picture in one command, as the protocol asks.
const CHUNK: usize = 4096;

pub struct Kitty;

impl Protocol for Kitty {
    /// Whether it could show one opaque pixel. It keeps nothing of it.
    fn question(&self) -> String {
        format!("\x1b_Gi={FIRST},s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\")
    }

    fn is_ready(&self, answer: &str) -> Option<bool> {
        let (keys, message) = answer.strip_prefix('G')?.split_once(';')?;
        let id = keys.split(',').find_map(|key| key.strip_prefix("i="))?;
        // Answers to other programs may still be on their way.
        let is_ours = id.parse().is_ok_and(|id: u32| id & !0xff == FIRST);
        is_ours.then_some(message == "OK")
    }

    /// `q=1` asks for an answer only if something is wrong.
    fn send(&self, name: u8, picture: &Picture) -> String {
        let data = BASE64_STANDARD.encode(png(picture));
        let mut chunks = data.as_bytes().chunks(CHUNK).peekable();
        let mut text = String::new();
        let mut keys = format!("a=t,i={},f=100,q=1,", id(name));
        while let Some(chunk) = chunks.next() {
            let more = u8::from(chunks.peek().is_some());
            let chunk = String::from_utf8_lossy(chunk);
            let _ = write!(text, "\x1b_G{keys}m={more};{chunk}\x1b\\");
            keys.clear();
        }
        text
    }

    /// `C=1` keeps the cursor where it is, so an image in the last row never scrolls.
    fn place(&self, name: u8, place: u16, part: &Part) -> String {
        let (cells, [x, y, width, height]) = (part.cells, part.pixels);
        format!(
            "\x1b[{};{}H\x1b_Ga=p,i={},p={place},x={x},y={y},w={width},h={height},c={},r={},C=1,q=1\x1b\\",
            cells.y + 1,
            cells.x + 1,
            id(name),
            cells.width,
            cells.height,
        )
    }

    fn remove(&self, name: u8, place: u16) -> String {
        format!("\x1b_Ga=d,d=i,i={},p={place},q=2\x1b\\", id(name))
    }

    fn forget(&self, name: u8) -> String {
        format!("\x1b_Ga=d,d=I,i={},q=2\x1b\\", id(name))
    }
}

fn id(name: u8) -> u32 {
    FIRST + u32::from(name)
}

/// Writing into memory cannot fail, and a picture has as many pixels as it says.
fn png(picture: &Picture) -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, picture.width as u32, picture.height as u32);
    encoder.set_color(png::ColorType::Rgba);
    if let Ok(mut writer) = encoder.write_header() {
        let _ = writer.write_image_data(picture.pixels.as_flattened());
        let _ = writer.finish();
    }
    file
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    fn commands(text: &str) -> Vec<&str> {
        let commands = text.split_terminator("\x1b\\");
        commands
            .map(|command| command.strip_prefix("\x1b_G").unwrap())
            .collect()
    }

    #[test]
    fn a_picture_arrives_whole_in_chunks_that_every_terminal_takes() {
        // Noise, so that it stays large.
        let mut seed = 1_u32;
        let mut byte = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) as u8
        };
        let pixels: Vec<[u8; 4]> = (0..60 * 40)
            .map(|_| [byte(), byte(), byte(), byte()])
            .collect();
        let picture = Picture {
            width: 60,
            height: 40,
            pixels: pixels.clone(),
        };
        let text = Kitty.send(3, &picture);
        let commands = commands(&text);
        assert!(commands.len() > 2);
        let mut data = String::new();
        for (i, command) in commands.iter().enumerate() {
            let (keys, chunk) = command.split_once(';').unwrap();
            let is_last = i == commands.len() - 1;
            let more = if is_last { "m=0" } else { "m=1" };
            assert!(keys.ends_with(more), "{keys}");
            assert_eq!(keys.contains("a=t,i=1651860483,f=100"), i == 0, "{keys}");
            assert!(chunk.len() <= CHUNK && (is_last || chunk.len() % 4 == 0));
            data += chunk;
        }
        let file = BASE64_STANDARD.decode(data).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(file))
            .read_info()
            .unwrap();
        let mut read = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut read).unwrap();
        assert_eq!(read, pixels.as_flattened());
    }

    #[test]
    fn a_part_has_its_cells_and_pixels_and_leaves_the_cursor() {
        let part = Part {
            cells: Rect::new(20, 7, 24, 13),
            pixels: [0, 16, 180, 190],
        };
        assert_eq!(
            Kitty.place(1, 2, &part),
            "\x1b[8;21H\x1b_Ga=p,i=1651860481,p=2,x=0,y=16,w=180,h=190,c=24,r=13,C=1,q=1\x1b\\"
        );
    }

    #[test]
    fn only_an_answer_to_buddy_counts() {
        for (answer, ready) in [
            ("Gi=1651860480;OK", Some(true)),
            ("Gi=1651860483,p=1;ENOENT:no such image", Some(false)),
            ("Gi=31;OK", None),
            ("Gi=1651860480", None),
            ("Xi=1651860480;OK", None),
            ("G;OK", None),
            ("", None),
        ] {
            assert_eq!(Kitty.is_ready(answer), ready, "{answer}");
        }
    }
}
