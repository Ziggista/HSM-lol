//! A session with one box, in pieces that fit one command.
use pico2hsm_threshold::CHUNK;

/// What a box says after each command.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    /// It has read everything and waits for more.
    Ready,
    /// It has more output.
    More,
    /// The session ended well.
    Done,
}

/// A box with a session under way.
pub trait Talk {
    /// Sends at most CHUNK bytes, and gives the status and the output.
    fn exchange(&mut self, piece: &[u8]) -> Result<(Status, Vec<u8>), String>;

    /// Sends a request and collects the whole reply.
    fn ask(&mut self, request: &[u8]) -> Result<Vec<u8>, String> {
        let (mut out, mut pieces) = (Vec::new(), request.chunks(CHUNK));
        loop {
            let (status, mut part) = self.exchange(pieces.next().unwrap_or(&[]))?;
            out.append(&mut part);
            while status == Status::More {
                let (next, mut part) = self.exchange(&[])?;
                out.append(&mut part);
                if next != Status::More {
                    break;
                }
            }
            if pieces.len() == 0 {
                return Ok(out);
            }
        }
    }
}
impl<T: Talk + ?Sized> Talk for Box<T> {
    fn exchange(&mut self, piece: &[u8]) -> Result<(Status, Vec<u8>), String> {
        (**self).exchange(piece)
    }
}

/// Asks all boxes at once, each its own request. Several may wait for their buttons together.
pub fn ask_all(boxes: &mut [Box<dyn Talk + Send>], requests: &[Vec<u8>]) -> Result<Vec<Vec<u8>>, String> {
    std::thread::scope(|scope| {
        let running: Vec<_> =
            boxes.iter_mut().zip(requests).map(|(b, r)| scope.spawn(move || b.ask(r))).collect();
        let replies: Vec<_> = running.into_iter().map(|t| t.join().expect("no panic")).collect();
        replies.into_iter().enumerate().map(|(m, r)| r.map_err(|e| format!("box {} of the list: {e}", m + 1))).collect()
    })
}
