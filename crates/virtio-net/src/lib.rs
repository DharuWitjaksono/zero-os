#![no_std]

//! Minimal clean-room VirtIO-net (legacy PCI I/O BAR0) driver library with
//! RX/TX virtqueue setup and ARP request/reply probing.
//!
//! DMA invariant: Virtqueue descriptor, avail, and used rings plus packet buffers
//! assume identity-mapped RAM below 4 GiB. All cross-device ring accesses use
//! `read_volatile` / `write_volatile` with explicit `fence(Ordering::Release/Acquire/SeqCst)`
//! and never hold `&mut [u8]` references across device ownership. IOMMU isolation is
//! required before moving this driver into user space.

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};
#[cfg(all(target_arch = "x86_64", target_os = "none"))]
use core::sync::atomic::{fence, Ordering};

pub const VIRTIO_VENDOR_ID: u16 = 0x1AF4;
pub const VIRTIO_NET_DEVICE_ID_LEGACY: u16 = 0x1000;
pub const VIRTIO_NET_DEVICE_ID_MODERN: u16 = 0x1041;

// Legacy VirtIO-PCI I/O BAR0 register offsets (VirtIO 0.9.5 / 1.0 §4.1.4.8).
pub const REG_DEVICE_FEATURES: u16 = 0x00;
pub const REG_GUEST_FEATURES: u16 = 0x04;
pub const REG_QUEUE_ADDR: u16 = 0x08;
pub const REG_QUEUE_SIZE: u16 = 0x0C;
pub const REG_QUEUE_SELECT: u16 = 0x0E;
pub const REG_QUEUE_NOTIFY: u16 = 0x10;
pub const REG_DEVICE_STATUS: u16 = 0x12;
pub const REG_ISR_STATUS: u16 = 0x13;
pub const REG_NET_MAC: u16 = 0x14;

pub const VIRTIO_STATUS_RESET: u8 = 0x00;
pub const VIRTIO_STATUS_ACKNOWLEDGE: u8 = 0x01;
pub const VIRTIO_STATUS_DRIVER: u8 = 0x02;
pub const VIRTIO_STATUS_DRIVER_OK: u8 = 0x04;

pub const VIRTIO_NET_F_MAC: u32 = 1 << 5;
pub const VIRTIO_NET_HDR_SIZE: usize = 10;
pub const LEGACY_QUEUE_SIZE: usize = 256;
pub const VRING_DESC_F_WRITE: u16 = 2;
pub const ARP_FRAME_LEN: usize = 42;
pub const ICMP_ECHO_FRAME_LEN: usize = 60;
const ICMP_ECHO_PAYLOAD: [u8; 18] = *b"ZERO-OS-PING-12345";
const ETHERTYPE_IPV4: u16 = 0x0800;
const ETHERTYPE_ARP: u16 = 0x0806;
const IP_PROTO_ICMP: u8 = 1;
const ARP_OPER_REQUEST: u16 = 1;
const ARP_OPER_REPLY: u16 = 2;
const ICMP_TYPE_ECHO_REPLY: u8 = 0;
const ICMP_TYPE_ECHO_REQUEST: u8 = 8;
#[cfg(all(target_arch = "x86_64", target_os = "none"))]
const POLL_LIMIT: u32 = 20_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtioNetError {
    InvalidIoBase,
    UnsupportedQueueSize(u16),
    MacNotAdvertised,
    InvalidMac,
    TxTimeout,
    ArpTimeout,
    IcmpTimeout,
    DhcpTimeout,
    TcpTimeout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MacAddress(pub [u8; 6]);

impl MacAddress {
    /// Rejects all-zero and broadcast MAC addresses.
    pub const fn is_valid(&self) -> bool {
        let b = self.0;
        let all_zero = b[0] == 0 && b[1] == 0 && b[2] == 0 && b[3] == 0 && b[4] == 0 && b[5] == 0;
        let broadcast = b[0] == 0xFF
            && b[1] == 0xFF
            && b[2] == 0xFF
            && b[3] == 0xFF
            && b[4] == 0xFF
            && b[5] == 0xFF;
        !all_zero && !broadcast
    }
}

#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct VirtqDesc {
    pub addr: u64,
    pub len: u32,
    pub flags: u16,
    pub next: u16,
}

#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct VirtqUsedElem {
    pub id: u32,
    pub len: u32,
}

/// 4 KiB-aligned legacy VirtIO split virtqueue for `Q = 256` (exact 12 KiB layout).
#[repr(C, align(4096))]
pub struct LegacyVirtQueue {
    pub desc: [VirtqDesc; LEGACY_QUEUE_SIZE],
    pub avail_flags: u16,
    pub avail_idx: u16,
    pub avail_ring: [u16; LEGACY_QUEUE_SIZE],
    pub _avail_pad: [u8; 4096 - (4 + LEGACY_QUEUE_SIZE * 2)],
    pub used_flags: u16,
    pub used_idx: u16,
    pub used_ring: [VirtqUsedElem; LEGACY_QUEUE_SIZE],
    pub _used_pad: [u8; 4096 - (4 + LEGACY_QUEUE_SIZE * 8)],
}

const _: () = {
    assert!(core::mem::size_of::<VirtqDesc>() == 16);
    assert!(core::mem::size_of::<VirtqUsedElem>() == 8);
    assert!(core::mem::size_of::<LegacyVirtQueue>() == 12_288);
    assert!(core::mem::offset_of!(LegacyVirtQueue, avail_flags) == 4096);
    assert!(core::mem::offset_of!(LegacyVirtQueue, used_flags) == 8192);
};

impl Default for LegacyVirtQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl LegacyVirtQueue {
    pub const fn new() -> Self {
        Self {
            desc: [VirtqDesc {
                addr: 0,
                len: 0,
                flags: 0,
                next: 0,
            }; LEGACY_QUEUE_SIZE],
            avail_flags: 0,
            avail_idx: 0,
            avail_ring: [0u16; LEGACY_QUEUE_SIZE],
            _avail_pad: [0u8; 4096 - (4 + LEGACY_QUEUE_SIZE * 2)],
            used_flags: 0,
            used_idx: 0,
            used_ring: [VirtqUsedElem { id: 0, len: 0 }; LEGACY_QUEUE_SIZE],
            _used_pad: [0u8; 4096 - (4 + LEGACY_QUEUE_SIZE * 8)],
        }
    }
}

#[repr(C, align(4096))]
pub struct VirtioNetDmaBuffers {
    pub tx_buf: [u8; 2048],
    pub rx_buf: [u8; 2048],
}

impl Default for VirtioNetDmaBuffers {
    fn default() -> Self {
        Self::new()
    }
}

impl VirtioNetDmaBuffers {
    pub const fn new() -> Self {
        Self {
            tx_buf: [0u8; 2048],
            rx_buf: [0u8; 2048],
        }
    }
}

#[inline]
pub const fn is_virtio_net_id(vendor_id: u16, device_id: u16) -> bool {
    vendor_id == VIRTIO_VENDOR_ID && device_id == VIRTIO_NET_DEVICE_ID_LEGACY
}

/// Build a 42-byte Ethernet + IPv4 ARP request frame.
pub fn build_arp_request(src_mac: [u8; 6], src_ip: [u8; 4], target_ip: [u8; 4]) -> [u8; 42] {
    let mut f = [0u8; 42];
    // Ethernet header: dst = broadcast, src = src_mac, ethertype = 0x0806 (ARP)
    f[0..6].copy_from_slice(&[0xFF; 6]);
    f[6..12].copy_from_slice(&src_mac);
    f[12..14].copy_from_slice(&ETHERTYPE_ARP.to_be_bytes());
    // ARP payload: Ethernet (1), IPv4 (0x0800), hlen=6, plen=4, oper=request(1)
    f[14..16].copy_from_slice(&1u16.to_be_bytes());
    f[16..18].copy_from_slice(&0x0800u16.to_be_bytes());
    f[18] = 6;
    f[19] = 4;
    f[20..22].copy_from_slice(&ARP_OPER_REQUEST.to_be_bytes());
    f[22..28].copy_from_slice(&src_mac);
    f[28..32].copy_from_slice(&src_ip);
    f[32..38].copy_from_slice(&[0u8; 6]);
    f[38..42].copy_from_slice(&target_ip);
    f
}

/// Parse an Ethernet + IPv4 ARP reply matching `expected_ip` and return the sender MAC.
pub fn parse_arp_reply(frame: &[u8], expected_ip: [u8; 4]) -> Option<MacAddress> {
    if frame.len() < ARP_FRAME_LEN {
        return None;
    }
    let ethertype = u16::from_be_bytes([frame[12], frame[13]]);
    if ethertype != ETHERTYPE_ARP {
        return None;
    }
    let htype = u16::from_be_bytes([frame[14], frame[15]]);
    let ptype = u16::from_be_bytes([frame[16], frame[17]]);
    let oper = u16::from_be_bytes([frame[20], frame[21]]);
    if htype != 1 || ptype != 0x0800 || frame[18] != 6 || frame[19] != 4 || oper != ARP_OPER_REPLY {
        return None;
    }
    if frame[28..32] != expected_ip {
        return None;
    }
    let mut mac = [0u8; 6];
    mac.copy_from_slice(&frame[22..28]);
    let addr = MacAddress(mac);
    if addr.is_valid() {
        Some(addr)
    } else {
        None
    }
}

/// Compute the RFC 1071 ones'-complement Internet checksum.
pub fn internet_checksum(data: &[u8]) -> u16 {
    let mut sum: u32 = 0;
    let mut i = 0usize;
    while i + 1 < data.len() {
        let word = u16::from_be_bytes([data[i], data[i + 1]]) as u32;
        sum = sum.wrapping_add(word);
        i += 2;
    }
    if i < data.len() {
        sum = sum.wrapping_add((data[i] as u32) << 8);
    }
    while (sum >> 16) != 0 {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    !(sum as u16)
}

/// Build a 60-byte Ethernet + IPv4 + ICMP Echo Request frame.
pub fn build_icmp_echo_request(
    src_mac: [u8; 6],
    dst_mac: [u8; 6],
    src_ip: [u8; 4],
    dst_ip: [u8; 4],
    id: u16,
    seq: u16,
) -> [u8; ICMP_ECHO_FRAME_LEN] {
    let mut f = [0u8; ICMP_ECHO_FRAME_LEN];
    // Ethernet header (0..14)
    f[0..6].copy_from_slice(&dst_mac);
    f[6..12].copy_from_slice(&src_mac);
    f[12..14].copy_from_slice(&ETHERTYPE_IPV4.to_be_bytes());
    // IPv4 header (14..34)
    let ip_total_len: u16 = (ICMP_ECHO_FRAME_LEN - 14) as u16;
    f[14] = 0x45; // version 4, IHL 5 (20 bytes)
    f[15] = 0x00;
    f[16..18].copy_from_slice(&ip_total_len.to_be_bytes());
    f[18..20].copy_from_slice(&id.to_be_bytes());
    f[20..22].copy_from_slice(&0u16.to_be_bytes()); // flags/fragment offset
    f[22] = 64; // TTL
    f[23] = IP_PROTO_ICMP;
    f[24..26].copy_from_slice(&0u16.to_be_bytes()); // checksum placeholder
    f[26..30].copy_from_slice(&src_ip);
    f[30..34].copy_from_slice(&dst_ip);
    let ip_csum = internet_checksum(&f[14..34]);
    f[24..26].copy_from_slice(&ip_csum.to_be_bytes());
    // ICMP Echo Request (34..60)
    f[34] = ICMP_TYPE_ECHO_REQUEST;
    f[35] = 0; // code
    f[36..38].copy_from_slice(&0u16.to_be_bytes()); // checksum placeholder
    f[38..40].copy_from_slice(&id.to_be_bytes());
    f[40..42].copy_from_slice(&seq.to_be_bytes());
    f[42..60].copy_from_slice(&ICMP_ECHO_PAYLOAD);
    let icmp_csum = internet_checksum(&f[34..60]);
    f[36..38].copy_from_slice(&icmp_csum.to_be_bytes());
    f
}

/// Return true if `frame` is an Ethernet + IPv4 ICMP Echo Reply matching
/// `expected_src_ip`, `expected_id`, and `expected_seq`.
pub fn parse_icmp_echo_reply(
    frame: &[u8],
    expected_src_ip: [u8; 4],
    expected_id: u16,
    expected_seq: u16,
) -> bool {
    if frame.len() < 14 + 20 + 8 {
        return false;
    }
    if u16::from_be_bytes([frame[12], frame[13]]) != ETHERTYPE_IPV4 {
        return false;
    }
    let ver = frame[14] >> 4;
    let ihl_bytes = ((frame[14] & 0x0F) as usize) * 4;
    if ver != 4 || ihl_bytes < 20 || frame.len() < 14 + ihl_bytes + 8 {
        return false;
    }
    if frame[23] != IP_PROTO_ICMP || frame[26..30] != expected_src_ip {
        return false;
    }
    let icmp_off = 14 + ihl_bytes;
    let icmp_type = frame[icmp_off];
    let icmp_code = frame[icmp_off + 1];
    let id = u16::from_be_bytes([frame[icmp_off + 4], frame[icmp_off + 5]]);
    let seq = u16::from_be_bytes([frame[icmp_off + 6], frame[icmp_off + 7]]);
    icmp_type == ICMP_TYPE_ECHO_REPLY && icmp_code == 0 && id == expected_id && seq == expected_seq
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
#[inline]
unsafe fn inb(port: u16) -> u8 {
    let val: u8;
    core::arch::asm!("in al, dx", in("dx") port, out("al") val, options(nomem, nostack, preserves_flags));
    val
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
#[inline]
unsafe fn inw(port: u16) -> u16 {
    let val: u16;
    core::arch::asm!("in ax, dx", in("dx") port, out("ax") val, options(nomem, nostack, preserves_flags));
    val
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
#[inline]
unsafe fn inl(port: u16) -> u32 {
    let val: u32;
    core::arch::asm!("in eax, dx", in("dx") port, out("eax") val, options(nomem, nostack, preserves_flags));
    val
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
#[inline]
unsafe fn outb(port: u16, val: u8) {
    core::arch::asm!("out dx, al", in("dx") port, in("al") val, options(nomem, nostack, preserves_flags));
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
#[inline]
unsafe fn outw(port: u16, val: u16) {
    core::arch::asm!("out dx, ax", in("dx") port, in("ax") val, options(nomem, nostack, preserves_flags));
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
#[inline]
unsafe fn outl(port: u16, val: u32) {
    core::arch::asm!("out dx, eax", in("dx") port, in("eax") val, options(nomem, nostack, preserves_flags));
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
#[inline]
unsafe fn post_desc(q: *mut LegacyVirtQueue, slot: u16, addr: u64, len: u32, flags: u16) {
    let d = addr_of_mut!((*q).desc[slot as usize]);
    write_volatile(
        d,
        VirtqDesc {
            addr,
            len,
            flags,
            next: 0,
        },
    );
    let idx = read_volatile(addr_of!((*q).avail_idx));
    let ring_slot = (idx as usize) % LEGACY_QUEUE_SIZE;
    write_volatile(addr_of_mut!((*q).avail_ring[ring_slot]), slot);
    fence(Ordering::Release);
    write_volatile(addr_of_mut!((*q).avail_idx), idx.wrapping_add(1));
    fence(Ordering::SeqCst);
}

/// Initialize a legacy VirtIO-net PCI device (`0x1AF4:0x1000`), verify `VIRTIO_NET_F_MAC`,
/// set up RX (queue 0) and TX (queue 1) virtqueues, send an ARP request for `gw_ip`,
/// wait for the ARP reply, then send an ICMP Echo Request to `gw_ip` and wait for the
/// Echo Reply. Returns `(local_mac, gateway_mac)`.
///
/// # Safety
/// - `io_base` must be the PCI I/O BAR0 base address with Bus Mastering enabled.
/// - `rx_q`, `tx_q`, and `bufs` must reside in identity-mapped RAM below 4 GiB.
#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub unsafe fn probe_arp_and_icmp_legacy_io(
    io_base: u16,
    src_ip: [u8; 4],
    gw_ip: [u8; 4],
    rx_q: *mut LegacyVirtQueue,
    tx_q: *mut LegacyVirtQueue,
    bufs: *mut VirtioNetDmaBuffers,
) -> Result<(MacAddress, MacAddress), VirtioNetError> {
    if io_base == 0 || (io_base & 0x3) != 0 {
        return Err(VirtioNetError::InvalidIoBase);
    }

    outb(io_base + REG_DEVICE_STATUS, VIRTIO_STATUS_RESET);
    outb(
        io_base + REG_DEVICE_STATUS,
        VIRTIO_STATUS_ACKNOWLEDGE | VIRTIO_STATUS_DRIVER,
    );

    let features = inl(io_base + REG_DEVICE_FEATURES);
    if (features & VIRTIO_NET_F_MAC) == 0 {
        return Err(VirtioNetError::MacNotAdvertised);
    }
    // Negotiate MAC feature only so virtio_net_hdr stays strictly 10 bytes.
    outl(io_base + REG_GUEST_FEATURES, VIRTIO_NET_F_MAC);

    let mut mac = [0u8; 6];
    let mut i = 0usize;
    while i < 6 {
        mac[i] = inb(io_base + REG_NET_MAC + i as u16);
        i += 1;
    }
    let local_mac = MacAddress(mac);
    if !local_mac.is_valid() {
        return Err(VirtioNetError::InvalidMac);
    }

    // Zero queues and buffers before handing addresses to the device.
    core::ptr::write_bytes(rx_q as *mut u8, 0, core::mem::size_of::<LegacyVirtQueue>());
    core::ptr::write_bytes(tx_q as *mut u8, 0, core::mem::size_of::<LegacyVirtQueue>());
    core::ptr::write_bytes(
        bufs as *mut u8,
        0,
        core::mem::size_of::<VirtioNetDmaBuffers>(),
    );

    // Queue 0: RX
    outw(io_base + REG_QUEUE_SELECT, 0);
    let rx_sz = inw(io_base + REG_QUEUE_SIZE);
    if rx_sz as usize != LEGACY_QUEUE_SIZE {
        return Err(VirtioNetError::UnsupportedQueueSize(rx_sz));
    }
    outl(io_base + REG_QUEUE_ADDR, ((rx_q as u64) >> 12) as u32);

    // Queue 1: TX
    outw(io_base + REG_QUEUE_SELECT, 1);
    let tx_sz = inw(io_base + REG_QUEUE_SIZE);
    if tx_sz as usize != LEGACY_QUEUE_SIZE {
        return Err(VirtioNetError::UnsupportedQueueSize(tx_sz));
    }
    outl(io_base + REG_QUEUE_ADDR, ((tx_q as u64) >> 12) as u32);

    // Pre-post RX descriptor 0 (writable by device) before marking DRIVER_OK.
    let rx_buf_ptr = addr_of_mut!((*bufs).rx_buf[0]);
    post_desc(rx_q, 0, rx_buf_ptr as u64, 1600, VRING_DESC_F_WRITE);

    outb(
        io_base + REG_DEVICE_STATUS,
        VIRTIO_STATUS_ACKNOWLEDGE | VIRTIO_STATUS_DRIVER | VIRTIO_STATUS_DRIVER_OK,
    );
    outw(io_base + REG_QUEUE_NOTIFY, 0);

    // Build 10-byte zero virtio_net_hdr + 42-byte ARP request in TX buffer.
    let tx_buf_ptr = addr_of_mut!((*bufs).tx_buf[0]);
    let arp_req = build_arp_request(local_mac.0, src_ip, gw_ip);
    let mut k = 0usize;
    while k < VIRTIO_NET_HDR_SIZE {
        write_volatile(tx_buf_ptr.add(k), 0);
        k += 1;
    }
    k = 0;
    while k < ARP_FRAME_LEN {
        write_volatile(tx_buf_ptr.add(VIRTIO_NET_HDR_SIZE + k), arp_req[k]);
        k += 1;
    }

    let mut tx_seen_used = 0u16;
    let tx_len = (VIRTIO_NET_HDR_SIZE + ARP_FRAME_LEN) as u32;
    post_desc(tx_q, 0, tx_buf_ptr as u64, tx_len, 0);
    outw(io_base + REG_QUEUE_NOTIFY, 1);

    // Wait for TX completion of ARP request.
    let mut tx_done = false;
    let mut spins = 0u32;
    while spins < POLL_LIMIT {
        if read_volatile(addr_of!((*tx_q).used_idx)) != tx_seen_used {
            fence(Ordering::Acquire);
            tx_seen_used = tx_seen_used.wrapping_add(1);
            tx_done = true;
            break;
        }
        core::hint::spin_loop();
        spins += 1;
    }
    if !tx_done {
        return Err(VirtioNetError::TxTimeout);
    }

    // Wait for ARP reply on RX queue (skip stray non-ARP frames if any).
    let mut rx_seen_used = 0u16;
    let mut gw_mac_opt: Option<MacAddress> = None;
    let mut attempts = 0u32;
    while attempts < 8 {
        let mut got_rx = false;
        spins = 0;
        while spins < POLL_LIMIT {
            let cur_used = read_volatile(addr_of!((*rx_q).used_idx));
            if cur_used != rx_seen_used {
                fence(Ordering::Acquire);
                got_rx = true;
                break;
            }
            core::hint::spin_loop();
            spins += 1;
        }
        if !got_rx {
            return Err(VirtioNetError::ArpTimeout);
        }

        let slot = (rx_seen_used as usize) % LEGACY_QUEUE_SIZE;
        let elem = read_volatile(addr_of!((*rx_q).used_ring[slot]));
        rx_seen_used = rx_seen_used.wrapping_add(1);

        let total_len = elem.len as usize;
        if (VIRTIO_NET_HDR_SIZE + ARP_FRAME_LEN..=1600).contains(&total_len) {
            let frame_len = total_len - VIRTIO_NET_HDR_SIZE;
            let mut copy = [0u8; ARP_FRAME_LEN];
            let mut j = 0usize;
            while j < ARP_FRAME_LEN && j < frame_len {
                copy[j] = read_volatile(rx_buf_ptr.add(VIRTIO_NET_HDR_SIZE + j));
                j += 1;
            }
            if let Some(found_mac) = parse_arp_reply(&copy, gw_ip) {
                gw_mac_opt = Some(found_mac);
                // Re-post RX descriptor 0 before sending ICMP Echo Request.
                post_desc(rx_q, 0, rx_buf_ptr as u64, 1600, VRING_DESC_F_WRITE);
                outw(io_base + REG_QUEUE_NOTIFY, 0);
                break;
            }
        }

        // Re-post RX buffer for next incoming frame.
        post_desc(rx_q, 0, rx_buf_ptr as u64, 1600, VRING_DESC_F_WRITE);
        outw(io_base + REG_QUEUE_NOTIFY, 0);
        attempts += 1;
    }

    let gw_mac = gw_mac_opt.ok_or(VirtioNetError::ArpTimeout)?;

    // Build 10-byte zero virtio_net_hdr + 60-byte ICMP Echo Request in TX buffer.
    const PING_ID: u16 = 0x1234;
    const PING_SEQ: u16 = 1;
    let icmp_req = build_icmp_echo_request(local_mac.0, gw_mac.0, src_ip, gw_ip, PING_ID, PING_SEQ);
    k = 0;
    while k < VIRTIO_NET_HDR_SIZE {
        write_volatile(tx_buf_ptr.add(k), 0);
        k += 1;
    }
    k = 0;
    while k < ICMP_ECHO_FRAME_LEN {
        write_volatile(tx_buf_ptr.add(VIRTIO_NET_HDR_SIZE + k), icmp_req[k]);
        k += 1;
    }

    let icmp_tx_len = (VIRTIO_NET_HDR_SIZE + ICMP_ECHO_FRAME_LEN) as u32;
    post_desc(tx_q, 0, tx_buf_ptr as u64, icmp_tx_len, 0);
    outw(io_base + REG_QUEUE_NOTIFY, 1);

    // Wait for TX completion of ICMP Echo Request.
    tx_done = false;
    spins = 0;
    while spins < POLL_LIMIT {
        if read_volatile(addr_of!((*tx_q).used_idx)) != tx_seen_used {
            fence(Ordering::Acquire);
            tx_done = true;
            break;
        }
        core::hint::spin_loop();
        spins += 1;
    }
    if !tx_done {
        return Err(VirtioNetError::TxTimeout);
    }

    // Wait for matching ICMP Echo Reply on RX queue.
    attempts = 0;
    while attempts < 8 {
        let mut got_rx = false;
        spins = 0;
        while spins < POLL_LIMIT {
            let cur_used = read_volatile(addr_of!((*rx_q).used_idx));
            if cur_used != rx_seen_used {
                fence(Ordering::Acquire);
                got_rx = true;
                break;
            }
            core::hint::spin_loop();
            spins += 1;
        }
        if !got_rx {
            return Err(VirtioNetError::IcmpTimeout);
        }

        let slot = (rx_seen_used as usize) % LEGACY_QUEUE_SIZE;
        let elem = read_volatile(addr_of!((*rx_q).used_ring[slot]));
        rx_seen_used = rx_seen_used.wrapping_add(1);

        let total_len = elem.len as usize;
        if (VIRTIO_NET_HDR_SIZE + 42..=1600).contains(&total_len) {
            let frame_len = (total_len - VIRTIO_NET_HDR_SIZE).min(128);
            let mut copy = [0u8; 128];
            let mut j = 0usize;
            while j < frame_len {
                copy[j] = read_volatile(rx_buf_ptr.add(VIRTIO_NET_HDR_SIZE + j));
                j += 1;
            }
            if parse_icmp_echo_reply(&copy[..frame_len], gw_ip, PING_ID, PING_SEQ) {
                return Ok((local_mac, gw_mac));
            }
        }

        post_desc(rx_q, 0, rx_buf_ptr as u64, 1600, VRING_DESC_F_WRITE);
        outw(io_base + REG_QUEUE_NOTIFY, 0);
        attempts += 1;
    }

    Err(VirtioNetError::IcmpTimeout)
}

/// Fixed-buffer `smoltcp::phy::Device` adapter for `no_std` Ethernet I/O without heap allocation.
pub struct FixedFramePhy {
    rx_buf: [u8; 1600],
    rx_len: usize,
    tx_buf: [u8; 1600],
    tx_len: usize,
    mtu: usize,
}

impl Default for FixedFramePhy {
    fn default() -> Self {
        Self::new()
    }
}

impl FixedFramePhy {
    pub const fn new() -> Self {
        Self {
            rx_buf: [0u8; 1600],
            rx_len: 0,
            tx_buf: [0u8; 1600],
            tx_len: 0,
            mtu: 1514,
        }
    }

    pub fn push_rx(&mut self, frame: &[u8]) -> bool {
        if frame.len() > self.rx_buf.len() {
            return false;
        }
        self.rx_buf[..frame.len()].copy_from_slice(frame);
        self.rx_len = frame.len();
        true
    }

    pub fn take_tx(&mut self) -> Option<&[u8]> {
        if self.tx_len == 0 {
            return None;
        }
        let len = self.tx_len;
        self.tx_len = 0;
        Some(&self.tx_buf[..len])
    }
}

pub struct FixedRxToken<'a> {
    buf: &'a [u8],
}

impl smoltcp::phy::RxToken for FixedRxToken<'_> {
    fn consume<R, F>(self, f: F) -> R
    where
        F: FnOnce(&[u8]) -> R,
    {
        f(self.buf)
    }
}

pub struct FixedTxToken<'a> {
    buf: &'a mut [u8; 1600],
    len_out: &'a mut usize,
}

impl smoltcp::phy::TxToken for FixedTxToken<'_> {
    fn consume<R, F>(self, len: usize, f: F) -> R
    where
        F: FnOnce(&mut [u8]) -> R,
    {
        let clamped = len.min(self.buf.len());
        *self.len_out = clamped;
        f(&mut self.buf[..clamped])
    }
}

impl smoltcp::phy::Device for FixedFramePhy {
    type RxToken<'a>
        = FixedRxToken<'a>
    where
        Self: 'a;
    type TxToken<'a>
        = FixedTxToken<'a>
    where
        Self: 'a;

    fn receive(
        &mut self,
        _timestamp: smoltcp::time::Instant,
    ) -> Option<(Self::RxToken<'_>, Self::TxToken<'_>)> {
        if self.rx_len == 0 {
            return None;
        }
        let rx_len = self.rx_len;
        self.rx_len = 0;
        Some((
            FixedRxToken {
                buf: &self.rx_buf[..rx_len],
            },
            FixedTxToken {
                buf: &mut self.tx_buf,
                len_out: &mut self.tx_len,
            },
        ))
    }

    fn transmit(&mut self, _timestamp: smoltcp::time::Instant) -> Option<Self::TxToken<'_>> {
        Some(FixedTxToken {
            buf: &mut self.tx_buf,
            len_out: &mut self.tx_len,
        })
    }

    fn capabilities(&self) -> smoltcp::phy::DeviceCapabilities {
        let mut caps = smoltcp::phy::DeviceCapabilities::default();
        caps.medium = smoltcp::phy::Medium::Ethernet;
        caps.max_transmission_unit = self.mtu;
        caps
    }
}

/// Smoke-test `smoltcp` `no_std` `Interface` configuration over `FixedFramePhy`
/// with zero heap allocation (fixed IPv4 CIDR + default gateway route + empty poll).
pub fn smoltcp_init_ok(mac: MacAddress, ip: [u8; 4], gw: [u8; 4]) -> bool {
    let mut phy = FixedFramePhy::new();
    let cfg = smoltcp::iface::Config::new(smoltcp::wire::HardwareAddress::Ethernet(
        smoltcp::wire::EthernetAddress(mac.0),
    ));
    let now = smoltcp::time::Instant::from_millis(0);
    let mut iface = smoltcp::iface::Interface::new(cfg, &mut phy, now);
    let ipv4 = smoltcp::wire::Ipv4Address::new(ip[0], ip[1], ip[2], ip[3]);
    let gw_ip = smoltcp::wire::Ipv4Address::new(gw[0], gw[1], gw[2], gw[3]);
    iface.update_ip_addrs(|addrs| {
        let _ = addrs.push(smoltcp::wire::IpCidr::new(
            smoltcp::wire::IpAddress::Ipv4(ipv4),
            24,
        ));
    });
    if iface.routes_mut().add_default_ipv4_route(gw_ip).is_err() {
        return false;
    }
    let mut sockets = smoltcp::iface::SocketSet::new(&mut [][..]);
    let _ = iface.poll(now, &mut phy, &mut sockets);
    iface.ipv4_addr() == Some(ipv4)
}

/// Live `smoltcp::phy::Device` backed by legacy VirtIO-net RX/TX split virtqueues.
/// Uses internal scratch buffers so no `&mut [u8]` references alias device-owned DMA memory.
#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub struct VirtioNetDevice {
    io_base: u16,
    rx_q: *mut LegacyVirtQueue,
    tx_q: *mut LegacyVirtQueue,
    bufs: *mut VirtioNetDmaBuffers,
    rx_seen_used: u16,
    tx_seen_used: u16,
    tx_failed: bool,
    rx_scratch: [u8; 1600],
    tx_scratch: [u8; 1600],
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub struct VirtioRxToken<'a> {
    buf: &'a [u8],
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
impl smoltcp::phy::RxToken for VirtioRxToken<'_> {
    fn consume<R, F>(self, f: F) -> R
    where
        F: FnOnce(&[u8]) -> R,
    {
        f(self.buf)
    }
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub struct VirtioTxToken<'a> {
    io_base: u16,
    tx_q: *mut LegacyVirtQueue,
    bufs: *mut VirtioNetDmaBuffers,
    tx_seen_used: &'a mut u16,
    tx_failed: &'a mut bool,
    tx_scratch: &'a mut [u8; 1600],
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
impl smoltcp::phy::TxToken for VirtioTxToken<'_> {
    fn consume<R, F>(self, len: usize, f: F) -> R
    where
        F: FnOnce(&mut [u8]) -> R,
    {
        let clamped = len.min(self.tx_scratch.len());
        let res = f(&mut self.tx_scratch[..clamped]);
        if *self.tx_failed {
            return res;
        }
        unsafe {
            let tx_buf_ptr = addr_of_mut!((*self.bufs).tx_buf[0]);
            let mut k = 0usize;
            while k < VIRTIO_NET_HDR_SIZE {
                write_volatile(tx_buf_ptr.add(k), 0);
                k += 1;
            }
            let max_frame = (*self.bufs).tx_buf.len() - VIRTIO_NET_HDR_SIZE;
            let send_len = clamped.min(max_frame);
            k = 0;
            while k < send_len {
                write_volatile(tx_buf_ptr.add(VIRTIO_NET_HDR_SIZE + k), self.tx_scratch[k]);
                k += 1;
            }
            let total_len = (VIRTIO_NET_HDR_SIZE + send_len) as u32;
            post_desc(self.tx_q, 0, tx_buf_ptr as u64, total_len, 0);
            outw(self.io_base + REG_QUEUE_NOTIFY, 1);

            let mut completed = false;
            let mut spins = 0u32;
            while spins < POLL_LIMIT {
                if read_volatile(addr_of!((*self.tx_q).used_idx)) != *self.tx_seen_used {
                    fence(Ordering::Acquire);
                    *self.tx_seen_used = self.tx_seen_used.wrapping_add(1);
                    completed = true;
                    break;
                }
                core::hint::spin_loop();
                spins += 1;
            }
            if !completed {
                *self.tx_failed = true;
            }
        }
        res
    }
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
impl smoltcp::phy::Device for VirtioNetDevice {
    type RxToken<'a>
        = VirtioRxToken<'a>
    where
        Self: 'a;
    type TxToken<'a>
        = VirtioTxToken<'a>
    where
        Self: 'a;

    fn receive(
        &mut self,
        _timestamp: smoltcp::time::Instant,
    ) -> Option<(Self::RxToken<'_>, Self::TxToken<'_>)> {
        let cur_used = unsafe { read_volatile(addr_of!((*self.rx_q).used_idx)) };
        if cur_used == self.rx_seen_used {
            return None;
        }
        fence(Ordering::Acquire);
        let slot = (self.rx_seen_used as usize) % LEGACY_QUEUE_SIZE;
        let elem = unsafe { read_volatile(addr_of!((*self.rx_q).used_ring[slot])) };
        self.rx_seen_used = self.rx_seen_used.wrapping_add(1);

        let total_len = elem.len as usize;
        let frame_len = if total_len > VIRTIO_NET_HDR_SIZE && total_len <= 1600 {
            let n = (total_len - VIRTIO_NET_HDR_SIZE).min(self.rx_scratch.len());
            unsafe {
                let rx_buf_ptr = addr_of!((*self.bufs).rx_buf[0]);
                let mut j = 0usize;
                while j < n {
                    self.rx_scratch[j] = read_volatile(rx_buf_ptr.add(VIRTIO_NET_HDR_SIZE + j));
                    j += 1;
                }
            }
            n
        } else {
            0
        };

        // Re-post RX descriptor 0 immediately so the device can receive the next frame.
        unsafe {
            let rx_buf_ptr = addr_of_mut!((*self.bufs).rx_buf[0]);
            post_desc(self.rx_q, 0, rx_buf_ptr as u64, 1600, VRING_DESC_F_WRITE);
            outw(self.io_base + REG_QUEUE_NOTIFY, 0);
        }

        if frame_len == 0 {
            return None;
        }

        Some((
            VirtioRxToken {
                buf: &self.rx_scratch[..frame_len],
            },
            VirtioTxToken {
                io_base: self.io_base,
                tx_q: self.tx_q,
                bufs: self.bufs,
                tx_seen_used: &mut self.tx_seen_used,
                tx_failed: &mut self.tx_failed,
                tx_scratch: &mut self.tx_scratch,
            },
        ))
    }

    fn transmit(&mut self, _timestamp: smoltcp::time::Instant) -> Option<Self::TxToken<'_>> {
        if self.tx_failed {
            return None;
        }
        Some(VirtioTxToken {
            io_base: self.io_base,
            tx_q: self.tx_q,
            bufs: self.bufs,
            tx_seen_used: &mut self.tx_seen_used,
            tx_failed: &mut self.tx_failed,
            tx_scratch: &mut self.tx_scratch,
        })
    }

    fn capabilities(&self) -> smoltcp::phy::DeviceCapabilities {
        let mut caps = smoltcp::phy::DeviceCapabilities::default();
        caps.medium = smoltcp::phy::Medium::Ethernet;
        caps.max_transmission_unit = 1514;
        caps
    }
}

/// Drive a full `smoltcp` ARP + IPv4 + ICMPv4 Echo Request/Reply round-trip over live
/// legacy VirtIO-net RX/TX virtqueues without heap allocation.
///
/// # Safety
/// - `io_base` must be the PCI I/O BAR0 base address with Bus Mastering enabled.
/// - `rx_q`, `tx_q`, and `bufs` must reside in identity-mapped RAM below 4 GiB.
#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub unsafe fn probe_smoltcp_icmp_legacy_io(
    io_base: u16,
    src_ip: [u8; 4],
    gw_ip: [u8; 4],
    rx_q: *mut LegacyVirtQueue,
    tx_q: *mut LegacyVirtQueue,
    bufs: *mut VirtioNetDmaBuffers,
) -> Result<MacAddress, VirtioNetError> {
    if io_base == 0 || (io_base & 0x3) != 0 {
        return Err(VirtioNetError::InvalidIoBase);
    }

    outb(io_base + REG_DEVICE_STATUS, VIRTIO_STATUS_RESET);
    outb(
        io_base + REG_DEVICE_STATUS,
        VIRTIO_STATUS_ACKNOWLEDGE | VIRTIO_STATUS_DRIVER,
    );

    let features = inl(io_base + REG_DEVICE_FEATURES);
    if (features & VIRTIO_NET_F_MAC) == 0 {
        return Err(VirtioNetError::MacNotAdvertised);
    }
    outl(io_base + REG_GUEST_FEATURES, VIRTIO_NET_F_MAC);

    let mut mac = [0u8; 6];
    let mut i = 0usize;
    while i < 6 {
        mac[i] = inb(io_base + REG_NET_MAC + i as u16);
        i += 1;
    }
    let local_mac = MacAddress(mac);
    if !local_mac.is_valid() {
        return Err(VirtioNetError::InvalidMac);
    }

    core::ptr::write_bytes(rx_q as *mut u8, 0, core::mem::size_of::<LegacyVirtQueue>());
    core::ptr::write_bytes(tx_q as *mut u8, 0, core::mem::size_of::<LegacyVirtQueue>());
    core::ptr::write_bytes(
        bufs as *mut u8,
        0,
        core::mem::size_of::<VirtioNetDmaBuffers>(),
    );

    outw(io_base + REG_QUEUE_SELECT, 0);
    let rx_sz = inw(io_base + REG_QUEUE_SIZE);
    if rx_sz as usize != LEGACY_QUEUE_SIZE {
        return Err(VirtioNetError::UnsupportedQueueSize(rx_sz));
    }
    outl(io_base + REG_QUEUE_ADDR, ((rx_q as u64) >> 12) as u32);

    outw(io_base + REG_QUEUE_SELECT, 1);
    let tx_sz = inw(io_base + REG_QUEUE_SIZE);
    if tx_sz as usize != LEGACY_QUEUE_SIZE {
        return Err(VirtioNetError::UnsupportedQueueSize(tx_sz));
    }
    outl(io_base + REG_QUEUE_ADDR, ((tx_q as u64) >> 12) as u32);

    let rx_buf_ptr = addr_of_mut!((*bufs).rx_buf[0]);
    post_desc(rx_q, 0, rx_buf_ptr as u64, 1600, VRING_DESC_F_WRITE);

    outb(
        io_base + REG_DEVICE_STATUS,
        VIRTIO_STATUS_ACKNOWLEDGE | VIRTIO_STATUS_DRIVER | VIRTIO_STATUS_DRIVER_OK,
    );
    outw(io_base + REG_QUEUE_NOTIFY, 0);

    let mut dev = VirtioNetDevice {
        io_base,
        rx_q,
        tx_q,
        bufs,
        rx_seen_used: 0,
        tx_seen_used: 0,
        tx_failed: false,
        rx_scratch: [0u8; 1600],
        tx_scratch: [0u8; 1600],
    };

    let cfg = smoltcp::iface::Config::new(smoltcp::wire::HardwareAddress::Ethernet(
        smoltcp::wire::EthernetAddress(local_mac.0),
    ));
    let mut now_ms = 0i64;
    let mut iface =
        smoltcp::iface::Interface::new(cfg, &mut dev, smoltcp::time::Instant::from_millis(now_ms));
    let src_v4 = smoltcp::wire::Ipv4Address::new(src_ip[0], src_ip[1], src_ip[2], src_ip[3]);
    let gw_v4 = smoltcp::wire::Ipv4Address::new(gw_ip[0], gw_ip[1], gw_ip[2], gw_ip[3]);
    iface.update_ip_addrs(|addrs| {
        let _ = addrs.push(smoltcp::wire::IpCidr::new(
            smoltcp::wire::IpAddress::Ipv4(src_v4),
            24,
        ));
    });
    let _ = iface.routes_mut().add_default_ipv4_route(gw_v4);

    let mut rx_meta = [smoltcp::socket::icmp::PacketMetadata::EMPTY; 4];
    let mut rx_data = [0u8; 256];
    let mut tx_meta = [smoltcp::socket::icmp::PacketMetadata::EMPTY; 4];
    let mut tx_data = [0u8; 256];
    let mut icmp_socket = smoltcp::socket::icmp::Socket::new(
        smoltcp::socket::icmp::PacketBuffer::new(&mut rx_meta[..], &mut rx_data[..]),
        smoltcp::socket::icmp::PacketBuffer::new(&mut tx_meta[..], &mut tx_data[..]),
    );
    const IDENT: u16 = 0x5678;
    const SEQ: u16 = 1;
    let _ = icmp_socket.bind(smoltcp::socket::icmp::Endpoint::Ident(IDENT));

    let mut storage = [smoltcp::iface::SocketStorage::EMPTY; 2];
    let mut sockets = smoltcp::iface::SocketSet::new(&mut storage[..]);
    let handle = sockets.add(icmp_socket);

    let mut sent = false;
    let mut tick = 0u32;
    while tick < 5_000 {
        let now = smoltcp::time::Instant::from_millis(now_ms);
        let _ = iface.poll(now, &mut dev, &mut sockets);
        if dev.tx_failed {
            return Err(VirtioNetError::TxTimeout);
        }

        let sock = sockets.get_mut::<smoltcp::socket::icmp::Socket>(handle);
        if !sent && sock.can_send() {
            let repr = smoltcp::wire::Icmpv4Repr::EchoRequest {
                ident: IDENT,
                seq_no: SEQ,
                data: b"ZERO-SMOLTCP",
            };
            let dst = smoltcp::wire::IpAddress::Ipv4(gw_v4);
            if let Ok(payload) = sock.send(repr.buffer_len(), dst) {
                let mut pkt = smoltcp::wire::Icmpv4Packet::new_unchecked(payload);
                repr.emit(&mut pkt, &smoltcp::phy::ChecksumCapabilities::default());
                sent = true;
            }
        }
        if sent && sock.can_recv() {
            if let Ok((data, _from)) = sock.recv() {
                if let Ok(pkt) = smoltcp::wire::Icmpv4Packet::new_checked(data) {
                    if pkt.msg_type() == smoltcp::wire::Icmpv4Message::EchoReply
                        && pkt.echo_ident() == IDENT
                        && pkt.echo_seq_no() == SEQ
                    {
                        return Ok(local_mac);
                    }
                }
            }
        }

        let mut pause = 0u32;
        while pause < 20_000 {
            core::hint::spin_loop();
            pause += 1;
        }
        now_ms = now_ms.wrapping_add(10);
        tick += 1;
    }

    Err(VirtioNetError::IcmpTimeout)
}

/// Acquire a dynamic IPv4 lease via `smoltcp`'s `dhcpv4::Socket` over live legacy
/// VirtIO-net RX/TX virtqueues without heap allocation.
/// Returns `(local_mac, leased_ip, default_gateway_ip)`.
///
/// # Safety
/// - `io_base` must be the PCI I/O BAR0 base address with Bus Mastering enabled.
/// - `rx_q`, `tx_q`, and `bufs` must reside in identity-mapped RAM below 4 GiB.
#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub unsafe fn probe_smoltcp_dhcp_legacy_io(
    io_base: u16,
    rx_q: *mut LegacyVirtQueue,
    tx_q: *mut LegacyVirtQueue,
    bufs: *mut VirtioNetDmaBuffers,
) -> Result<(MacAddress, [u8; 4], [u8; 4]), VirtioNetError> {
    if io_base == 0 || (io_base & 0x3) != 0 {
        return Err(VirtioNetError::InvalidIoBase);
    }

    outb(io_base + REG_DEVICE_STATUS, VIRTIO_STATUS_RESET);
    outb(
        io_base + REG_DEVICE_STATUS,
        VIRTIO_STATUS_ACKNOWLEDGE | VIRTIO_STATUS_DRIVER,
    );

    let features = inl(io_base + REG_DEVICE_FEATURES);
    if (features & VIRTIO_NET_F_MAC) == 0 {
        return Err(VirtioNetError::MacNotAdvertised);
    }
    outl(io_base + REG_GUEST_FEATURES, VIRTIO_NET_F_MAC);

    let mut mac = [0u8; 6];
    let mut i = 0usize;
    while i < 6 {
        mac[i] = inb(io_base + REG_NET_MAC + i as u16);
        i += 1;
    }
    let local_mac = MacAddress(mac);
    if !local_mac.is_valid() {
        return Err(VirtioNetError::InvalidMac);
    }

    core::ptr::write_bytes(rx_q as *mut u8, 0, core::mem::size_of::<LegacyVirtQueue>());
    core::ptr::write_bytes(tx_q as *mut u8, 0, core::mem::size_of::<LegacyVirtQueue>());
    core::ptr::write_bytes(
        bufs as *mut u8,
        0,
        core::mem::size_of::<VirtioNetDmaBuffers>(),
    );

    outw(io_base + REG_QUEUE_SELECT, 0);
    let rx_sz = inw(io_base + REG_QUEUE_SIZE);
    if rx_sz as usize != LEGACY_QUEUE_SIZE {
        return Err(VirtioNetError::UnsupportedQueueSize(rx_sz));
    }
    outl(io_base + REG_QUEUE_ADDR, ((rx_q as u64) >> 12) as u32);

    outw(io_base + REG_QUEUE_SELECT, 1);
    let tx_sz = inw(io_base + REG_QUEUE_SIZE);
    if tx_sz as usize != LEGACY_QUEUE_SIZE {
        return Err(VirtioNetError::UnsupportedQueueSize(tx_sz));
    }
    outl(io_base + REG_QUEUE_ADDR, ((tx_q as u64) >> 12) as u32);

    let rx_buf_ptr = addr_of_mut!((*bufs).rx_buf[0]);
    post_desc(rx_q, 0, rx_buf_ptr as u64, 1600, VRING_DESC_F_WRITE);

    outb(
        io_base + REG_DEVICE_STATUS,
        VIRTIO_STATUS_ACKNOWLEDGE | VIRTIO_STATUS_DRIVER | VIRTIO_STATUS_DRIVER_OK,
    );
    outw(io_base + REG_QUEUE_NOTIFY, 0);

    let mut dev = VirtioNetDevice {
        io_base,
        rx_q,
        tx_q,
        bufs,
        rx_seen_used: 0,
        tx_seen_used: 0,
        tx_failed: false,
        rx_scratch: [0u8; 1600],
        tx_scratch: [0u8; 1600],
    };

    let cfg = smoltcp::iface::Config::new(smoltcp::wire::HardwareAddress::Ethernet(
        smoltcp::wire::EthernetAddress(local_mac.0),
    ));
    let mut now_ms = 0i64;
    let mut iface =
        smoltcp::iface::Interface::new(cfg, &mut dev, smoltcp::time::Instant::from_millis(now_ms));

    let dhcp_socket = smoltcp::socket::dhcpv4::Socket::new();
    let mut storage = [smoltcp::iface::SocketStorage::EMPTY; 2];
    let mut sockets = smoltcp::iface::SocketSet::new(&mut storage[..]);
    let handle = sockets.add(dhcp_socket);

    let mut tick = 0u32;
    while tick < 5_000 {
        let now = smoltcp::time::Instant::from_millis(now_ms);
        let _ = iface.poll(now, &mut dev, &mut sockets);
        if dev.tx_failed {
            return Err(VirtioNetError::TxTimeout);
        }

        if let Some(smoltcp::socket::dhcpv4::Event::Configured(config)) = sockets
            .get_mut::<smoltcp::socket::dhcpv4::Socket>(handle)
            .poll()
        {
            let ip = config.address.address().octets();
            let gw = config.router.map(|r| r.octets()).unwrap_or([0; 4]);
            return Ok((local_mac, ip, gw));
        }

        let mut pause = 0u32;
        while pause < 20_000 {
            core::hint::spin_loop();
            pause += 1;
        }
        now_ms = now_ms.wrapping_add(20);
        tick += 1;
    }

    Err(VirtioNetError::DhcpTimeout)
}

/// Perform a full Layer 4 TCP 3-way handshake and echo round-trip (`b"ZERO-TCP-OK"`)
/// via `smoltcp::socket::tcp::Socket` over live legacy VirtIO-net RX/TX virtqueues.
///
/// # Safety
/// - `io_base` must be the PCI I/O BAR0 base address with Bus Mastering enabled.
/// - `rx_q`, `tx_q`, and `bufs` must reside in identity-mapped RAM below 4 GiB.
#[cfg(all(target_arch = "x86_64", target_os = "none"))]
#[allow(clippy::too_many_arguments)]
pub unsafe fn probe_smoltcp_tcp_echo_legacy_io(
    io_base: u16,
    src_ip: [u8; 4],
    gw_ip: [u8; 4],
    dst_ip: [u8; 4],
    dst_port: u16,
    rx_q: *mut LegacyVirtQueue,
    tx_q: *mut LegacyVirtQueue,
    bufs: *mut VirtioNetDmaBuffers,
) -> Result<MacAddress, VirtioNetError> {
    if io_base == 0 || (io_base & 0x3) != 0 {
        return Err(VirtioNetError::InvalidIoBase);
    }

    outb(io_base + REG_DEVICE_STATUS, VIRTIO_STATUS_RESET);
    outb(
        io_base + REG_DEVICE_STATUS,
        VIRTIO_STATUS_ACKNOWLEDGE | VIRTIO_STATUS_DRIVER,
    );

    let features = inl(io_base + REG_DEVICE_FEATURES);
    if (features & VIRTIO_NET_F_MAC) == 0 {
        return Err(VirtioNetError::MacNotAdvertised);
    }
    outl(io_base + REG_GUEST_FEATURES, VIRTIO_NET_F_MAC);

    let mut mac = [0u8; 6];
    let mut i = 0usize;
    while i < 6 {
        mac[i] = inb(io_base + REG_NET_MAC + i as u16);
        i += 1;
    }
    let local_mac = MacAddress(mac);
    if !local_mac.is_valid() {
        return Err(VirtioNetError::InvalidMac);
    }

    core::ptr::write_bytes(rx_q as *mut u8, 0, core::mem::size_of::<LegacyVirtQueue>());
    core::ptr::write_bytes(tx_q as *mut u8, 0, core::mem::size_of::<LegacyVirtQueue>());
    core::ptr::write_bytes(
        bufs as *mut u8,
        0,
        core::mem::size_of::<VirtioNetDmaBuffers>(),
    );

    outw(io_base + REG_QUEUE_SELECT, 0);
    let rx_sz = inw(io_base + REG_QUEUE_SIZE);
    if rx_sz as usize != LEGACY_QUEUE_SIZE {
        return Err(VirtioNetError::UnsupportedQueueSize(rx_sz));
    }
    outl(io_base + REG_QUEUE_ADDR, ((rx_q as u64) >> 12) as u32);

    outw(io_base + REG_QUEUE_SELECT, 1);
    let tx_sz = inw(io_base + REG_QUEUE_SIZE);
    if tx_sz as usize != LEGACY_QUEUE_SIZE {
        return Err(VirtioNetError::UnsupportedQueueSize(tx_sz));
    }
    outl(io_base + REG_QUEUE_ADDR, ((tx_q as u64) >> 12) as u32);

    let rx_buf_ptr = addr_of_mut!((*bufs).rx_buf[0]);
    post_desc(rx_q, 0, rx_buf_ptr as u64, 1600, VRING_DESC_F_WRITE);

    outb(
        io_base + REG_DEVICE_STATUS,
        VIRTIO_STATUS_ACKNOWLEDGE | VIRTIO_STATUS_DRIVER | VIRTIO_STATUS_DRIVER_OK,
    );
    outw(io_base + REG_QUEUE_NOTIFY, 0);

    let mut dev = VirtioNetDevice {
        io_base,
        rx_q,
        tx_q,
        bufs,
        rx_seen_used: 0,
        tx_seen_used: 0,
        tx_failed: false,
        rx_scratch: [0u8; 1600],
        tx_scratch: [0u8; 1600],
    };

    let cfg = smoltcp::iface::Config::new(smoltcp::wire::HardwareAddress::Ethernet(
        smoltcp::wire::EthernetAddress(local_mac.0),
    ));
    let mut now_ms = 0i64;
    let mut iface =
        smoltcp::iface::Interface::new(cfg, &mut dev, smoltcp::time::Instant::from_millis(now_ms));
    let src_v4 = smoltcp::wire::Ipv4Address::new(src_ip[0], src_ip[1], src_ip[2], src_ip[3]);
    let gw_v4 = smoltcp::wire::Ipv4Address::new(gw_ip[0], gw_ip[1], gw_ip[2], gw_ip[3]);
    let dst_v4 = smoltcp::wire::Ipv4Address::new(dst_ip[0], dst_ip[1], dst_ip[2], dst_ip[3]);
    iface.update_ip_addrs(|addrs| {
        let _ = addrs.push(smoltcp::wire::IpCidr::new(
            smoltcp::wire::IpAddress::Ipv4(src_v4),
            24,
        ));
    });
    let _ = iface.routes_mut().add_default_ipv4_route(gw_v4);

    let mut rx_data = [0u8; 512];
    let mut tx_data = [0u8; 512];
    let mut tcp_socket = smoltcp::socket::tcp::Socket::new(
        smoltcp::socket::tcp::SocketBuffer::new(&mut rx_data[..]),
        smoltcp::socket::tcp::SocketBuffer::new(&mut tx_data[..]),
    );
    let _ = tcp_socket.connect(
        iface.context(),
        (smoltcp::wire::IpAddress::Ipv4(dst_v4), dst_port),
        49152,
    );

    let mut storage = [smoltcp::iface::SocketStorage::EMPTY; 2];
    let mut sockets = smoltcp::iface::SocketSet::new(&mut storage[..]);
    let handle = sockets.add(tcp_socket);

    const PAYLOAD: &[u8] = b"ZERO-TCP-OK";
    let mut sent = false;
    let mut recv_buf = [0u8; 11];
    let mut recv_len = 0usize;

    let mut tick = 0u32;
    while tick < 5_000 {
        let now = smoltcp::time::Instant::from_millis(now_ms);
        let _ = iface.poll(now, &mut dev, &mut sockets);
        if dev.tx_failed {
            return Err(VirtioNetError::TxTimeout);
        }

        let sock = sockets.get_mut::<smoltcp::socket::tcp::Socket>(handle);
        if !sent && sock.may_send() {
            if let Ok(n) = sock.send_slice(PAYLOAD) {
                if n == PAYLOAD.len() {
                    sent = true;
                }
            }
        }
        if sent && sock.may_recv() {
            if let Ok(n) = sock.recv_slice(&mut recv_buf[recv_len..]) {
                recv_len += n;
                if recv_len == PAYLOAD.len() {
                    sock.close();
                    let _ = iface.poll(now, &mut dev, &mut sockets);
                    if dev.tx_failed {
                        return Err(VirtioNetError::TxTimeout);
                    }
                    if recv_buf == PAYLOAD {
                        return Ok(local_mac);
                    }
                    return Err(VirtioNetError::TcpTimeout);
                }
            }
        }

        let mut pause = 0u32;
        while pause < 20_000 {
            core::hint::spin_loop();
            pause += 1;
        }
        now_ms = now_ms.wrapping_add(10);
        tick += 1;
    }

    Err(VirtioNetError::TcpTimeout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_only_legacy_virtio_net_driver_id() {
        assert!(is_virtio_net_id(0x1AF4, 0x1000));
        assert!(!is_virtio_net_id(0x1AF4, 0x1041));
        assert!(!is_virtio_net_id(0x1AF4, 0x1001));
        assert!(!is_virtio_net_id(0x8086, 0x1000));
    }

    #[test]
    fn validates_mac_addresses() {
        assert!(MacAddress([0x52, 0x54, 0x00, 0x12, 0x34, 0x56]).is_valid());
        assert!(!MacAddress([0x00; 6]).is_valid());
        assert!(!MacAddress([0xFF; 6]).is_valid());
    }

    #[test]
    fn arp_request_and_reply_roundtrip() {
        let src_mac = [0x52, 0x54, 0x00, 0x12, 0x34, 0x56];
        let gw_mac = [0x52, 0x55, 0x0A, 0x00, 0x02, 0x02];
        let req = build_arp_request(src_mac, [10, 0, 2, 15], [10, 0, 2, 2]);
        assert_eq!(&req[0..6], &[0xFF; 6]);
        assert_eq!(&req[6..12], &src_mac);
        assert_eq!(&req[12..14], &[0x08, 0x06]);
        assert_eq!(&req[20..22], &[0x00, 0x01]); // request
        assert_eq!(&req[28..32], &[10, 0, 2, 15]);
        assert_eq!(&req[38..42], &[10, 0, 2, 2]);
        assert_eq!(parse_arp_reply(&req, [10, 0, 2, 2]), None);

        let mut reply = req;
        reply[0..6].copy_from_slice(&src_mac);
        reply[6..12].copy_from_slice(&gw_mac);
        reply[20..22].copy_from_slice(&[0x00, 0x02]); // reply
        reply[22..28].copy_from_slice(&gw_mac);
        reply[28..32].copy_from_slice(&[10, 0, 2, 2]);
        reply[32..38].copy_from_slice(&src_mac);
        reply[38..42].copy_from_slice(&[10, 0, 2, 15]);

        assert_eq!(
            parse_arp_reply(&reply, [10, 0, 2, 2]),
            Some(MacAddress(gw_mac))
        );
        assert_eq!(parse_arp_reply(&reply, [10, 0, 2, 3]), None);
        assert_eq!(parse_arp_reply(&reply[..20], [10, 0, 2, 2]), None);
    }

    #[test]
    fn icmp_echo_request_and_reply_roundtrip() {
        let src_mac = [0x52, 0x54, 0x00, 0x12, 0x34, 0x56];
        let gw_mac = [0x52, 0x55, 0x0A, 0x00, 0x02, 0x02];
        let req =
            build_icmp_echo_request(src_mac, gw_mac, [10, 0, 2, 15], [10, 0, 2, 2], 0x1234, 1);
        // Checksums over completed IPv4 and ICMP headers must verify to 0.
        assert_eq!(internet_checksum(&req[14..34]), 0);
        assert_eq!(internet_checksum(&req[34..60]), 0);
        assert!(!parse_icmp_echo_reply(&req, [10, 0, 2, 2], 0x1234, 1));

        let mut reply = req;
        reply[0..6].copy_from_slice(&src_mac);
        reply[6..12].copy_from_slice(&gw_mac);
        reply[26..30].copy_from_slice(&[10, 0, 2, 2]);
        reply[30..34].copy_from_slice(&[10, 0, 2, 15]);
        reply[24..26].copy_from_slice(&0u16.to_be_bytes());
        let ip_csum = internet_checksum(&reply[14..34]);
        reply[24..26].copy_from_slice(&ip_csum.to_be_bytes());
        reply[34] = ICMP_TYPE_ECHO_REPLY;
        reply[36..38].copy_from_slice(&0u16.to_be_bytes());
        let icmp_csum = internet_checksum(&reply[34..60]);
        reply[36..38].copy_from_slice(&icmp_csum.to_be_bytes());

        assert!(parse_icmp_echo_reply(&reply, [10, 0, 2, 2], 0x1234, 1));
        assert!(!parse_icmp_echo_reply(&reply, [10, 0, 2, 3], 0x1234, 1));
        assert!(!parse_icmp_echo_reply(&reply, [10, 0, 2, 2], 0x9999, 1));
        assert!(!parse_icmp_echo_reply(&reply, [10, 0, 2, 2], 0x1234, 2));
        assert!(!parse_icmp_echo_reply(
            &reply[..30],
            [10, 0, 2, 2],
            0x1234,
            1
        ));
    }

    #[test]
    fn smoltcp_fixed_phy_initializes_ipv4() {
        let mac = MacAddress([0x52, 0x54, 0x00, 0x12, 0x34, 0x56]);
        assert!(smoltcp_init_ok(mac, [10, 0, 2, 15], [10, 0, 2, 2]));
    }
}
