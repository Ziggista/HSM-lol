//! The transport against a made-up USB driver: what goes over the wire for
//! commands and responses of every length that is a special case.
extern crate std;

use core::future::Future;
use core::pin::pin;
use core::task::{Context, Poll, Waker};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::vec;
use std::vec::Vec as StdVec;

use embassy_usb::driver::*;

use super::*;

const MAX: usize = BULK_MAX_PACKET_SIZE as usize;

#[derive(Default)]
struct Wire {
    to_box: VecDeque<StdVec<u8>>,
    from_box: StdVec<StdVec<u8>>,
}

struct End(EndpointInfo, Rc<RefCell<Wire>>);
struct Usb(Rc<RefCell<Wire>>);
struct Nothing;

impl Endpoint for End {
    fn info(&self) -> &EndpointInfo {
        &self.0
    }
    async fn wait_enabled(&mut self) {}
}

impl EndpointOut for End {
    async fn read(&mut self, buf: &mut [u8]) -> Result<usize, EndpointError> {
        let p = self.1.borrow_mut().to_box.pop_front();
        let p = p.ok_or(EndpointError::Disabled)?;
        buf[..p.len()].copy_from_slice(&p);
        Ok(p.len())
    }
}

impl EndpointIn for End {
    async fn write(&mut self, buf: &[u8]) -> Result<(), EndpointError> {
        assert!(buf.len() <= MAX);
        self.1.borrow_mut().from_box.push(buf.to_vec());
        Ok(())
    }
}

impl ControlPipe for Nothing {
    fn max_packet_size(&self) -> usize {
        64
    }
    async fn setup(&mut self) -> [u8; 8] {
        unreachable!()
    }
    async fn data_out(&mut self, _: &mut [u8], _: bool, _: bool) -> Result<usize, EndpointError> {
        unreachable!()
    }
    async fn data_in(&mut self, _: &[u8], _: bool, _: bool) -> Result<(), EndpointError> {
        unreachable!()
    }
    async fn accept(&mut self) {}
    async fn reject(&mut self) {}
    async fn accept_set_address(&mut self, _: u8) {}
}

impl Bus for Nothing {
    async fn enable(&mut self) {}
    async fn disable(&mut self) {}
    async fn poll(&mut self) -> Event {
        unreachable!()
    }
    fn endpoint_set_enabled(&mut self, _: EndpointAddress, _: bool) {}
    fn endpoint_set_stalled(&mut self, _: EndpointAddress, _: bool) {}
    fn endpoint_is_stalled(&mut self, _: EndpointAddress) -> bool {
        false
    }
    async fn remote_wakeup(&mut self) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
}

impl Usb {
    fn end(&self, dir: Direction, ep_type: EndpointType, max: u16, interval_ms: u8) -> End {
        let info = EndpointInfo {
            addr: EndpointAddress::from_parts(1, dir),
            ep_type,
            max_packet_size: max,
            interval_ms,
        };
        End(info, self.0.clone())
    }
}

impl<'a> Driver<'a> for Usb {
    type EndpointOut = End;
    type EndpointIn = End;
    type ControlPipe = Nothing;
    type Bus = Nothing;
    fn alloc_endpoint_out(
        &mut self,
        t: EndpointType,
        _: Option<EndpointAddress>,
        max: u16,
        ms: u8,
    ) -> Result<End, EndpointAllocError> {
        Ok(self.end(Direction::Out, t, max, ms))
    }
    fn alloc_endpoint_in(
        &mut self,
        t: EndpointType,
        _: Option<EndpointAddress>,
        max: u16,
        ms: u8,
    ) -> Result<End, EndpointAllocError> {
        Ok(self.end(Direction::In, t, max, ms))
    }
    fn start(self, _: u16) -> (Nothing, Nothing) {
        (Nothing, Nothing)
    }
}

/// Nothing here ever waits.
fn now<F: Future>(f: F) -> F::Output {
    match pin!(f).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(v) => v,
        Poll::Pending => panic!("waits"),
    }
}

fn message(kind: u8, seq: u8, data: &[u8]) -> StdVec<u8> {
    let mut m = vec![kind];
    m.extend((data.len() as u32).to_le_bytes());
    m.extend([0, seq, 0, 0, 0]);
    m.extend(data);
    m
}

/// As the host's controller cuts it up, or expects it: full packets, then a
/// shorter one, which may be empty.
fn packets(message: &[u8]) -> StdVec<StdVec<u8>> {
    let mut p: StdVec<_> = message.chunks(MAX).map(<[u8]>::to_vec).collect();
    if message.len().is_multiple_of(MAX) {
        p.push(StdVec::new());
    }
    p
}

fn data(n: usize) -> StdVec<u8> {
    (0..n).map(|i| (i * 7 + i / 251) as u8).collect()
}

/// One test, since the session count is the whole program's.
#[test]
fn commands_and_responses_of_every_length() {
    let wire = Rc::new(RefCell::new(Wire::default()));
    let (mut a, mut b, mut c, mut d) = ([0; 256], [0; 256], [0; 256], [0; 64]);
    let config = embassy_usb::Config::new(1, 2);
    let mut builder = Builder::new(Usb(wire.clone()), config, &mut a, &mut b, &mut c, &mut d);
    let mut ccid = CcidTransport::new(&mut builder);
    let mut apdu = Vec::new();

    let sizes = [0, 1, 2].into_iter().chain((1..=8).flat_map(|k| {
        let edge = k * MAX - CCID_HEADER_LEN;
        [edge - 1, edge, edge + 1, edge + CCID_HEADER_LEN]
    }));
    wire.borrow_mut().to_box.push_back(message(0x62, 0, &[]));
    for (seq, n) in sizes.chain([4086, 4095, 4096]).enumerate() {
        let (seq, n) = (seq as u8, n.min(4096));
        // The box takes commands of up to 4096 bytes with their header.
        let command = data(n.clamp(1, 4096 - CCID_HEADER_LEN));
        // The empty packet that may follow isn't part of a message.
        let sent = message(0x6F, seq, &command);
        wire.borrow_mut()
            .to_box
            .extend(sent.chunks(MAX).map(<[u8]>::to_vec));
        assert!(now(ccid.recv_apdu_into(&mut apdu)).is_ok());
        assert_eq!(apdu[..], command[..]);

        wire.borrow_mut().from_box.clear();
        assert!(now(ccid.send_response(&data(n))).is_ok());
        let want = packets(&message(RDR_TO_PC_DATABLOCK, seq, &data(n)));
        assert!(wire.borrow().from_box == want, "{n} bytes");
    }
    // Unplugged.
    let end = now(ccid.recv_apdu_into(&mut apdu));
    assert!(matches!(end, Err(CcidError::UsbDisconnected)));
}
