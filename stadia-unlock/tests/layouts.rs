use stadia_unlock::layouts::{Dtd, EhciRegs, EhciState, EpCallback, UsbDevice};

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

#[test]
fn layout_sizes_match_sdk() {
    assert_eq!(EpCallback::SIZE, 12);
    assert_eq!(UsbDevice::SIZE, 112);
    assert_eq!(EhciState::SIZE, 92);
    assert_eq!(EhciRegs::SIZE, 128);
    assert_eq!(Dtd::SIZE, 20);
}

#[test]
fn ep_callback_encodes_fields_and_padding() {
    let callback = EpCallback {
        callback_fn: 0x1122_3344,
        callback_param: 0x5566_7788,
        is_busy: true,
    };
    let bytes = callback.encode();
    assert_eq!(read_u32(&bytes, 0), 0x1122_3344);
    assert_eq!(read_u32(&bytes, 4), 0x5566_7788);
    assert_eq!(&bytes[8..], &[1, 0, 0, 0]);
}

#[test]
fn usb_device_encodes_callback_array_and_tail_fields() {
    let mut callbacks = [EpCallback::default(); 8];
    callbacks[0] = EpCallback {
        callback_fn: 0x1111_0001,
        callback_param: 0x2222_0002,
        is_busy: false,
    };
    callbacks[7] = EpCallback {
        callback_fn: 0x3333_0003,
        callback_param: 0x4444_0004,
        is_busy: true,
    };
    let device = UsbDevice {
        controller_handle: 0xaaaa_bbbb,
        controller_interface: 0xcccc_dddd,
        device_callback: 2,
        ep_callbacks: callbacks,
        device_address: 3,
        controller_id: 4,
        state: 5,
        is_resetting: true,
    };
    let bytes = device.encode();
    assert_eq!(read_u32(&bytes, 0), 0xaaaa_bbbb);
    assert_eq!(read_u32(&bytes, 4), 0xcccc_dddd);
    assert_eq!(read_u32(&bytes, 8), 2);
    assert_eq!(&bytes[12..24], &callbacks[0].encode());
    assert_eq!(&bytes[96..108], &callbacks[7].encode());
    assert_eq!(&bytes[108..], &[3, 4, 5, 1]);
}

#[test]
fn ehci_state_encodes_pointers_and_flags() {
    let state = EhciState {
        device_handle: 1,
        register_base: 2,
        qh: 3,
        dtd: 4,
        dtd_free: 5,
        dtd_hard: [6, 7, 8, 9, 10, 11, 12, 13],
        dtd_tail: [14, 15, 16, 17, 18, 19, 20, 21],
        dtd_count: 22,
        endpoint_count: 23,
        is_resetting: true,
        controller_id: 24,
        speed: 25,
        is_suspending: true,
    };
    let bytes = state.encode();
    for index in 0..5 {
        assert_eq!(read_u32(&bytes, index * 4), (index + 1) as u32);
    }
    assert_eq!(read_u32(&bytes, 20), 6);
    assert_eq!(read_u32(&bytes, 52), 14);
    assert_eq!(read_u32(&bytes, 80), 21);
    assert_eq!(&bytes[84..90], &[22, 23, 1, 24, 25, 1]);
    assert_eq!(&bytes[90..92], &[0, 0]);
}

#[test]
fn ehci_registers_skip_reserved_areas() {
    let regs = EhciRegs {
        usbcmd: 1,
        usbsts: 2,
        usbintr: 3,
        portsc1: 4,
        endptsetupstat: 5,
        endptprime: 6,
        endptflush: 7,
        endptstat: 8,
        endptcomplete: 9,
    };
    let bytes = regs.encode();
    assert_eq!(read_u32(&bytes, 0), 1);
    assert_eq!(read_u32(&bytes, 8), 3);
    assert_eq!(read_u32(&bytes, 68), 4);
    assert_eq!(read_u32(&bytes, 108), 5);
    assert_eq!(read_u32(&bytes, 124), 9);
    assert!(bytes[12..68].iter().all(|byte| *byte == 0));
    assert!(bytes[72..108].iter().all(|byte| *byte == 0));
}

#[test]
fn dtd_encodes_header_and_zero_padding() {
    let dtd = Dtd {
        next_dtd_pointer: 0x0102_0304,
        dtd_token: 0x0506_0708,
    };
    let bytes = dtd.encode();
    assert_eq!(read_u32(&bytes, 0), 0x0102_0304);
    assert_eq!(read_u32(&bytes, 4), 0x0506_0708);
    assert_eq!(&bytes[8..], &[0u8; 12]);
}
