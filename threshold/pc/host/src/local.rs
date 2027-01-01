//! A box in this process, for tests: the same code as on the chip, on a thread of its own.
use crate::talk::{Status, Talk};
use pico2hsm_threshold::{Abort, Bench, CHUNK, CODE, Device, Link, Parties, SPACE, Share, Show, Want, keygen, sign};
use std::pin::pin;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::task::{Context, Poll, Waker};

/// What a test's box does in place of the chip and the person.
pub trait Person: Send + 'static {
    fn random(&mut self, out: &mut [u8]);
    /// Whether they approve this message for these signers.
    fn approve(&mut self, signers: Parties, message: &[u8]) -> bool;
    /// Whether they approve a new group, whose code is on the screen.
    fn join(&mut self, name: &[u8], code: [u8; CODE]) -> bool;
    /// Takes a share that the box stores.
    fn store(&mut self, share: Share);
}
struct Board<P> {
    person: std::rc::Rc<std::cell::RefCell<P>>,
    message: Vec<u8>,
    approves: std::rc::Rc<std::cell::Cell<bool>>,
}
impl<P: Person> Device for Board<P> {
    fn random(&mut self, out: &mut [u8]) {
        self.person.borrow_mut().random(out);
    }
    fn message(&mut self, piece: &[u8]) {
        if piece.is_empty() {
            self.message.clear();
        }
        self.message.extend(piece);
    }
    fn show(&mut self, what: &Show<'_>) {
        let mut person = self.person.borrow_mut();
        self.approves.set(match *what {
            Show::Sign { signers } => person.approve(signers, &self.message),
            Show::Group { name, code, .. } => person.join(name, code),
        });
    }
    fn bench(&mut self, f: &mut dyn FnMut(&mut Bench)) {
        f(&mut Bench::new());
    }
}

type Reply = Result<(Status, Vec<u8>), String>;
pub struct Local {
    to: Sender<Vec<u8>>,
    from: Receiver<Reply>,
}
impl Talk for Local {
    fn exchange(&mut self, piece: &[u8]) -> Reply {
        self.to.send(piece.to_vec()).map_err(|_| "the session is over".to_string())?;
        self.from.recv().map_err(|_| "the session is over".to_string())?
    }
}

impl Local {
    /// Starts a signing session of the share.
    pub fn sign(share: &Share, person: impl Person) -> Self {
        Self::start(Some(share.clone()), person)
    }
    /// Starts the making of a key.
    pub fn keygen(person: impl Person) -> Self {
        Self::start(None, person)
    }
    fn start(share: Option<Share>, person: impl Person) -> Self {
        let ((to, input), (output, from)) = (channel(), channel());
        std::thread::spawn(move || {
            let person = std::rc::Rc::new(std::cell::RefCell::new(person));
            let approves = std::rc::Rc::default();
            let mut board =
                Board { person: person.clone(), message: Vec::new(), approves: std::rc::Rc::clone(&approves) };
            let (link, mut space) = (Link::new(), vec![0u64; SPACE]);
            let session = pin!(async {
                match &share {
                    Some(share) => sign(&link, &mut board, share, &mut space).await,
                    None => keygen(&link, &mut board, &mut space).await,
                }
            });
            serve(&link, session, &input, &output, |want| match want {
                Want::Record => {
                    person.borrow_mut().store(Share::decode(&link.take_record()[..]).unwrap());
                    true
                }
                _ => approves.get(),
            });
        });
        Self { to, from }
    }
}

/// The command loop of a box.
fn serve(
    link: &Link,
    mut session: std::pin::Pin<&mut impl Future<Output = Result<(), Abort>>>,
    input: &Receiver<Vec<u8>>,
    output: &Sender<Reply>,
    mut answer: impl FnMut(Want) -> bool,
) {
    while let Ok(piece) = input.recv() {
        if !link.push(&piece) {
            let _ = output.send(Err("the box has not read the last piece".into()));
            return;
        }
        let status = loop {
            match session.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
                Poll::Ready(Ok(())) => break Status::Done,
                Poll::Ready(Err(e)) => {
                    let _ = output.send(Err(format!("{e:?}")));
                    return;
                }
                Poll::Pending => match link.want() {
                    Want::Time => (),
                    Want::Input => break Status::Ready,
                    Want::Output => break Status::More,
                    want => link.answer(answer(want)),
                },
            }
        };
        let mut out = vec![0; CHUNK];
        let n = link.pull(&mut out);
        out.truncate(n);
        let _ = output.send(Ok((status, out)));
        if status == Status::Done {
            return;
        }
    }
}
