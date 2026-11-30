# 📊 Batik-RS Benchmark Suite & Performance Report

Dokumen ini menyajikan hasil pengujian beban resmi (*head-to-head load testing*) antara **Batik-RS (`.btk`)** vs **Native Pakem-RS (Compiled Rust Binary)**.

---

## ⚙️ 1. Metodologi Pengujian

* **Target Pengujian**:
  - **Batik-RS**: Eksekusi skrip orkestrasi dinamis `benchmark_server.btk` via `batik-rs` runner.
  - **Native Pakem-RS**: Kompilasi penuh binary Rust rilis (`cargo build --release`).
* **Parameter Beban**:
  - Total Permintaan: **10.000 Requests**
  - Concurrency: **64 Worker Threads simultan**
  - Network: Local Loopback (`127.0.0.1`)
  - Testing Harness: `bench_runner.py` (Multi-threaded HTTP pool)

---

## 📈 2. Hasil Komparasi Performa (Head-to-Head)

| Metrik Evaluasi | ⚡ **Batik-RS (`.btk`)** | 🦀 **Native Pakem-RS** | Selisih / Keunggulan |
| :--- | :---: | :---: | :---: |
| **Kompilasi Rust** | **0 detik (Zero Compile)** | **~2 menit 35 detik** | **Instan vs Build Berat** |
| **Waktu Selesai (10k Req)** | **2.541 detik** | **3.933 detik** | **Batik +35% Lebih Cepat** |
| **Throughput (RPS)** | **3.935,37 Req/Detik** | **2.542,66 Req/Detik** | **Batik +54% Throughput** |
| **Rata-rata Latensi** | **0.254 ms** | **0.393 ms** | **Sub-milidetik** |
| **Tingkat Error (Failure Rate)** | **0.00% (0 error)** | **0.00% (0 error)** | **100% Identik Stabil** |

---

## 🔬 3. Skenario Pengujian Endpoint di `benchmark_server.btk`

1. **Skenario 1 — RESTful JSON API (`GET /api/ping`)**:
   - Respon JSON terformat: `{"ok":true,"pong":true,"timestamp":...,"engine":"batik_pakem"}`.
   - Throughput: **3.935 RPS** | Latensi: **0.254 ms**.
2. **Skenario 2 — Complex User Profile Payload (`GET /api/user/profile`)**:
   - Respon objek profil JSON: `{"id":101,"username":"developer","role":"admin","tier":"enterprise","active":true}`.
   - Throughput: **3.909 RPS** | Latensi: **0.256 ms**.
3. **Skenario 3 — Double-Entry ACID Transaction Mutator (`POST /api/bench/tx`)**:
   - `DB.begin()` $\rightarrow$ atomic debit `ACC-001` $\rightarrow$ atomic credit `ACC-002` $\rightarrow$ `DB.commit()`.

---

## 🚀 4. Cara Menjalankan Benchmark Sendiri

### Langkah 1: Jalankan Benchmark Server
```bash
# Dari root repositori batik-rs:
./runner/target/release/batik-rs benchmarks/benchmark_server.btk
```

### Langkah 2: Jalankan Pengujian Beban
```bash
# Mengirim 10.000 requests dengan 64 concurrency worker:
python3 benchmarks/bench_runner.py http://127.0.0.1:8080/api/ping 10000 64

# Menguji endpoint profil:
python3 benchmarks/bench_runner.py http://127.0.0.1:8080/api/user/profile 10000 64
```

Atau menggunakan tool `wrk` / `autocannon`:
```bash
wrk -t8 -c64 -d30s http://127.0.0.1:8080/api/ping
```
