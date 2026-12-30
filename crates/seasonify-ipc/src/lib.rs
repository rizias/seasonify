mod mutations;
mod protocol;
mod service;
#[cfg(test)]
mod tests;

pub use protocol::{
    FrameError, IpcErrorCode, IpcReply, IpcRequestBody, MAX_FRAME_BYTES, Mutation,
    PROTOCOL_VERSION, PreferencesPatch, RawEnvelope, handle_preview_request_lockfree, read_frame,
    write_frame,
};
pub use service::{StateInitError, StateService};
