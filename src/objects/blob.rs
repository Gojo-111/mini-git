use super::{Kind, ObjectId, with_header};

/// The hash a file's content would get as a blob, without storing it.
pub fn blob_id(content: &[u8]) -> ObjectId {
    ObjectId::hash(&with_header(Kind::Blob, content))
}

/// Git's rule for "binary": a zero byte somewhere in the first 8,000 bytes.
pub fn is_binary(content: &[u8]) -> bool {
    content.iter().take(8000).any(|&b| b == 0)
}
