# Stage 8a — Console PE32+ Parser Specification

**Status:** IMPLEMENTED and VALIDATED within the read-only parser and kernel self-test scope.  
**Implementation:** crates/zero-pe and kernel/zero-kernel/src/pe_test.rs.  
**Boundary:** Stage 8a parses and validates a constrained PE32+ Console image. It does not load or execute a PE in Ring 3.

## 1. Clean-room boundary

The parser is based on the public PE/COFF format contract and independently written tests. It must not copy, decompile, or derive implementation code from proprietary, GPL, or LGPL sources. LiberNT remains a black-box behavioral reference only.

The zero-pe crate must remain no_std and forbid unsafe code. Keep publish=false and MIT licensing in the crate manifest.

## 2. Minimum parser scope

The read-only parser supports the x86-64 PE32+ Console profile:

- DOS header: MZ magic 0x5A4D and e_lfanew at offset 0x3C.
- PE signature: PE followed by two zero bytes.
- COFF header: 20 bytes, Machine = 0x8664, section count, and optional-header size.
- PE32+ Optional Header: magic 0x020B, entry point, Console subsystem = 3, and NumberOfRvaAndSizes.
- Section table: 40 bytes per section, checked file bounds, virtual-range validation, overlap rejection, and executable-entry-point validation.
- Import directory, when present in the parser profile, is bounds-checked but not loaded or resolved.

## 3. Mandatory fail-closed invariants

1. Parse little-endian fields explicitly with from_le_bytes and checked slices. Do not use unsafe pointer casts or transmute on untrusted input.
2. Require e_lfanew >= 0x40. Use checked arithmetic for the PE signature, COFF header, optional header, and complete section table.
3. Before reading a data-directory entry, verify both NumberOfRvaAndSizes and SizeOfOptionalHeader bounds. A completely empty directory pair is valid for the read-only parser.
4. For each section with SizeOfRawData > 0, require PointerToRawData + SizeOfRawData to fit within the input buffer using checked arithmetic.
5. Permit BSS where SizeOfRawData = 0 and VirtualSize > 0.
6. Reject overlapping virtual section ranges.
7. Require AddressOfEntryPoint to reside inside a section marked executable.
8. Return explicit PeError variants. Do not silently clamp, zero-fill, or substitute a default for invalid metadata.

## 4. Required negative and positive host tests

The test matrix must cover:

- Empty and truncated buffers at DOS, PE, COFF, Optional Header, and Section Table boundaries.
- Invalid DOS magic, PE signature, Optional Header magic, Machine, and Subsystem.
- e_lfanew below 0x40, overflow, and offsets beyond the input buffer.
- A claimed data-directory array larger than SizeOfOptionalHeader permits.
- Raw-data offset-plus-size overflow and out-of-bounds intervals.
- Virtual section overlap.
- Entry points outside executable sections.
- A valid image with no Import Directory.
- A valid BSS section.

## 5. Explicitly out of scope

- PE image mapping and execution in Ring 3.
- DLL loading, import resolution, relocations, and TLS initialization.
- Win32 system calls, GUI, GPU, and audio.
- Stage 8b strict layout and loader behavior, which have a separate specification.
- Stage 9 IOMMU and Stage 10 SMEP/SMAP security gates.

## 6. Backward compatibility

Keep zero_pe::Pe32PlusHeader::parse() and its Stage 8a behavior stable. Stage 8b adds a separate strict validation path; it must not silently change the Stage 8a parser contract.
