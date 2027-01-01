/* How many writes a second the disk takes, and for how long.
 *
 *   gcc -O2 -pthread -o /tmp/diskwrites bench/tools/diskwrites.c
 *   dd if=/dev/urandom of=FILE bs=4M count=1024 oflag=direct
 *   /tmp/diskwrites FILE MIB MODE BLOCK THREADS SECS RATE
 *
 * O_DIRECT reads and writes of BLOCK bytes inside FILE, which has been
 * written before and is MIB long. MODE is w, r, s (writes one after another,
 * each thread in its own part of the file) or the percent that read. RATE
 * is how many a second in all, 0 for as many as the disk takes. Prints for
 * each second: its number, operations, their mean and their p99 in ms.
 */
#define _GNU_SOURCE
#include <fcntl.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#define SLOTS 96
#define SECOND 1000000000L

static int fd, block, threads, reads, in_order;
static long blocks, rate;
static atomic_int done;
static atomic_long ops, nanos, slots[SLOTS];

static long now(void)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * SECOND + t.tv_nsec;
}

/* Slot i ends at 10 us times 1.2 to the i. */
static int slot(long ns)
{
    double end = 10e3;
    int i = 0;
    while (ns > end && i < SLOTS - 1) {
        end *= 1.2;
        i++;
    }
    return i;
}

static void *go(void *arg)
{
    long me = (long)arg, turn = 0, part = blocks / threads;
    unsigned long s = me * 7919 + 88172645463325252UL;
    long every = rate ? SECOND * threads / rate : 0, next = now();
    void *buf;

    if (posix_memalign(&buf, 4096, block))
        exit(1);
    memset(buf, (int)me + 1, block);
    while (!done) {
        long at, t;
        ssize_t n;
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        if (every) {
            long wait = next - now();
            if (wait > 0) {
                struct timespec ts = {wait / SECOND, wait % SECOND};
                nanosleep(&ts, NULL);
            } else if (wait < -SECOND)
                next = now();
            next += every;
        }
        at = in_order ? me * part + turn++ % part : (long)((s >> 20) % blocks);
        t = now();
        n = (long)(s % 100) < reads ? pread(fd, buf, block, at * block)
                                    : pwrite(fd, buf, block, at * block);
        if (n != block) {
            perror("read or write");
            exit(1);
        }
        t = now() - t;
        ops++;
        nanos += t;
        slots[slot(t)]++;
    }
    return NULL;
}

int main(int argc, char **argv)
{
    pthread_t ids[256];
    long last;

    if (argc != 8 || (threads = atoi(argv[5])) < 1 || threads > 256) {
        fprintf(stderr, "usage: %s FILE MIB r|w|s|PERCENT BLOCK THREADS "
                        "SECS RATE\n", argv[0]);
        return 2;
    }
    in_order = *argv[3] == 's';
    reads = *argv[3] == 'r' ? 100 : atoi(argv[3]);
    block = atoi(argv[4]);
    rate = atol(argv[7]);
    blocks = (atol(argv[2]) << 20) / block;
    fd = open(argv[1], O_RDWR | O_DIRECT);
    if (fd < 0) {
        perror(argv[1]);
        return 1;
    }
    for (long i = 0; i < threads; i++)
        pthread_create(&ids[i], NULL, go, (void *)i);
    last = now();
    for (int i = 0; i < atoi(argv[6]); i++) {
        long t, n, ns, seen = 0;
        double end = 0.01, p99 = 0;
        sleep(1);
        t = now();
        n = atomic_exchange(&ops, 0);
        ns = atomic_exchange(&nanos, 0);
        for (int j = 0; j < SLOTS; j++, end *= 1.2) {
            seen += atomic_exchange(&slots[j], 0);
            if (!p99 && seen * 100 >= n * 99)
                p99 = end;
        }
        printf("%d %.0f %.3f %.2f\n", i, (double)n * SECOND / (t - last),
               n ? ns / 1e6 / n : 0.0, p99);
        fflush(stdout);
        last = t;
    }
    done = 1;
    for (int i = 0; i < threads; i++)
        pthread_join(ids[i], NULL);
    return 0;
}
