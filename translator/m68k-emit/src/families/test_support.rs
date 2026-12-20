//! Shared helpers of the family unit tests.

use m68k_core::decode;

use crate::emit::{TestFlow, emit_insn};

/// Decodes `words` at 0x1000 of a zeroed buffer, as the Python family tests
/// do, and emits the instruction with [`TestFlow`].
pub(crate) fn emitted(words: &[u16]) -> Vec<String> {
    let mut buffer = vec![0u8; 0x1000 + 2 * words.len() + 8];
    for (index, word) in words.iter().enumerate() {
        let at = 0x1000 + 2 * index;
        buffer[at..at + 2].copy_from_slice(&word.to_be_bytes());
    }
    emit_insn(&decode(&buffer, 0x1000), &mut TestFlow).expect("decoded instructions emit")
}
