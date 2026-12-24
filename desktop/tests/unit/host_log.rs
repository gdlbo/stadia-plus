use super::*;

fn entry(seq: u16) -> [u8; 20] {
    let mut entry = [0u8; 20];
    entry[..2].copy_from_slice(&seq.to_le_bytes());
    entry[2..4].copy_from_slice(&3u16.to_le_bytes());
    entry[4] = 1;
    entry[5] = 2;
    entry[7] = 4;
    entry[8..12].copy_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF]);
    entry
}

fn page(total: u8, start: u8, seqs: &[u16]) -> Vec<u8> {
    let mut payload = vec![1, total, start, seqs.len() as u8, 0x34, 0x12, 2, 0];
    for seq in seqs {
        payload.extend_from_slice(&entry(*seq));
    }
    payload
}

#[test]
fn reads_all_pages_two_at_a_time() {
    let mut starts = Vec::new();
    let log = read_host_log(|start| {
        starts.push(start);
        Ok(match start {
            0 => page(5, 0, &[10, 11]),
            2 => page(5, 2, &[12, 13]),
            4 => page(5, 4, &[14]),
            other => panic!("unexpected start {other}"),
        })
    })
    .unwrap();
    assert_eq!(starts, [0, 2, 4]);
    assert_eq!(log.total, 5);
    assert_eq!(log.out, 0x1234);
    assert_eq!(log.bad, 2);
    assert_eq!(
        log.entries
            .iter()
            .map(|entry| entry.seq)
            .collect::<Vec<_>>(),
        [10, 11, 12, 13, 14]
    );
    assert_eq!(log.entries[0].data[..4], [0xDE, 0xAD, 0xBE, 0xEF]);
}

#[test]
fn empty_log_is_one_page() {
    let log = read_host_log(|start| {
        assert_eq!(start, 0);
        Ok(page(0, 0, &[]))
    })
    .unwrap();
    assert!(log.entries.is_empty());
}

#[test]
fn rejects_bad_pages() {
    // Wrong version, oversized count, truncated entry, wrong start echo,
    // and a page that makes no progress towards the reported total.
    assert!(read_host_log(|_| Ok(vec![2, 0, 0, 0, 0, 0, 0, 0])).is_err());
    assert!(read_host_log(|_| Ok(page(3, 0, &[1, 2, 3]))).is_err());
    assert!(read_host_log(|_| Ok(page(1, 0, &[1])[..20].to_vec())).is_err());
    assert!(read_host_log(|_| Ok(page(2, 1, &[1]))).is_err());
    assert!(read_host_log(|_| Ok(page(2, 0, &[]))).is_err());
}

#[test]
fn clear_uses_the_sentinel() {
    let mut starts = Vec::new();
    clear_host_log(|start| {
        starts.push(start);
        Ok(page(0, 0, &[]))
    })
    .unwrap();
    assert_eq!(starts, [HOST_LOG_CLEAR]);
}
