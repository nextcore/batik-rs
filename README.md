# ⚡ Batik-RS (`.zl`) — Dynamic Scripting Runtime for Pakem-RS

> **Write like PHP/Laravel, Run at Rust Speed with Zero Rust Compilation.**

**Batik-RS** adalah *pure scripting runtime* dan *application orchestrator* berbasis Zeno Language (`.zl`) di atas **Pakem-RS Framework**. 

Dengan Batik-RS, Anda **tidak perlu mengompilasi kode Rust sama sekali** (*zero Rust compilation*). Anda cukup menulis file skrip `.zl` deklaratif (berisi rute, controller, validasi, dan transaksi bisnis), lalu menjalankannya langsung di atas mesin inti Rust yang sudah terkompilasi (*pre-compiled*).

---

## 💡 Mengapa Batik-RS?

1. **Tanpa Toolchain / Kompilasi Rust:**
   Tidak perlu menginstal `rustc` atau `cargo`, tidak perlu menunggu *build time*, dan bebas dari kerumitan *borrow checker / lifetimes*. Anda menulis logika bisnis semudah PHP / Python.
2. **Performa Native Rust:**
   Meskipun ditulis dalam skrip `.zl`, seluruh eksekusi berat (web server multi-thread Axum, connection pool database, transaksi ACID, kriptografi, dan financial math) dieksekusi langsung oleh engine **Pakem-RS** pada kecepatan penuh CPU.
3. **Agent-Friendly:**
   AI Agent (seperti Cursor, Claude Code, Antigravity) dapat membaca dokumentasi langsung via perintah `batik guide` dan menulis modul `.zl` baru tanpa terjebak *compilation error loop*.

---

## 🏛️ Arsitektur Tiga Tingkat (Tri-Tier Engine)

1. **`batik` (Runner & Scripting CLI, ~570 KB):** Runner ultra-ramping yang mem-parsing AST skrip `.zl` dan melakukan dispatching *lock-free multi-threaded* ke seluruh core CPU.
2. **`libbatik_bridge.so` (~400 KB):** Jembatan C-ABI FFI perantara yang mengelola alokasi memori secara aman.
3. **`libpakem.so` (~14 MB):** Pakem-RS Core Engine yang menyediakan Tokio Multi-Thread, Axum Web Server, SQL Connection Pool (PostgreSQL / MySQL / SQLite), ACID Transactions, Blade Template SSR, serta Financial Decimal Math (`rust_decimal`).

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
batik app.zl
```

### 3. Struktur Proyek Aplikasi (Laravel Style):
```text
my-app/
├── app.zl              # Master Router Bootstrap
├── routes/
│   ├── web.zl          # Route web & SSR Blade templates
│   └── api.zl          # Route REST API
├── app/
│   └── Controllers/    # Domain Controllers (*Controller.zl)
└── resources/
    └── views/          # Blade Template Views (*.blade.html)
```

### 4. Contoh Controller Finansial ACID di `.zl`:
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
