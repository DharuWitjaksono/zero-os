#!/usr/bin/env bash
set -euo pipefail

QEMU_CPUS="${QEMU_CPUS:-1}"
QEMU_MEM="${QEMU_MEM:-1024M}"
QEMU_TIMEOUT="${QEMU_TIMEOUT:-25s}"

OVMF_CODE="${OVMF_CODE:-/usr/share/OVMF/OVMF_CODE_4M.fd}"
OVMF_VARS_SRC="${OVMF_VARS:-}"
if [[ -f "$OVMF_CODE" && -z "$OVMF_VARS_SRC" && "$OVMF_CODE" == *"_4M.fd" ]]; then
    OVMF_VARS_SRC="/usr/share/OVMF/OVMF_VARS_4M.fd"
fi
if [[ ! -f "$OVMF_CODE" ]]; then
    OVMF_CODE="/usr/share/OVMF/OVMF_CODE.fd"
    if [[ -z "$OVMF_VARS_SRC" ]]; then
        OVMF_VARS_SRC="/usr/share/OVMF/OVMF_VARS.fd"
    fi
fi
if [[ ! -f "$OVMF_CODE" ]]; then
    echo "ERROR: OVMF_CODE.fd not found. Set OVMF_CODE env var."
    exit 1
fi

LOCK_FLAG=""
if [[ -f "Cargo.lock" ]]; then
    LOCK_FLAG="--locked"
else
    echo "[WARN] Cargo.lock missing; running cargo generate-lockfile to bootstrap..."
    cargo generate-lockfile
    LOCK_FLAG="--locked"
fi

mkdir -p target/rg01-logs

run_qemu_case() {
    local case_name="$1"
    local esp_dir="$2"
    local expected_rc="$3"
    local forbid_kernel_entry="$4"
    shift 4
    local log_file="target/rg01-logs/${case_name}.log"

    echo "=== Running scenario: ${case_name} ==="
    set +e
    local ovmf_vars_args=()
    local ovmf_vars_tmp=""
    if [[ -n "${OVMF_VARS_SRC}" && -f "${OVMF_VARS_SRC}" ]]; then
        ovmf_vars_tmp="target/rg01-vars-${case_name}.fd"
        cp "${OVMF_VARS_SRC}" "${ovmf_vars_tmp}"
        ovmf_vars_args=(-drive "if=pflash,format=raw,file=${ovmf_vars_tmp}")
    fi

    timeout "${QEMU_TIMEOUT}" qemu-system-x86_64 \
        -machine q35 \
        -cpu qemu64 \
        -smp "${QEMU_CPUS}" \
        -m "${QEMU_MEM}" \
        -nographic \
        -no-reboot \
        -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
        -netdev user,id=net0,guestfwd=tcp:10.0.2.100:7777-cmd:cat \
        -device virtio-net-pci,netdev=net0,disable-modern=on,mac=52:54:00:12:34:56 \
        -serial stdio \
        -monitor none \
        -drive if=pflash,format=raw,readonly=on,file="${OVMF_CODE}" \
        "${ovmf_vars_args[@]}" \
        -drive format=raw,file="fat:rw:${esp_dir}" \
        > "${log_file}" 2>&1
    local qemu_rc=$?
    set -e

    if [[ "${expected_rc}" != "any_non_crash" && "${qemu_rc}" -ne "${expected_rc}" ]]; then
        echo "[FAIL] ${case_name}: exit code=${qemu_rc}, expected=${expected_rc}"
        cat "${log_file}"
        exit 1
    fi

    if [[ "${forbid_kernel_entry}" == "1" ]] && grep -Fq "ZERO_KERNEL_ENTRY" "${log_file}"; then
        echo "[FAIL] ${case_name}: ZERO_KERNEL_ENTRY appeared during negative test!"
        cat "${log_file}"
        exit 1
    fi

    for marker in "$@"; do
        if ! grep -Fq "${marker}" "${log_file}"; then
            echo "[FAIL] ${case_name}: missing expected marker '${marker}'!"
            cat "${log_file}"
            exit 1
        fi
    done
    echo "[PASS] ${case_name}: exit=${qemu_rc}, all assertions passed."
}

echo "0. Host unit tests (elf64)..."
cargo test ${LOCK_FLAG} -p elf64

echo "1. Build uefi-loader..."
cargo build ${LOCK_FLAG} -p uefi-loader --target x86_64-unknown-uefi

echo "2. Build zero-kernel (boot_ok + qemu-debug-exit)..."
RUSTFLAGS="-C relocation-model=static -C link-arg=-Tlinker/zero-kernel.ld" \
    cargo build ${LOCK_FLAG} -p zero-kernel --target x86_64-unknown-none --features qemu-debug-exit

ESP_OK="target/rg01-esp-ok"
rm -rf "${ESP_OK}"
mkdir -p "${ESP_OK}/EFI/BOOT" "${ESP_OK}/EFI/ZERO"
cp target/x86_64-unknown-uefi/debug/uefi-loader.efi "${ESP_OK}/EFI/BOOT/BOOTX64.EFI"
cp target/x86_64-unknown-none/debug/zero-kernel "${ESP_OK}/EFI/ZERO/zero-kernel.elf"

run_qemu_case "boot_ok" "${ESP_OK}" 33 0 "ZERO_UEFI_START" "ZERO_KERNEL_ENTRY" "PMM:" "VMM: cr3=" "hh_alias_ok=true" "SEC: nxe=true wp=true text=RX rodata=RO+NX data=RW+NX ok" "SMP_PREP: percpu_id=0 gs_base_ok=true pmm_lock=ok ok" "INT: gdt=ok idt=ok timer_ticks=" "SCHED: tasks=2 switches=" "a=3 b=3 ok" "CAP: insert=ok attenuate=ok stale_reject=ok live=0 ok" "HIPC: tls=0x100 bytes=" "zero_copy=true bounds_reject=ok ok" "SM: reg=ok get=ok dup_reject=true auth_reject=true count=1 ok" "ACPI: rev=" "tables=" "LAPIC: base=0x" "enabled=true" "madt_cpus=" "SMP: online=${QEMU_CPUS}" "ap_ok=true ok" "TLB_LAPIC: tlb_acks=$((QEMU_CPUS - 1)) expected=$((QEMU_CPUS - 1)) lapic_ticks=" "SHM: page=4096 sector=512 ro_reject=true oob_reject=true ok" "PCI: funcs=" "ahci=00:" "AHCI: port=" "sig=0xaa55" "efi_dir=true" "NET: virtio=00:" "mac=52:54:00:12:34:56" "arp_gw=10.0.2.2" "icmp_gw=10.0.2.2" "smoltcp=ok" "smoltcp_icmp=ok" "dhcp=10.0.2.15" "smoltcp_tcp=ok" "RING3: cpl=3 syscall=0xa5a5 bad_ptr_reject=3 pf_vec=14 pf_err=0x5 user_read_kernel=denied ok" "PROC_ISO:" "b_read=ok" "a_read_b=denied" "pf_err=0x4" "b_intact=true ok" "RING3_IRQ: from_cpl3=" "exit_clean=true ok" "ZERO_BOOT_OK"

if [[ "${RUN_DESKTOP_SMOKE:-0}" == "1" ]]; then
    echo "2b. Build zero-kernel (desktop + qemu-debug-exit)..."
    RUSTFLAGS="-C relocation-model=static -C link-arg=-Tlinker/zero-kernel.ld" \
        cargo build ${LOCK_FLAG} -p zero-kernel --target x86_64-unknown-none --features "qemu-debug-exit,desktop"

    ESP_DESKTOP="target/rg01-esp-desktop"
    rm -rf "${ESP_DESKTOP}"
    mkdir -p "${ESP_DESKTOP}/EFI/BOOT" "${ESP_DESKTOP}/EFI/ZERO"
    cp target/x86_64-unknown-uefi/debug/uefi-loader.efi "${ESP_DESKTOP}/EFI/BOOT/BOOTX64.EFI"
    cp target/x86_64-unknown-none/debug/zero-kernel "${ESP_DESKTOP}/EFI/ZERO/zero-kernel.elf"

    run_qemu_case "boot_desktop" "${ESP_DESKTOP}" 33 0 "ZERO_UEFI_START" "ZERO_KERNEL_ENTRY" "FB: addr=" "DESKTOP: compositor=ok shell=ok palette=warm_neutral ok" "ZERO_BOOT_OK"
fi

echo "3. Build zero-kernel (test-panic + qemu-debug-exit)..."
RUSTFLAGS="-C relocation-model=static -C link-arg=-Tlinker/zero-kernel.ld" \
    cargo build ${LOCK_FLAG} -p zero-kernel --target x86_64-unknown-none --features "test-panic,qemu-debug-exit"

ESP_PANIC="target/rg01-esp-panic"
rm -rf "${ESP_PANIC}"
mkdir -p "${ESP_PANIC}/EFI/BOOT" "${ESP_PANIC}/EFI/ZERO"
cp target/x86_64-unknown-uefi/debug/uefi-loader.efi "${ESP_PANIC}/EFI/BOOT/BOOTX64.EFI"
cp target/x86_64-unknown-none/debug/zero-kernel "${ESP_PANIC}/EFI/ZERO/zero-kernel.elf"

run_qemu_case "panic_test" "${ESP_PANIC}" 35 0 "ZERO_UEFI_START" "ZERO_KERNEL_ENTRY" "ZERO_KERNEL_PANIC"

make_bad_elf() {
    local out_path="$1"
    local mode="$2"
    python3 - "$out_path" "$mode" << 'PYEOF'
import struct, sys
out_path, mode = sys.argv[1], sys.argv[2]
buf = bytearray(4096)
ehsize = 64 if mode != "bad_ehsize" else 10
phnum = 2 if mode == "overlap" else 1
buf[0:64] = struct.pack("<16sHHIQQQIHHHHHH",
    b"\x7fELF\x02\x01\x01" + b"\x00"*9, 2, 0x3E, 1, 0x200000, 64, 0, 0, ehsize, 56, phnum, 0, 0, 0)
filesz = 2048 if mode == "bad_filesz" else 512
memsz = 1024 if mode == "bad_filesz" else 4096
buf[64:120] = struct.pack("<IIQQQQQQ", 1, 1, 0, 0x200000, 0x200000, filesz, memsz, 4096)
if mode == "overlap":
    buf[120:176] = struct.pack("<IIQQQQQQ", 1, 1, 0, 0x200000, 0x200000, 512, 4096, 4096)
if mode == "bad_magic":
    buf[0] = 0
with open(out_path, "wb") as f:
    f.write(buf)
PYEOF
}

run_negative_elf() {
    local name="$1"
    local mode="$2"
    local expected_err="$3"
    local esp="target/rg01-esp-${name}"
    rm -rf "${esp}"
    mkdir -p "${esp}/EFI/BOOT" "${esp}/EFI/ZERO"
    cp target/x86_64-unknown-uefi/debug/uefi-loader.efi "${esp}/EFI/BOOT/BOOTX64.EFI"
    make_bad_elf "${esp}/EFI/ZERO/zero-kernel.elf" "${mode}"
    run_qemu_case "${name}" "${esp}" 124 1 "ZERO_UEFI_START" "${expected_err}"
}

run_negative_elf "negative_bad_magic" "bad_magic" "ERR: Invalid ELF64 magic"
run_negative_elf "negative_bad_ehsize" "bad_ehsize" "ERR: Invalid ELF64 e_ehsize"
run_negative_elf "negative_overlap" "overlap" "ERR: Overlapping ELF PT_LOAD segments"
run_negative_elf "negative_bad_filesz" "bad_filesz" "ERR: ELF p_filesz > p_memsz"

ESP_MISSING="target/rg01-esp-missing"
rm -rf "${ESP_MISSING}"
mkdir -p "${ESP_MISSING}/EFI/BOOT" "${ESP_MISSING}/EFI/ZERO"
cp target/x86_64-unknown-uefi/debug/uefi-loader.efi "${ESP_MISSING}/EFI/BOOT/BOOTX64.EFI"
run_qemu_case "negative_missing_elf" "${ESP_MISSING}" 124 1 "ZERO_UEFI_START" "ERR: zero-kernel.elf not found"

echo "=== ALL RG-01 TESTS PASSED ==="
