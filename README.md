# ⚡ Batik-RS (`.zl`) — High-Performance Enterprise Application Platform

> **Write like PHP/Laravel, Run at Rust Speed with Zero Compile Time.**

Batik adalah platform pengembangan backend dan enterprise application berbasis Zeno Language (`.zl`). Logika bisnis, controller, route, dan model ditulis secara deklaratif dan dinamis tanpa waktu kompilasi (*Zero Compilation Business Logic*), namun dieksekusi dengan kecepatan penuh Rust dan integritas data perbankan (ACID).

---

## 🏛️ Arsitektur Tiga Tingkat (Tri-Tier Engine)

1. **`batik` (Runner & CLI):** Runner ultra-ramping (~570 KB) yang mem-parsing AST skrip `.zl` dan melakukan dispatching *lock-free multi-threaded* ke seluruh core CPU.
2. **`libbatik_bridge.so`:** Jembatan C-ABI FFI perantara yang aman dan cepat.
3. **`libpakem.so`:** Pakem-RS Core Engine yang menyediakan Tokio Multi-Thread, Axum Web Server, SQL Connection Pool (PostgreSQL / MySQL / SQLite), ACID Transactions, Blade Template SSR, serta Financial Decimal Math (`rust_decimal`).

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
