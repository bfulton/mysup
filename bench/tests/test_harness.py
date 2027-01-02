"""Checks of the harness's own arithmetic. No server needed.

    cd bench && python3 -m unittest discover tests
"""

import math
import os
import subprocess
import sys
import time
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from mysupbench import plan, probes, profile, report, sysbench  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))


def stack(*frames):
    return "\n" + "".join(f"\t{i:x} {sym} ({dso})\n"
                          for i, (sym, dso) in enumerate(frames, 1))


SERVER = "/usr/sbin/mariadbd"
PLUGIN = "/usr/lib/mysql/plugin/ha_rocksdb.so"
LIBC = "/usr/lib/x86_64-linux-gnu/libc.so.6"
ROOT = ("start_thread", LIBC)


class Attribution(unittest.TestCase):
    def owners(self, *stacks):
        return profile.attribute("".join(stacks))["owners"]

    def test_innermost_engine_frame_owns_the_sample(self):
        # libc under RocksDB under the transaction wrapper under MyRocks:
        # the core owns it.
        got = self.owners(stack(
            ("__memcmp_evex_movbe", LIBC),
            ("rocksdb::DBIter::Seek(rocksdb::Slice const&)", PLUGIN),
            ("rocksdb::BaseDeltaIterator::Seek(rocksdb::Slice const&)", PLUGIN),
            ("myrocks::ha_rocksdb::index_read_map_impl(unsigned char*)",
             PLUGIN),
            ("handler::ha_index_read_map(unsigned char*)", SERVER), ROOT))
        self.assertEqual(got, {"rocksdb_core": 1})

    def test_transaction_utilities_are_apart_from_the_core(self):
        got = self.owners(
            stack(("rocksdb::WriteBatchWithIndex::Rep::ClearIndex()", PLUGIN),
                  ROOT),
            stack(("rocksdb::PessimisticTransaction::Clear()", PLUGIN), ROOT),
            stack(("rocksdb::TransactionBaseImpl::SetSavePoint()", PLUGIN),
                  ROOT),
            stack(("rocksdb::PointLockManager::UnLock("
                   "rocksdb::PessimisticTransaction*, "
                   "rocksdb::LockTracker const&, rocksdb::Env*)", PLUGIN),
                  ROOT))
        self.assertEqual(got, {"rocksdb_txn": 4})

    def test_a_core_function_taking_a_transaction_is_core(self):
        # The class name appears only among the arguments.
        got = self.owners(stack(
            ("rocksdb::DBImpl::GetImpl(rocksdb::ReadOptions const&, "
             "rocksdb::Slice const&, rocksdb::DBImpl::GetImplOptions&)",
             PLUGIN), ROOT))
        self.assertEqual(got, {"rocksdb_core": 1})

    def test_myrocks_method_with_rocksdb_arguments_is_myrocks(self):
        got = self.owners(stack(
            ("myrocks::Rdb_transaction_impl::get(rocksdb::ColumnFamilyHandle*,"
             " rocksdb::Slice const&, rocksdb::PinnableSlice*) const",
             PLUGIN), ROOT))
        self.assertEqual(got, {"myrocks": 1})

    def test_server_code_called_from_an_engine_is_the_engines(self):
        got = self.owners(stack(
            ("Field_long::unpack(unsigned char*)", SERVER),
            ("myrocks::Rdb_converter::decode(unsigned char*)", PLUGIN),
            ROOT))
        self.assertEqual(got, {"myrocks": 1})

    def test_unnamed_plugin_frames_fall_to_their_caller(self):
        got = self.owners(stack(
            ("[unknown]", PLUGIN),
            ("myrocks::ha_rocksdb::external_lock(THD*, int)", PLUGIN), ROOT))
        self.assertEqual(got, {"myrocks": 1})

    def test_innodb_is_known_by_its_entry_points(self):
        got = self.owners(
            stack(("btr_cur_t::search_leaf(dtuple_t const*)", SERVER),
                  ("row_search_mvcc(unsigned char*)", SERVER),
                  ("ha_innobase::index_read(unsigned char*)", SERVER),
                  ("handler::ha_index_read_map(unsigned char*)", SERVER),
                  ROOT),
            stack(("trx_commit_for_mysql(trx_t*)", SERVER),
                  ("innobase_commit(handlerton*, THD*, bool)", SERVER),
                  ("ha_commit_trans(THD*, bool)", SERVER), ROOT))
        self.assertEqual(got, {"innodb": 2})

    def test_mysup_s_three_owners_are_told_apart(self):
        so = "/home/user/mysup/engine/build/ha_mysup.so"
        got = self.owners(
            # supdb's scan, generic over the core's closure: supdb's.
            stack(("<supdb::db::Reader>::scan::<<mysup_core::Reader>::turn"
                   "::{closure#0}>", so),
                  ("<mysup_core::Reader>::turn", so),
                  ("mysup_next", so),
                  ("(anonymous namespace)::ha_mysup::next_entry("
                   "unsigned char*)", so),
                  ("handler::ha_index_next(unsigned char*)", SERVER), ROOT),
            # A copy made by the core for the plugin, in libc.
            stack(("__memmove_avx512_unaligned_erms", LIBC),
                  ("mysup_core::Reader::get", so),
                  ("mysup_get", so),
                  ("(anonymous namespace)::ha_mysup::rnd_pos(unsigned char*, "
                   "unsigned char*)", so), ROOT),
            # The handler's own work.
            stack(("(anonymous namespace)::ha_mysup::index_read_map("
                   "unsigned char*, unsigned char const*, unsigned long, "
                   "ha_rkey_function)", so),
                  ("handler::ha_index_read_map(unsigned char*)", SERVER),
                  ROOT),
            # The standard library under supdb is supdb's.
            stack(("core::slice::memchr::memchr_aligned", so),
                  ("supdb::blob::Blob::read_all", so),
                  ("mysup_get", so), ROOT),
            # The boundary itself is the core's.
            stack(("mysup_next", so),
                  ("(anonymous namespace)::ha_mysup::next_entry("
                   "unsigned char*)", so), ROOT))
        self.assertEqual(got, {"supdb": 2, "mysup_core": 2,
                               "mysup_plugin": 1})

    def test_no_engine_frame_is_the_server(self):
        text = stack(("entry_SYSCALL_64", "[kernel.kallsyms]"),
                     ("__send", LIBC),
                     ("Protocol::send_result_set_row(List<Item>*)", SERVER),
                     ROOT)
        got = profile.attribute(text)
        self.assertEqual(got["owners"], {"server": 1})
        self.assertEqual(got["kernel"], {"server": 1})
        self.assertEqual(got["rooted"], 1)

    def test_an_engines_own_thread_owns_what_no_frame_claims(self):
        # The page cleaner writes pages out through no handler call.
        flush = ("buf_flush_page_cleaner()", SERVER)
        text = ("page_cleaner \n\t1 pwrite64 (" + LIBC + ")\n\t2 "
                + flush[0] + " (" + SERVER + ")\n\n"
                "one_connection \n\t1 Protocol::net_store_data() ("
                + SERVER + ")\n\n"
                "ib_tpool_worker \n\t1 fil_aio_callback() (" + SERVER
                + ")\n\n"
                "rocksdb:low \n\t1 __memmove_avx512 (" + LIBC + ")\n")
        got = profile.attribute(text)
        self.assertEqual(got["owners"],
                         {"innodb": 2, "server": 1, "rocksdb_core": 1})
        self.assertEqual(got["own_threads"],
                         {"innodb": 2, "rocksdb_core": 1})
        self.assertEqual(got["by_thread"]["one_connection"], 1)

    def test_a_thread_that_works_by_the_clock_is_counted_apart_too(self):
        plugin = "/opt/mysup/ha_mysup.so"
        tick = "<supdb[b6]::db::Maint>::z_tick"
        text = ("supdb-maint \n\t1 xas_load ([kernel.kallsyms])\n\t2 "
                + tick + " (" + plugin + ")\n\n"
                "supdb-maint \n\t1 " + tick + " (" + plugin + ")\n\n"
                # Another of supdb's threads: its own, and by the work.
                "supdb-zbuild \n\t1 memcpy (" + LIBC + ")\n\n"
                "one_connection \n\t1 mysup_get (" + plugin + ")\n")
        got = profile.attribute(text)
        self.assertEqual(got["owners"], {"supdb": 3, "mysup_core": 1})
        self.assertEqual(got["own_threads"], {"supdb": 3})
        self.assertEqual(got["by_clock"],
                         {"owners": {"supdb": 2}, "kernel": {"supdb": 1}})

    def test_a_query_thread_decides_nothing(self):
        self.assertIsNone(profile.thread_owner("one_connection"))
        self.assertIsNone(profile.thread_owner("mariadbd"))
        self.assertIsNone(profile.thread_owner(None))
        self.assertEqual(profile.thread_owner("ib_pg_flush_co"), "innodb")
        self.assertEqual(profile.thread_owner("myrocks-bg"), "myrocks")

    def test_a_truncated_stack_is_counted_as_not_rooted(self):
        got = profile.attribute(stack(("[unknown]", "[unknown]")))
        self.assertEqual((got["samples"], got["rooted"]), (1, 0))


class Plan(unittest.TestCase):
    def test_suites_name_real_workloads(self):
        for cells in plan.SUITES.values():
            for workload, threads in cells:
                self.assertIn(workload, plan.WORKLOADS)
                self.assertGreater(threads, 0)

    def test_one_statement_workloads_isolate_one_range_type(self):
        for name, on in (("sum100", "sum_ranges"),
                         ("range100", "simple_ranges")):
            opts = plan.WORKLOADS[name]["opts"]
            self.assertIn(f"--{on}=1", opts)
            self.assertIn("--point_selects=0", opts)
            self.assertIn("--skip_trx=on", opts)
            ones = [o for o in opts if o.endswith("=1")]
            self.assertEqual(ones, [f"--{on}=1"])

    def test_cache_reaches_the_engine_that_uses_it(self):
        s = dict(plan.arm_settings("innodb", 123))
        self.assertEqual(s["innodb_buffer_pool_size"], 123)
        s = dict(plan.arm_settings("myrocks", 123))
        self.assertEqual(s["rocksdb_block_cache_size"], 123)
        self.assertEqual(s["innodb_buffer_pool_size"], 32 * plan.MIB)

    def test_an_allocator_is_named_only_for_an_arm(self):
        for cond in plan.CONDITIONS.values():
            for arm, lib in cond["malloc"].items():
                self.assertIn(arm, plan.ARMS)
                self.assertTrue(lib.startswith("lib"))

    def test_rust_names_as_binutils_prints_them_have_owners(self):
        so = "/home/user/mysup/engine/build/ha_mysup.so"
        self.assertEqual(profile.owner_of(
            "<supdb[b62426833290498e]::blob::Blob<supdb[b62426833290498e]"
            "::bytes::MmapBytes>>::read_all_fixed_hashed::<<mysup_core"
            "[bf2d7aaca3c755dd]::Reader>::get::{closure#0}>", so), "supdb")
        self.assertEqual(profile.owner_of(
            "<mysup_core[bf2d7aaca3c755dd]::Reader>::turn", so),
            "mysup_core")
        # A name perf could not read says nothing; the frame outside it
        # decides.
        self.assertIsNone(profile.owner_of(
            "_RNvMs2B_NtCsfDx4oozTwLO_5supdb2dbNtB6_6Reader5count", so))

    def test_mysup_is_pointed_at_its_build(self):
        s = dict(plan.arm_settings("mysup", 123))
        self.assertEqual(s["plugin_dir"], plan.ENGINE_BUILD)
        self.assertTrue(s["plugin_dir"].endswith("engine/build"))

    def test_baselines_are_arms(self):
        for arm in plan.BASELINE_ARMS:
            self.assertIn(arm, plan.ARMS)


class Sysbench(unittest.TestCase):
    def test_reads_what_sysbench_printed(self):
        # The fixture is a real three-second oltp_read_only run, two
        # threads; the numbers below were read off it by eye.
        with open(os.path.join(HERE, "sysbench-1.0.20.out")) as f:
            got = sysbench.parse(f.read())
        want = {
            "reads": 59318, "writes": 0, "other": 8474, "queries": 67792,
            "transactions": 4237, "ignored_errors": 0, "reconnects": 0,
            "seconds": 3.0032, "lat_min_ms": 0.44, "lat_avg_ms": 1.41,
            "lat_max_ms": 6.41, "lat_p99_ms": 3.07,
            "tps_by_second": [1383.68, 1298.53, 1550.98],
            "qps_by_second": [22161.89, 20768.54, 24815.71],
        }
        self.assertEqual(got, want)

    def test_output_without_a_summary_is_an_error(self):
        with self.assertRaises(ValueError):
            sysbench.parse("FATAL: unable to connect to MySQL server\n")


class Threads(unittest.TestCase):
    def test_this_process_has_a_named_thread_with_cpu(self):
        got = probes.thread_cpu(os.getpid())
        name, cpu = got[os.getpid()]
        self.assertTrue(name)
        self.assertGreaterEqual(cpu, 0.0)

    def test_delta_keeps_only_threads_alive_at_both_ends(self):
        before = {1: ("page_cleaner", 1.0), 2: ("one_connection", 5.0)}
        after = {1: ("page_cleaner", 1.5), 3: ("one_connection", 9.0),
                 4: ("page_cleaner", 0.0)}
        self.assertEqual(probes.thread_cpu_delta(after, before),
                         {"page_cleaner": 0.5})


class Quartiles(unittest.TestCase):
    def test_median_ignores_a_bad_stretch(self):
        calm = [100.0] * 90
        disturbed = [160.0] * 10
        lo, mid, hi = report.quartiles(calm + disturbed)
        self.assertEqual((lo, mid, hi), (100.0, 100.0, 100.0))


    def test_nearest_rank_percentile(self):
        xs = list(range(1, 101))
        self.assertEqual(report.percentile(xs, 10), 10)
        self.assertEqual(report.percentile(xs, 90), 90)
        self.assertEqual(report.percentile([5.0], 10), 5.0)
        self.assertEqual(report.percentile([1, 2, 3], 90), 3)

    def test_best_tenth_ignores_a_slow_pass(self):
        quiet = [100.0 + i * 0.01 for i in range(120)]
        slow = [112.0 + i * 0.01 for i in range(60)]
        self.assertLess(report.percentile(quiet + slow, 10), 100.2)
        self.assertGreater(report.quartiles(quiet + slow)[1], 100.8)


class SameTableSameAnswers(unittest.TestCase):
    """The two checks that stop a run whose arms are not comparable."""

    class Stub:
        def __init__(self, arms):
            self.doc = {"arms": arms}

    ANSWER = {"statements": 3, "rows": 3, "asked": "a", "answered": "b",
              "in_order": "c"}

    def test_arms_with_the_same_rows_pass(self):
        from mysupbench.run import Run
        stub = self.Stub({"innodb": {"load": {"fingerprint": ["1", "2"]}}})
        Run._same_rows(stub, "mysup", {"fingerprint": ["1", "2"]})

    def test_arms_with_other_rows_stop_the_run(self):
        from mysupbench.run import Run
        stub = self.Stub({"innodb": {"load": {"fingerprint": ["1", "2"]}}})
        with self.assertRaises(SystemExit):
            Run._same_rows(stub, "mysup", {"fingerprint": ["1", "3"]})

    def test_another_answer_stops_the_run(self):
        from mysupbench.run import Run
        stub = self.Stub({"innodb": {"answers": {"w": self.ANSWER}}})
        Run._same_answers(stub, "mysup", {"w": dict(self.ANSWER)})
        with self.assertRaises(SystemExit):
            Run._same_answers(stub, "mysup",
                              {"w": dict(self.ANSWER, answered="x")})

    def test_other_statements_stop_the_run(self):
        from mysupbench.run import Run
        stub = self.Stub({"innodb": {"answers": {"w": self.ANSWER}}})
        with self.assertRaises(SystemExit):
            Run._same_answers(stub, "mysup",
                              {"w": dict(self.ANSWER, asked="x")})


class SameTerms(unittest.TestCase):
    """The check that stops a run whose arms are given or promise different
    things: memory, processors, isolation, what a commit is worth."""

    CGROUP = {"limit": 1 << 30, "swap": 1 << 30}
    INNODB = {"innodb_flush_log_at_trx_commit": "1",
              "innodb_doublewrite": "ON",
              "innodb_checksum_algorithm": "full_crc32",
              "transaction_isolation": "REPEATABLE-READ", "log_bin": "OFF"}
    MYSUP = {"transaction_isolation": "REPEATABLE-READ", "log_bin": "OFF"}

    def held(self, engine, variables, cgroup=(), cpus=(0, 1), **more):
        from mysupbench.run import held
        return held(engine, dict(variables, **more),
                    dict(self.CGROUP, **dict(cgroup)), set(cpus))

    def check(self, mine):
        from mysupbench.run import Run
        stub = SameTableSameAnswers.Stub(
            {"innodb": {"held": self.held("innodb", self.INNODB)},
             "mysup": {}})
        Run._same_terms(stub, "mysup", mine)

    def test_arms_on_the_same_terms_pass(self):
        self.check(self.held("mysup", self.MYSUP))

    def test_other_terms_stop_the_run(self):
        for mine in (
                self.held("mysup", self.MYSUP, {"limit": 2 << 30}),
                self.held("mysup", self.MYSUP, {"limit": None}),
                self.held("mysup", self.MYSUP, {"swap": None}),
                self.held("mysup", self.MYSUP, cpus=(0, 1, 2)),
                self.held("mysup", self.MYSUP,
                          transaction_isolation="READ-COMMITTED")):
            with self.assertRaises(SystemExit):
                self.check(mine)

    def test_an_arm_that_may_lose_a_commit_stops_the_run(self):
        self.assertTrue(self.held("innodb", self.INNODB)["durable"])
        for less in ({"innodb_flush_log_at_trx_commit": "2"},
                     {"innodb_doublewrite": "OFF"},
                     {"innodb_checksum_algorithm": "none"},
                     {"log_bin": "ON", "sync_binlog": "0"}):
            mine = self.held("innodb", self.INNODB, **less)
            self.assertFalse(mine["durable"], less)
            with self.assertRaises(SystemExit):
                self.check(mine)
        # The engine that keeps the log has it on the device with its own.
        inside = self.held("mysup", self.MYSUP, log_bin="ON",
                           sync_binlog="0", binlog_storage_engine="mysup")
        self.assertTrue(inside["durable"])

    def test_every_condition_holds_its_servers_to_a_limit(self):
        for name, cond in plan.CONDITIONS.items():
            self.assertGreater(cond["limit"], cond["cache"], name)
            self.assertIn(cond["isolation"], plan.ISOLATIONS)

    def test_what_a_run_sets_leaves_the_table_s_settings_alone(self):
        import tempfile
        from types import SimpleNamespace
        from mysupbench.server import Instance
        with tempfile.TemporaryDirectory() as d:
            inst = Instance(SimpleNamespace(
                kind="mariadb", group="mariadbd", settings=lambda: []), d, "t")
            tables = []
            for level in plan.ISOLATIONS:
                inst.write_cnf([("a", 1), ("b", None)], plan.running_settings(
                    "mysup", "limit", {"isolation": level}))
                self.assertIn(f"\ntransaction-isolation={level}\n",
                              inst.cnf_text())
                tables.append(inst.table_cnf())
            self.assertEqual(tables[0], tables[1])
            self.assertTrue(tables[0].endswith("a=1\nb\n"))

    def test_a_log_is_written_over_with_its_own_bytes(self):
        import tempfile
        from types import SimpleNamespace
        from mysupbench.server import Instance
        with tempfile.TemporaryDirectory() as d:
            inst = Instance(SimpleNamespace(settings=lambda: []), d, "t")
            self.assertIsNone(inst.innodb_log_size())
            os.mkdir(inst.datadir)
            path = os.path.join(inst.datadir, "ib_logfile0")
            size, text = (9 << 20) + 5, b"the log's head"
            with open(path, "wb") as f:
                f.write(text)
                os.posix_fallocate(f.fileno(), 0, size)
            inst.write_innodb_log()
            self.assertEqual(inst.innodb_log_size(), size)
            with open(path, "rb") as f:
                self.assertEqual(f.read(), text.ljust(size, b"\0"))

    def test_what_innodb_is_given_leaves_its_table_alone(self):
        for arm in ("innodb", "innodb-binlog", "innodb-binlog-inside"):
            level = {"isolation": "REPEATABLE-READ"}
            names = {k for k, _ in plan.running_settings(arm, "limit", level)}
            self.assertEqual(names, {
                "transaction-isolation", "innodb_buffer_pool_size",
                "innodb_log_file_size", "innodb_adaptive_flushing_lwm"})
            self.assertEqual(
                [k for k, _ in plan.running_settings(arm, "mem", level)],
                ["transaction-isolation"])

    def test_what_myrocks_may_take_leaves_room_under_the_limit(self):
        cond = plan.CONDITIONS["limit"]
        given = dict(plan.running_settings("myrocks", "limit", cond))
        self.assertEqual(set(given), {
            "transaction-isolation", "rocksdb_block_cache_size",
            "rocksdb_db_write_buffer_size"})
        # It was seen to take twice these two, and with 448 and 256 MiB it
        # was killed in three cells of ten.
        taken = given["rocksdb_block_cache_size"] + \
            given["rocksdb_db_write_buffer_size"]
        self.assertLess(taken, cond["limit"] / 2)
        # In memory it has room for both.
        self.assertEqual(
            [k for k, _ in plan.running_settings("myrocks", "mem", cond)],
            ["transaction-isolation"])

    def test_an_arm_may_be_given_more_under_one_condition(self):
        from unittest import mock
        level = {"isolation": "REPEATABLE-READ"}
        more = {"innodb": {"running": {"limit": [("c", 2)]}}}
        with mock.patch.object(plan, "ARMS", more):
            self.assertEqual(
                plan.running_settings("innodb", "limit", level),
                [("transaction-isolation", "REPEATABLE-READ"), ("c", 2)])
            self.assertEqual(
                plan.running_settings("innodb", "mem", level),
                [("transaction-isolation", "REPEATABLE-READ")])


class OneCopyAtATime(unittest.TestCase):
    """A run has one arm's working copy on the disk at a time: three of them
    filled it on 2027-01-01, InnoDB's with a log of 8 GiB in it."""

    def test_an_arm_s_copy_is_gone_before_the_next_arm_starts(self):
        from unittest import mock
        from mysupbench.run import Run
        for how in ("measure", "writes"):
            on_disk, most, started = set(), [0], []
            insts = {}

            def start(inst, arm, restore):
                on_disk.add(arm)
                started.append(arm)
                most[0] = max(most[0], len(on_disk))

            for arm in ("innodb", "mysup", "myrocks"):
                inst = insts[arm] = mock.Mock()
                inst.discard.side_effect = \
                    lambda arm=arm: on_disk.discard(arm)
            run = mock.Mock(doc={"arms": {}})
            run.prepare.side_effect = lambda arm: (insts[arm], {})
            run.instance.side_effect = insts.get
            run._start.side_effect = start
            if how == "measure":
                for arm in insts:
                    Run.measure(run, arm, [("sum100", 1), ("sum100", 4)])
            else:
                Run.writes(run, list(insts), [("oltp_insert", 1)])
            self.assertEqual(started, list(insts), how)
            self.assertEqual((most[0], on_disk), (1, set()), how)


class Shutdown(unittest.TestCase):
    """A server killed while it shuts down leaves its pid file, and the
    client that asked for the shutdown waits an hour for that to go: it cost
    a run 50 minutes on 2027-01-02."""

    def stop(self, server, asked):
        """Stop a stand-in: a shell that runs `server`, and a client that
        runs `asked` with the server's pid in $SERVER."""
        import tempfile
        from types import SimpleNamespace
        from mysupbench.server import Instance
        with tempfile.TemporaryDirectory() as d:
            admin = os.path.join(d, "admin")
            with open(admin, "w") as f:
                f.write("#!/bin/sh\n" + asked)
            os.chmod(admin, 0o755)
            proc = subprocess.Popen(["sh", "-c", server], cwd=d)
            inst = Instance(SimpleNamespace(
                settings=lambda: [], admin=admin,
                env=lambda: dict(os.environ, SERVER=str(proc.pid), AT=d)),
                d, "t")
            inst.cgroup = SimpleNamespace(
                read=lambda: {"oom_kill": 1, "failcnt": 7})
            inst.proc = proc
            t0 = time.monotonic()
            try:
                inst.stop()
            finally:
                self.assertLess(time.monotonic() - t0, 20)
                self.assertIsNone(inst.proc)

    def test_one_that_ends_is_not_waited_for_by_its_client(self):
        self.stop("until [ -e stop ]; do sleep 0.02; done",
                  "touch $AT/stop; exec sleep 60")

    def test_one_that_is_killed_raises_and_says_by_what(self):
        from mysupbench.server import ServerDied
        with self.assertRaises(ServerDied) as e:
            self.stop("exec sleep 60", "kill -9 $SERVER; exec sleep 60")
        self.assertIn("died while it shut down; cgroup oom_kill=1",
                      str(e.exception))

    def test_a_server_that_dies_under_the_check_has_no_result(self):
        from unittest import mock
        from mysupbench import run as R
        from mysupbench.server import ServerDied
        for death in (None, ServerDied("t: server died\nits log")):
            before = {"workload": "oltp_insert", "pass": 0}
            row = {"transactions": 10, "seconds": 1.0, "queries": 10,
                   "server": {"cpu_s": 1.0}, "block": {"read_ios": 0},
                   "cgroup": {"peak": 1 << 30}}
            run = mock.Mock(doc={"rows": [before]}, cond={"warmup": 0},
                            reps=2, seconds=1, pass_no=1, condition="limit")
            run._written.side_effect = death
            with mock.patch.object(R.sysbench, "measured",
                                   side_effect=lambda *a: dict(row)):
                went = R.Run._cell(run, mock.Mock(), "myrocks",
                                   "oltp_insert", 4)
            self.assertEqual(went, death is None)
            self.assertEqual(["failed" in r for r in run.doc["rows"]],
                             [False] + [death is not None] * 2)

    def test_a_run_notes_it_beside_what_was_measured(self):
        from unittest import mock
        from mysupbench.run import Run
        from mysupbench.server import ServerDied
        row = {"workload": "oltp_insert", "threads": 4, "pass": 1}
        run = mock.Mock(doc={"rows": [row], "condition": "limit"})
        good, bad = mock.Mock(), mock.Mock()
        bad.stop.side_effect = ServerDied("t: server died\nits log")
        Run._stop(run, good, "innodb")
        self.assertIsNone(report.shutdowns([run.doc], "limit"))
        Run._stop(run, bad, "myrocks")
        self.assertEqual(run.doc["rows"], [row])
        self.assertEqual(run.doc["died_at_shutdown"], [
            {"arm": "myrocks", "what": "t: server died", **row}])
        said = report.shutdowns([run.doc], "limit")
        self.assertIn(": MyRocks after oltp_insert x4 in pass 2.", said)
        self.assertIsNone(report.shutdowns([run.doc], "mem"))


class DiskHeldBack(unittest.TestCase):
    """What tells a pass in which the disk held an engine back, by a run in
    which it did in two passes of three."""

    def test_the_time_of_a_write_is_kept_for_each_pass(self):
        import json
        path = os.path.join(os.path.dirname(os.path.dirname(
            os.path.abspath(__file__))), "runs", "m4-final", "limit",
            "20261230T021410Z-33920b8.json")
        with open(path) as f:
            cells = report.cells_of([json.load(f)])
        key = ("oltp_update_index", 4)
        innodb, mysup = (cells[("limit", a) + key] for a in ("innodb",
                                                             "mysup"))
        self.assertEqual([round(x, 1) for x in
                          innodb.write_ms_by_pass.values()], [3.5, 4.0, 0.7])
        self.assertTrue(all(x < 0.1 for x in mysup.write_ms_by_pass.values()))
        self.assertAlmostEqual(innodb.writes_per_tx, 2.15, places=1)
        lines = report.write_table(cells, "limit").splitlines()
        row, = (x for x in lines if x.startswith(
            "| oltp_update_index | 4 | InnoDB | "))
        self.assertIn("| 3.52, 3.97, 0.65 |", row)


class TheMachinesSpeed(unittest.TestCase):
    """What tells a pass the machine was slower in for one arm than for the
    other, by a run in which it was."""

    def test_the_client_s_cpu_for_an_event_is_kept_for_each_pass(self):
        import json
        path = os.path.join(os.path.dirname(os.path.dirname(
            os.path.abspath(__file__))), "runs", "m5-read-committed", "limit",
            "20270101T125141Z-34c2c3b.json")
        with open(path) as f:
            cells = report.cells_of([json.load(f)])
        key = ("oltp_update_index", 4)
        innodb, mysup = (cells[("limit", a) + key] for a in ("innodb",
                                                             "mysup"))
        self.assertEqual([round(x, 1) for x in
                          innodb.client_us_by_pass.values()],
                         [26.2, 34.4, 35.3])
        self.assertEqual([round(x, 1) for x in
                          mysup.client_us_by_pass.values()],
                         [25.8, 26.7, 31.2])
        lines = report.write_table(cells, "limit").splitlines()
        row, = (x for x in lines if x.startswith(
            "| oltp_update_index | 4 | InnoDB | "))
        self.assertIn("| 26.2, 34.4, 35.3 |", row)


class OneTableManySettings(unittest.TestCase):
    """An arm that differs from MySup's default by one of supdb's options
    opens the default arm's table under a limit, so the option is the only
    difference; in memory it loads its own."""

    class Stub:
        def __init__(self, past):
            self.cond = {"past": bool(past)}

    def test_under_a_limit_the_option_arms_open_the_default_s_table(self):
        from mysupbench.run import Run
        for arm in ("mysup-off", "mysup-always", "mysup-prefetch",
                    "mysup-always-prefetch"):
            self.assertEqual(Run._table_arm(self.Stub(2**30), arm), "mysup")
            self.assertEqual(Run._table_arm(self.Stub(None), arm), arm)

    def test_every_other_arm_reads_its_own_table(self):
        from mysupbench.run import Run
        for arm in ("innodb", "innodb-nodive", "mysup"):
            self.assertEqual(Run._table_arm(self.Stub(2**30), arm), arm)

    def test_with_the_binary_log_on_an_arm_opens_the_table_of_the_one_without(self):
        from mysupbench.run import Run
        for arm, owner in (("innodb-binlog", "innodb"),
                           ("innodb-binlog-inside", "innodb"),
                           ("mysup-binlog", "mysup"),
                           ("mysup-binlog-inside", "mysup")):
            for limit in (None, 2**30):
                self.assertEqual(Run._table_arm(self.Stub(limit), arm), owner)
            # Its settings are the other's, and the log's.
            its = plan.ARMS[arm]["settings"]
            of = plan.ARMS[owner]["settings"]
            self.assertEqual(its[:len(of)], of)
            self.assertIn("log-bin", dict(its[len(of):]))

    def test_what_has_a_log_is_held_against_what_has_one(self):
        self.assertEqual(plan.rival_of("mysup-binlog"), "innodb-binlog")
        self.assertEqual(plan.rival_of("innodb-binlog-inside"), "innodb-binlog")
        self.assertEqual(plan.rival_of("mysup-binlog-inside"),
                         "innodb-binlog-inside")
        for arm in ("mysup", "mysup-m3", "innodb-binlog"):
            self.assertEqual(plan.rival_of(arm), "innodb")

    def test_a_table_belongs_to_the_build_that_loaded_it(self):
        import tempfile
        from unittest import mock
        from mysupbench.run import _plugin_of
        with tempfile.TemporaryDirectory() as d:
            builds = {}
            for name in ("{mysup}", "{mysup-m3}"):
                builds[name] = os.path.join(d, name)
                os.mkdir(builds[name])
                with open(os.path.join(builds[name], "ha_mysup.so"), "w") as f:
                    f.write(name)
            with mock.patch.object(plan, "ENGINE_BUILDS", builds):
                self.assertNotEqual(_plugin_of("mysup"), _plugin_of("mysup-m3"))
                self.assertEqual(_plugin_of("mysup"), _plugin_of("mysup-binlog"))
        self.assertIsNone(_plugin_of("innodb-binlog"))

    def test_a_table_is_borrowed_from_an_arm_that_rests_it(self):
        for arm, a in plan.ARMS.items():
            owner = a.get("rested_table_of")
            if owner:
                self.assertTrue(plan.ARMS[owner].get("rest_under_limit"))
                self.assertEqual(a["engine"], plan.ARMS[owner]["engine"])
                self.assertEqual(a.get("prepare"),
                                 plan.ARMS[owner].get("prepare"))

    def test_a_table_rests_until_supdb_has_chosen_its_form(self):
        from mysupbench.run import _undecided

        class Server:
            def __init__(self, phase):
                self.rows = [["Mysup_z_phase", str(phase)]]

            def sql(self, _statement):
                return self.rows
        self.assertEqual(
            {name: _undecided(Server(at), "mysup")
             for at, name in enumerate(report.PHASES)},
            {"FITS": False, "SUSPECT": True, "building": True,
             "COMPACT": False, "trial": False})
        self.assertFalse(_undecided(Server(1), "innodb"))


class RunsWithoutPlainInnodb(unittest.TestCase):
    """The runs with a binary log have no arm without one."""

    class Cell:
        n, failed = 1, False

        def __init__(self, rate):
            self.rate, self.tps = rate, (rate, rate, rate)

    def test_their_throughput_is_drawn_against_the_arm_they_have(self):
        cells = {("limit", a, "oltp_insert", 4): self.Cell(r)
                 for a, r in (("innodb-binlog", 200.0),
                              ("mysup-binlog", 180.0))}
        self.assertEqual(
            report.throughput_table(cells, "limit").splitlines(),
            ["| Test | Threads | InnoDB, binary log tps | "
             "MySup, binary log tps | against InnoDB, binary log |",
             "|---|---|---|---|---|",
             "| oltp_insert | 4 | 200 (200) | 180 (180) | -10% |"])

    def test_a_table_with_nothing_in_it_is_not_drawn(self):
        cells = {("limit", "mysup-binlog", "oltp_insert", 4): self.Cell(1.0)}
        self.assertIsNone(report.cpu_table(cells, "limit"))
        self.assertIsNone(report.throughput_table(cells, "mem"))


class CellsInOrder(unittest.TestCase):
    """A server carries what one cell left into the next, so the order of
    the cells is part of what was measured."""

    def test_cells_are_taken_in_the_order_given_and_may_repeat(self):
        from mysupbench.run import cells_named
        self.assertEqual(
            cells_named("select_random_points:4,oltp_point_select:1,"
                        "select_random_points:4"),
            [("select_random_points", 4), ("oltp_point_select", 1),
             ("select_random_points", 4)])

    def test_a_cell_that_names_no_workload_stops_the_run(self):
        from mysupbench.run import cells_named
        for bad in ("nothing:1", "oltp_point_select", "oltp_point_select:0",
                    "oltp_point_select:x"):
            with self.assertRaises(SystemExit):
                cells_named(bad)


class ByTurns(unittest.TestCase):
    """Arms measured by turns: which copy each opens, what may be measured
    so, and the ratio the rounds come to."""

    class Stub:
        cond = {"past": True}

        def _table_arm(self, arm):
            from mysupbench.run import Run
            return Run._table_arm(self, arm)

    def test_arms_over_one_table_change_copies_between_starts(self):
        from mysupbench.run import Run
        arms = ["innodb", "mysup", "mysup-main"]
        self.assertEqual(Run._copies(self.Stub(), arms, 0),
                         {"innodb": 0, "mysup": 0, "mysup-main": 1})
        self.assertEqual(Run._copies(self.Stub(), arms, 1),
                         {"innodb": 0, "mysup": 1, "mysup-main": 0})

    def test_what_cannot_be_measured_by_turns_stops_the_run(self):
        from mysupbench.run import check_turns
        check_turns(["innodb", "mysup"], [("sum100", 1)], [])
        for arms, cell, prof in (
                (["mysup"], "sum100", []),
                (["mysup", "mysup"], "sum100", []),
                (["innodb", "mysup"], "sum100", ["sum100"])):
            with self.assertRaises(SystemExit):
                check_turns(arms, [(cell, 1)], prof)

    def test_a_cell_that_writes_is_the_last_its_servers_see(self):
        from mysupbench.run import _by_table
        read, write, range_ = ("sum100", 1), ("oltp_insert", 4), ("range100", 1)
        self.assertEqual(_by_table([read, range_]), [[read, range_]])
        self.assertEqual(_by_table([read, write, write, range_]),
                         [[read, write], [write], [range_]])
        self.assertEqual(_by_table([write]), [[write]])

    def test_a_turn_waits_for_the_servers_to_be_quiet(self):
        from mysupbench.run import _quiet
        busy = subprocess.Popen([sys.executable, "-c", "while True: pass"])
        idle = subprocess.Popen(["sleep", "60"])
        try:
            time.sleep(0.3)
            self.assertTrue(_quiet([idle.pid], most=1, every=0.05))
            self.assertFalse(_quiet([idle.pid, busy.pid], most=0.3,
                                    every=0.05))
        finally:
            for p in (busy, idle):
                p.kill()
                p.wait()

    def test_the_interval_is_student_s(self):
        from mysupbench.report import interval
        mid, lo, hi = interval([math.exp(x) for x in (0, .1, .2, .3, .4, .5)])
        # t(0.975, 5) is 2.5706; the logs' deviation 0.18708, over sqrt(6).
        self.assertAlmostEqual(math.log(mid), 0.25, 6)
        self.assertAlmostEqual(math.log(hi) - 0.25, 2.5706 * 0.076376, 3)
        self.assertAlmostEqual(0.25 - math.log(lo), 2.5706 * 0.076376, 3)

    def test_a_host_that_halves_moves_no_ratio(self):
        from mysupbench.report import SLOWEST, turns_of, turns_table
        rows = []
        for rnd in range(6):
            slow = 2 if rnd % 2 else 1
            for arm, tps, p99 in (("innodb", 100, 0.5), ("mysup", 120, 0.4)):
                rows.append({"arm": arm, "workload": "sum100", "threads": 1,
                             "seq": 0, "pass": 0, "rep": rnd, "seconds": 5,
                             "transactions": 5 * tps // slow,
                             "lat_p99_ms": p99 * slow})
        doc = {"condition": "limit", "rows": rows,
               "turns": {"arms": ["innodb", "mysup"]}}
        self.assertIsNone(turns_of([dict(doc, turns=None)], "limit"))
        # A round one arm is missing from is no round.
        rows.append(dict(rows[0], rep=6))
        text = turns_table(turns_of([doc], "limit"))
        self.assertIn("| sum100 | 1 | 6 | 90 | 75 "
                      "| +20.0% [+20.0%, +20.0%] |", text)
        text = turns_table(turns_of([doc], "limit"), SLOWEST)
        self.assertIn("| MySup p99 ms | InnoDB p99 ms |", text)
        self.assertIn("| sum100 | 1 | 6 | 0.60 | 0.75 "
                      "| -20.0% [-20.0%, -20.0%] |", text)

    def test_each_of_mysup_s_arms_stands_beside_its_rival(self):
        from mysupbench.report import turns_pairs
        self.assertEqual(turns_pairs(["innodb", "mysup"]),
                         [("mysup", "innodb")])
        self.assertEqual(turns_pairs(["innodb", "mysup-m3", "mysup"]),
                         [("mysup", "innodb"), ("mysup", "mysup-m3"),
                          ("mysup-m3", "innodb")])
        logs = ["innodb-binlog", "mysup-binlog", "innodb-binlog-inside",
                "mysup-binlog-inside"]
        inside = "mysup-binlog-inside"
        self.assertEqual(turns_pairs(logs), [
            (inside, "innodb-binlog"), (inside, "mysup-binlog"),
            (inside, "innodb-binlog-inside"),
            ("mysup-binlog", "innodb-binlog")])
        self.assertEqual(turns_pairs(["innodb", "innodb-nodive"]),
                         [("innodb", "innodb-nodive")])


class Controller(unittest.TestCase):
    """The table of what supdb's controller did: counts per query from the
    measured runs, the gauges as the cell's last run left them."""

    @staticmethod
    def row(seq, workload, rep, queries, reads, held, p=0):
        return {"arm": "mysup", "workload": workload, "threads": 1,
                "pass": p, "seq": seq, "rep": rep, "queries": queries,
                "transactions": queries, "seconds": 20.0,
                "block": {"read_ios": queries // 2},
                "status": {"Mysup_z_reads": reads}, "supdb": held}

    def test_a_cell_is_its_runs_together_and_its_last_run_s_gauges(self):
        z = {"phase": 3, "gate": 2, "sel_exit_e1": 0, "sel_exit_e2": 0,
             "sel_exit_e3": 0, "sel_t_f_ns": 250, "sel_t_hit_ns": 61000,
             "sel_t_z_ns": 0}
        raw = dict(z, phase=1, gate=1, sel_exit_e3=1)
        doc = {"condition": "limit", "_file": "f.json", "rows": [
            self.row(0, "oltp_point_select", 0, 1000, 1000, z),
            self.row(0, "oltp_point_select", 1, 3000, 1000, raw),
            self.row(1, "select_random_points", 0, 100, 0, raw),
            # A row of an engine that is not supdb's has no gauges.
            {"arm": "innodb", "workload": "oltp_point_select", "threads": 1,
             "pass": 0, "queries": 5, "transactions": 5, "seconds": 20.0,
             "block": {"read_ios": 1}, "status": {}}]}
        lines = report.controller_table([doc], "limit").splitlines()
        self.assertEqual(len(lines), 4)
        first = [c.strip() for c in lines[2].strip("|").split("|")]
        self.assertEqual(first[:8], ["MySup", "1", "oltp_point_select", "1",
                                     "100", "0.50", "0.50", "0.00"])
        self.assertEqual(first[8:], ["SUSPECT: raw, counted", "0, 0, 1",
                                     "250 ns", "61.0 µs", "none"])
        self.assertIn("select_random_points", lines[3])

    def test_no_table_without_supdb_s_gauges(self):
        doc = {"condition": "mem", "_file": "f.json", "rows": []}
        self.assertIsNone(report.controller_table([doc], "mem"))


class WhoseCpu(unittest.TestCase):
    """A query's CPU shared out by a profile's samples, with what a
    thread working by the clock took in the cell set apart first."""

    class Cell:
        # 10,000 queries a second, each 100 µs of server CPU, 40 µs of
        # it in the kernel.
        queries, seconds = 200000, 20.0
        cpu_us_total, sys_share = 100.0, 0.4
        thread_cpu_s = {}

    class Ticking(Cell):
        # The same, 4 of its 20 CPU seconds the maintenance thread's:
        # 20 µs a query. A thread of supdb's that works by the job is
        # shared out with the rest.
        thread_cpu_s = {"supdb-maint": 4.0, "supdb-zbuild": 9.0}

    @staticmethod
    def profile(clock=None):
        # The query threads' samples are 20,000, half in the kernel, a
        # quarter of each kind the engine's.
        p = {"samples": 20000, "hz": 1000, "seconds": 20,
             "owners": {"server": 15000, "supdb": 5000},
             "kernel": {"server": 7500, "supdb": 2500}}
        if clock:
            n, k = clock
            p["samples"] += n
            p["owners"]["supdb"] += n
            p["kernel"]["supdb"] += k
            p["by_clock"] = {"owners": {"supdb": n}, "kernel": {"supdb": k}}
        return p

    def test_each_kind_of_sample_is_scaled_by_its_own_clock(self):
        got = report.owned_us(self.profile(), self.Cell)
        self.assertAlmostEqual(got, 60 * 0.25 + 40 * 0.25)
        self.assertAlmostEqual(
            report.owned_us(self.profile(), self.Cell, kernel=True), 10.0)
        self.assertEqual(report.by_clock_us(self.profile(), self.Cell), 0.0)

    def test_a_thread_by_the_clock_costs_what_the_cell_measured(self):
        # However many samples the profile took of it: here twice what
        # the cell's 4 seconds would give, three quarters in the kernel.
        p = self.profile(clock=(8000, 6000))
        self.assertAlmostEqual(report.by_clock_us(p, self.Ticking), 20.0)
        self.assertAlmostEqual(
            report.by_clock_us(p, self.Ticking, kernel=True), 15.0)
        # What is left of each clock is shared out by the query
        # threads' samples: a quarter of 55 µs of user time and of 25 µs
        # of kernel time, and the thread's 20 µs on top.
        self.assertAlmostEqual(report.owned_us(p, self.Ticking),
                               55 * 0.25 + 25 * 0.25 + 20.0)
        self.assertAlmostEqual(
            report.owned_us(p, self.Ticking, kernel=True), 25 * 0.25 + 15.0)
        # And the server keeps the rest: nothing is lost or made.
        self.assertAlmostEqual(
            report.owned_us(p, self.Ticking)
            + report.owned_us(p, self.Ticking, ["server"]), 100.0)

    def test_a_thread_busy_in_the_profile_and_idle_in_the_cell(self):
        # The profile caught the thread at work; the cell it is laid
        # beside ran before the thread had any. Its samples are out of
        # the sharing and it costs the cell nothing.
        p = self.profile(clock=(8000, 6000))
        self.assertEqual(report.by_clock_us(p, self.Cell), 0.0)
        self.assertAlmostEqual(report.owned_us(p, self.Cell),
                               60 * 0.25 + 40 * 0.25)

    def test_an_older_profile_has_the_thread_by_name_alone(self):
        p = self.profile(clock=(4000, 3000))
        del p["by_clock"]
        p["by_thread"] = {"one_connection": 20000, "supdb-maint": 4000,
                          "supdb-zbuild": 7}
        # supdb's samples are 9,000, 5,500 of them in the kernel: the
        # thread's 4,000 are taken to be in the kernel by that share.
        self.assertAlmostEqual(report.by_clock_us(p, self.Ticking), 20.0)
        self.assertAlmostEqual(
            report.by_clock_us(p, self.Ticking, kernel=True),
            20.0 * 5500 / 9000)
        self.assertAlmostEqual(
            report.owned_us(p, self.Ticking)
            + report.owned_us(p, self.Ticking, ["server"]), 100.0)

    def test_the_thread_s_part_is_its_owner_s_alone(self):
        p = self.profile(clock=(4000, 3000))
        self.assertEqual(report.by_clock_us(p, self.Ticking, ["server"]), 0.0)
        self.assertAlmostEqual(report.owned_us(p, self.Ticking, ["server"]),
                               55 * 0.75 + 25 * 0.75)


if __name__ == "__main__":
    unittest.main()
