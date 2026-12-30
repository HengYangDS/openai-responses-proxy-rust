
use super::*;
use std::sync::Mutex;

struct FakeTransport {
    current: Mutex<Option<f64>>,
    seen: Mutex<Vec<Option<f64>>>,
    writes: Mutex<usize>,
    fail_write: bool,
}

impl FakeTransport {
    fn new(previous: Option<f64>, fail_write: bool) -> Self {
        Self {
            current: Mutex::new(previous),
            seen: Mutex::new(Vec::new()),
            writes: Mutex::new(0),
            fail_write,
        }
    }
}

impl DownstreamTransport for FakeTransport {
    fn send_response(&self, _status: i64, _response_only: bool) -> errors::Result<()> {
        Ok(())
    }
    fn send_header(&self, _name: &str, _value: &str) -> errors::Result<()> {
        Ok(())
    }
    fn end_headers(&self) -> errors::Result<()> {
        Ok(())
    }
    fn write(&self, _data: &[u8]) -> errors::Result<()> {
        if self.fail_write {
            return Err(errors::labelled(errors::IO, "write failed"));
        }
        *self.writes.lock().unwrap() += 1;
        Ok(())
    }
    fn flush(&self) -> errors::Result<()> {
        Ok(())
    }
    fn set_close(&self) {}
    fn date_time_string(&self) -> String {
        "Thu, 01 Jan 1970 00:00:00 GMT".to_string()
    }
    fn get_timeout(&self) -> errors::Result<Option<f64>> {
        Ok(*self.current.lock().unwrap())
    }
    fn set_timeout(&self, timeout: Option<f64>) -> errors::Result<()> {
        self.seen.lock().unwrap().push(timeout);
        *self.current.lock().unwrap() = timeout;
        Ok(())
    }
    fn read_request_body(&self, _length: usize, _timeout: f64) -> errors::Result<Vec<u8>> {
        Ok(Vec::new())
    }
    fn header_values(&self, _name: &str) -> Vec<String> {
        Vec::new()
    }
}

#[test]
fn write_deadline_arms_and_restores_previous_timeout() {
    let transport = FakeTransport::new(None, false);
    let deadline = clock::monotonic() + 10.0;
    with_write_deadline(&transport, deadline, || transport.write(b"x")).unwrap();
    let seen = transport.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 2);
    let armed = seen[0].expect("armed timeout");
    assert!(armed > 0.0 && armed <= 10.0, "{armed}");
    assert_eq!(seen[1], None);
    assert_eq!(*transport.writes.lock().unwrap(), 1);
}

#[test]
fn write_deadline_keeps_a_tighter_previous_timeout() {
    let transport = FakeTransport::new(Some(5.0), false);
    let deadline = clock::monotonic() + 100.0;
    with_write_deadline(&transport, deadline, || transport.write(b"x")).unwrap();
    let seen = transport.seen.lock().unwrap().clone();
    assert_eq!(seen, vec![Some(5.0), Some(5.0)]);
}

#[test]
fn write_deadline_refuses_an_expired_deadline_without_writing() {
    let transport = FakeTransport::new(None, false);
    let error = with_write_deadline(&transport, clock::monotonic() - 1.0, || {
        transport.write(b"x")
    })
    .unwrap_err();
    assert!(error.is_class(DOWNSTREAM_DEADLINE), "{error}");
    assert!(transport.seen.lock().unwrap().is_empty());
    assert_eq!(*transport.writes.lock().unwrap(), 0);
}

#[test]
fn write_deadline_restores_timeout_after_a_write_error() {
    let transport = FakeTransport::new(Some(7.0), true);
    let deadline = clock::monotonic() + 10.0;
    let error = with_write_deadline(&transport, deadline, || transport.write(b"x")).unwrap_err();
    assert!(error.is_class(errors::IO), "{error}");
    let seen = transport.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[1], Some(7.0));
}
