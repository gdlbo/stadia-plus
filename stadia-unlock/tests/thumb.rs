use stadia_unlock::thumb::{Assembler, COND_MI, NOP};
use stadia_unlock::Error;

#[test]
fn duplicate_label_is_rejected() {
    let mut asm = Assembler::new(0x1000);
    asm.label("start").unwrap();
    assert!(matches!(
        asm.label("start"),
        Err(Error::DuplicateLabel("start"))
    ));
}

#[test]
fn missing_label_is_rejected() {
    let mut asm = Assembler::new(0x1000);
    asm.branch("missing");
    assert!(matches!(asm.finish(), Err(Error::MissingLabel("missing"))));
}

#[test]
fn conditional_branch_out_of_range_is_rejected() {
    let mut asm = Assembler::new(0x1000);
    asm.branch_cond(COND_MI, "far");
    for _ in 0..130 {
        asm.emit16(NOP);
    }
    asm.label("far").unwrap();
    assert!(matches!(asm.finish(), Err(Error::BranchOutOfRange("far"))));
}

#[test]
fn branch_out_of_range_is_rejected() {
    let mut asm = Assembler::new(0x1000);
    asm.branch("far");
    for _ in 0..1025 {
        asm.emit16(NOP);
    }
    asm.label("far").unwrap();
    assert!(matches!(asm.finish(), Err(Error::BranchOutOfRange("far"))));
}

#[test]
fn halfword_aligned_base_pads_and_resolves() {
    let mut asm = Assembler::new(0x1002);
    asm.emit16(NOP);
    asm.ldr_literal(0, 0x1234_5678);
    let bytes = asm.finish().unwrap();
    assert_eq!(
        bytes,
        [0x00, 0xbf, 0x00, 0x48, 0x00, 0xbf, 0x78, 0x56, 0x34, 0x12]
    );
}

#[test]
fn literal_pool_out_of_range_is_rejected() {
    let mut asm = Assembler::new(0x1000);
    asm.ldr_literal(0, 0x1234_5678);
    for _ in 0..512 {
        asm.emit16(NOP);
    }
    assert!(matches!(asm.finish(), Err(Error::LiteralOutOfRange)));
}

#[test]
fn unaligned_base_is_rejected() {
    let asm = Assembler::new(0x1001);
    assert!(matches!(
        asm.finish(),
        Err(Error::UnalignedShellcode(0x1001))
    ));
}
