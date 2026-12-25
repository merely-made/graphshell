use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;

use crate::Result;

pub type Fields = Vec<(String, String)>;

pub struct Message {
    pub start: String,
    pub headers: Fields,
    pub body: Vec<u8>,
    pub trailers: Fields,
}

impl Message {
    pub fn header(&self, name: &str) -> Option<&str> {
        find(&self.headers, name)
    }

    pub fn read(stream: &TcpStream, is_response: bool, has_body: bool) -> Result<Self> {
        let mut from = BufReader::new(stream);
        let start = line(&mut from)?.ok_or("the connection closed before a message")?;
        let headers = fields(&mut from)?;
        let mut message = Self {
            start,
            headers,
            body: Vec::new(),
            trailers: Vec::new(),
        };
        if !has_body {
            return Ok(message);
        }
        if message
            .header("transfer-encoding")
            .is_some_and(|value| value.to_ascii_lowercase().contains("chunked"))
        {
            loop {
                let size = line(&mut from)?.ok_or("the connection closed inside a body")?;
                let size = size.split(';').next().unwrap_or_default().trim();
                let size = usize::from_str_radix(size, 16)?;
                if size == 0 {
                    break;
                }
                let start = message.body.len();
                message.body.resize(start + size, 0);
                from.read_exact(&mut message.body[start..])?;
                from.read_exact(&mut [0; 2])?;
            }
            message.trailers = fields(&mut from)?;
        } else if let Some(length) = message.header("content-length") {
            message.body.resize(length.parse()?, 0);
            from.read_exact(&mut message.body)?;
        } else if is_response {
            from.read_to_end(&mut message.body)?;
        }
        Ok(message)
    }
}

pub fn find<'a>(fields: &'a Fields, name: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

fn line(from: &mut impl BufRead) -> Result<Option<String>> {
    let mut bytes = Vec::new();
    if from.read_until(b'\n', &mut bytes)? == 0 {
        return Ok(None);
    }
    let text = String::from_utf8(bytes)?;
    Ok(Some(text.trim_end_matches(['\r', '\n']).to_owned()))
}

fn fields(from: &mut impl BufRead) -> Result<Fields> {
    let mut found = Vec::new();
    while let Some(line) = line(from)?.filter(|line| !line.is_empty()) {
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| format!("no field in {line:?}"))?;
        found.push((name.trim().to_owned(), value.trim().to_owned()));
    }
    Ok(found)
}

pub fn write(to: &mut impl Write, start: &str, headers: &Fields, body: &[u8]) -> io::Result<()> {
    let mut head = format!("{start}\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    to.write_all(head.as_bytes())?;
    to.write_all(body)?;
    to.flush()
}

pub fn chunked(chunks: &[String], trailers: impl Iterator<Item = (String, String)>) -> Vec<u8> {
    let mut body = Vec::new();
    for chunk in chunks {
        body.extend_from_slice(format!("{:x}\r\n{chunk}\r\n", chunk.len()).as_bytes());
    }
    body.extend_from_slice(b"0\r\n");
    for (name, value) in trailers {
        body.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
    }
    body.extend_from_slice(b"\r\n");
    body
}
