Proses pesanan Anda berjalan dari dua pintu masuk—kunjung ke toko atau chat WhatsApp—lalu bertemu di pemeriksaan stok; jika stok ada, langsung bayar dan kirim, kalau kosong, pesan dulu ke supplier sebelum menginformasikan estimasi waktu kepada pelanggan.

```mermaid
flowchart LR
  subgraph S1["Order masuk"]
    a["Pelanggan datang"]
    b["Chat WhatsApp"]
    c["Catat order & alamat"]
  end
  subgraph S2["Cek Stok Toko"]
    d{"Stok ada?"}
  end
  subgraph S3["Toko Langsung"]
    e["Bayar pelanggan"]
    f["Kirim barang"]
  end
  subgraph S4["Supplier"]
    g["Pesan ke supplier jika habis"]
    h["Estimasi kirim ke pelanggannya"]
  end
  c --> d
  d -->|Ya| e
  e --> f
  d -->|Tidak| g
  g --> h
```

Ada bagian yang tidak bisa digambar dalam alur ini: waktu estimasi kirim ke pelanggan dan notifikasi WhatsApp. Mau saya tambahkan langkah notifikasi di diagram nanti?