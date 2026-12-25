//! Brings the device logs of two devices into line over an ordered byte
//! stream.
//!
//! Both sides name the entries they have, and then send what the other one
//! lacks. Entries come in packets, and each one after its parents: whatever
//! arrived before the connection broke can be kept.

use std::{
    collections::HashSet,
    sync::{Mutex, MutexGuard, PoisonError},
};

use mentalibra_core::{
    device_log::{EntryId, SignedEntry},
    device_log_codec::{DeviceLogCodec, MAX_ENTRY_BYTES},
};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::{
    SyncError,
    frame::{Frame, read_frame, write_frame},
};

const ENTRIES_PER_PACKET: usize = 1_000;

/// The most new entries in one exchange. The next one goes on from there.
const MAX_NEW_ENTRIES: usize = 20_000;

/// What another device sent of its device log. Nothing is checked yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReceivedEntries {
    pub entries: Vec<SignedEntry>,
    /// Whether every entry arrived that the other device has. Otherwise one of
    /// those missing may have removed a device.
    pub is_complete: bool,
}

/// Exchanges the entries with the device at the other end, which does the
/// same. `entries` has parents first. What arrives is in `received` at once,
/// so that it stays there if this ends early.
pub async fn exchange_entries<R, W>(
    entries: &[SignedEntry],
    received: &Mutex<ReceivedEntries>,
    reader: &mut R,
    writer: &mut W,
) -> Result<(), SyncError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let own: Vec<EntryId> = entries
        .iter()
        .map(|entry| DeviceLogCodec::identify(&entry.bytes))
        .collect();
    let (theirs, ()) = tokio::try_join!(read_names(&own, reader), write_names(&own, writer))?;
    let lacking: Vec<&SignedEntry> = entries
        .iter()
        .zip(&own)
        .filter(|(_, entry_id)| !theirs.shared.contains(entry_id))
        .map(|(entry, _)| entry)
        .take(MAX_NEW_ENTRIES)
        .collect();
    let mut missing = theirs.new;
    tokio::try_join!(
        read_entries(&mut missing, received, reader),
        write_entries(&lacking, writer)
    )?;
    lock(received).is_complete = missing.is_empty() && !theirs.has_too_many;
    Ok(())
}

/// The entries the other device has.
#[derive(Debug, Default)]
struct TheirEntries {
    /// This device has them too.
    shared: HashSet<EntryId>,
    /// This device lacks them.
    new: HashSet<EntryId>,
    /// There are more new ones than one exchange can bring.
    has_too_many: bool,
}

async fn write_names<W>(own: &[EntryId], writer: &mut W) -> Result<(), SyncError>
where
    W: AsyncWrite + Unpin,
{
    for names in own.chunks(ENTRIES_PER_PACKET) {
        let bytes = postcard::to_stdvec(names).expect("plain data can always be written");
        write_frame(writer, &Frame::Message(bytes)).await?;
    }
    write_frame(writer, &Frame::Quiet).await
}

/// However many names come, only so many are kept.
async fn read_names<R>(own: &[EntryId], reader: &mut R) -> Result<TheirEntries, SyncError>
where
    R: AsyncRead + Unpin,
{
    let own: HashSet<EntryId> = own.iter().copied().collect();
    let mut theirs = TheirEntries::default();
    while let Frame::Message(bytes) = read_frame(reader).await? {
        let names: Vec<EntryId> = postcard::from_bytes(&bytes)
            .map_err(|error| SyncError::InvalidMessage(error.to_string()))?;
        for entry_id in names {
            if own.contains(&entry_id) {
                theirs.shared.insert(entry_id);
            } else if theirs.new.len() < MAX_NEW_ENTRIES {
                theirs.new.insert(entry_id);
            } else if !theirs.new.contains(&entry_id) {
                theirs.has_too_many = true;
            }
        }
    }
    Ok(theirs)
}

async fn write_entries<W>(entries: &[&SignedEntry], writer: &mut W) -> Result<(), SyncError>
where
    W: AsyncWrite + Unpin,
{
    for packet in entries.chunks(ENTRIES_PER_PACKET) {
        let bytes = DeviceLogCodec::encode_entries(packet.iter().copied());
        write_frame(writer, &Frame::Message(bytes)).await?;
    }
    write_frame(writer, &Frame::Quiet).await
}

/// Takes the entries out of `missing` as they arrive. Any other entry is
/// refused, and with it the rest: no honest device sends one.
async fn read_entries<R>(
    missing: &mut HashSet<EntryId>,
    received: &Mutex<ReceivedEntries>,
    reader: &mut R,
) -> Result<(), SyncError>
where
    R: AsyncRead + Unpin,
{
    while let Frame::Message(bytes) = read_frame(reader).await? {
        let packet = DeviceLogCodec::decode_entries(&bytes)
            .ok_or_else(|| SyncError::InvalidMessage("no entries".into()))?;
        for entry in packet {
            let is_expected = entry.bytes.len() <= MAX_ENTRY_BYTES
                && missing.remove(&DeviceLogCodec::identify(&entry.bytes));
            if !is_expected {
                return Err(SyncError::InvalidMessage("not an expected entry".into()));
            }
            lock(received).entries.push(entry);
        }
    }
    Ok(())
}

/// A list of entries is never left half changed.
fn lock(received: &Mutex<ReceivedEntries>) -> MutexGuard<'_, ReceivedEntries> {
    received.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::{
        io::{AsyncWriteExt, DuplexStream, duplex, split},
        time::timeout,
    };

    use super::*;

    fn entry(number: usize) -> SignedEntry {
        SignedEntry {
            bytes: number.to_be_bytes().to_vec(),
            signature: [7; 64],
        }
    }

    fn entries(numbers: std::ops::Range<usize>) -> Vec<SignedEntry> {
        numbers.map(entry).collect()
    }

    fn names(entries: &[SignedEntry]) -> Vec<EntryId> {
        let names = entries.iter();
        names
            .map(|entry| DeviceLogCodec::identify(&entry.bytes))
            .collect()
    }

    async fn run(own: &[SignedEntry], stream: DuplexStream) -> (ReceivedEntries, bool) {
        let received = Mutex::default();
        let (mut reader, mut writer) = split(stream);
        let exchange = exchange_entries(own, &received, &mut reader, &mut writer);
        let done = timeout(Duration::from_secs(20), exchange).await;
        let is_done = done.expect("nobody waits for ever").is_ok();
        (received.into_inner().unwrap(), is_done)
    }

    /// Both sides at once, over a pipe that holds far less than they send.
    async fn exchange(
        one: &[SignedEntry],
        other: &[SignedEntry],
    ) -> (ReceivedEntries, ReceivedEntries) {
        let (here, there) = duplex(1_000);
        let ((one, _), (other, _)) = tokio::join!(run(one, here), run(other, there));
        (one, other)
    }

    /// A device that names `named` and then sends `packets`, whatever they are.
    async fn hear(own: &[SignedEntry], named: &[EntryId], packets: Vec<Frame>) -> ReceivedEntries {
        let (here, there) = duplex(1 << 26);
        let (_reader, mut writer) = split(there);
        write_names(named, &mut writer).await.unwrap();
        for packet in packets {
            write_frame(&mut writer, &packet).await.unwrap();
        }
        writer.shutdown().await.unwrap();
        run(own, here).await.0
    }

    fn packet(entries: &[SignedEntry]) -> Frame {
        Frame::Message(DeviceLogCodec::encode_entries(entries))
    }

    fn complete(entries: Vec<SignedEntry>) -> ReceivedEntries {
        ReceivedEntries {
            entries,
            is_complete: true,
        }
    }

    #[tokio::test]
    async fn each_side_gets_only_what_it_lacks_and_in_order() {
        let (one, other) = exchange(&entries(0..2_500), &entries(2_000..6_000)).await;
        assert_eq!(one, complete(entries(2_500..6_000)));
        assert_eq!(other, complete(entries(0..2_000)));
    }

    #[tokio::test]
    async fn nothing_is_sent_between_equal_devices() {
        let (one, other) = exchange(&entries(0..3), &entries(0..3)).await;
        assert_eq!(one, complete(Vec::new()));
        assert_eq!(other, complete(Vec::new()));
    }

    #[tokio::test]
    async fn only_so_many_new_names_are_kept() {
        let (one, other) = duplex(64 * 1024);
        let (mut reader, _keep) = split(one);
        let (_open, mut writer) = split(other);
        let named = names(&entries(0..MAX_NEW_ENTRIES + 1));
        let naming = async {
            tokio::try_join!(
                read_names(&[], &mut reader),
                write_names(&named, &mut writer)
            )
        };
        let done = timeout(Duration::from_secs(20), naming).await;
        let (theirs, ()) = done.expect("nobody waits for ever").unwrap();
        assert_eq!(theirs.new.len(), MAX_NEW_ENTRIES);
        assert!(theirs.has_too_many);
    }

    #[tokio::test]
    async fn very_many_entries_come_in_several_exchanges() {
        assert_eq!(MAX_NEW_ENTRIES, 20_000);
        assert_eq!(ENTRIES_PER_PACKET, 1_000);
        let all = entries(0..MAX_NEW_ENTRIES + 1);
        let (first, _) = exchange(&[], &all).await;
        assert_eq!(first.entries, all[..MAX_NEW_ENTRIES]);
        assert!(!first.is_complete, "the last one may be a removal");
        let (second, _) = exchange(&first.entries, &all).await;
        assert_eq!(second, complete(all[MAX_NEW_ENTRIES..].to_vec()));
        let (exact, _) = exchange(&[], &all[1..]).await;
        assert_eq!(exact, complete(all[1..].to_vec()));
    }

    #[tokio::test]
    async fn entries_that_were_named_but_not_sent_are_noticed() {
        let theirs = entries(0..3);
        let packets = vec![packet(&theirs[..2]), Frame::Quiet];
        let received = hear(&[], &names(&theirs), packets).await;
        assert_eq!(received.entries, theirs[..2]);
        assert!(!received.is_complete);
        // The same if the connection breaks.
        let received = hear(&[], &names(&theirs), vec![packet(&theirs[..1])]).await;
        assert_eq!(received.entries, theirs[..1]);
        assert!(!received.is_complete);
    }

    #[tokio::test]
    async fn whatever_was_not_named_ends_the_exchange() {
        let theirs = entries(0..2);
        let too_long = SignedEntry {
            bytes: vec![0; MAX_ENTRY_BYTES + 1],
            signature: [7; 64],
        };
        let unreadable = Frame::Message(vec![255; 9]);
        for (named, bad) in [
            (names(&theirs), packet(&[entry(5)])),
            (names(&theirs), packet(&theirs[..1])),
            (names(&theirs), unreadable),
            (
                names(&[theirs[0].clone(), too_long.clone()]),
                packet(&[too_long]),
            ),
        ] {
            let packets = vec![
                packet(&theirs[..1]),
                bad,
                packet(&theirs[1..]),
                Frame::Quiet,
            ];
            let received = hear(&[], &named, packets).await;
            assert_eq!(received.entries, theirs[..1]);
            assert!(!received.is_complete);
        }
    }

    #[tokio::test]
    async fn an_entry_of_the_greatest_size_is_accepted() {
        let long = SignedEntry {
            bytes: vec![0; MAX_ENTRY_BYTES],
            signature: [7; 64],
        };
        let (received, _) = exchange(&[], std::slice::from_ref(&long)).await;
        assert_eq!(received, complete(vec![long]));
    }

    #[tokio::test]
    async fn a_name_that_comes_twice_is_still_one_entry() {
        let theirs = entries(0..MAX_NEW_ENTRIES);
        let mut named = names(&theirs);
        named.push(named[0]);
        let mut packets: Vec<Frame> = theirs.chunks(ENTRIES_PER_PACKET).map(packet).collect();
        packets.push(Frame::Quiet);
        assert!(hear(&[], &named, packets).await.is_complete);
    }

    #[tokio::test]
    async fn unreadable_names_bring_nothing() {
        let (here, there) = duplex(1_000);
        let (_reader, mut writer) = split(there);
        let frame = Frame::Message(vec![255; 9]);
        write_frame(&mut writer, &frame).await.unwrap();
        let (received, is_done) = run(&[], here).await;
        assert!(!is_done);
        assert_eq!(received, ReceivedEntries::default());
    }
}
