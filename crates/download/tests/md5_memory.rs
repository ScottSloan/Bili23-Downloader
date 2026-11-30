//! 流式 MD5 的内存占用是常数（ledger 第 7 行：4 GB 文件校验时峰值内存不超过 64 MB）。
//!
//! 用计数分配器测量本进程在校验期间新增的堆内存峰值。CI 上用 256 MiB 的稀疏文件；
//! 4 GiB 的版本标为 `#[ignore]`，本机手动运行：
//! `cargo nextest run -p bili23-download --release --run-ignored only -E 'test(md5_4gib)'`

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use bili23_download::integrity::file_md5;
use tokio_util::sync::CancellationToken;

struct Counting;

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

#[allow(unsafe_code)] // 测试专用的计数分配器，直接转给系统分配器
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            let now = CURRENT.fetch_add(layout.size(), Ordering::SeqCst) + layout.size();
            PEAK.fetch_max(now, Ordering::SeqCst);
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        CURRENT.fetch_sub(layout.size(), Ordering::SeqCst);
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn peak_during(len: u64) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.bin");
    std::fs::File::create(&path).unwrap().set_len(len).unwrap();
    let base = CURRENT.load(Ordering::SeqCst);
    PEAK.store(base, Ordering::SeqCst);
    let digest = file_md5(&path, &CancellationToken::new()).unwrap().unwrap();
    assert_eq!(digest.len(), 32);
    PEAK.load(Ordering::SeqCst) - base
}

#[test]
fn md5_memory_is_constant() {
    let extra = peak_during(256 * 1024 * 1024);
    assert!(
        extra <= 8 * 1024 * 1024,
        "校验 256 MiB 时堆内存新增 {extra} 字节"
    );
}

#[test]
#[ignore = "本机手动运行：读 4 GiB 稀疏文件"]
fn md5_4gib() {
    let extra = peak_during(4 * 1024 * 1024 * 1024);
    println!("校验 4 GiB 时堆内存新增峰值 {} KiB", extra / 1024);
    assert!(extra <= 64 * 1024 * 1024);
}
