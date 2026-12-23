//! Where the coverage counters begin and end in a Windows program. These names come with the address sanitizer, which
//! is not used here (the engine has no `unsafe`), so they are defined as `sanitizer_coverage_win_sections.cpp` of LLVM
//! does: the linker sorts the parts of a section by what follows the `$`, and the compiler skips the first 8 bytes.
//! In assembly, because this crate is instrumented too and a Rust item of the same name would clash.

std::arch::global_asm!(
    // The counters, which are written
    ".section .SCOV$CA,\"dw\"",
    ".p2align 3",
    ".globl __start___sancov_cntrs",
    "__start___sancov_cntrs: .quad 0",
    // Not aligned: the bytes skipped before it would count as counters
    ".section .SCOV$CZ,\"dw\"",
    ".p2align 0",
    ".globl __stop___sancov_cntrs",
    "__stop___sancov_cntrs: .quad 0",
    // The places they belong to
    ".section .SCOVP$A,\"dr\"",
    ".p2align 3",
    ".globl __start___sancov_pcs",
    "__start___sancov_pcs: .quad 0",
    ".section .SCOVP$Z,\"dr\"",
    ".p2align 3",
    ".globl __stop___sancov_pcs",
    "__stop___sancov_pcs: .quad 0",
    ".text",
);
