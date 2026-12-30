use super::*;

#[allow(unsafe_code)]
pub(super) fn wait_overlapped(
    pipe: HANDLE,
    ov: &mut OVERLAPPED,
    io_ev: &SafeEvent,
    shutdown_ev: &SafeEvent,
    stop: &AtomicBool,
) -> io::Result<u32> {
    let handles = [io_ev.handle(), shutdown_ev.handle()];
    // SAFETY: Both `io_ev` and `shutdown_ev` are valid non-null kernel event handles alive across this wait.
    let wait = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
    if wait == WAIT_OBJECT_0 {
        let mut transferred = 0u32;
        // SAFETY: `pipe` and `ov` correspond to the completed overlapped operation signaled on `io_ev`.
        unsafe { GetOverlappedResult(pipe, ov, &raw mut transferred, false) }.map_err(|e| {
            if e.code() == ERROR_BROKEN_PIPE.to_hresult() {
                io::Error::new(io::ErrorKind::UnexpectedEof, "broken pipe")
            } else {
                io::Error::other(e.to_string())
            }
        })?;
        Ok(transferred)
    } else {
        // SAFETY: `pipe` is open and `ov` points to the active stack `OVERLAPPED` structure for this I/O.
        let _ = unsafe { CancelIoEx(pipe, Some(std::ptr::from_ref::<OVERLAPPED>(ov))) };
        let mut transferred = 0u32;
        // SAFETY: Blocking `GetOverlappedResult(..., true)` drains cancellation before `ov` leaves scope.
        let _ = unsafe { GetOverlappedResult(pipe, ov, &raw mut transferred, true) };
        if stop.load(Ordering::SeqCst) {
            Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "server shutdown",
            ))
        } else {
            Err(io::Error::other("overlapped wait aborted"))
        }
    }
}

#[allow(unsafe_code)]
fn read_exact_overlapped(
    pipe: HANDLE,
    buf: &mut [u8],
    io_ev: &SafeEvent,
    shutdown_ev: &SafeEvent,
    stop: &AtomicBool,
) -> io::Result<()> {
    let mut offset = 0usize;
    while offset < buf.len() {
        if stop.load(Ordering::SeqCst) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "server shutdown",
            ));
        }
        io_ev.reset();
        let mut ov = OVERLAPPED {
            hEvent: io_ev.handle(),
            ..Default::default()
        };
        let mut read = 0u32;
        // SAFETY: `pipe` is an open overlapped pipe handle; `&mut buf[offset..]` and `ov` stay pinned on stack until `wait_overlapped` completes or cancels the I/O.
        let n = match unsafe {
            ReadFile(
                pipe,
                Some(&mut buf[offset..]),
                Some(&raw mut read),
                Some(&raw mut ov),
            )
        } {
            Ok(()) => read,
            Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                wait_overlapped(pipe, &mut ov, io_ev, shutdown_ev, stop)?
            }
            Err(e) if e.code() == ERROR_BROKEN_PIPE.to_hresult() => {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "broken pipe"));
            }
            Err(e) => return Err(io::Error::other(e.to_string())),
        };
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "eof"));
        }
        offset += n as usize;
    }
    Ok(())
}

#[allow(unsafe_code)]
fn write_all_overlapped(
    pipe: HANDLE,
    buf: &[u8],
    io_ev: &SafeEvent,
    shutdown_ev: &SafeEvent,
    stop: &AtomicBool,
) -> io::Result<()> {
    let mut offset = 0usize;
    while offset < buf.len() {
        if stop.load(Ordering::SeqCst) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "server shutdown",
            ));
        }
        io_ev.reset();
        let mut ov = OVERLAPPED {
            hEvent: io_ev.handle(),
            ..Default::default()
        };
        let mut written = 0u32;
        // SAFETY: `pipe` is an open overlapped pipe handle; `&buf[offset..]` and `ov` stay alive on stack until `wait_overlapped` completes or cancels the I/O.
        let n = match unsafe {
            WriteFile(
                pipe,
                Some(&buf[offset..]),
                Some(&raw mut written),
                Some(&raw mut ov),
            )
        } {
            Ok(()) => written,
            Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                wait_overlapped(pipe, &mut ov, io_ev, shutdown_ev, stop)?
            }
            Err(e) => return Err(io::Error::other(e.to_string())),
        };
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::WriteZero, "write zero"));
        }
        offset += n as usize;
    }
    Ok(())
}

pub(super) fn read_frame_overlapped(
    pipe: HANDLE,
    io_ev: &SafeEvent,
    shutdown_ev: &SafeEvent,
    stop: &AtomicBool,
) -> Result<Vec<u8>, FrameError> {
    let mut header = [0u8; 4];
    read_exact_overlapped(pipe, &mut header, io_ev, shutdown_ev, stop)?;
    let len = u32::from_le_bytes(header) as usize;
    if len == 0 {
        return Err(FrameError::Empty);
    }
    if len > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge(len));
    }
    let mut buf = vec![0u8; len];
    read_exact_overlapped(pipe, &mut buf, io_ev, shutdown_ev, stop)?;
    Ok(buf)
}

pub(super) fn write_frame_overlapped(
    pipe: HANDLE,
    payload: &[u8],
    io_ev: &SafeEvent,
    shutdown_ev: &SafeEvent,
    stop: &AtomicBool,
) -> Result<(), FrameError> {
    if payload.is_empty() {
        return Err(FrameError::Empty);
    }
    if payload.len() > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge(payload.len()));
    }
    let len = (payload.len() as u32).to_le_bytes();
    write_all_overlapped(pipe, &len, io_ev, shutdown_ev, stop)?;
    write_all_overlapped(pipe, payload, io_ev, shutdown_ev, stop)?;
    Ok(())
}
