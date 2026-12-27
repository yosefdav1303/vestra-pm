Pesanan dicek stoknya dulu. Kalau kosong, toko pesan ke pemasok lalu stoknya dicek lagi.

```mermaid
flowchart LR
  a["Pesanan masuk"] --> b{"Stok ada?"}
  b -->|Ya| c["Siapkan barang"]
  b -->|Tidak| d["Pesan ke pemasok"]
  d --> b
  c --> e["Kirim ke pembeli"]
```

Pembayaran belum masuk ke alur ini.
