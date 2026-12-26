# Vestra Bot | PRD dan rencana implementasi native

## Masalah dan tujuan
Pengguna ingin pekerjaan berulang di Tasks selesai tanpa mengetik prompt berulang. Dari AI Assistant, sembunyikan navigasi workspace dan buka Vestra Bot. Back kembali ke halaman asal. Pertahankan komponen Rune, tema, dan kemampuan chat lama. Tidak ada bot contoh atau aktivitas palsu.

## Acuan alur
- [Grok Automations](https://grok.com/news/grok-automations) mengatur pemicu lalu melaporkan hasil. Terapkan jadwal lokal dan riwayat.
- [CopilotKit OpenBot](https://github.com/CopilotKit/OpenBot) menghubungkan bot ke alat dan menampilkan hasil untuk disetujui. Gunakan Tasks dan Notes lokal.
- [Nod](https://github.com/n8n-io/nod) meminta persetujuan sebelum bertindak. Pisahkan membaca, meninjau, dan menyimpan.

## Alur dan kriteria penerimaan
1. Vestra tersedia saat pertama dibuka. Tambah bot dengan nama dan instruksi. Setiap bot punya chat, pengaturan otomatisasi, dan hasil sendiri. Data Tasks dan Notes tetap milik workspace bersama.
2. Halaman kerja menampilkan pekerjaan yang bisa dijalankan, status jadwal, hasil terbaru dan tindakan. Chat terpisah menggunakan provider yang sudah dikonfigurasi dan instruksi bot. Data chat lama tetap milik Vestra.
3. Jalankan ringkasan tugas hari ini dan terlambat, atau pantau tugas bertenggat. Hasil berasal dari SQLite tanpa kunci AI. Pengguna bisa menjalankan manual, mengaktifkan dan menjeda pemicu. Jadwal harian berjalan sekali setelah jam yang dipilih ketika aplikasi aktif, termasuk saat membuka aplikasi lagi pada hari yang sama.
4. Hasil otomatis masuk antrean lokal dengan waktu dan nama bot. Tinjau lalu simpan sebagai catatan atau abaikan. Cegah penyimpanan ganda. Jangan panggil provider otomatis.
5. Data bertahan setelah restart. Pengguna dapat kembali ke workspace dan melihat hasil yang disimpan di Notes.

## Risiko dan batas
Tugas berubah setelah laporan dibuat. Tampilkan waktu pengambilan. Batasi riwayat dan ukuran laporan. Jangan mencampur percakapan antarbot atau mengalihkan jawaban yang sedang diproses. Aplikasi yang sepenuhnya ditutup tidak menjalankan proses. Integrasi situs, email, kontrol komputer, dan layanan OS berada di luar versi ini. Pemantauan tenggat menghasilkan laporan lokal, belum alarm OS.

## Urutan eksekusi
- [x] Mesin lokal dan tes SQLite di native/src/bots.rs. Uji jadwal, perubahan tenggat, jeda, restart, persetujuan dan deduplikasi.
- [x] Pisahkan penyimpanan chat dan instruksi di pages/assistant.rs. Verifikasi kompatibilitas chat lama.
- [x] Hubungkan navigasi, siklus aplikasi, UI Rune dan terjemahan. Verifikasi Back, pembuatan bot, pemilihan bot dan hasil.
- [x] Jalankan cargo test dan build native, cek casing, lalu periksa UI dengan workspace uji terpisah.

## Verifikasi build dev Windows

Pada 22 Desember 2026, 317 tes native lulus dan 3 tes integrasi eksternal dilewati. Uji Rune pada executable terpasang memakai workspace sementara dan memeriksa data langsung di SQLite. Alur mencakup navigasi keluar dan masuk, bot kedua, perubahan tenggat setelah restart, pembuatan tugas tindak lanjut, penyimpanan laporan, persetujuan tugas dari chat dan Undo. Undo mengarsipkan tugas dengan status cancelled. Provider AI eksternal belum diuji langsung.

Dari root repo, gunakan toolchain native dan Node 24 untuk mengulang pengujian.

```powershell
Set-Location native
cargo test --locked --features dev-install
cargo build --locked --features dev-install
Set-Location ..
node scripts/test-bots-dev.mjs
```

Vestra Dev memakai data di %APPDATA%\com.vestra.productivity.dev dan layanan keyring Vestra Dev AI. Pengaturan provider perlu diisi terpisah. Aplikasi dev membuka jendela utama saja, tanpa tray, Notch, hotkey global dan pemeriksaan pembaruan. Versi stabil tetap memakai folder dan identitas proses lamanya.

Pemantauan memeriksa perubahan setiap 15 detik. Satu bot menyimpan maksimal 50 laporan dengan prioritas pada laporan yang belum ditinjau. Tiap bagian menampilkan hingga 30 tugas beserta jumlah sisanya. Instruksi bot mengatur respons provider di chat. Dua otomatisasi memakai aturan lokal tetap. Tindakan Create follow-up task membuka formulir tugas dengan salinan laporan, lalu pengguna mengonfirmasi pembuatan tugas.

## Status distribusi

Rilis publik ditahan. Sebelum publikasi perlu uji provider yang dipilih, peninjauan pemisahan data dan migrasi pada salinan workspace representatif, serta persetujuan pemilik untuk rilis. Tidak ada paket rilis atau tag yang dibuat.
