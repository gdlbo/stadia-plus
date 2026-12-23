// btleplug Source Code File
//
// Copyright 2020 Nonpolynomial Labs LLC. All rights reserved.
//
// Licensed under the BSD 3-Clause license. See LICENSE file in the project root
// for full license information.

/// GAP Appearance advertising data type.
pub(crate) const APPEARANCE_DATA_TYPE: u8 = 0x19;

/// Parse the payload of a GAP Appearance advertising data section.
pub(crate) fn parse_appearance(data: &[u8]) -> Option<u16> {
    let bytes: [u8; 2] = data.try_into().ok()?;
    Some(u16::from_le_bytes(bytes))
}

/// Parse GAP Appearance from a length-prefixed Bluetooth LE advertising record.
#[cfg(any(target_os = "android", test))]
pub(crate) fn parse_appearance_from_advertisement(data: &[u8]) -> Option<u16> {
    let mut offset = 0;

    while let Some(&length) = data.get(offset) {
        offset += 1;

        if length == 0 {
            break;
        }

        let end = offset.checked_add(usize::from(length))?;
        let section = data.get(offset..end)?;
        let (&data_type, payload) = section.split_first()?;

        if data_type == APPEARANCE_DATA_TYPE
            && let Some(appearance) = parse_appearance(payload)
        {
            return Some(appearance);
        }

        offset = end;
    }

    None
}

