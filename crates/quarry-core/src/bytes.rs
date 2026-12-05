use std::sync::Arc;

pub trait ByteSource: Send + Sync {
    fn as_slice(&self) -> &[u8];

    fn len(&self) -> usize {
        self.as_slice().len()
    }

    fn is_empty(&self) -> bool {
        self.as_slice().is_empty()
    }
}

impl ByteSource for Vec<u8> {
    fn as_slice(&self) -> &[u8] {
        self.as_slice()
    }
}

impl ByteSource for Arc<[u8]> {
    fn as_slice(&self) -> &[u8] {
        self.as_ref()
    }
}
