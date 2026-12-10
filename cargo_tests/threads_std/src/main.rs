//! Threads, thread-locals and atomics through the standard library. Each check prints `ok <name>`; a failed
//! check prints `FAILED <name>` and the program exits with 1.
#![feature(thread_local)]
use std::cell::Cell;
use std::sync::atomic::{
    AtomicBool, AtomicPtr, AtomicU16, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering,
};
use std::sync::{mpsc, Arc, Barrier, Condvar, Mutex, Once, RwLock};
use std::thread;

const THREADS: usize = 8;
const ROUNDS: usize = 20_000;

#[thread_local]
static mut RAW_LOCAL: usize = 5;
thread_local! {
    static CELL_LOCAL: Cell<usize> = const { Cell::new(11) };
    static LAZY_LOCAL: Cell<usize> = Cell::new(std::hint::black_box(13));
}

fn raw_local() -> usize {
    unsafe { *std::ptr::addr_of!(RAW_LOCAL) }
}
fn set_raw_local(value: usize) {
    unsafe { *std::ptr::addr_of_mut!(RAW_LOCAL) = value }
}

fn report(name: &str, good: bool, failed: &mut bool) {
    if good {
        println!("ok {name}");
    } else {
        println!("FAILED {name}");
        *failed = true;
    }
}

/// Every thread sees the initial values, then only its own writes; the main thread's values survive.
fn thread_locals() -> bool {
    set_raw_local(1000);
    CELL_LOCAL.set(2000);
    LAZY_LOCAL.set(3000);
    let barrier = Arc::new(Barrier::new(THREADS));
    let handles: Vec<_> = (1..=THREADS)
        .map(|id| {
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                let fresh = raw_local() == 5 && CELL_LOCAL.get() == 11 && LAZY_LOCAL.get() == 13;
                barrier.wait();
                set_raw_local(id);
                CELL_LOCAL.set(id * 10);
                LAZY_LOCAL.set(id * 100);
                let mut kept = true;
                for _ in 0..200 {
                    thread::yield_now();
                    kept &= raw_local() == id && CELL_LOCAL.get() == id * 10 && LAZY_LOCAL.get() == id * 100;
                }
                fresh && kept
            })
        })
        .collect();
    let all = handles.into_iter().all(|handle| handle.join().unwrap());
    all && raw_local() == 1000 && CELL_LOCAL.get() == 2000 && LAZY_LOCAL.get() == 3000
}

fn spawned<F: Fn(usize) + Send + Sync + 'static>(work: F) {
    let work = Arc::new(work);
    let handles: Vec<_> = (0..THREADS)
        .map(|id| {
            let work = Arc::clone(&work);
            thread::spawn(move || work(id))
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
}

macro_rules! counted {
    ($atomic:ty, $int:ty) => {{
        let added = Arc::new(<$atomic>::new(0));
        let swapped = Arc::new(<$atomic>::new(0));
        let (a, s) = (Arc::clone(&added), Arc::clone(&swapped));
        spawned(move |_| {
            for _ in 0..ROUNDS {
                a.fetch_add(1, Ordering::SeqCst);
                let mut seen = s.load(Ordering::SeqCst);
                loop {
                    match s.compare_exchange(seen, seen.wrapping_add(1), Ordering::SeqCst, Ordering::SeqCst) {
                        Ok(_) => break,
                        Err(now) => seen = now,
                    }
                }
            }
        });
        let want = (THREADS * ROUNDS) as $int;
        added.load(Ordering::SeqCst) == want && swapped.load(Ordering::SeqCst) == want
    }};
}

/// A lock made of one atomic flag guards a plain counter; a lost update shows as a short total.
fn flag_lock(by_swap: bool) -> bool {
    struct Shared(std::cell::UnsafeCell<usize>);
    unsafe impl Sync for Shared {}
    let flag = Arc::new(AtomicBool::new(false));
    let total = Arc::new(Shared(std::cell::UnsafeCell::new(0)));
    let (f, t) = (Arc::clone(&flag), Arc::clone(&total));
    spawned(move |_| {
        for _ in 0..ROUNDS {
            if by_swap {
                while f.swap(true, Ordering::Acquire) {
                    std::hint::spin_loop();
                }
            } else {
                while f.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
                    std::hint::spin_loop();
                }
            }
            unsafe { *t.0.get() += 1 };
            f.store(false, Ordering::Release);
        }
    });
    unsafe { *total.0.get() == THREADS * ROUNDS }
}

/// Two threads each store to their own flag and then read the other's. With sequentially consistent stores
/// at least one of them must see the other's store.
fn store_buffering() -> bool {
    let x = Arc::new(AtomicUsize::new(0));
    let y = Arc::new(AtomicUsize::new(0));
    let start = Arc::new(Barrier::new(2));
    for _ in 0..ROUNDS {
        x.store(0, Ordering::SeqCst);
        y.store(0, Ordering::SeqCst);
        let (x1, y1, s1) = (Arc::clone(&x), Arc::clone(&y), Arc::clone(&start));
        let (x2, y2, s2) = (Arc::clone(&x), Arc::clone(&y), Arc::clone(&start));
        let one = thread::spawn(move || {
            s1.wait();
            x1.store(1, Ordering::SeqCst);
            y1.load(Ordering::SeqCst)
        });
        let two = thread::spawn(move || {
            s2.wait();
            y2.store(1, Ordering::SeqCst);
            x2.load(Ordering::SeqCst)
        });
        if one.join().unwrap() == 0 && two.join().unwrap() == 0 {
            return false;
        }
    }
    true
}

fn pointer_swaps() -> bool {
    let slots: Vec<usize> = (0..THREADS).collect();
    let shared = Arc::new(AtomicPtr::new(std::ptr::null_mut::<usize>()));
    let seen = Arc::new(AtomicUsize::new(0));
    let base = slots.as_ptr() as usize;
    let (p, n) = (Arc::clone(&shared), Arc::clone(&seen));
    spawned(move |id| {
        let mine = (base + id * std::mem::size_of::<usize>()) as *mut usize;
        for _ in 0..ROUNDS {
            let old = p.swap(mine, Ordering::SeqCst);
            if old.is_null() || (old as usize >= base && (old as usize) < base + THREADS * 8) {
                n.fetch_add(1, Ordering::Relaxed);
            }
        }
    });
    seen.load(Ordering::SeqCst) == THREADS * ROUNDS
}

fn mutex_and_condvar() -> bool {
    let total = Arc::new(Mutex::new(0usize));
    let t = Arc::clone(&total);
    spawned(move |_| {
        for _ in 0..ROUNDS {
            *t.lock().unwrap() += 1;
        }
    });
    let pair = Arc::new((Mutex::new(0usize), Condvar::new()));
    let other = Arc::clone(&pair);
    let ponger = thread::spawn(move || {
        let (turn, moved) = &*other;
        for _ in 0..1000 {
            let mut now = moved.wait_while(turn.lock().unwrap(), |now| *now % 2 == 0).unwrap();
            *now += 1;
            moved.notify_one();
        }
    });
    let (turn, moved) = &*pair;
    for _ in 0..1000 {
        let mut now = moved.wait_while(turn.lock().unwrap(), |now| *now % 2 == 1).unwrap();
        *now += 1;
        moved.notify_one();
    }
    ponger.join().unwrap();
    let pinged = *turn.lock().unwrap();
    *total.lock().unwrap() == THREADS * ROUNDS && pinged == 2000
}

fn rwlock_once_channel() -> bool {
    let shared = Arc::new(RwLock::new(0usize));
    let once = Arc::new(Once::new());
    let ran = Arc::new(AtomicUsize::new(0));
    let (sender, receiver) = mpsc::channel::<usize>();
    let sender = Mutex::new(sender);
    let (lock, o, r) = (Arc::clone(&shared), Arc::clone(&once), Arc::clone(&ran));
    spawned(move |id| {
        o.call_once(|| {
            r.fetch_add(1, Ordering::SeqCst);
        });
        let own = sender.lock().unwrap().clone();
        for round in 0..1000 {
            if round % 10 == 0 {
                *lock.write().unwrap() += 1;
            } else {
                let _ = *lock.read().unwrap();
            }
            own.send(id).unwrap();
        }
    });
    let received = receiver.try_iter().count();
    *shared.read().unwrap() == THREADS * 100 && ran.load(Ordering::SeqCst) == 1 && received == THREADS * 1000
}

fn scoped_and_parked() -> bool {
    let mut parts = vec![0usize; THREADS];
    thread::scope(|scope| {
        for (id, part) in parts.iter_mut().enumerate() {
            scope.spawn(move || *part = id + 1);
        }
    });
    let woken = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&woken);
    let sleeper = thread::spawn(move || {
        while !flag.load(Ordering::SeqCst) {
            thread::park();
        }
        7usize
    });
    woken.store(true, Ordering::SeqCst);
    sleeper.thread().unpark();
    parts.iter().sum::<usize>() == THREADS * (THREADS + 1) / 2 && sleeper.join().unwrap() == 7
}

fn main() {
    let mut failed = false;
    report("thread_locals", thread_locals(), &mut failed);
    report("atomic_u8", counted!(AtomicU8, u8), &mut failed);
    report("atomic_u16", counted!(AtomicU16, u16), &mut failed);
    report("atomic_u32", counted!(AtomicU32, u32), &mut failed);
    report("atomic_u64", counted!(AtomicU64, u64), &mut failed);
    report("atomic_usize", counted!(AtomicUsize, usize), &mut failed);
    report("flag_lock_swap", flag_lock(true), &mut failed);
    report("flag_lock_compare_exchange", flag_lock(false), &mut failed);
    report("pointer_swaps", pointer_swaps(), &mut failed);
    report("mutex_and_condvar", mutex_and_condvar(), &mut failed);
    report("rwlock_once_channel", rwlock_once_channel(), &mut failed);
    report("scoped_and_parked", scoped_and_parked(), &mut failed);
    report("store_buffering", store_buffering(), &mut failed);
    std::process::exit(i32::from(failed));
}
