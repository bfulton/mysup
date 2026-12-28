//! Where the core and supdb have their memory from: what is small from the
//! server's allocator, and a large block from the system, which has it back as
//! soon as it is freed.
//!
//! glibc keeps what is freed. Threads allocate from arenas, eight a processor in
//! a server of many sessions, and an arena gives back only what lies free at its
//! end, once that is more than a threshold; which is twice the largest block that
//! the process has freed so far, up to 64 MiB. A transaction of a few ten
//! thousand rows raises it so far that no arena gives back anything any more: a
//! server of 128 sessions held 300 MiB in them, of which 55 were in use.

use std::alloc::{GlobalAlloc, Layout, System};
use std::ptr;

/// From this many bytes on a block is large: what supdb puts a file together
/// from is. It holds all the file's blocks until the keys are written, on a
/// thread that lives as long, and each such thread is given the next arena: a
/// server of 128 sessions kept another 10 to 40 MiB with every table written
/// out, until the kernel killed it at 512. Such a block takes longer to fill
/// than to map.
const LARGE: usize = 64 << 10;

/// What a mapping is aligned to on every machine that supdb runs on.
const PAGE: usize = 4096;

struct Blocks;

#[global_allocator]
static BLOCKS: Blocks = Blocks;

fn large(block: Layout) -> bool {
    block.size() >= LARGE && block.align() <= PAGE
}

/// Zeroed, as the system gives them. Null where it has none to give.
fn map(bytes: usize) -> *mut u8 {
    // SAFETY: a new mapping, where the system finds room for it.
    let at = unsafe {
        libc::mmap(
            ptr::null_mut(),
            bytes,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
            -1,
            0,
        )
    };
    if at == libc::MAP_FAILED {
        ptr::null_mut()
    } else {
        at.cast()
    }
}

// SAFETY: a block is freed and resized with the layout it was made by, which
// says where it came from; and what is mapped is nobody else's.
unsafe impl GlobalAlloc for Blocks {
    unsafe fn alloc(&self, block: Layout) -> *mut u8 {
        if large(block) {
            map(block.size())
        } else {
            System.alloc(block)
        }
    }

    unsafe fn alloc_zeroed(&self, block: Layout) -> *mut u8 {
        if large(block) {
            map(block.size())
        } else {
            System.alloc_zeroed(block)
        }
    }

    unsafe fn dealloc(&self, at: *mut u8, block: Layout) {
        if large(block) {
            libc::munmap(at.cast(), block.size());
        } else {
            System.dealloc(at, block)
        }
    }

    unsafe fn realloc(&self, at: *mut u8, block: Layout, bytes: usize) -> *mut u8 {
        let new = Layout::from_size_align_unchecked(bytes, block.align());
        if !large(block) && !large(new) {
            return System.realloc(at, block, bytes);
        }
        if large(block) && large(new) {
            // The pages move, and nothing in them is copied.
            let to = libc::mremap(at.cast(), block.size(), bytes, libc::MREMAP_MAYMOVE);
            return if to == libc::MAP_FAILED { ptr::null_mut() } else { to.cast() };
        }
        let to = self.alloc(new);
        if !to.is_null() {
            ptr::copy_nonoverlapping(at, to, block.size().min(bytes));
            self.dealloc(at, block);
        }
        to
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether all of these bytes are mapped.
    fn mapped(at: usize, bytes: usize) -> bool {
        let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
        maps.lines().any(|line| {
            let (from, to) = line.split(' ').next().unwrap().split_once('-').unwrap();
            let hex = |s| usize::from_str_radix(s, 16).unwrap();
            hex(from) <= at && at + bytes <= hex(to)
        })
    }

    #[test]
    fn a_large_block_is_the_systems_again_once_it_is_freed() {
        // What the server may have freed before. From then on glibc has a block
        // of up to this size from an arena, and keeps it there.
        let of_the_server = Layout::from_size_align(24 << 20, 8).unwrap();
        // SAFETY: freed as it was made, and not used.
        unsafe { System.dealloc(System.alloc(of_the_server), of_the_server) };
        let gone = || {
            let block = vec![1u8; 8 << 20];
            let at = block.as_ptr() as usize;
            assert!(mapped(at, block.len()));
            drop(block);
            !mapped(at, 8 << 20)
        };
        // Another test may have mapped something there meanwhile, now and then.
        assert!((0..100).any(|_| gone()), "kept");
    }

    #[test]
    fn a_block_of_a_file_supdb_writes_is_large() {
        let bytes = crate::store::fixed_options().segment.block_size;
        assert!(large(Layout::array::<u8>(bytes).unwrap()), "{bytes}");
    }

    #[test]
    fn a_block_keeps_what_is_in_it_as_it_grows_and_shrinks() {
        let sizes = [
            1,
            4096,
            LARGE - 1,
            LARGE,
            LARGE + 1,
            3 * LARGE + 77,
            40 * LARGE,
            LARGE,
            LARGE - 1,
            LARGE + 4096,
            100,
            2 * LARGE,
            0,
        ];
        let byte = |i: usize| (i * 7 + i / 4096) as u8;
        let mut block: Vec<u8> = Vec::new();
        for n in sizes {
            block.truncate(n);
            block.shrink_to_fit();
            block.reserve_exact(n - block.len());
            assert_eq!(block.capacity(), n);
            block.extend((block.len()..n).map(byte));
            assert!(block.iter().enumerate().all(|(i, b)| *b == byte(i)), "{n}");
        }
    }

    /// In a process of its own: what other tests map meanwhile counts too.
    #[test]
    fn a_block_that_crosses_the_line_leaves_nothing_behind() {
        const ALONE: &str = "MYSUP_TEST_ALONE";
        if std::env::var_os(ALONE).is_none() {
            let name = "blocks::tests::a_block_that_crosses_the_line_leaves_nothing_behind";
            let mut test = std::process::Command::new(std::env::current_exe().unwrap());
            let run = test.args(["--exact", name]).env(ALONE, "1").output().unwrap();
            let said = String::from_utf8_lossy(&run.stdout);
            assert!(run.status.success() && said.contains("1 passed"), "{said}");
            return;
        }
        let held = || -> usize {
            let pages = std::fs::read_to_string("/proc/self/statm").unwrap();
            pages.split(' ').next().unwrap().parse::<usize>().unwrap() * PAGE
        };
        let before = held();
        for _ in 0..(200 << 20) / LARGE {
            let mut block: Vec<u8> = Vec::with_capacity(LARGE - 1);
            block.reserve_exact(LARGE);
            block.shrink_to(LARGE - 1);
        }
        // Left there, either half would be 200 MiB.
        let more = held().saturating_sub(before);
        assert!(more < 20 << 20, "{} MiB more", more >> 20);
    }

    #[test]
    fn a_block_is_aligned_and_zeroed_as_asked() {
        for bytes in [100, LARGE, LARGE + 1] {
            for align in [1, 8, 64, PAGE, 2 * PAGE, 1 << 20] {
                let block = Layout::from_size_align(bytes, align).unwrap();
                // Freed with something in it, to be found by who has it next.
                for _ in 0..3 {
                    // SAFETY: written within its size, and freed as made.
                    unsafe {
                        let at = std::alloc::alloc_zeroed(block);
                        assert_eq!(at as usize % align, 0, "{block:?}");
                        let all = std::slice::from_raw_parts_mut(at, bytes);
                        assert!(all.iter().all(|b| *b == 0), "{block:?}");
                        all.fill(1);
                        std::alloc::dealloc(at, block);
                    }
                }
            }
        }
    }
}
