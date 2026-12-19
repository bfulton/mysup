-- sysbench's own prepare, with the seed applied.
--
-- sysbench 1.0.20 hands --rand-seed to libc's generator only on `run`
-- (print_run_mode in sysbench.c). On `prepare` the worker thread seeds
-- itself from libc's generator as it stands, and Ubuntu's LuaJIT has
-- already seeded that from a value that changes with every process
-- (str_hash_init_sse42, called as the library loads). So two loads
-- from one --rand-seed hold different rows.
--
-- This script changes nothing else: the table, the statements and the
-- order of the draws are oltp_common.lua's.

require("oltp_common")

local ffi = require("ffi")

ffi.cdef[[
void srandom(unsigned int seed);
void sb_rand_thread_init(void);
]]

local stock = sysbench.cmdline.commands.prepare[1]

local function seeded()
   assert(sysbench.opt.threads == 1,
          "one thread: each thread would draw from the same seed")
   assert(sysbench.opt.rand_seed ~= 0, "--rand-seed is needed")
   ffi.C.srandom(sysbench.opt.rand_seed)
   ffi.C.sb_rand_thread_init()
   stock()
end

sysbench.cmdline.commands.prepare =
   {seeded, sysbench.cmdline.PARALLEL_COMMAND}
