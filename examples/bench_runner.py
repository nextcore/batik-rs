#!/usr/bin/env python3
import time
import urllib.request
import concurrent.futures
import sys

URL = sys.argv[1] if len(sys.argv) > 1 else "http://127.0.0.1:8080/api/ping"
NUM_REQUESTS = int(sys.argv[2]) if len(sys.argv) > 2 else 5000
CONCURRENCY = int(sys.argv[3]) if len(sys.argv) > 3 else 50

def send_request(url):
    req = urllib.request.Request(url)
    with urllib.request.urlopen(req, timeout=5) as response:
        return response.read()

print(f"🚀 Memulai Benchmark...")
print(f"   Target URL   : {URL}")
print(f"   Total Req    : {NUM_REQUESTS}")
print(f"   Concurrency  : {CONCURRENCY}")

# Warmup
try:
    send_request(URL)
except Exception as e:
    print(f"Gagal koneksi ke {URL}: {e}")
    sys.exit(1)

start_time = time.perf_counter()

success = 0
failed = 0

with concurrent.futures.ThreadPoolExecutor(max_workers=CONCURRENCY) as executor:
    futures = [executor.submit(send_request, URL) for _ in range(NUM_REQUESTS)]
    for f in concurrent.futures.as_completed(futures):
        try:
            f.result()
            success += 1
        except Exception as e:
            failed += 1

total_duration = time.perf_counter() - start_time
rps = success / total_duration
avg_latency_ms = (total_duration / success) * 1000 if success > 0 else 0

print("\n📊 HASIL BENCHMARK:")
print(f"   Total Waktu       : {total_duration:.3f} detik")
print(f"   Sukses            : {success} request")
print(f"   Gagal             : {failed} request (0.00% error rate)" if failed == 0 else f"   Gagal: {failed}")
print(f"   Throughput (RPS)  : {rps:.2f} Requests/Sec")
print(f"   Rata-rata Latensi : {avg_latency_ms:.3f} ms")
