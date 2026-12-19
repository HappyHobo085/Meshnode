mod common;

use common::{AcceptAll, node, store};
use mesh_hlc::ManualClock;
use mesh_proto::{NodeId, SignedOp, VersionVector};
use mesh_store::{RegEntry, SETTLE_MS, Store, SyncItem, TOMBSTONE_TTL_MS};
use proptest::prelude::*;
use proptest::sample::Index;
use proptest::test_runner::TestRunner;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

const T0: u64 = 1_700_000_000_000;
const NSS: [&str; 2] = ["a", "ab"];
const KEYS: [&str; 4] = ["k", "k2", "kk", "l"];
const SETS: [&str; 2] = ["m", "mm"];
const MEMBERS: [&[u8]; 3] = [b"x", b"xy", b"y"];
const READER_BASE: u8 = 100;
const MAX_ACTIONS: usize = 16;
const MAX_ROUNDS: usize = 32;

type S = Store<ManualClock>;

fn cases() -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(256)
}

#[derive(Clone, Debug)]
enum Write {
    Set,
    Delete,
    Ordered { order: u8, tomb: bool },
    Add { set: usize, member: usize },
}

#[derive(Clone, Debug)]
struct Action {
    writer: usize,
    ns: usize,
    key: usize,
    write: Write,
    tick: u64,
}

fn write_strategy() -> impl Strategy<Value = Write> {
    prop_oneof![
        3 => Just(Write::Set),
        1 => Just(Write::Delete),
        2 => (0u8..4, any::<bool>()).prop_map(|(order, tomb)| Write::Ordered { order, tomb }),
        2 => (0..SETS.len(), 0..MEMBERS.len()).prop_map(|(set, member)| Write::Add { set, member }),
    ]
}

fn action_strategy(writers: usize) -> impl Strategy<Value = Action> {
    (
        0..writers,
        0..NSS.len(),
        0..KEYS.len(),
        write_strategy(),
        prop_oneof![3 => Just(0u64), 1 => 1u64..3],
    )
        .prop_map(|(writer, ns, key, write, tick)| Action {
            writer,
            ns,
            key,
            write,
            tick,
        })
}

fn offsets_strategy(writers: usize) -> impl Strategy<Value = Vec<u64>> {
    prop::collection::vec(prop::sample::select(vec![0u64, 0, 1, 2, 700]), writers)
}

fn script_strategy(
    writers: std::ops::RangeInclusive<usize>,
) -> impl Strategy<Value = (Vec<u64>, Vec<Action>)> {
    writers.prop_flat_map(|n| {
        (
            offsets_strategy(n),
            prop::collection::vec(action_strategy(n), 1..=MAX_ACTIONS),
        )
    })
}

struct Writers {
    stores: Vec<S>,
    clocks: Vec<ManualClock>,
}

impl Writers {
    fn new(dir: &Path, offsets: &[u64]) -> Self {
        let clocks: Vec<ManualClock> = offsets.iter().map(|o| ManualClock::new(T0 + o)).collect();
        let stores = clocks
            .iter()
            .enumerate()
            .map(|(i, c)| store(dir, i as u8 + 1, c))
            .collect();
        Writers { stores, clocks }
    }

    fn run(&self, script: &[Action], first: usize) -> Vec<SignedOp> {
        script
            .iter()
            .enumerate()
            .map(|(i, a)| {
                self.clocks[a.writer].advance(a.tick);
                let w = &self.stores[a.writer];
                let (ns, key) = (NSS[a.ns], KEYS[a.key]);
                let value = format!("w{}#{}", a.writer + 1, first + i).into_bytes();
                match a.write {
                    Write::Set => w.set(ns, key, &value),
                    Write::Delete => w.delete(ns, key),
                    Write::Ordered { order, tomb } => {
                        w.set_ordered(ns, key, &[order], (!tomb).then_some(value.as_slice()))
                    }
                    Write::Add { set, member } => w.set_add(ns, SETS[set], MEMBERS[member]),
                }
                .expect("local write")
            })
            .collect()
    }
}

fn run_writers(dir: &Path, offsets: &[u64], script: &[Action]) -> Vec<SignedOp> {
    Writers::new(dir, offsets).run(script, 0)
}

fn in_order(ops: &[SignedOp]) -> Vec<SignedOp> {
    let mut v = ops.to_vec();
    v.sort_by_key(|o| (o.body.origin, o.body.seq));
    v
}

#[derive(Clone, Debug)]
enum Step {
    Op(usize),
    Pull {
        peer: usize,
        limit: usize,
        batch: bool,
    },
    Compact,
    Remove(usize),
    Gc,
}

struct ScheduleSpec {
    subset: bool,
    pulls: std::ops::RangeInclusive<usize>,
    compacts: std::ops::RangeInclusive<usize>,
    removals: usize,
    gcs: std::ops::RangeInclusive<usize>,
}

fn schedule_strategy(n_ops: usize, spec: ScheduleSpec) -> impl Strategy<Value = Vec<Step>> {
    let perm = Just((0..n_ops).collect::<Vec<_>>()).prop_shuffle();
    let keep = any::<Index>();
    let dups = prop::collection::vec((0..n_ops, any::<Index>()), 0..=n_ops / 5);
    let pulls = prop::collection::vec(
        (0usize..3, 1usize..8, any::<bool>(), any::<Index>()),
        spec.pulls,
    );
    let compacts = prop::collection::vec(any::<Index>(), spec.compacts);
    let removals = prop::collection::vec(any::<Index>(), spec.removals);
    let gcs = prop::collection::vec(any::<Index>(), spec.gcs);
    let subset = spec.subset;
    (perm, keep, dups, pulls, compacts, removals, gcs).prop_map(
        move |(perm, keep, dups, pulls, compacts, removals, gcs)| {
            let mut perm = perm;
            if subset {
                perm.truncate(keep.index(n_ops + 1));
            }
            let mut steps: Vec<Step> = perm.into_iter().map(Step::Op).collect();
            for (i, at) in dups {
                let at = at.index(steps.len() + 1);
                steps.insert(at, Step::Op(i));
            }
            for (peer, limit, batch, at) in pulls {
                let at = at.index(steps.len() + 1);
                steps.insert(at, Step::Pull { peer, limit, batch });
            }
            for at in compacts {
                let at = at.index(steps.len() + 1);
                steps.insert(at, Step::Compact);
            }
            for (i, at) in removals.into_iter().enumerate() {
                let at = at.index(steps.len() + 1);
                steps.insert(at, Step::Remove(i));
            }
            for at in gcs {
                let at = at.index(steps.len() + 1);
                steps.insert(at, Step::Gc);
            }
            steps
        },
    )
}

struct Reader {
    store: S,
    clock: ManualClock,
}

fn readers(dir: &Path, m: usize) -> Vec<Reader> {
    (0..m)
        .map(|i| {
            let clock = ManualClock::new(T0);
            Reader {
                store: store(dir, READER_BASE + i as u8, &clock),
                clock,
            }
        })
        .collect()
}

fn peer_of(r: usize, peer: usize, m: usize) -> usize {
    (r + 1 + peer % (m - 1)) % m
}

fn feed(to: &S, items: Vec<SyncItem>, advertised: &VersionVector, batch: bool) {
    let mut run: Vec<SignedOp> = Vec::new();
    let flush = |run: &mut Vec<SignedOp>| {
        if !run.is_empty() {
            to.apply_batch(std::mem::take(run), &AcceptAll)
                .expect("apply_batch");
        }
    };
    for item in items {
        match item {
            SyncItem::Op(o) if batch => run.push(o),
            SyncItem::Op(o) => {
                to.apply(o, &AcceptAll).expect("apply");
            }
            SyncItem::Covered { origin, upto } => {
                flush(&mut run);
                to.apply_covered(origin, upto, advertised.get(&origin), &AcceptAll)
                    .expect("apply_covered");
            }
        }
    }
    flush(&mut run);
}

fn pull(to: &S, from: &S, limit: usize, batch: bool) -> usize {
    let items = from
        .diff_since(&to.version_vector().expect("vv"), limit)
        .expect("diff_since");
    let n = items.len();
    feed(to, items, &from.version_vector().expect("vv"), batch);
    n
}

fn full_exchange(rs: &[&S]) -> bool {
    let mut settled = false;
    for round in 0..MAX_ROUNDS {
        let mut moved = 0;
        for (i, to) in rs.iter().enumerate() {
            for (j, from) in rs.iter().enumerate() {
                if i != j {
                    moved += pull(to, from, usize::MAX, (i + j + round) % 2 == 0);
                }
            }
        }
        if moved == 0 {
            settled = true;
            break;
        }
    }
    for s in rs {
        s.retry_pending(&AcceptAll).expect("retry_pending");
    }
    settled
}

fn run_schedules(
    rs: &[Reader],
    schedules: &[Vec<Step>],
    ops: &[SignedOp],
    pull_from: &dyn Fn(usize, usize) -> usize,
    remove: &dyn Fn(&S, usize),
) -> usize {
    let mut gcd = 0;
    let longest = schedules.iter().map(Vec::len).max().unwrap_or(0);
    for i in 0..longest {
        for (r, sched) in schedules.iter().enumerate() {
            let Some(step) = sched.get(i) else { continue };
            let me = &rs[r];
            match *step {
                Step::Op(k) => {
                    me.store.apply(ops[k].clone(), &AcceptAll).expect("apply");
                }
                Step::Pull { peer, limit, batch } => {
                    let p = pull_from(r, peer);
                    pull(&me.store, &rs[p].store, limit, batch);
                }
                Step::Compact => {
                    me.clock.advance(SETTLE_MS + 1);
                    me.store.compact().expect("compact");
                }
                Step::Remove(k) => remove(&me.store, k),
                Step::Gc => gcd += me.store.gc().expect("gc"),
            }
        }
    }
    gcd
}

#[derive(Debug, PartialEq, Eq)]
struct Dump {
    entries: Vec<KeyRead>,
    keys: Vec<Vec<String>>,
    members: Vec<Vec<Vec<u8>>>,
    contains: Vec<bool>,
    vv: VersionVector,
    pending: u64,
}

#[derive(Debug, PartialEq, Eq)]
struct KeyRead {
    ns: &'static str,
    key: &'static str,
    entry: Option<RegEntry>,
    value: Option<Vec<u8>>,
}

fn dump(s: &S) -> Dump {
    let mut d = Dump {
        entries: Vec::new(),
        keys: Vec::new(),
        members: Vec::new(),
        contains: Vec::new(),
        vv: s.version_vector().expect("vv"),
        pending: s.pending_len().expect("pending_len"),
    };
    for ns in NSS {
        for key in KEYS {
            d.entries.push(KeyRead {
                ns,
                key,
                entry: s.get_entry(ns, key).expect("get_entry"),
                value: s.get(ns, key).expect("get"),
            });
        }
        d.keys
            .push(s.list_keys(ns, "", None, 1000).expect("list_keys"));
        for set in SETS {
            d.members
                .push(s.set_members(ns, set, None, 1000).expect("set_members"));
            for m in MEMBERS {
                d.contains
                    .push(s.set_contains(ns, set, m).expect("set_contains"));
            }
        }
    }
    d
}

fn reference(dir: &Path, ops: &[SignedOp], finish: impl FnOnce(&S)) -> Dump {
    reference_at(dir, T0, ops, finish)
}

fn reference_at(dir: &Path, now: u64, ops: &[SignedOp], finish: impl FnOnce(&S)) -> Dump {
    let clock = ManualClock::new(now);
    let s = store(dir, READER_BASE - 1, &clock);
    for op in in_order(ops) {
        s.apply(op, &AcceptAll).expect("apply");
    }
    finish(&s);
    dump(&s)
}

type ConvergenceCase = (Vec<u64>, Vec<Action>, Vec<Vec<Step>>);

fn convergence_strategy() -> impl Strategy<Value = ConvergenceCase> {
    (script_strategy(2..=5), 2usize..=4).prop_flat_map(|((offsets, script), m)| {
        let n = script.len();
        let one = |subset| {
            schedule_strategy(
                n,
                ScheduleSpec {
                    subset,
                    pulls: 0..=4,
                    compacts: 0..=0,
                    removals: 0,
                    gcs: 0..=0,
                },
            )
        };
        let first = one(false);
        let rest = prop::collection::vec(one(true), m - 1);
        (Just(offsets), Just(script), first, rest).prop_map(|(o, s, first, mut rest)| {
            rest.insert(0, first);
            (o, s, rest)
        })
    })
}

type CompactionCase = (Vec<u64>, Vec<Action>, Vec<Step>, Vec<Step>);

fn compaction_strategy() -> impl Strategy<Value = CompactionCase> {
    script_strategy(2..=5).prop_flat_map(|(offsets, script)| {
        let n = script.len();
        let compacting = schedule_strategy(
            n,
            ScheduleSpec {
                subset: false,
                pulls: 0..=0,
                compacts: 1..=4,
                removals: 0,
                gcs: 0..=0,
            },
        );
        let catching_up = schedule_strategy(
            n,
            ScheduleSpec {
                subset: true,
                pulls: 0..=4,
                compacts: 0..=0,
                removals: 0,
                gcs: 0..=0,
            },
        );
        (Just(offsets), Just(script), compacting, catching_up)
    })
}

type RetractionCase = (Vec<u64>, Vec<Action>, u64, Option<u64>, Vec<Vec<Step>>);

fn retraction_strategy() -> impl Strategy<Value = RetractionCase> {
    script_strategy(2..=4).prop_flat_map(|(offsets, script)| {
        let n = script.len();
        let max_x = script.iter().filter(|a| a.writer == 0).count() as u64;
        let one = |subset| {
            schedule_strategy(
                n,
                ScheduleSpec {
                    subset,
                    pulls: 0..=3,
                    compacts: 0..=0,
                    removals: 2,
                    gcs: 0..=0,
                },
            )
        };
        let cutoffs =
            (0..=max_x).prop_flat_map(move |c| (Just(c), prop::option::of(c + 1..=max_x + 1)));
        (Just(offsets), Just(script), cutoffs, one(false), one(true))
            .prop_map(|(o, s, (c, c2), a, b)| (o, s, c, c2, vec![a, b]))
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases()))]

    #[test]
    fn convergence((offsets, script, schedules) in convergence_strategy()) {
        let dir = tempfile::tempdir().expect("tempdir");
        let ops = run_writers(dir.path(), &offsets, &script);
        let want = reference(dir.path(), &ops, |_| {});
        let rs = readers(dir.path(), schedules.len());
        let m = rs.len();
        let _ = run_schedules(&rs, &schedules, &ops, &|r, p| peer_of(r, p, m), &|_, _| {});
        let stores: Vec<&S> = rs.iter().map(|r| &r.store).collect();
        prop_assert!(full_exchange(&stores), "full exchange did not settle");
        for (i, r) in rs.iter().enumerate() {
            prop_assert_eq!(&dump(&r.store), &want, "reader {}", i);
        }
    }

    #[test]
    fn compaction_invisible((offsets, script, compacting, catching_up) in compaction_strategy()) {
        let dir = tempfile::tempdir().expect("tempdir");
        let ops = run_writers(dir.path(), &offsets, &script);
        let want = reference(dir.path(), &ops, |_| {});
        let rs = readers(dir.path(), 2);
        let _ = run_schedules(&rs, &[compacting, catching_up], &ops, &|_, _| 0, &|_, _| {});
        prop_assert_eq!(&dump(&rs[0].store), &want, "compacting reader");
        let mut settled = false;
        for _ in 0..MAX_ROUNDS {
            if pull(&rs[1].store, &rs[0].store, usize::MAX, false) == 0 {
                settled = true;
                break;
            }
        }
        prop_assert!(settled, "catch-up did not settle");
        rs[1].store.retry_pending(&AcceptAll).expect("retry_pending");
        prop_assert_eq!(&dump(&rs[1].store), &want, "reader caught up from compacted peer");
    }

    #[test]
    fn retraction_deterministic((offsets, script, c, c2, schedules) in retraction_strategy()) {
        let dir = tempfile::tempdir().expect("tempdir");
        let ops = run_writers(dir.path(), &offsets, &script);
        let x: NodeId = node(1);
        let effective = c2.unwrap_or(c).max(c);
        let want = reference(dir.path(), &ops, |s| {
            s.on_removal(x, effective).expect("on_removal");
        });
        let rs = readers(dir.path(), 2);
        let remove = |s: &S, i: usize| {
            let cutoff = match i {
                0 => Some(c),
                _ => c2,
            };
            if let Some(cutoff) = cutoff {
                s.on_removal(x, cutoff).expect("on_removal");
            }
        };
        let _ = run_schedules(&rs, &schedules, &ops, &|r, p| peer_of(r, p, 2), &remove);
        let stores: Vec<&S> = rs.iter().map(|r| &r.store).collect();
        prop_assert!(full_exchange(&stores), "full exchange did not settle");
        for (i, r) in rs.iter().enumerate() {
            prop_assert_eq!(&dump(&r.store), &want, "reader {}", i);
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum SyncMode {
    Never,
    Early,
    Fresh,
}

type GcCase = (
    Vec<u64>,
    Vec<Action>,
    usize,
    Vec<Action>,
    Vec<SyncMode>,
    Vec<Vec<Step>>,
    Vec<Vec<Step>>,
);

fn late_action_strategy() -> impl Strategy<Value = Action> {
    let write = prop_oneof![
        1 => Just(Write::Delete),
        1 => (0u8..4).prop_map(|order| Write::Ordered { order, tomb: true }),
        1 => (0..SETS.len(), 0..MEMBERS.len()).prop_map(|(set, member)| Write::Add { set, member }),
    ];
    (0..NSS.len(), 0..KEYS.len(), write, 0u64..3).prop_map(|(ns, key, write, tick)| Action {
        writer: 0,
        ns,
        key,
        write,
        tick,
    })
}

fn gc_schedule(
    n: usize,
    subset: bool,
    gcs: std::ops::RangeInclusive<usize>,
) -> impl Strategy<Value = Vec<Step>> {
    schedule_strategy(
        n,
        ScheduleSpec {
            subset,
            pulls: 0..=3,
            compacts: 0..=0,
            removals: 0,
            gcs,
        },
    )
}

fn gc_schedules(
    m: usize,
    n: usize,
    gcs: std::ops::RangeInclusive<usize>,
) -> impl Strategy<Value = Vec<Vec<Step>>> {
    (
        gc_schedule(n, false, gcs.clone()),
        prop::collection::vec(gc_schedule(n, true, gcs), m - 1),
    )
        .prop_map(|(first, mut rest)| {
            rest.insert(0, first);
            rest
        })
}

fn gc_strategy() -> impl Strategy<Value = GcCase> {
    let deletes = prop::collection::vec((0..NSS.len(), 0..KEYS.len()), 1..=3);
    (
        script_strategy(2..=4),
        deletes,
        prop::collection::vec(late_action_strategy(), 0..=3),
        2usize..=3,
    )
        .prop_flat_map(|((offsets, mut script), deletes, tail, m)| {
            let n_writers = offsets.len();
            let tail_len = tail.len();
            script.extend(deletes.into_iter().map(|(ns, key)| Action {
                writer: 1,
                ns,
                key,
                write: Write::Delete,
                tick: 1,
            }));
            script.extend(tail);
            let modes = prop::collection::vec(
                prop_oneof![
                    1 => Just(SyncMode::Never),
                    1 => Just(SyncMode::Early),
                    2 => Just(SyncMode::Fresh),
                ],
                m,
            );
            let b = prop::collection::vec(action_strategy(n_writers), 1..=8);
            (Just(offsets), Just(script), 0..=tail_len, b, modes)
        })
        .prop_flat_map(|(offsets, script, late, b, modes)| {
            let m = modes.len();
            let p1 = gc_schedules(m, script.len() - late, 0..=0);
            let p2 = gc_schedules(m, late + b.len(), 1..=3);
            (
                Just(offsets),
                Just(script),
                Just(late),
                Just(b),
                Just(modes),
                p1,
                p2,
            )
        })
}

fn live(mut d: Dump) -> Dump {
    for e in &mut d.entries {
        e.entry = e.entry.take().filter(|x| x.value.is_some());
    }
    d
}

fn gc_case(case: GcCase) -> Result<usize, TestCaseError> {
    let (offsets, script, late, b_script, modes, p1, p2) = case;
    let dir = tempfile::tempdir().expect("tempdir");
    let writers = Writers::new(dir.path(), &offsets);
    let a_ops = writers.run(&script, 0);
    let rs = readers(dir.path(), modes.len());
    let m = rs.len();
    let (on_time, late_ops) = a_ops.split_at(a_ops.len() - late);

    let mut gcd = run_schedules(&rs, &p1, on_time, &|r, p| peer_of(r, p, m), &|_, _| {});
    let stores: Vec<&S> = rs.iter().map(|r| &r.store).collect();
    prop_assert!(full_exchange(&stores), "phase-1 exchange did not settle");
    for (r, mode) in rs.iter().zip(&modes) {
        if matches!(mode, SyncMode::Early) {
            mark_synced(&r.store);
        }
    }

    let jump = TOMBSTONE_TTL_MS + 10_000;
    for c in rs.iter().map(|r| &r.clock).chain(&writers.clocks) {
        c.advance(jump);
    }
    for (r, mode) in rs.iter().zip(&modes) {
        if matches!(mode, SyncMode::Fresh) {
            mark_synced(&r.store);
        }
    }
    let b_ops = writers.run(&b_script, a_ops.len());
    let phase2: Vec<SignedOp> = late_ops.iter().chain(&b_ops).cloned().collect();
    gcd += run_schedules(&rs, &p2, &phase2, &|r, p| peer_of(r, p, m), &|_, _| {});
    prop_assert!(full_exchange(&stores), "final exchange did not settle");

    let all: Vec<SignedOp> = a_ops.iter().chain(&b_ops).cloned().collect();
    let want = live(reference_at(dir.path(), T0 + jump, &all, |_| {}));
    for (i, (r, mode)) in rs.iter().zip(&modes).enumerate() {
        if r.store.is_stale().expect("is_stale") {
            prop_assert!(matches!(mode, SyncMode::Early));
            continue;
        }
        prop_assert_eq!(&live(dump(&r.store)), &want, "reader {} ({:?})", i, mode);
    }
    Ok(gcd)
}

fn mark_synced(s: &S) {
    s.mark_full_sync(0).expect("mark_full_sync");
}

#[test]
fn gc_invisible_to_live_reads() {
    let gcd = AtomicUsize::new(0);
    let mut runner = TestRunner::new(ProptestConfig::with_cases(cases()));
    let result = runner.run(&gc_strategy(), |case| {
        gcd.fetch_add(gc_case(case)?, Ordering::Relaxed);
        Ok(())
    });
    if let Err(e) = result {
        panic!("{e}");
    }
    let total = gcd.load(Ordering::Relaxed);
    println!(
        "gc_invisible_to_live_reads: {total} keys GC'd over {} cases",
        cases()
    );
    assert!(total > 0, "no case GC'd anything");
}
