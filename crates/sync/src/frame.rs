//! Wire format: each frame is a big-endian `u32` length followed by that many bytes.
//!
//! A length of zero is the *quiet* frame: "I have nothing more to send right now".
//! Automerge never produces an empty sync message, so the two cannot be confused.

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::SyncError;

/// Largest frame we accept. Large enough for a household document, small
/// enough that a broken peer cannot make a cheap phone allocate gigabytes.
pub const MAX_FRAME_LEN: usize = 16_777_216; // 16 MiB

/// One unit on the wire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// An encoded Automerge sync message.
    Message(Vec<u8>),
    /// The sender has nothing to send at the moment.
    Quiet,
}

impl Frame {
    /// `true` for [`Frame::Quiet`].
    pub fn is_quiet(&self) -> bool {
        matches!(self, Frame::Quiet)
    }
}

/// Writes one frame and flushes it.
pub async fn write_frame<W>(writer: &mut W, frame: &Frame) -> Result<(), SyncError>
where
    W: AsyncWrite + Unpin,
{
    let payload: &[u8] = match frame {
        Frame::Message(bytes) => bytes,
        Frame::Quiet => &[],
    };
    if payload.len() > MAX_FRAME_LEN {
        return Err(SyncError::FrameTooLarge {
            size: payload.len(),
            limit: MAX_FRAME_LEN,
        });
    }
    // Cannot truncate: MAX_FRAME_LEN fits into u32.
    let len = payload.len() as u32;
    writer.write_all(&len.to_be_bytes()).await?;
    writer.write_all(payload).await?;
    writer.flush().await?;
    Ok(())
}

/// Reads one frame, rejecting frames above [`MAX_FRAME_LEN`] before allocating.
pub async fn read_frame<R>(reader: &mut R) -> Result<Frame, SyncError>
where
    R: AsyncRead + Unpin,
{
    let mut len = [0u8; 4];
    reader.read_exact(&mut len).await?;
    let len = u32::from_be_bytes(len) as usize;
    if len == 0 {
        return Ok(Frame::Quiet);
    }
    if len > MAX_FRAME_LEN {
        return Err(SyncError::FrameTooLarge {
            size: len,
            limit: MAX_FRAME_LEN,
        });
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).await?;
    Ok(Frame::Message(payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn roundtrip(frame: Frame) -> Frame {
        let mut buffer = Vec::new();
        write_frame(&mut buffer, &frame).await.unwrap();
        read_frame(&mut buffer.as_slice()).await.unwrap()
    }

    #[tokio::test]
    async fn message_survives_roundtrip() {
        let frame = Frame::Message(vec![1, 2, 3]);
        assert_eq!(roundtrip(frame.clone()).await, frame);
    }

    #[tokio::test]
    async fn quiet_survives_roundtrip() {
        assert_eq!(roundtrip(Frame::Quiet).await, Frame::Quiet);
    }

    #[tokio::test]
    async fn encoding_is_big_endian_length_then_payload() {
        let mut buffer = Vec::new();
        write_frame(&mut buffer, &Frame::Message(vec![7, 8]))
            .await
            .unwrap();
        assert_eq!(buffer, vec![0, 0, 0, 2, 7, 8]);

        let mut buffer = Vec::new();
        write_frame(&mut buffer, &Frame::Quiet).await.unwrap();
        assert_eq!(buffer, vec![0, 0, 0, 0]);
    }

    #[tokio::test]
    async fn frames_follow_each_other_on_one_stream() {
        let mut buffer = Vec::new();
        write_frame(&mut buffer, &Frame::Message(vec![1]))
            .await
            .unwrap();
        write_frame(&mut buffer, &Frame::Quiet).await.unwrap();
        let mut reader = buffer.as_slice();
        assert_eq!(
            read_frame(&mut reader).await.unwrap(),
            Frame::Message(vec![1])
        );
        assert_eq!(read_frame(&mut reader).await.unwrap(), Frame::Quiet);
    }

    #[tokio::test]
    async fn frame_at_the_limit_is_accepted() {
        let frame = Frame::Message(vec![0; MAX_FRAME_LEN]);
        assert_eq!(roundtrip(frame.clone()).await, frame);
    }

    #[tokio::test]
    async fn oversized_incoming_frame_is_rejected() {
        let len = (MAX_FRAME_LEN as u32 + 1).to_be_bytes();
        let error = read_frame(&mut len.as_slice()).await.unwrap_err();
        assert!(matches!(
            error,
            SyncError::FrameTooLarge { size, limit }
                if size == MAX_FRAME_LEN + 1 && limit == MAX_FRAME_LEN
        ));
    }

    #[tokio::test]
    async fn oversized_outgoing_frame_is_rejected() {
        let mut buffer = Vec::new();
        let frame = Frame::Message(vec![0; MAX_FRAME_LEN + 1]);
        let error = write_frame(&mut buffer, &frame).await.unwrap_err();
        assert!(matches!(error, SyncError::FrameTooLarge { .. }));
        assert!(buffer.is_empty());
    }

    #[tokio::test]
    async fn truncated_frame_is_an_io_error() {
        let bytes = [0u8, 0, 0, 3, 1];
        let error = read_frame(&mut bytes.as_slice()).await.unwrap_err();
        assert!(matches!(error, SyncError::Io(_)));
    }

    #[test]
    fn limit_is_sixteen_mebibytes() {
        assert_eq!(MAX_FRAME_LEN, 16 << 20);
    }

    #[test]
    fn only_quiet_is_quiet() {
        assert!(Frame::Quiet.is_quiet());
        assert!(!Frame::Message(vec![1]).is_quiet());
    }
}
