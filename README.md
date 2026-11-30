# ⚡ Batik-RS (`.btk`) — Framework-Agnostic Scripting Runtime for Rust Web Engines

> **Write like PHP/Laravel, Run at Rust Speed with Zero Rust Compilation.**

**Batik-RS** adalah *framework-agnostic scripting runtime* dan *application orchestrator* berbasis Batik Script (`.btk`). 

Batik-RS memisahkan logika bisnis dari engine biner: Anda menulis rute, controller, validasi, dan alur transaksi bisnis dalam skrip `.btk` deklaratif yang dinamis (**tanpa perlu mengompilasi Rust**), sementara seluruh beban kerja berat dieksekusi oleh mesin inti Rust *pre-compiled* pilihan Anda di kecepatan penuh CPU.

---

## 🌐 Pluggable & Framework-Agnostic (Bebas Lock-in)

Batik-RS tidak terkunci pada satu framework Rust tertentu. Melalui antarmuka **C-ABI Slot Architecture (`libbatik_bridge.so`)**, backend engine dapat ditukar secara modular:

```text
                      ┌────────────────────────┐
                      │    BATIK-RS RUNNER     │
                      │  (AST & .btk Evaluator) │
                      └───────────┬────────────┘
                                  │ C-ABI (slot, payload)
                      ┌───────────▼────────────┐
                      │   libbatik_bridge.so   │
                      └───────────┬────────────┘
         ┌────────────────────────┼────────────────────────┐
         │                        │                        │
┌────────▼──────────┐    ┌────────▼──────────┐    ┌────────▼──────────┐
│  Pakem-RS Engine  │    │  Actix-Web Core   │    │  Axum / Salvo     │
│ (Default Battery) │    │  (Pluggable .so)  │    │  (Pluggable .so)  │
└───────────────────┘    └───────────────────┘    └───────────────────┘
```

- **Default Engine:** Menggunakan **Pakem-RS Core** (`libpakem.so`) yang menyediakan baterai lengkap: Web Server Axum, Tokio Multi-Thread, SQLx Connection Pool (PostgreSQL / MySQL / SQLite), Transaksi ACID, SSR Blade View Engine, Crypto, dan Financial Math (`rust_decimal`).
- **Pluggable Engine:** Dapat dipasangkan dengan backend engine Rust lain (Actix-Web, Salvo, Poem, dll) cukup dengan mengarahkan jembatan FFI tanpa mengubah kode bisnis `.btk`.

---

## 💡 Mengapa Menggunakan Batik-RS?

1. **Zero Rust Compilation:**
   Tidak perlu menginstal `rustc` atau `cargo`, tidak perlu menunggu *build time*, dan bebas dari kerumitan *borrow checker / lifetimes*. Pengembang menulis kode bisnis semudah PHP / Python.
2. **Performa & Keamanan Native Rust:**
   Seluruh I/O jaringan, multi-thread concurrency, mutasi saldo anti-race condition, dan komputasi finansial berjalan langsung di level native Rust.
3. **Agent-First Architecture:**
   AI Agent (seperti Cursor, Claude Code, Antigravity) dapat membaca dokumentasi langsung via perintah `batik guide` dan menulis modul `.btk` baru tanpa terjebak *compilation error loop*.

---

## 🏛️ Arsitektur Tiga Tingkat (Tri-Tier Engine)

1. **`batik` (Runner & Scripting CLI, ~570 KB):** Runner ultra-ramping yang mem-parsing AST skrip `.btk` dan melakukan dispatching *lock-free multi-threaded* ke seluruh core CPU.
2. **`libbatik_bridge.so` (~400 KB):** Jembatan C-ABI FFI perantara yang mengelola alokasi memori secara aman.
3. **Core Engine `.so` (Default: `libpakem.so`):** Mesin performa tinggi penyedia web server, database pool, dan kriptografi.

---

## 🚀 Panduan Cepat

### 1. Periksa Panduan Resmi via CLI:
```bash
batik guide
# Atau dalam format teks human-readable:
batik guide --text
```

### 2. Menjalankan Aplikasi:
```bash
batik app.btk
```

### 3. Struktur Proyek Aplikasi (Laravel Style):
```text
my-app/
├── app.btk              # Master Router Bootstrap
├── routes/
│   ├── web.btk          # Route web & SSR Blade templates
│   └── api.btk          # Route REST API
├── app/
│   └── Controllers/    # Domain Controllers (*Controller.btk)
└── resources/
    └── views/          # Blade Template Views (*.blade.html)
```

### 4. Contoh Controller Finansial ACID di `.btk`:
```zl
on "post:/api/v1/finance/transfer" (req) {
    var err = req.validate("from_acc:required|to_acc:required|amount:min:1000")
    if err != "" { return req.error(err) }

    var from_acc = req.input("from_acc")
    var to_acc = req.input("to_acc")
    var amount = req.input("amount")

    // Mulai transaksi database ACID
    var tx = DB.begin()
    var tx_id = json_get(tx, "tx_id")

    // Atomic debit & kredit (anti race-condition)
    DB.tx_decrement(tx_id, "accounts:code:" + from_acc + ":balance:" + amount)
    DB.tx_increment(tx_id, "accounts:code:" + to_acc + ":balance:" + amount)
    Audit.record("TRANSFER", "accounts", from_acc, "Transfer to " + to_acc)

    // Commit transaksi fisik
    DB.commit(tx_id)

    return response.json("ok:true|status:COMPLETED")
}
```

---

## 📜 Lisensi
Apache License 2.0.
