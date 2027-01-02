"""What is measured: the arms, the conditions, the workloads.

This file is the registered definition of the baseline. A number in
`bench/runs/` means what these tables say and nothing else, so a change
here is a change to the benchmark and belongs in the same commit as the
rows it produces.
"""

import os

MIB = 1 << 20
GIB = 1 << 30

# Where engine/build.sh leaves ha_mysup.so, and where the builds over other
# commits of supdb are kept for the arms that read through them.
ENGINE_BUILD = os.path.normpath(os.path.join(
    os.path.dirname(os.path.abspath(__file__)), "..", "..", "engine",
    "build"))
ENGINE_BUILDS = {"{mysup}": ENGINE_BUILD,
                 "{mysup-main}": ENGINE_BUILD + "-main",
                 "{mysup-review}": ENGINE_BUILD + "-review",
                 "{mysup-m3}": ENGINE_BUILD + "-m3"}

# -- conditions ----------------------------------------------------------
#
# rows:   rows in the one table. sysbench's select_random_points and
#         select_random_ranges refuse more than one table, so every test
#         runs against one table and the two conditions differ in its size.
# cache:  the engine's own cache (InnoDB buffer pool, RocksDB block cache).
# limit:  the cgroup memory limit on the server process. Every arm of a run
#         is held to it, what the kernel caches for it included.
# past:   whether the table is larger than that. MySup's is then brought to
#         rest under the limit before it is measured.
# isolation: the level every client runs at; --isolation names another.
# warmup: seconds of the workload itself before the first measured run.
# malloc: arms that run under an allocator other than the C library's,
#         as the shared library the server is started with.
#
# MyRocks runs with jemalloc under the limit because with glibc's
# allocator it is killed there. Its block cache holds 639 MiB by its own
# count either way; the process around it holds 730 MiB after one client
# thread has filled the cache, and 1,016 MiB five seconds after four
# threads start, in glibc's per-thread arenas. Held to one arena it stays
# under 830 MiB, and with jemalloc at 890 MiB at any thread count. A smaller
# cache does not save it: at 448 MiB glibc reaches the limit all the same.
# docs/baselines.md has the trials.

JEMALLOC = "libjemalloc.so.2"

CONDITIONS = {
    # Until 2026-12-31 no limit was set here.
    "mem": {"rows": 1_000_000, "cache": 2 * GIB, "limit": 3 * GIB,
            "past": False, "isolation": "REPEATABLE-READ",
            "warmup": 10, "preload": True, "malloc": {}},
    "limit": {"rows": 16_000_000, "cache": 640 * MIB, "limit": 1 * GIB,
              "past": True, "isolation": "REPEATABLE-READ",
              "warmup": 60, "preload": False,
              "malloc": {"myrocks": JEMALLOC}},
    # The harness's own check: seconds to run, proves nothing about engines.
    "smoke": {"rows": 50_000, "cache": 256 * MIB, "limit": 1 * GIB,
              "past": True, "isolation": "REPEATABLE-READ",
              "warmup": 2, "preload": True,
              "malloc": {"myrocks": JEMALLOC}},
}

# A sysbench row as the table declares it: id INT, k INT, c CHAR(120),
# pad CHAR(60), in latin1. Bytes on disk are reported against this.
ROW_BYTES = 4 + 4 + 120 + 60

# -- arms ----------------------------------------------------------------
#
# Every setting an arm changes from the server's default is listed here
# and written to the arm's my.cnf. {cache} is the condition's cache size.

COMMON = [
    ("skip-networking", None),
    ("character-set-server", "latin1"),
    ("collation-server", "latin1_swedish_ci"),
    ("max_connections", 256),
    # A buffer pool reloaded at startup makes a cold start partly warm.
    ("innodb_buffer_pool_load_at_startup", "OFF"),
    ("innodb_buffer_pool_dump_at_shutdown", "OFF"),
]

# The column-family options MyRocks' own tuning page gives in its example
# (facebook/mysql-5.6 wiki, "my.cnf tuning"), without the lines that size
# it for a 32 GB cache: LZ4 above the last level, ZSTD in it, a bloom
# filter, and index and filter blocks charged to the block cache so the
# cache size bounds them.
MYROCKS_CF = (
    "compression_per_level=kLZ4Compression;"
    "bottommost_compression=kZSTD;"
    "compression_opts=-14:6:0;"
    "block_based_table_factory={cache_index_and_filter_blocks=1;"
    "filter_policy=bloomfilter:10:false;whole_key_filtering=1};"
    "level_compaction_dynamic_level_bytes=true;"
    "optimize_filters_for_hits=true;"
    "compaction_pri=kMinOverlappingRatio"
)

# InnoDB is compiled in and holds system tables, so the other arms keep it
# but give it no memory to speak of.
INNODB_IDLE = [("innodb_buffer_pool_size", 32 * MIB)]


def mysup_settings(build):
    """MySup from a build of the engine, given the memory InnoDB gets for its
    cache. For MySup it is the memory for what is written and not yet in the
    files, and what supdb reckons that the kernel has for the files' pages,
    which only the condition's limit holds it to."""
    return INNODB_IDLE + [
        # In place of the server's own plugin directory: the last setting of a
        # name wins.
        ("plugin_dir", build),
        ("plugin_maturity", "experimental"),
        ("plugin-load-add", "ha_mysup.so"),
        ("mysup_memory_budget", "{cache}"),
    ]


INNODB = [
    ("innodb_buffer_pool_size", "{cache}"),
    ("innodb_flush_method", "O_DIRECT"),
    ("innodb_log_file_size", 1 * GIB),
    ("innodb_flush_log_at_trx_commit", 1),
]

# What InnoDB is given when it runs, by condition, after what its table was
# loaded with: the best that was found within the condition's limit, which
# docs/m5.md has, with what else was tried. In memory nothing beat the above.
INNODB_RUNNING = {"limit": [
    ("innodb_buffer_pool_size", 864 * MIB),
    ("innodb_log_file_size", 8 * GIB),
    ("innodb_adaptive_flushing_lwm", 70),
]}

# MyRocks' write buffers come on top of its block cache, and have no bound of
# their own: with the cache its table was loaded with, the limit had the kernel
# kill it in the first of the write tests. Besides, it keeps some that are
# written out already, to check transactions against. This is what held for as
# long as a cell of writes takes; 448 and 256 held for 90 s (docs/m5.md).
MYROCKS_RUNNING = {"limit": [
    ("rocksdb_block_cache_size", 320 * MIB),
    ("rocksdb_db_write_buffer_size", 128 * MIB),
]}

# The server's binary log, on the device before a commit is answered: a
# primary that loses nothing. Row events, since MySup writes no others.
BINLOG = [("log-bin", "binlog"), ("sync_binlog", 1),
          ("binlog_format", "ROW"), ("server_id", 1)]

# The log kept in InnoDB's own files, which 12.3 brought: InnoDB's changes
# and their events are on the device with one sync.
BINLOG_IN_INNODB = [("log-bin", None), ("binlog_storage_engine", "innodb"),
                    ("binlog_format", "ROW"), ("server_id", 1)]

# And in MySup's store, one commit with MySup's rows.
BINLOG_IN_MYSUP = [("log-bin", None), ("binlog_storage_engine", "mysup"),
                   ("binlog_format", "ROW"), ("server_id", 1)]

ARMS = {
    "innodb": {
        "engine": "innodb",
        "title": "InnoDB",
        "settings": INNODB,
        "running": INNODB_RUNNING,
    },
    # InnoDB with the optimizer's index dives off for IN lists of five
    # values or more: it then estimates rows from stored statistics. M0
    # found the dives to be half of InnoDB's cost in select_random_points,
    # and this is the setting an InnoDB user has against them. Not the
    # goal's baseline; measured beside it to show what the setting is
    # worth against a candidate.
    "innodb-nodive": {
        "engine": "innodb",
        "title": "InnoDB, no index dives for IN lists",
        "settings": [
            ("innodb_buffer_pool_size", "{cache}"),
            ("innodb_flush_method", "O_DIRECT"),
            ("innodb_log_file_size", 1 * GIB),
            ("innodb_flush_log_at_trx_commit", 1),
            ("eq_range_index_dive_limit", 5),
        ],
    },
    # MyRocks, compressed as its users run it. A reference, measured in
    # M0 beside InnoDB; not a rival for the goal since 2026-11-27.
    "myrocks": {
        "engine": "rocksdb",
        "title": "MyRocks",
        "settings": INNODB_IDLE + [
            ("plugin-load-add", "ha_rocksdb.so"),
            ("rocksdb_block_cache_size", "{cache}"),
            ("rocksdb_block_size", 16384),
            ("rocksdb_use_direct_reads", "ON"),
            ("rocksdb_use_direct_io_for_flush_and_compaction", "ON"),
            ("rocksdb_flush_log_at_trx_commit", 1),
            ("rocksdb_default_cf_options", MYROCKS_CF),
        ],
        "running": MYROCKS_RUNNING,
    },
    # MyRocks as the server ships it: the arm the brief measured. Kept to
    # tie this harness to those numbers and to show what the tuned arm
    # changes.
    "myrocks-default": {
        "engine": "rocksdb",
        "title": "MyRocks, server defaults",
        "settings": INNODB_IDLE + [
            ("plugin-load-add", "ha_rocksdb.so"),
            ("rocksdb_block_cache_size", "{cache}"),
            ("rocksdb_use_direct_reads", "ON"),
            ("rocksdb_use_direct_io_for_flush_and_compaction", "ON"),
            ("rocksdb_flush_log_at_trx_commit", 1),
        ],
    },
    # MySup, from engine/. It has no cache of its own to size: supdb maps
    # its files and reads the memory it may use from the server's cgroup.
    # Its log is on the device at every commit; no setting says otherwise.
    "mysup": {
        "engine": "mysup",
        "title": "MySup",
        "settings": mysup_settings("{mysup}"),
        # supdb builds its compact form when it sees memory pressure. A
        # load has none, so under a limit the load ends with the table
        # read under that limit until its files stop changing.
        "rest_under_limit": True,
    },
    # MySup with one of supdb's options moved off its default, to price
    # the option beside the default. The tables hold the same rows. Under
    # a limit they are the same files: these arms open the table the
    # default arm loaded and brought to rest there, with their one setting
    # changed, so that the option is the only difference. In memory each
    # loads its own, since no compact form is built there unless the
    # arm's own setting builds it.
    "mysup-prefetch": {
        "engine": "mysup",
        "title": "MySup, a range's bytes asked for ahead",
        "settings": mysup_settings("{mysup}") + [
            ("mysup_read_advice", "prefetch"),
        ],
        "rested_table_of": "mysup",
    },
    "mysup-off": {
        "engine": "mysup",
        "title": "MySup, the raw form alone",
        "settings": mysup_settings("{mysup}") + [
            ("mysup_zpages", "off"),
        ],
        "rested_table_of": "mysup",
    },
    "mysup-always": {
        "engine": "mysup",
        "title": "MySup, the compact form always read",
        "settings": mysup_settings("{mysup}") + [
            ("mysup_zpages", "always"),
        ],
        "rested_table_of": "mysup",
    },
    "mysup-always-prefetch": {
        "engine": "mysup",
        "title": "MySup, the compact form always read and a range asked "
                 "for ahead",
        "settings": mysup_settings("{mysup}") + [
            ("mysup_zpages", "always"),
            ("mysup_read_advice", "prefetch"),
        ],
        "rested_table_of": "mysup",
    },
    # A range read from the compact form asked for ahead at every range
    # (`Options::zpages_scan_prefetch`): the pages the range will cross
    # are asked for before the first is read. Beside supdb's own choice
    # of form, and with the compact form always read. Without it supdb
    # asks by its own count of the ranges' faults, from its `7f3cbb8` on,
    # and asked nothing before.
    "mysup-scanahead": {
        "engine": "mysup",
        "title": "MySup, a range through the compact form asked for ahead",
        "settings": mysup_settings("{mysup}") + [
            ("mysup_scan_prefetch", "on"),
        ],
        "rested_table_of": "mysup",
    },
    "mysup-always-scanahead": {
        "engine": "mysup",
        "title": "MySup, the compact form always read and a range through "
                 "it asked for ahead",
        "settings": mysup_settings("{mysup}") + [
            ("mysup_zpages", "always"),
            ("mysup_scan_prefetch", "on"),
        ],
        "rested_table_of": "mysup",
    },
    # MySup over another commit of supdb, reading the same table in the same
    # run, so that what a change of supdb's is worth is not read off two runs
    # on a host whose speed moved between them. bench/README.md says how the
    # two are built.
    "mysup-main": {
        "engine": "mysup",
        "title": "MySup on supdb's main",
        "settings": mysup_settings("{mysup-main}"),
        "rested_table_of": "mysup",
    },
    "mysup-review": {
        "engine": "mysup",
        "title": "MySup on supdb's review commit",
        "settings": mysup_settings("{mysup-review}"),
        "rested_table_of": "mysup",
    },
    # MySup as it was at the end of M3 (3753503), from a build of its own: what
    # M4 cost or gave where there is no log. The two do not read each
    # other's tables.
    "mysup-m3": {
        "engine": "mysup",
        "title": "MySup after M3",
        "settings": mysup_settings("{mysup-m3}"),
        "rest_under_limit": True,
    },
    # With the binary log on, each over the table of the arm without.
    "innodb-binlog": {
        "engine": "innodb",
        "title": "InnoDB, binary log",
        "settings": INNODB + BINLOG,
        "running": INNODB_RUNNING,
        "table_of": "innodb",
    },
    "innodb-binlog-inside": {
        "engine": "innodb",
        "title": "InnoDB, binary log inside InnoDB",
        "settings": INNODB + BINLOG_IN_INNODB,
        "running": INNODB_RUNNING,
        "table_of": "innodb",
        "against": "innodb-binlog",
    },
    "mysup-binlog": {
        "engine": "mysup",
        "title": "MySup, binary log",
        "settings": mysup_settings("{mysup}") + BINLOG,
        "table_of": "mysup",
        "against": "innodb-binlog",
    },
    "mysup-binlog-inside": {
        "engine": "mysup",
        "title": "MySup, binary log inside MySup",
        "settings": mysup_settings("{mysup}") + BINLOG_IN_MYSUP,
        "table_of": "mysup",
        "against": "innodb-binlog-inside",
    },
    # No lookup, no row: what a query costs before any engine.
    "blackhole": {
        "engine": "blackhole",
        "title": "BLACKHOLE",
        "settings": INNODB_IDLE + [("plugin-load-add", "ha_blackhole.so")],
    },
}

# The arms the goal is measured against: MySup's throughput is reported
# test by test as a ratio to theirs, taken in the same run. InnoDB alone
# since 2026-11-27; MyRocks was a second rival before that.
BASELINE_ARMS = ("innodb",)

# What is being tried against the goal. The goal's table shows these
# beside the rival; the other arms are for reference and have tables of
# their own.
CANDIDATE_ARMS = ("mysup", "mysup-off", "mysup-always", "mysup-prefetch",
                  "mysup-always-prefetch", "mysup-scanahead",
                  "mysup-always-scanahead", "mysup-main", "mysup-review",
                  "mysup-m3", "innodb-nodive", "innodb-binlog",
                  "innodb-binlog-inside", "mysup-binlog",
                  "mysup-binlog-inside")


def rival_of(arm):
    """Which arm a candidate's ratios are to: InnoDB's, or where a binary
    log is on, InnoDB's with one."""
    return ARMS[arm].get("against", BASELINE_ARMS[0])


# Where MySQL names a thing differently, or ships it differently. MariaDB
# has no binary log unless asked; MySQL has one unless told not to, and
# every arm here runs without. MySQL builds BLACKHOLE in. Percona's MyRocks
# registers its plugins under names, MariaDB's by library.
MYSQL_COMMON = [("skip-log-bin", None), ("loose-mysqlx", "OFF")]
MYSQL_RENAMES = {"innodb_log_file_size": "innodb_redo_log_capacity"}
MYSQL_DROPS = {("plugin-load-add", "ha_blackhole.so")}


ISOLATIONS = ("REPEATABLE-READ", "READ-COMMITTED")


def running_settings(arm, condition, cond):
    """What a run sets that has no part in how a table is loaded: the level
    its clients run at, and what the arm is given under that condition, after
    its own settings and so in their place."""
    return [("transaction-isolation", cond["isolation"])] + \
        ARMS[arm].get("running", {}).get(condition, [])


def arm_settings(arm, cache, kind="mariadb"):
    out = list(COMMON)
    if kind == "mysql":
        out += MYSQL_COMMON
    for k, v in ARMS[arm]["settings"]:
        if kind == "mysql":
            if (k, v) in MYSQL_DROPS:
                continue
            k = MYSQL_RENAMES.get(k, k)
        v = {"{cache}": cache, **ENGINE_BUILDS}.get(v, v)
        out.append((k, v))
    return out


# -- workloads -----------------------------------------------------------
#
# Each is one sysbench 1.0 test with the options given. `per_event` is the
# number of statements one event sends, for the reader; the rows record
# what sysbench counted.

_ONLY = ["--skip_trx=on", "--point_selects=0", "--simple_ranges=0",
         "--sum_ranges=0", "--order_ranges=0", "--distinct_ranges=0",
         "--range_size=100"]


def _only(which):
    return [o if not o.startswith(f"--{which}=") else f"--{which}=1"
            for o in _ONLY]


WORKLOADS = {
    # One statement per event, so CPU per query is CPU per event.
    "oltp_point_select": {
        "test": "oltp_point_select", "opts": [], "writes": False,
        "what": "SELECT c FROM sbtest1 WHERE id=?"},
    "sum100": {
        "test": "oltp_read_only", "opts": _only("sum_ranges"),
        "writes": False,
        "what": "SELECT SUM(k) FROM sbtest1 WHERE id BETWEEN ? AND ?+99"},
    "range100": {
        "test": "oltp_read_only", "opts": _only("simple_ranges"),
        "writes": False,
        "what": "SELECT c FROM sbtest1 WHERE id BETWEEN ? AND ?+99"},
    # sysbench's tests as shipped.
    "oltp_read_only": {
        "test": "oltp_read_only", "opts": [], "writes": False,
        "what": "BEGIN; 10 point selects; 4 range queries of 100 rows "
                "(plain, SUM, ORDER BY, DISTINCT); COMMIT"},
    "select_random_points": {
        "test": "select_random_points", "opts": [], "writes": False,
        "what": "SELECT id,k,c,pad FROM sbtest1 WHERE k IN (10 values)"},
    "select_random_ranges": {
        "test": "select_random_ranges", "opts": [], "writes": False,
        "what": "SELECT count(k) FROM sbtest1 WHERE k BETWEEN ? AND ?+5 "
                "OR ... (10 ranges)"},
    "oltp_write_only": {
        "test": "oltp_write_only", "opts": [], "writes": True,
        "what": "BEGIN; UPDATE k; UPDATE c; DELETE; INSERT; COMMIT"},
    "oltp_read_write": {
        "test": "oltp_read_write", "opts": [], "writes": True,
        "what": "oltp_read_only's reads and oltp_write_only's writes in "
                "one transaction"},
    "oltp_update_index": {
        "test": "oltp_update_index", "opts": [], "writes": True,
        "what": "UPDATE sbtest1 SET k=k+1 WHERE id=?"},
    "oltp_update_non_index": {
        "test": "oltp_update_non_index", "opts": [], "writes": True,
        "what": "UPDATE sbtest1 SET c=? WHERE id=?"},
    "oltp_insert": {
        "test": "oltp_insert", "opts": [], "writes": True,
        "what": "INSERT INTO sbtest1 (id,k,c,pad) VALUES (0,?,?,?)"},
}

SUITES = {
    # Nothing measured: for a run that only profiles.
    "none": [],
    # The brief's per-query tables: one statement, one client thread.
    "micro": [("oltp_point_select", 1), ("sum100", 1), ("range100", 1)],
    # The two range statements with every vCPU busy. The point select at
    # four threads is already in "read".
    "micro4": [("sum100", 4), ("range100", 4)],
    "read":[(w, t) for w in ("oltp_point_select", "oltp_read_only",
                              "select_random_points", "select_random_ranges")
             for t in (1, 4)],
    "write": [(w, t) for w in ("oltp_write_only", "oltp_read_write",
                               "oltp_update_index", "oltp_update_non_index",
                               "oltp_insert")
              for t in (1, 4)],
}

# BLACKHOLE answers nothing, so only the one-statement workloads mean
# anything on it.
BLACKHOLE_WORKLOADS = {"oltp_point_select", "sum100", "range100"}

# The plans the optimizer chose, recorded per arm so that a difference in
# plan is seen and not mistaken for a difference in engine.
EXPLAINS = {
    "oltp_point_select": "SELECT c FROM sbtest1 WHERE id=500",
    "sum100": "SELECT SUM(k) FROM sbtest1 WHERE id BETWEEN 500 AND 599",
    "range100": "SELECT c FROM sbtest1 WHERE id BETWEEN 500 AND 599",
    "order100": "SELECT c FROM sbtest1 WHERE id BETWEEN 500 AND 599 "
                "ORDER BY c",
    "distinct100": "SELECT DISTINCT c FROM sbtest1 WHERE id BETWEEN 500 "
                   "AND 599 ORDER BY c",
    "select_random_points":
        "SELECT id, k, c, pad FROM sbtest1 WHERE k IN "
        "(101,1202,2303,3404,4505,5606,6707,7808,8909,9910)",
    "select_random_ranges":
        "SELECT count(k) FROM sbtest1 WHERE " + " OR ".join(
            f"k BETWEEN {a} AND {a + 5}" for a in range(1000, 11000, 1000)),
}
