use std::fmt;

/// What stopped an operation. The broker sends the kind by its name, so the names are part of its protocol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A failed check, a refused request.
    Error,
    /// The USB transfer itself failed (device gone, timeout, interface not available).
    UsbError,
    /// The device answered, but not with a good status.
    ReplyError,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Error {
    pub kind: Kind,
    pub message: String,
}
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(message: impl Into<String>) -> Error {
        Error { kind: Kind::Error, message: message.into() }
    }
    pub fn usb(message: impl Into<String>) -> Error {
        Error { kind: Kind::UsbError, message: message.into() }
    }
    pub fn reply(message: impl Into<String>) -> Error {
        Error { kind: Kind::ReplyError, message: message.into() }
    }
}
impl Kind {
    pub fn from_name(name: &str) -> Kind {
        match name {
            "UsbError" => Kind::UsbError,
            "ReplyError" => Kind::ReplyError,
            _ => Kind::Error,
        }
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:?}({:?})", self.kind, self.message)
    }
}
