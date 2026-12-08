//! Reading a streamed HTTP answer line by line (from Nook's `brain::http`).

use futures_util::{Stream, StreamExt};

use crate::Result;

/// Bytes to lines, also when a line is split over two chunks.
pub fn lines<S, B>(stream: S) -> impl Stream<Item = Result<String>>
where
    S: Stream<Item = Result<B>> + Unpin,
    B: AsRef<[u8]>,
{
    futures_util::stream::unfold((stream, Vec::<u8>::new(), false), |(mut stream, mut buffer, mut done)| async move {
        loop {
            if let Some(pos) = buffer.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = buffer.drain(..=pos).collect();
                let text = String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']).to_string();
                return Some((Ok(text), (stream, buffer, done)));
            }
            if done {
                if buffer.is_empty() {
                    return None;
                }
                let text = String::from_utf8_lossy(&buffer).to_string();
                buffer.clear();
                return Some((Ok(text), (stream, buffer, done)));
            }
            match stream.next().await {
                Some(Ok(chunk)) => buffer.extend_from_slice(chunk.as_ref()),
                Some(Err(e)) => return Some((Err(e), (stream, buffer, true))),
                None => done = true,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn joins_split_lines() {
        let chunks: Vec<Result<&[u8]>> = vec![Ok(b"one\ntw"), Ok(b"o\r\nthree")];
        let all: Vec<String> = lines(futures_util::stream::iter(chunks)).map(|l| l.unwrap()).collect().await;
        assert_eq!(all, vec!["one", "two", "three"]);
    }
}
