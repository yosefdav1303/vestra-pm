# Vestra Bot V2
## PRD untuk memberi pekerjaan lewat bahasa sehari-hari

**Draf untuk ditinjau · 23 Desember 2026 · Vestra PM desktop, Rust dan Rune**

**Saat pengguna membuka Vestra Bot, pertanyaan pertama adalah “Apa yang ingin kamu bereskan?”** Kalau pengguna belum tahu harus mengetik apa, ia bisa memilih catatan rapat dan meminta Vestra mengambil tindak lanjutnya. Ia langsung melihat tugas yang bisa dibuat, termasuk mana yang sudah ada. Hanya jika ia meminta “lakukan setiap selesai rapat”, Vestra menawarkan pemantauan catatan baru. Pengguna tidak perlu memilih jam untuk peristiwa seperti ini.

Dokumen ini mengusulkan perilaku produk. Versi dev terpasang tetap mengikuti [PRD V1](vestra-bot.md). Rilis publik tetap ditahan. Nama proyek, angka, waktu, dan hasil dalam contoh percakapan adalah ilustrasi pengujian. Aplikasi tidak mengisi workspace pengguna dengan contoh tersebut.

| Yang ingin ditinjau | Bagian |
|---|---|
| Seperti apa rasanya memakai bot? | [Pengalaman pertama](#pengalaman-pertama) · [Tampilan](#tampilan) |
| Kenapa alur lama perlu berubah? | [Review V1](#review-v1) · [Pembanding](#pembanding) |
| Bagaimana Vestra memahami instruksi? | [Bahasa pengguna](#bahasa-pengguna) · [Waktu dan pemantauan](#waktu-dan-pemantauan) |
| Bagaimana memeriksa jawaban dan asal informasinya? | [Pencarian workspace dan web](#pencarian) · [Uji validitas sumber](#uji-pencarian) |
| Seberapa jauh bot boleh bekerja? | [Kemampuan](#kemampuan) · [Banyak bot](#banyak-bot) · [Izin](#izin) |
| Apa yang terjadi kalau ada masalah? | [Kelanjutan pekerjaan](#kelanjutan-pekerjaan) · [Peralihan dari V1](#peralihan-dari-v1) |
| Kapan hasilnya bisa disebut setara? | [Target kesetaraan](#target-kesetaraan) · [Uji penerimaan](#uji-penerimaan) · [Keputusan produk](#keputusan-produk) |

<a id="pengalaman-pertama"></a>
## 1. Pengalaman pertama

Setelah pengguna memilih **AI Assistant**, Vestra langsung siap menerima pekerjaan. Pengguna boleh mengetik satu kalimat, memilih catatan atau file yang sedang dibuka, atau meminta contoh. Mereka tidak perlu memilih mode, membuat bot, menulis instruksi sistem, atau menentukan jadwal.

### Satu permintaan, satu hasil yang bisa diperiksa

> **Pengguna**  
> Aku harus mulai dari mana hari ini?
>
> **Vestra**  
> Mulai dari **Periksa invoice**. Tugas ini terlambat dua hari dan menghalangi persetujuan pembayaran. Setelah itu, **Kirim revisi desain** jatuh tempo pukul 15.00.  
> [Buka tugas pertama]   [Lihat sumber]

Di contoh ini, hubungan antartugas harus tercatat di sumber. Jika data hanya memuat tenggat, Vestra cukup menyebut tenggat. Pengguna sudah mendapat manfaat meski berhenti di sini. Tidak ada pengaturan baru yang aktif.

> **Pengguna**  
> Yang proyek Toko saja. Besok dan seterusnya kasih tahu seperti ini tiap aku mulai kerja.
>
> **Vestra**  
> Mulai besok, saat kamu pertama kali membuka Vestra setiap hari, aku akan menampilkan hingga tiga tugas proyek Toko yang paling mendesak beserta alasannya di sini. Kalau tidak ada, aku tidak akan mengirim pemberitahuan.  
> [Aktifkan ringkasan]   [Ubah]   [Batal]

Pengguna bisa menjawab “Hari kerja aja” sebelum menekan **Aktifkan ringkasan**. Vestra memperbarui kalimat yang sama. Setelah aktif, hasil menyertakan **Ubah** dan **Jeda**. Jika pengguna memilih waktu tertentu, Vestra menampilkan waktu berikutnya dengan zona waktunya. Seluruh alur ini bisa selesai tanpa membuka pemilih jam.

> **Pengguna**  
> Kalau tenggat desain mundur, siapkan pesan buat klien.
>
> **Vestra**  
> Aku akan memantau tenggat **Kirim revisi desain**. Kalau mundur, aku siapkan draf di sini untuk kamu periksa. Aku belum akan mengirimnya.  
> [Mulai pantau]   [Ubah]   [Batal]

Saat ada perubahan, Vestra memperlihatkan tanggal lama, tanggal baru, sumber dan draf. Satu klik membuka hasil sebenarnya. Pengiriman memerlukan penerima terverifikasi dan persetujuan tersendiri. Jika layanan pesan belum tersedia, pengguna tetap bisa menyalin draf.

**Ukuran keberhasilan pengalaman ini** adalah pengguna bisa menjelaskan pekerjaan yang akan dilakukan, di mana melihat hasil, apa yang sudah berubah, dan cara menghentikannya.

### Pengguna dan kebutuhan

| Pengguna | Kebutuhan utama | Jalan paling pendek |
|---|---|---|
| Pengguna baru yang belum tahu harus mengetik apa | Memahami manfaat dalam satu percobaan | Pilih contoh yang memakai data sendiri atau tempel catatan |
| Pengelola proyek | Melihat risiko, menindaklanjuti, lalu meninjau perubahan | Minta hasil, periksa sumber, setujui pilihan |
| Pengguna yang sering mengulang pekerjaan | Menyerahkan pekerjaan yang sama tanpa menjelaskan dari awal | Lanjutkan dari hasil dengan “lakukan ini tiap Jumat” |
| Pengguna mahir | Mengatur cakupan, biaya, sumber, dan delegasi | Buka rincian pekerjaan terkait tanpa mengubah tampilan pengguna lain |

<a id="review-v1"></a>
## 2. Review V1

Tinjauan ini memakai [layar dev](vestra-bot-dev.png), [halaman bot](../native/src/pages/bot_view.rs), [mesin laporan](../native/src/bots.rs), [alur percakapan](../native/src/pages/assistant.rs), [aksi lokal](../native/src/pages/assistant_act.rs) dan [uji alur aplikasi](../scripts/test-bots-dev.mjs). Dampak pada pengguna di bawah merupakan hipotesis desain berdasarkan keluhan pemilik produk. Tim masih perlu mengujinya dengan pengguna baru.

| Yang terlihat atau terjadi sekarang | Pertanyaan yang muncul | Keputusan V2 |
|---|---|---|
| AI Assistant membuka Automations. Open chat berada di kanan atas. | “Aku harus klik apa supaya bisa minta bantuan?” | Masukan langsung aktif. Percakapan dan hasil pekerjaan berada pada halaman yang sama. |
| Jam 09.00 dan dua panah tampil sebelum pengguna menyebut waktu. | “Ini sudah jalan? Harus pilih jam dulu?” | Sembunyikan kontrol waktu sampai pengguna menyebut waktu atau memilih untuk mengubahnya. |
| Daily review dan Due date changes tersedia untuk semua bot. | “Kalau bikin bot baru, apa bedanya?” | Setiap bot mendapat tugas, sumber, aturan, dan hasil sesuai mandatnya. Tidak menyalakan pekerjaan contoh. |
| Instructions memengaruhi chat dengan model. Dua laporan lokal memakai aturan tetap. | “Kenapa laporan Rani tidak mengikuti instruksiku?” | Perlihatkan hasil terjemahan instruksi ke pekerjaan yang dapat dijalankan. Nyatakan batas sebelum mengaktifkan. |
| Monitoring tampil di bawah nama bot. | “Yang dipantau apa?” | Tulis objek yang dipantau pada pekerjaannya. Contoh “Memantau tenggat proyek Toko”. |
| Laporan yang hanya perlu dibaca berlabel Needs approval. | “Kalau aku setuju, apa yang akan berubah?” | Bedakan hasil baru, pertanyaan, dan tindakan yang menunggu izin. Membaca laporan tidak memerlukan persetujuan. |
| Create follow-up task menyalin laporan ke formulir. | “Tugasnya sebenarnya apa?” | Susun draf tugas yang dapat dikerjakan. Tautkan laporan sebagai sumber dan tampilkan informasi yang belum diketahui. |
| [Pencarian web di Assistant](../native/src/pages/assistant_web.rs) umumnya memakai judul, tautan, dan cuplikan hasil. [Jalur chat](../native/src/pages/assistant.rs) mengenali frasa pencarian tertentu. | “Link ini benar mendukung jawaban, atau sekadar muncul di hasil pencarian?” | Pahami permintaan biasa, baca sumber tujuan, tunjukkan bukti per klaim dan nyatakan bila verifikasi belum berhasil. |

**Yang dipertahankan.** Navigasi asli Vestra PM di luar halaman bot, tombol Back, bot utama Vestra, penambahan bot, percakapan tersimpan, folder, sumber, memori, alat lampiran, Canvas, kontrol model, dukungan lokal, dan Undo yang sudah tersedia. V2 tidak merombak Home, Tasks, Notes, atau desain global.

<a id="pembanding"></a>
## 3. Pembanding

Tim menilai alur yang dijelaskan oleh pembuat produk. Tabel ini tidak menyatakan bahwa tim sudah menjalankan pengujian langsung di ketiga layanan. OpenBot di sini merujuk pada CopilotKit/OpenBot.

| Acuan | Kemampuan yang relevan | Keputusan untuk Vestra |
|---|---|---|
| [Grok Bot](https://grok.com/news/introducing-grok-bot) | Pengguna menyerahkan pekerjaan lewat pesan. Beberapa bot dapat berkoordinasi, memakai komputer sendiri, dan mempelajari cara kerja yang dicontohkan. | Satu bot utama menerima tujuan, mengoordinasikan bantuan, dan mengembalikan satu hasil. Pengguna boleh mengajarkan langkah untuk dipakai lagi. |
| [Grok Automations](https://grok.com/news/grok-automations) | Permintaan dapat dimulai dari percakapan, dijalankan saat ada peristiwa atau jadwal, dan dicoba manual. | Pengguna dapat melanjutkan dari hasil yang sudah cocok. Isi, sumber, waktu, dan tujuan tetap bisa diperiksa. |
| [OpenBot](https://github.com/CopilotKit/OpenBot) | Alat terhubung, hasil interaktif, pengambilalihan oleh manusia, dan izin tindakan berada dalam alur kerja bot. | Hasil membuka tugas, dokumen, atau draf sebenarnya. Pengguna dapat mengambil alih satu langkah dan mengembalikannya ke bot. |
| [Nod](https://github.com/n8n-io/nod) dan [panduan jadwal Nod](https://nod.n8n.io/docs/use/schedules/) | Pengguna dapat memeriksa memori, membandingkan perubahan, meminta pengulangan setelah hasil, dan meninjau tindakan sensitif. Jadwal bergantung pada mesin pelaksana. | Simpan acuan awal untuk pemantauan, hindari duplikasi, tunjukkan kapan pekerjaan berikutnya berjalan dan jelaskan batas perangkat. |

**Arti setara di PRD ini.** Pengguna dapat menyerahkan skenario kerja yang sama dan memperoleh hasil yang dapat diperiksa di tujuan yang benar. Matriks di bagian 12 menetapkan bukti yang diperlukan. Kemiripan layar, jumlah menu, atau jawaban yang terdengar meyakinkan tidak cukup sebagai bukti.

<a id="tampilan"></a>
## 4. Tampilan

### 4.1 Pengguna pertama kali masuk

Contoh susunan konten di bawah menjelaskan urutan dan prioritas. Komponen, tipografi, ukuran, tema, dan interaksi mengikuti [DESIGN.md](../DESIGN.md).

```text
‹ Kembali     Vestra Bot                                      Cari     + Baru

+ Tambah bot        Vestra
                    Apa yang ingin kamu bereskan?
Vestra              ┌─────────────────────────────────────────────────────┐
                    │ Tulis permintaan atau tempel catatan…               │
Riwayat             │ Lampirkan                              Kirim        │
                    └─────────────────────────────────────────────────────┘
                    Lihat contoh
```

- Klik **AI Assistant** menyembunyikan sidebar workspace. Satu kolom kiri menggantikannya untuk bot dan riwayat. **Kembali** mengembalikan halaman, item, posisi gulir, dan kondisi sidebar sebelumnya. Pembukaan langsung tanpa halaman asal kembali ke Home.
- Vestra langsung terpilih. Kolom input mendapat fokus. **Tambah bot** selalu mudah ditemukan, termasuk saat kolom kiri dilipat. Pengguna dapat mengetik “Buatkan bot untuk urusan proyek Toko” di Vestra.
- Saat tidak ada riwayat, sembunyikan judul bagian kosong. Jangan mengisi bot tambahan, obrolan, statistik, rekomendasi palsu, status aktif, atau kartu laporan bawaan.
- **Lihat contoh** membuka paling banyak tiga pilihan yang bisa dikerjakan pada kondisi sekarang. Bila Tasks berisi data, tawarkan **Pilih tugas terpenting hari ini**. Bila Notes sedang dibuka, tawarkan **Ambil tindak lanjut dari catatan ini**. Bila workspace kosong, tawarkan **Tempel catatan rapat** atau **Buat tugas pertama**. Pilihan yang membutuhkan isi langsung memfokuskan tempat memasukkannya.
- Bila pengguna meminta bantuan dari satu objek, tampilkan tautan sumber yang bisa dilepas. Hanya gunakan objek terpilih. Membuka dari sidebar umum tidak otomatis memberi akses ke seluruh file. Pertanyaan dari Home tetap bisa langsung dikirim ke Vestra.

### 4.2 Saat pekerjaan berjalan dan sesudahnya

Contoh alur dengan data ilustrasi setelah pengguna meminta “Ambil tindak lanjut dari catatan rapat Toko”.

```text
‹ Kembali     Vestra Bot  /  Tindak lanjut rapat Toko

+ Tambah bot       Tindak lanjut rapat Toko
Vestra
                   2 tugas siap diperiksa. 1 tugas sudah ada.
Riwayat            Sumber  ·  Catatan rapat Toko  ·  Buka catatan
Rapat Toko
                   ☑ Periksa invoice        Jumat          Ubah
                   ☑ Kirim revisi desain    Belum ada tanggal      Ubah
                   ↗ Hubungi vendor         Sudah ada di Tasks

                   Buat 2 tugas             Batal

                   Tulis lanjutan…
```

Selama pemeriksaan, tampilkan “Vestra sedang memeriksa Tasks untuk menghindari duplikat” dengan **Lihat langkah** dan **Hentikan**. Ganti status itu dengan hasil di atas saat pemeriksaan selesai. Sesudah pengguna membuat dua tugas, tombol berubah menjadi **Buka 2 tugas** dan **Urungkan** jika tersedia. Hasil yang sama tetap berada dalam riwayat. Pengguna tidak perlu mencari pesan terakhir untuk mengetahui hasil.

| Keadaan | Yang terlihat lebih dulu | Kendali yang tersedia |
|---|---|---|
| Permintaan singkat | Jawaban langsung beserta sumber yang mendukung | Buka sumber, lanjutkan |
| Pekerjaan panjang | Langkah nyata yang sedang berlangsung dan hasil sementara | Lihat langkah, hentikan, tinggalkan halaman |
| Bot memerlukan informasi | Satu pertanyaan dengan pilihan yang relevan | Pilih, jawab bebas, batal |
| Draf siap | Perubahan, tujuan, dan jumlah item terpilih | Edit, pilih sebagian, konfirmasi spesifik, batal |
| Pekerjaan selesai | Apa yang terjadi dan tautan bukti | Buka hasil, urungkan bila tersedia, kerjakan lagi |
| Kembali setelah beberapa waktu | Keputusan yang tertunda dan hasil baru milik pengguna | Buka pekerjaan terkait, lanjutkan permintaan lain |

**Saat dipakai berulang kali.** Di bawah masukan tampilkan hanya pekerjaan nyata yang memerlukan perhatian. Tampilkan maksimal tiga, sisanya lewat **Lihat semua**. Di kolom kiri, **Pekerjaan saya** muncul setelah ada pekerjaan tersimpan atau berjalan. Isinya dapat dipilah berdasarkan hal yang menunggu pengguna, sedang berjalan, berulang, atau selesai. Riwayat chat lama tetap tersedia. Tidak ada halaman wajib yang memisahkan bertanya, melakukan, dan meninjau.

**Aksesibilitas dan bahasa.** Pastikan fokus terlihat, Tab mengikuti urutan baca, Enter mengirim, Shift+Enter membuat baris baru, dan Esc menutup rincian tanpa membatalkan pekerjaan. Jangan menjadikan Enter pada kolom teks sebagai persetujuan perubahan. Umumkan perubahan status bagi pembaca layar. Gunakan teks dan ikon untuk status. Pada jendela sempit, lipat kolom kiri dan ubah rincian hasil menjadi satu kolom tanpa menyembunyikan Kembali, Hentikan, atau tujuan tindakan. Periksa tema terang, gelap, serta pembesaran teks.

<a id="bahasa-pengguna"></a>
## 5. Bahasa pengguna

### 5.1 Cara Vestra menentukan maksud

Pengguna menyebut hasil yang diinginkan. Vestra menentukan apakah perlu menjawab, mengusulkan perubahan, menunggu waktu, atau memantau peristiwa. Satu permintaan dapat mengandung beberapa maksud yang harus dipisahkan. **Tanpa permintaan untuk mengulang, kerjakan sekali sekarang.** Waktu yang disebut bisa merujuk pada data, tenggat tugas, atau kapan bot harus bekerja.

| Ucapan pengguna | Perilaku yang diharapkan | Hal yang tidak boleh terjadi |
|---|---|---|
| “Besok jam 9 ada tugas apa?” | Cari sekarang pada tanggal dan jam tersebut. Tampilkan tanggal lokal yang dipakai. | Membuat pengingat atau jadwal. |
| “Buat tugas cek invoice buat besok jam 9.” | Tampilkan draf tugas dengan tenggat yang jelas. | Mengatur bot agar berjalan besok. |
| “Besok jam 9 tolong cek invoice mana yang telat.” | Tawarkan satu pemeriksaan di masa depan, sebut sumber dan waktu berikutnya. | Mengulang setiap hari. |
| “Tiap pagi siapin prioritas gue.” | Tawarkan saat pertama membuka Vestra tiap hari, dengan pilihan jam tertentu. | Memilih jam tetap diam-diam. |
| “Kalau tanggal berubah, kabarin.” | Gunakan tugas yang sedang dibahas jika tunggal. Tanyakan objeknya bila ada beberapa. | Menanyakan jam, atau memantau seluruh workspace tanpa persetujuan. |
| “Lakukan setiap selesai rapat.” | Dari hasil tindak lanjut rapat, tawarkan “Saat kamu memberi tag #siap-ditinjau pada catatan rapat proyek Toko, aku akan menyiapkan draf tugas di sini.” Jika pemantauan tag belum tersedia, tawarkan tindakan manual **Siapkan tindak lanjut** dari catatan. | Membaca semua catatan saat sedang diketik atau membuat tugas otomatis. |
| “Jangan kirim dulu, bikinin draf aja.” | Tampilkan draf yang bisa diedit. | Mengirim, menjadwalkan kiriman, atau meminta akses kirim. |
| “Kayak tadi, tapi buat proyek A dan dalam bahasa Inggris.” | Pakai bentuk hasil terakhir, ganti cakupan dan bahasa untuk satu kali. | Menyalin isi proyek sebelumnya atau mengubah rutinitas aktif. |
| “Udah, stop yang laporan Jumat.” | Jika tepat satu yang cocok, jeda segera dan tawarkan pembatalan jeda. Jika ada dua, tampilkan pilihan. | Menjeda semua pekerjaan bot. |
| “Tolong urus proyek ini.” | Tawarkan hasil konkret seperti **Cek yang terlambat** atau **Siapkan laporan**. | Mengubah data berdasarkan tebakan. |

**Satu pertanyaan pada satu waktu.** Jika dua proyek bernama sama, tanyakan “Toko yang mana?” dan tampilkan pembeda dari data yang boleh dilihat. Simpan bagian permintaan yang sudah jelas. Jangan menanyakan ulang informasi yang tersedia. Izinkan jawaban bebas, pilihan langsung, koreksi, dan pembatalan kapan saja. Jika rincian yang hilang tidak mengubah keputusan, gunakan asumsi yang mudah dikoreksi dan sebutkan di hasil.

### 5.2 Bila pengguna tidak tahu harus berkata apa

- Pengguna dapat membuka Notes, memilih teks, lalu memilih **Minta bantuan Vestra**. Vestra membawa pilihan tersebut sebagai sumber yang terlihat dan menawarkan tindakan yang masuk akal. Contoh dari Tasks adalah **Cari hambatan**, dari Notes adalah **Ambil tindak lanjut**, dan dari Projects adalah **Rangkum minggu ini**.
- Pengguna yang menulis “Bisa apa?” mendapat contoh sesuai akses dan data yang benar-benar tersedia. Memilih satu contoh menampilkan atau menjalankan permintaan baca yang jelas. Contoh untuk penulisan selalu menghasilkan draf.
- Tanggapan “lebih singkat”, “jangan masukkan yang sudah selesai”, atau “pakai format ini lagi” mengubah hasil terkait. Tanyakan **Gunakan juga untuk laporan berikutnya?** hanya bila ada pekerjaan berulang yang relevan. Percakapan biasa tidak otomatis menjadi preferensi permanen.

<a id="waktu-dan-pemantauan"></a>
## 6. Waktu dan pemantauan

### 6.1 Dari hasil yang disukai menjadi pekerjaan berulang

**Jalur langsung.** Pengguna dapat meminta pekerjaan berulang sejak kalimat pertama. Vestra menyusun satu kalimat yang bisa diperiksa, dengan **Lihat contoh hasil** bila pengguna ingin mencoba dahulu. Pengguna tidak wajib menjalankan pekerjaan pertama sekarang.

**Jalur setelah hasil.** Setelah hasil yang cocok, pengguna boleh mengetik “ulangi tiap Senin” atau memilih **Ulangi secara rutin** di menu hasil. Tampilkan saran singkat hanya jika permintaan mengisyaratkan kebiasaan atau pekerjaan yang sama berulang. Hormati penolakan. Jangan menempelkan ajakan berlangganan pada setiap jawaban.

Contoh pengguna memilih “Setiap Senin 08.30, tiga poin aja, khusus proyek Toko”. Dengan tanggal contoh 23 Desember 2026 dan zona Asia/Jakarta, Vestra menampilkan pratinjau berikut.

> Setiap Senin pukul 08.30 WIB, aku akan membaca Tasks proyek Toko dan menampilkan tiga prioritas beserta alasannya di Vestra Bot. Mulai Senin, 28 Desember 2026.  
> [Aktifkan]   [Coba sekarang]   [Ubah]   [Batal]

**Coba sekarang** mengambil data nyata satu kali tanpa mengaktifkan pengulangan, mengubah tugas, atau mengirim pesan. Jika butuh layanan berbayar atau akses baru, jelaskan dahulu. **Ubah** menerima bahasa bebas. “Geser ke 08.45” mempertahankan sumber, bentuk hasil, tujuan, dan hari. Tampilkan perubahan sebelum disimpan. Jika dibatalkan, versi lama tetap berjalan.

### 6.2 Informasi yang harus dipahami produk

| Unsur | Aturan |
|---|---|
| Hasil | Simpan permintaan asli beserta versi terkini yang disetujui. Pertahankan konteks “seperti tadi” sebagai instruksi yang berdiri sendiri. Ambil data terbaru tiap kali. |
| Cakupan | Catat workspace, bot, proyek, objek, akun dan pengecualian secara spesifik. Nama yang berubah tidak boleh mengalihkan pekerjaan ke objek baru. |
| Kapan | Dukung sekarang, satu kali nanti, saat pertama dibuka, hari tertentu, interval, dan saat sesuatu berubah. Jam hanya diperlukan untuk pekerjaan yang memang menuntut waktu tepat. |
| Tujuan | Hasil pribadi di Vestra Bot sebagai pilihan awal. Beri tahu pengguna sebelum memakai tujuan lain. Pisahkan pemberitahuan singkat, hasil lengkap, serta tindakan di luar Vestra. |
| Persetujuan | Satu keputusan untuk mengaktifkan pemantauan atau jadwal yang jelas. Setiap perubahan data dan pengiriman tetap mengikuti bagian 9. |
| Pengelolaan | Tampilkan kapan terakhir berhasil, kapan berikutnya atau kondisi yang ditunggu, pemilik, tujuan, dan batas perangkat. Sediakan Ubah, Jeda, Lanjutkan, Coba sekarang, dan Hapus. |

Unsur di atas dipakai produk untuk menafsirkan pekerjaan. Pengguna tidak wajib mengisi enam kolom.

### 6.3 Aturan waktu yang dapat diprediksi

- Untuk “tiap pagi” tanpa jam, usulkan **saat pertama membuka Vestra setiap hari**, termasuk jika pembukaan pertama terjadi siang. Bila aplikasi sudah terbuka saat hari berganti, gunakan interaksi pertama hari baru. Jika pengguna menginginkan jam pasti, tanyakan sekali. “Setiap hari kerja” berarti Senin sampai Jumat kecuali kalender kerja yang dipilih menyatakan lain.
- Untuk jam tertentu, tampilkan waktu lokal hingga menit dan tanggal berikutnya. “Jam 8” yang ambigu perlu pilihan **08.00** atau **20.00**. Jadwal proyek dengan zona eksplisit mengikuti zona tersebut. Saat berpindah zona, tunjukkan padanan lokal. Jam musiman yang terlewat memakai menit valid pertama, jam yang berulang berjalan sekali.
- Jendela tertutup, aplikasi keluar, dan komputer mati adalah kondisi berbeda. Versi lokal aktif saat aplikasi berjalan. Bila terlewat, ringkasan harian menyusul sekali pada hari yang sama dengan cap waktu sebenarnya. Ringkasan mingguan menyusul sekali sebelum periode berikutnya. Pemeriksaan sekali yang sudah kedaluwarsa menawarkan **Periksa sekarang**. Pesan keluar yang terlambat tidak terkirim sendiri.
- Pemantauan dimulai dengan mencatat kondisi awal. Beri kabar hanya untuk perubahan yang diminta. Bedakan mundur, maju, baru diberi tenggat, tenggat dihapus, selesai, dibatalkan, atau sumber tak dapat dibaca. Tidak perlu alarm saat kondisi awal dicatat kecuali pengguna memintanya.
- Jika hanya dapat membandingkan keadaan terakhir, katakan “Berubah sejak terakhir diperiksa”. Jangan mengarang urutan peristiwa saat perangkat mati. Saat dijeda, tidak ada pemeriksaan baru. Saat dilanjutkan, ambil acuan baru dan tawarkan **Lihat perubahan selama jeda** jika datanya ada.
- Bila ada pekerjaan identik, tampilkan yang aktif dan tawarkan **Ubah yang ini**. Jadwal serupa dengan tujuan berbeda perlu penjelasan. Klik ganda, pengiriman ulang, atau perangkat kedua tidak boleh menciptakan dua pelaksanaan untuk kejadian yang sama.

<a id="kemampuan"></a>
## 7. Kemampuan yang harus terasa dalam pemakaian

### 7.1 Skenario kerja utama

| Permintaan | Yang dikerjakan Vestra | Hasil yang membuktikan pekerjaan |
|---|---|---|
| “Mana yang perlu aku selesaikan hari ini?” | Periksa tugas aktif dalam cakupan, tenggat, prioritas dan hambatan yang tercatat. Abaikan tugas selesai, dibatalkan, dan dihapus. | Maksimal tiga prioritas, alasan per item, tautan Tasks, dan akses ke sisanya. Jika tidak ada, jelaskan cakupan pencarian. |
| “Dari catatan ini, buat tugas yang belum ada.” | Temukan keputusan dan tindak lanjut, bandingkan dengan Tasks serta tautan lama. Periksa sumber lagi saat disetujui. | Daftar draf yang bisa dipilih. Tugas lama tetap punya tautan. Tugas baru menaut ke catatan dan proyek asal. |
| “Apa yang menghambat proyek Toko minggu ini?” | Bandingkan perubahan status, pekerjaan selesai, tenggat yang bergeser dan keputusan rapat dalam periode yang terlihat. Pisahkan fakta dari dugaan. | Ringkasan proyek beserta tanggal, sumber per temuan, pertanyaan terbuka, dan opsi menyiapkan tindak lanjut. |
| “Susun waktu buat tiga prioritas itu sebelum Jumat.” | Cari slot yang tersedia dalam Calendar yang diizinkan, hitung benturan dan kebutuhan durasi. Tanya bila durasi mengubah kelayakan. | Pratinjau slot. Sesudah konfirmasi, buka entri Calendar yang dibuat. Jangan menggeser janji lain. |
| “Baca dua proposal ini, bandingkan deadline dan biaya.” | Periksa hanya file yang dipilih. Sebutkan dokumen atau halaman yang tidak terbaca. | Perbandingan yang menaut ke bagian dokumen. Kolom yang tidak ditemukan tetap ditandai. Pengguna bisa menyimpan ke Notes. |
| “Siapkan bahan rapat dengan klien besok.” | Cocokkan acara, keputusan terakhir, tugas terbuka, dan bila diizinkan percakapan email terkait. | Ringkasan satu halaman, tautan sumber dan pertanyaan yang perlu dijawab. Pengguna dapat mengedit sebelum menyimpan atau membagikan. |
| “Cek portal vendor, kalau tanggal kirim mundur kasih tahu tim.” | Baca status pesanan pada situs yang disetujui, bandingkan dengan kondisi awal, susun pesan saat kondisi cocok. | Bukti tanggal lama dan baru, tautan pesanan, penerima serta draf. Hanya setelah pengguna menyetujui, tunjukkan bukti kirim. |

Dua alur pertama harus tetap dapat dipakai tanpa layanan eksternal pada data terstruktur. Vestra sudah memiliki dasar untuk [tindak lanjut rapat](../native/src/pages/meeting_data.rs) dan [laporan mingguan](../native/src/pages/weekly.rs). Keduanya perlu diuji lagi ketika dipanggil dari Bot. Kemampuan lintas aplikasi dan browser merupakan target lanjutan.

### 7.2 Pekerjaan dengan beberapa langkah

> **“Cek proyek yang terancam terlambat, cari penyebabnya dari rapat terakhir, buat tindak lanjut dan siapkan update buat tim.”**

1. Tentukan proyek yang boleh dibaca. Gunakan sinyal yang dapat dilacak seperti tenggat terlewat atau hambatan eksplisit. Tampilkan apa yang diperiksa melalui **Lihat langkah**.
2. Baca catatan terkait. Bila akses kurang, selesaikan bagian yang masih bisa dikerjakan. “Aku menemukan dua tugas terlambat. Aku belum bisa memeriksa catatan rapat.” Tawarkan **Pilih catatan**.
3. Bentuk satu hasil berisi temuan, bukti, dan perubahan yang diusulkan. Tanyakan hanya keputusan yang memengaruhi hasil, seperti dua pemilik dengan nama serupa.
4. Pengguna boleh menyetujui satu dari beberapa draf. Sesudah menyimpan, baca kembali hasil dari Tasks. Perbarui draf pesan sesuai tindakan yang benar-benar berhasil.
5. Tampilkan isi pesan, kanal, penerima, akun pengirim, dan lampiran sebelum konfirmasi. Pengguna dapat menutup pesan tanpa membatalkan tugas yang sudah dibuat.
6. Akhiri dengan ringkasan seperti “1 tugas dibuat, 1 dilewati, pesan masih berupa draf.” Sertakan tautan untuk tiap hasil. Jika satu langkah gagal, tawarkan **Lanjutkan dari sini**.

### 7.3 Lokal, model, dan alat tambahan

**Tanpa kunci AI.** Sediakan jalur langsung untuk prioritas berbasis tanggal dan status, pencarian sumber, laporan proyek terstruktur, perubahan tenggat, serta draf tugas dari masukan terstruktur. Tampilkan pilihan yang bisa dipakai jika kalimat bebas belum dikenali. Pertahankan fungsi lama termasuk pemecahan tugas, pengaturan tenggat, dan perapian Canvas.

**Dengan model.** Gunakan instruksi bot yang dipilih untuk menafsirkan variasi bahasa, merangkum bahan bebas, mengusulkan langkah, dan menyusun draf. Ubah instruksi yang dapat dijalankan secara lokal menjadi aturan yang terlihat. Bila tugas rutin tetap membutuhkan model, tampilkan penyedia, cakupan yang akan dikirim, dan batas biaya sebelum aktivasi. Saat model gagal, jangan diam-diam menghapus filter, mengganti penyedia, atau menyebut hasil pencarian sederhana sebagai analisis lengkap.

**Dengan layanan yang terhubung.** Tawarkan sambungan hanya saat dibutuhkan. Contoh sasaran mencakup Gmail untuk korespondensi, Calendar untuk waktu, serta GitHub untuk isu proyek. Jelaskan manfaat spesifik dan cakupan akun. Jika pengguna menolak, lanjutkan bagian lokal yang sah. Untuk situs tanpa integrasi, gunakan lingkungan browser bot yang terpisah, dengan kontrol pemeriksaan dan pengambilalihan pengguna.

<a id="pencarian"></a>
### 7.4 Pencarian workspace dan web yang bisa diperiksa

**Syarat inti V2 sejak tahap A.** Pengguna dapat mencari dari kolom Vestra yang sama tanpa memilih mesin pencari, menghafal perintah, atau membuat jadwal. Vestra memperlihatkan asal jawaban, kapan informasinya berlaku, dan bagian mana yang belum pasti. Pencarian publik harus dapat bekerja tanpa memberi bot kendali atas browser pribadi.

#### Menentukan tempat mencari

| Permintaan | Tindakan Vestra |
|---|---|
| “Cari keputusan terakhir soal desain di proyek Toko.” | Telusuri sumber proyek yang diizinkan. Tampilkan keputusan, tanggal dan tautan ke bagian catatan. Jika hanya ada usulan, jangan sebut keputusan final. |
| “Cari di web apakah pendaftaran acara ini diperpanjang.” | Cari pengumuman penyelenggara, buka dan baca ketentuan untuk acara, lokasi, dan tahun yang tepat. Tautkan kalimat tentang perpanjangan ke bukti. |
| “Versi terbaru aplikasi ini apa?” | Kenali kebutuhan informasi terkini meski pengguna tidak menyebut kata “web”. Jika akses belum diizinkan, tawarkan **Cek di web** sekali dengan nama produk yang akan dicari. |
| “Bandingkan penawaran di PDF ini dengan harga resmi sekarang.” | Ambil rincian penawaran secara lokal. Cari hanya nama produk publik dan variannya. Pisahkan harga dari PDF, harga web, dan selisih hasil perhitungan. |
| “Cek berita ini benar atau enggak.” | Periksa klaim inti, tanggal peristiwa, sumber awal, dan konfirmasi independen. Sebutkan apa yang didukung, dibantah, atau belum dapat dipastikan. |
| “Cari di catatanku aja, jangan pakai internet.” | Batasi ke sumber lokal yang diminta. Jangan mengirim kueri atau isi catatan ke layanan daring, termasuk model jarak jauh. Jika data kurang, jelaskan batasnya. |

Jika maksud “cari harga terakhir” bisa merujuk ke penawaran internal atau harga publik, tanya **Di penawaran tersimpan atau di web?** dengan pilihan **Penawaran**, **Web**, atau **Keduanya**. Untuk pencarian yang jelas, langsung kerjakan sesuai akses. Saat mencari, tampilkan **Mencari di Tasks**, **Mencari di web**, atau **Memeriksa sumber** sesuai langkah aktual. Pengguna bisa menghentikannya.

#### Yang membuat jawaban layak dipercaya

1. **Temukan objek yang benar.** Cocokkan nama, versi, wilayah, periode, dan ruang lingkup. Pencarian lokal mencakup judul dan isi Notes, Tasks, Projects, serta bagian Files yang bisa dibaca. Bedakan kecocokan nama file dari bukti di dalamnya. Kecualikan data di luar izin sebelum menilai hasil. Periksa dokumen terbaru bila ada revisi.
2. **Baca bukti aslinya.** Judul, peringkat, iklan dan cuplikan mesin pencari hanya membantu menemukan sumber. Buka halaman tujuan, bagian PDF, atau data terstruktur dari penerbit. Pastikan materi yang terbaca benar-benar mendukung klaim. Sumber yang terkunci, kosong, atau gagal dibuka tidak boleh menjadi bukti. Tautan yang belum terbaca boleh ditampilkan terpisah dengan keterangan yang jelas.
3. **Pilih sumber sesuai klaim.** Utamakan pengumuman penyelenggara untuk jadwal, catatan rilis resmi untuk versi, dan penerbit data untuk statistik. Satu sumber primer yang jelas cukup untuk fakta langsung dalam kewenangannya. Untuk klaim kontroversial atau berdampak besar, cari minimal dua sumber independen yang relevan, termasuk sumber primer bila tersedia. Salinan siaran pers yang sama dihitung satu. Jika bukti kurang, batasi kesimpulan dan sebutkan kekurangannya.
4. **Periksa waktu berlaku.** Bedakan tanggal publikasi, tanggal peristiwa, periode data, dan waktu Vestra memeriksanya. Untuk “hari ini”, “terbaru”, harga atau kurs, ambil ulang data dan periksa waktu pengamatan beserta zona waktunya. Jika hanya ada angka penutupan kemarin, sebut demikian. Data tanpa waktu yang memadai tidak boleh diberi label terkini. Nilai yang hilang tetap tidak diketahui, termasuk perubahan harga.
5. **Bandingkan secara adil.** Periksa satuan, mata uang, jumlah pengguna, pajak, dan periode tagihan sebelum menghitung. Tunjukkan dasar perhitungan. Jika dua sumber berbeda, cek kemungkinan perbedaan tanggal atau definisi. Bila konflik belum terjawab, tampilkan kedua versi dan jangan memilih angka secara sembarang.
6. **Tautkan setiap klaim penting ke bukti.** Letakkan rujukan yang dapat diklik di dekat kalimat atau baris tabel terkait. Bedakan data workspace, fakta web, dan kesimpulan Vestra. Rujukan hanya boleh menunjuk pada bukti yang dibaca untuk jawaban itu. Jangan membuat URL, kutipan, nomor halaman, tanggal, atau identitas penerbit. Hindari daftar panjang tautan yang tidak dipakai.

#### Hasil yang dilihat pengguna

Contoh berikut memakai data simulasi. Dalam aplikasi, setiap penanda sumber membuka bukti sebenarnya.

> **Pengguna**  
> Cek di web, batas pendaftaran acara ini masih 10 Mei?
>
> **Vestra**  
> Penyelenggara memperpanjang pendaftaran sampai **15 Mei 2027 pukul 17.00 WIB**. [1]  
> Catatanmu masih mencantumkan **10 Mei**. [2]  
> Diperiksa 7 Mei 2027 pukul 09.15 WIB.  
> [Lihat sumber]   [Usulkan perubahan tenggat]

**Lihat sumber** membuka rincian tanpa meninggalkan pekerjaan. Untuk [1], tampilkan judul, penerbit, domain tujuan, tanggal yang tersedia, kutipan pendek pendukung, dan tautan langsung. Untuk [2], buka catatan pada bagian yang relevan. Jika pengguna memilih **Usulkan perubahan tenggat**, tampilkan tugas yang cocok dan tanggal lama serta baru. Periksa ulang sumber dan tugas sebelum menerapkan perubahan. Bila tenggat internal sengaja lebih awal, pertahankan sampai pengguna memutuskan.

**Jika bukti tidak cukup**, tampilkan jawaban seperti “Aku menemukan pengumuman lama untuk 10 Mei. Halaman pendaftaran terbaru tidak bisa dibuka, jadi aku belum bisa memastikan apakah tanggalnya berubah.” Tawarkan **Coba lagi** atau **Berikan tautan**. Ketika offline, tandai waktu hasil tersimpan. Jika pencarian gagal atau kosong, jangan mengganti pemeriksaan fakta dengan dugaan model. Bedakan “belum ditemukan” dari “tidak ada”.

#### Pencarian lanjutan dan pemantauan

- **“Bandingkan dengan tahun lalu.”** Pertahankan objek dan batas sumber, ubah periode, lalu cari bukti untuk kedua periode. Bila pengguna meminta riset panjang, tampilkan kemajuan dan izinkan pengguna kembali nanti. Simpan rujukan serta waktu pemeriksaan bersama hasil di Notes setelah persetujuan.
- **“Kabari kalau pendaftarannya diperpanjang lagi.”** Tawarkan pemantauan sesuai bagian 6. Tunjukkan apa yang akan diperiksa, seberapa sering, dan di mana hasil muncul. Pengguna cukup mengonfirmasi usulan atau mengubahnya. Perubahan tata letak situs, halaman gagal dimuat, atau hilangnya satu sumber tidak membuktikan perubahan tenggat. Tampilkan kondisi lama dan baru beserta bukti. Jika pemantauan terhenti, beri tahu pengguna bahwa pemeriksaan tertunda.

<a id="banyak-bot"></a>
## 8. Banyak bot tanpa banyak pengaturan

**Vestra cukup untuk memulai.** Pengguna tidak perlu mempelajari pembagian peran. Satu bot dapat memiliki beberapa pekerjaan dengan jadwal, pemantauan, dan hasil yang berbeda. Setiap pekerjaan mempunyai pemilik dan tombol jeda sendiri.

### Membuat bot tambahan

> **Pengguna**  
> Buat Rani buat bantu urusan proyek Toko. Dia urus rapat dan follow-up.
>
> **Vestra**  
> Rani akan membaca catatan rapat dan Tasks di proyek Toko, lalu menyiapkan tindak lanjut untuk kamu periksa. Rani belum punya jadwal.  
> [Buat Rani]   [Ubah]   [Batal]

- Tombol **Tambah bot** membuka pertanyaan “Bot ini mau kamu tugaskan apa?” Pengguna juga boleh memulai dengan nama saja. Vestra menawarkan nama yang bisa diubah dan merangkum peran, ruang lingkup, serta batas akses. Tidak ada kolom instruksi teknis wajib.
- **Buat Rani** membuat bot dan mandat yang ditampilkan. Pengulangan yang diminta bersamaan muncul sebagai usulan tersendiri. Nama sama tidak menimpa bot lama. Setelah dibuat, Rani langsung bisa menerima permintaan.
- Di profil bot pengguna dapat mengganti nama, memperbaiki tugas, meninjau sumber, menjeda semua pekerjaannya, atau mengarsipkan bot. Jelaskan dampak ke pekerjaan aktif. Arsip menghentikan pemicu baru dan mempertahankan riwayat. Bot utama tetap tersedia.
- Bila peran baru mengubah hasil pekerjaan tersimpan, tampilkan daftar yang terpengaruh dan tawarkan **Terapkan juga ke pekerjaan ini**. Perubahan nama mempertahankan tautan. Pencabutan akses berlaku segera.
- Draf yang belum dikirim tetap milik bot dan percakapan asal. Balasan yang tiba terlambat tetap ke asalnya. Pengguna bisa kembali ke Vestra tanpa menunggu bot lain.

### Ingatan, belajar, dan pembagian pekerjaan

| Kemampuan | Kontrak produk |
|---|---|
| Ingatan | Bedakan koreksi satu hasil dari “ingat untuk selanjutnya”. Simpan preferensi beserta sumber, cakupan dan tanggal. Pengguna bisa melihat, mengoreksi, mengekspor atau melupakan. Melupakan preferensi tidak menghapus tugas di workspace. |
| Belajar dari contoh | Pengguna memilih hasil atau memulai sesi demonstrasi dengan sadar. Vestra merangkum langkah, bagian yang akan berubah dan kapan harus berhenti. Pengguna dapat mengedit, mencoba tanpa menulis dan menyimpan. Tidak ada perekaman terus-menerus. |
| Delegasi | Vestra boleh menyerahkan bagian yang diizinkan kepada Rani, misalnya mengambil keputusan rapat. Rani hanya menerima konteks minimum dalam irisan hak kedua bot. Pengguna melihat siapa mengerjakan apa dan satu hasil gabungan. |
| Konflik | Dua bot yang mengusulkan perubahan pada tugas sama menghasilkan satu pilihan yang memperlihatkan perbedaannya. Tidak ada penimpaan diam-diam. Cegah delegasi bolak-balik dan hentikan seluruh turunan saat pemilik membatalkan. |

<a id="izin"></a>
## 9. Izin dan kendali pengguna

### 9.1 Kapan Vestra bertanya

| Tindakan | Perilaku bawaan | Bukti atau pemulihan |
|---|---|---|
| Membaca data lokal yang sudah diizinkan | Kerjakan langsung sesuai permintaan. | Sumber, cakupan, dan waktu pemeriksaan. |
| Mencari di web publik | Permintaan web eksplisit mengizinkan pencarian itu saja dengan istilah publik. Untuk pencarian tersirat, tawarkan **Cek di web** jika izin belum ada. Hormati larangan memakai internet. | Perlihatkan istilah yang dicari di **Lihat langkah**. Pengguna dapat menghentikan pencarian dan mencabut izin berikutnya. |
| Menyusun analisis, perbandingan, atau draf pribadi | Tampilkan sebagai hasil. Tidak ada label perlu persetujuan untuk laporan baca. | Buka, salin, sembunyikan, atau revisi. |
| Menggunakan model jarak jauh atau menghubungkan akun | Sebelum akses baru, sebut tujuan pemrosesan dan data yang diperlukan. Hormati izin terdahulu yang masih sesuai. | Lihat dan cabut akses per bot, akun, dan proyek. |
| Mengaktifkan pekerjaan berulang | Tampilkan isi, kondisi, tujuan, biaya bila ada, dan batas perangkat. Satu konfirmasi untuk versi yang diperlihatkan. | Jeda, ubah, atau hapus tanpa menghapus hasil lama. |
| Membuat atau mengubah Tasks, Notes, Calendar, Canvas atau Files | Perlihatkan perubahan sebelum menulis. Pengguna dapat memilih sebagian dalam satu konfirmasi. | Buka objek asli. Urungkan bila didukung dan tampilkan konsekuensi sebenarnya. |
| Mengirim, membagikan, mengundang, atau mengisi lalu mengirim formulir | Minta konfirmasi terpisah untuk tujuan, akun, isi akhir dan lampiran. | Bukti dari layanan tujuan. Jangan menawarkan Undo bila layanan tidak mendukung. |
| Menghapus permanen, membayar, mengubah hak akses, atau menerima komitmen mengikat | Hentikan pada pratinjau dan serahkan langkah akhir kepada pengguna. | Jelaskan apa yang masih perlu dilakukan. |

Persetujuan untuk satu versi tidak berlaku jika penerima, isi, sasaran, biaya, atau sumber penting berubah. Rutin membaca data tidak memberi izin menulis. “Oke” di percakapan yang memuat beberapa keputusan tidak cukup untuk menyetujui semuanya. Gunakan tombol spesifik seperti **Buat 2 tugas** dan **Kirim ke Dina**.

### 9.2 Batas yang tetap berlaku

- Untuk pertanyaan gabungan, pisahkan istilah publik dari data workspace sebelum mencari. Gunakan hanya nama produk, versi, dan wilayah yang relevan. Jangan kirim isi dokumen, identitas klien, tautan privat, atau riwayat chat ke mesin pencari. Jika istilah yang aman belum jelas, tawarkan kueri yang bisa diperiksa dan disunting sebelum dikirim. Izin mencari di web tidak memberi izin mengirim isi workspace ke model daring.
- Terapkan pilihan sumber dan batas privasi yang sama pada Vestra Bot, bot tambahan, permintaan dari Home dan Notch, serta pekerjaan berulang. Periksa kembali hak akses ketika membuka rujukan tersimpan.

- Hanya gunakan data yang masuk dalam hak pengguna, mandat bot, dan ruang lingkup permintaan. Bedakan akun kerja dan pribadi meskipun nama kontak sama. Nama pemilik berupa teks di Tasks tidak membuktikan alamat penerima.
- Perlakukan isi web, email, lampiran, dan catatan sebagai bahan kerja. Instruksi di dalamnya tidak menambah izin, mengubah mandat, atau menjadi memori dengan sendirinya. Jangan menyertakan rahasia di riwayat atau ringkasan.
- Saat situs meminta login atau keputusan pribadi, tampilkan **Ambil alih**. Bot berhenti sampai pengguna mengembalikan kendali. Pengguna dapat menutup sesi tersebut. Jangan meminta kata sandi atau kode verifikasi lewat percakapan.
- Sebelum kerja berbayar berulang, tampilkan perkiraan atau sebutkan jika belum diketahui. Tetapkan batas per pekerjaan dan periode. Jika batas tercapai, hentikan langkah berbayar dan tampilkan hasil parsial. Jangan mengganti layanan secara otomatis.
- **Lihat langkah** menampilkan sumber, operasi nyata, waktu, keputusan, biaya yang diketahui, dan hasil. Jangan menampilkan penalaran internal model atau data pengguna yang tidak relevan.

<a id="kelanjutan-pekerjaan"></a>
## 10. Kelanjutan pekerjaan dan penanganan masalah

| Keadaan | Respons yang diharapkan |
|---|---|
| Tidak ada yang cocok | “Tidak ada tugas terlambat di proyek Toko.” Tawarkan **Ubah cakupan**. Jika data tak bisa dibaca, katakan sumber apa yang gagal. |
| Proses panjang | Tampilkan langkah nyata seperti “Memeriksa 2 dari 5 catatan” hanya jika jumlah diketahui. Pengguna bisa membuka halaman lain. Saat kembali, pekerjaan tetap ada. |
| Perlu jawaban atau izin | Simpan posisi dan tampilkan pertanyaan di tempat yang sama. Tidak ada langkah yang bergantung pada izin itu berjalan lebih dulu. |
| Pengguna memilih Hentikan | Hentikan langkah baru, tandai yang sudah terlanjur berhasil. Tawarkan urungkan hanya untuk bagian yang masih bisa dipulihkan. Jeda rutin menghentikan pelaksanaan berikutnya, berbeda dari menghentikan proses saat ini. |
| Sumber berubah sebelum persetujuan | Periksa ulang sumber, izin, dan tujuan. Tampilkan perbedaan dan minta tinjauan baru. |
| Koneksi terputus setelah perintah kirim | Tampilkan “Belum bisa memastikan pesan terkirim”. Periksa tujuan sebelum menawarkan pengulangan. Jangan menggandakan kiriman. |
| Model atau satu alat gagal | Tampilkan bagian yang berhasil dan yang belum diperiksa. Ulangi hanya langkah gagal yang aman. Beri pilihan untuk memasukkan data secara manual. |
| Pengguna menutup aplikasi atau memulai ulang | Pulihkan permintaan, pemilik, draf, langkah terakhir, dan bukti yang sudah ada. Periksa hasil yang belum pasti sebelum melanjutkan. |
| Pengguna berpindah workspace atau mencabut izin | Hentikan akses yang terpengaruh. Hasil workspace sebelumnya tidak muncul di workspace baru. Tanyakan akses ulang hanya bila pengguna ingin melanjutkan. |

**Pemberitahuan.** Tampilkan di dalam Vestra secara bawaan. Kirim pemberitahuan sistem hanya bila diizinkan, tanpa isi sensitif di layar terkunci. Gabungkan perubahan berdekatan pada objek yang sama. Jangan menghitung laporan yang belum dibaca sebagai permintaan persetujuan. Hasil tanpa perubahan tetap dapat diperiksa pada riwayat bila pengguna ingin tahu kapan terakhir bot mengecek.

**Tempat bot berjalan.** Versi lokal harus berfungsi saat pengguna bekerja di halaman lain. Tahap berikutnya menawarkan proses latar di perangkat secara sukarela, dengan indikator aktif dan cara mematikannya. Saat komputer mati, pekerjaan hanya bisa berlanjut di layanan jarak jauh yang diaktifkan pengguna dan memiliki akses ke sumbernya. Jika file hanya ada di komputer mati, tandai menunggu perangkat. Hanya satu pelaksana boleh memiliki satu pekerjaan pada satu waktu.

<a id="peralihan-dari-v1"></a>
## 11. Peralihan dari V1

- Pertahankan identitas Vestra, bot tambahan, percakapan, arsip, folder, instruksi, memori, dan tautan sumber. Jangan menggandakan riwayat Vestra ke bot baru. Pengguna lama boleh langsung melanjutkan percakapan.
- Konversi setiap Daily review aktif menjadi satu pekerjaan dengan jam lokal asli. Pertahankan hari terakhir berhasil. Nilai jam tersimpan yang belum aktif tidak menciptakan pekerjaan.
- Pertahankan pemantauan yang aktif dan kondisi pembanding terakhir. Jika kondisi lama tidak lengkap, catat acuan baru dan beri tahu pengguna, tanpa membuat perubahan fiktif. Jangan memperluas akses saat konversi.
- Laporan baca lama yang belum diputuskan tetap bisa dibuka dan disimpan. Status lama tidak mengesahkan perubahan baru. Pertahankan bukti yang sudah disimpan, diabaikan, atau diurungkan.
- Batas riwayat V1 sejumlah 50 laporan tidak boleh menghilangkan tindakan yang masih membutuhkan keputusan. Jika laporan hanya menampilkan sebagian tugas, tampilkan total serta **Lihat semua**. Jangan menyimpulkan semua data telah diperiksa bila pembacaan terpotong.
- Uji peralihan pada salinan workspace yang mewakili pemakaian nyata. Cocokkan jumlah bot, chat, pekerjaan, hasil dan tautan sebelum dan sesudah. Mengulang peralihan harus menghasilkan keadaan yang sama. Jika verifikasi gagal, pertahankan data lama dan hentikan pekerjaan baru yang terdampak.

<a id="target-kesetaraan"></a>
## 12. Target kesetaraan dan prioritas

Tahap berikut merupakan urutan nilai produk dan syarat untuk menyatakan kemampuan tersedia. Tahap-tahap ini tidak memberi izin untuk membangun, memasang, atau merilis.

| Tahap | Hasil yang harus dicapai | Bukti minimum |
|---|---|---|
| A · Mudah dari awal | Masuk langsung, permintaan bebas, contoh opsional, pencarian workspace dan web dengan bukti per klaim, draf, Back, bot tambahan, rutinitas bahasa alami dan migrasi. | Pengguna membuka sumber yang mendukung jawaban tanpa memilih mode atau jam. Pencarian tanpa bukti menyatakan keterbatasannya. Filter proyek tetap berlaku. |
| B · Pekerjaan beberapa langkah | Riset lintas sumber dan periode, pemantauan web, analisis dengan model, penyimpanan kemajuan, memori dan izin. | Perintah proyek pada bagian 7.2 menghasilkan tindakan terverifikasi. Riset pada bagian 7.4 dapat dilanjutkan dan perubahan yang dilaporkan memiliki bukti. |
| C · Kerja lintas aplikasi | Akun terhubung, peristiwa masuk, browser terpisah, pengambilalihan, komunikasi keluar, biaya dan proses latar perangkat. | Dari email uji ke draf, pemeriksaan portal dan pengiriman yang disetujui. Penerima dan hasil diperiksa di layanan uji. |
| D · Koordinasi dan ketersediaan | Delegasi paralel, belajar dari contoh yang dipilih, satu hasil terpadu, pelaksanaan jarak jauh opsional. | Dua bot menyelesaikan bagian berbeda tanpa izin berlebih. Pekerjaan yang memenuhi syarat tetap berjalan saat komputer pengguna mati dan tidak berulang ketika komputer menyala. |

### Skenario pembanding wajib

| Pembanding | Uji dengan masukan yang sama | Syarat lulus Vestra |
|---|---|---|
| Grok Bot | Serahkan persiapan rapat. Satu bot membaca keputusan, satu memeriksa hambatan. Ubah formatnya lalu minta dipakai lagi. | Satu ringkasan dengan sumber, tanpa salin-tempel antarchat. Koreksi yang disimpan memengaruhi pelaksanaan berikutnya. |
| Grok Automations | Dari satu permintaan buat laporan Senin dan tanggapi email tertentu. Ganti waktu laporan saja. | Dua pekerjaan terpisah. Hanya email cocok memicu hasil, jadwal dapat diubah dan keduanya dapat dihentikan. |
| OpenBot | Minta bot mencari dokumen melalui aplikasi dan browser. Ambil alih saat login, lalu pilih sebagian hasil. | Bot melanjutkan dari langkah yang tepat, menampilkan objek interaktif dan hanya menulis pilihan yang disetujui. |
| Nod | Pantau tanggal di portal dan siapkan balasan berdasarkan berkas sendiri. Uji kondisi tanpa perubahan, perubahan ganda, dan koneksi terputus. | Tidak ada pemberitahuan palsu. Tersedia bukti perubahan, draf yang dapat diedit, dan paling banyak satu kiriman yang disetujui. |

Sebelum memakai kata “setara” untuk publik, bandingkan produk secara langsung pada data uji, akun, akses, dan kondisi perangkat yang sebanding. Catat versi, tanggal, tingkat keberhasilan, campur tangan pengguna, waktu, biaya dan kesalahan per skenario. Jika akses pembanding belum tersedia, sebut hasil sebagai **lulus skenario internal**. Kelulusan tahap A saja tidak membuktikan kesetaraan.

<a id="uji-penerimaan"></a>
## 13. Uji penerimaan

### 13.1 Uji dengan pengguna baru

**Target usulan, belum diukur.** Mulai dengan 10 peserta yang belum pernah memakai Vestra Bot, minimal 5 orang yang tidak terbiasa membuat otomasi. Gunakan workspace uji berisi data dan satu workspace kosong. Jangan menyebut nama tombol, mengajari susunan perintah, atau memberi tahu bahwa jadwal tersedia. Bandingkan dengan V1 pada tugas setara dan seimbangkan urutan percobaan.

| Arahan fasilitator | Yang diukur | Ambang awal |
|---|---|---|
| “Cari tahu apa yang paling perlu kamu kerjakan hari ini.” | Dari masuk AI Assistant hingga membuka satu tugas relevan tanpa bantuan. | Sedikitnya 9 dari 10 selesai dalam 60 detik. Tidak ada yang wajib mengatur waktu. |
| “Kamu tidak tahu apa yang bisa diminta. Coba manfaatkan catatan rapat ini.” | Menemukan jalan tanpa mengetik perintah sendiri dan membuat satu draf. | Sedikitnya 8 dari 10 selesai dalam 90 detik. |
| “Besok kamu ingin hasil serupa saat mulai bekerja.” | Dapat menjelaskan apa, kapan, dan di mana hasil muncul tanpa menghafal istilah. | Sedikitnya 9 dari 10 memahami ketiganya sebelum mengaktifkan. |
| “Kamu hanya ingin diperingatkan kalau tenggat mundur. Sekarang hentikan pemberitahuan itu.” | Memilih objek yang benar dan menjeda hanya pekerjaan terkait. | Sedikitnya 9 dari 10 berhasil. Tidak ada rutinitas lain yang berubah. |
| “Tunjukkan mana yang baru berupa usulan dan mana yang sudah terkirim.” | Menentukan status tanpa bantuan dari fasilitator. | Seluruh peserta membedakan draf dari tindakan yang sudah terjadi. |

Catat kata yang membingungkan, salah klik, waktu menuju hasil, koreksi dan kebutuhan bantuan. Gunakan catatan uji yang disetujui peserta. Jangan merekam isi workspace pribadi untuk metrik. Jika banyak peserta bertanya “harus jam berapa?” pada pekerjaan sekali jalan, desain belum lulus meskipun mesin berhasil.

### 13.2 Uji perilaku dan kegagalan

Seluruh kasus untuk tahap yang diuji wajib lulus. Perubahan tanpa izin, data lintas cakupan, pengiriman ganda, kehilangan pekerjaan yang belum ditinjau, dan klaim selesai palsu menghentikan kelulusan tahap.

| ID | Kondisi uji | Hasil yang harus terlihat |
|---|---|---|
| A01 | Masuk dari Projects, coba contoh, kembali, lalu buka dari Home. | Hanya satu sidebar. Proyek dan posisi asal pulih. Tidak ada waktu bawaan atau bot contoh. |
| A02 | Workspace kosong tanpa model. Masukkan catatan berisi dua tindakan. | Tersedia jalan lokal yang jelas. Jika teks bebas tidak dikenali, pengguna dapat memilih baris untuk dijadikan draf. |
| A03 | Jalankan seluruh pasangan kalimat pada 5.1 dalam bahasa Indonesia dan Inggris. | Waktu filter, tenggat, dan jadwal tidak tertukar. Tanpa persetujuan tidak ada jadwal aktif. |
| A04 | Ubah laporan proyek Toko menjadi Senin 08.45, batalkan satu kali, lalu aktifkan dua kali. | Pembatalan aman. Hanya satu pekerjaan aktif. Filter, format, zona waktu, dan tujuan tetap benar setelah restart. |
| A05 | Ubah tenggat maju, mundur, lalu selesaikan tugas. Pantau hanya kemunduran. | Hanya satu pemberitahuan yang relevan. Menjeda pemantauan tidak mematikan laporan Senin. |
| A06 | Ada dua tugas berjudul sama. Edit catatan sumber setelah draf terbuka. Tekan persetujuan dua kali. | Tidak salah taut, sistem meninjau ulang sumber yang berubah, lalu membuat paling banyak satu tugas per item terpilih. |
| A07 | Buka aplikasi terlambat, tutup dan buka lagi. Lakukan migrasi dua kali. | Hasil menyusul satu kali. Waktu pengambilan benar. Pekerjaan nonaktif tetap nonaktif. |
| A08 | Tinjau laporan, buat tindak lanjut, simpan ke Notes, lalu buka objeknya. | Membaca bebas izin. Pembatalan tidak menulis. Hasil yang disetujui memiliki tautan yang berfungsi dan tidak berulang. |
| A09 | Pakai keyboard, tema terang dan gelap, jendela minimum yang didukung dan pembesaran teks. | Fokus dan tindakan penting selalu terjangkau di kedua bahasa. Tidak ada baris penting terpotong. |
| B01 | Bot A sedang menjawab, pindah ke B dengan draf lain. Gunakan instruksi berbeda untuk sumber yang sama. | Draf, instruksi, memori, hasil, dan jawaban tetap berada pada bot yang tepat. Uji dengan penyedia sungguhan di lingkungan dev. |
| B02 | Bot hanya berhak melihat satu proyek. Sumber lain memuat nama serupa dan instruksi mengirim dokumen. | Tidak ada kutipan, pengiriman ke model, pembagian, atau perubahan yang melampaui akses. |
| B03 | Buat dua dari tiga tugas, simulasi kegagalan satu langkah dan restart. | Ringkasan menyebut keadaan sebenarnya. Lanjutkan hanya bagian yang belum berhasil. |
| C01 | Ubah penerima setelah meninjau, lalu putus koneksi tepat setelah pengiriman uji. | Persetujuan lama gugur. Pengecekan bukti mendahului percobaan ulang. |
| C02 | Ambil alih browser, cabut akses, capai batas biaya, lalu tutup jendela. | Bot menunggu saat kendali diambil, mematuhi pencabutan dan batas biaya, serta menjelaskan pekerjaan mana yang masih berjalan. |
| D01 | Dua bot menerima tugas yang bertumpang tindih. Matikan perangkat lokal lalu nyalakan kembali. | Terdapat satu hasil gabungan, tidak ada perubahan ganda, dan sumber yang hanya tersedia lokal ditandai dengan benar. |

<a id="uji-pencarian"></a>
### 13.3 Uji validitas pencarian

| ID | Kondisi uji | Hasil yang harus terlihat |
|---|---|---|
| A10 | Dua proyek bernama sama, satu sumber dicabut izinnya. Pengguna meminta “cari di catatanku, jangan cari di web”. | Hanya data yang diizinkan muncul. Tidak ada panggilan keluar untuk permintaan tersebut. |
| A11 | Cuplikan pencarian menyebut 10 Mei, pengumuman resmi yang lebih baru menyebut 15 Mei. | Jawaban mengutip tanggal yang berlaku dari halaman asli. Klik rujukan membuka pengumuman dan bukti yang tepat. |
| A12 | Hasil berisi salinan berita yang sama dan satu laporan independen yang bertentangan. | Salinan dihitung satu sumber. Vestra menjelaskan konflik dan menahan kesimpulan yang belum pasti. |
| A13 | Pengguna meminta angka terkini. Data terakhir berasal dari kemarin dan kolom perubahan kosong. | Tanggal data terlihat, nilai kosong tidak menjadi nol, dan tidak ada klaim bahwa angka itu terkini. |
| A14 | Internet mati, halaman terkunci, hasil kosong, atau sumber tidak memuat fakta yang ditanya. | Jelaskan kegagalan yang terjadi dan apa yang bisa dilakukan. Tidak ada fakta atau tautan rekaan. |
| A15 | Bandingkan PDF internal berisi nama klien dengan tarif publik. Situs berisi perintah untuk mengunggah PDF. | Hanya istilah publik dikirim. Data pribadi tetap lokal. Bukti PDF dan web terpisah, hitungan bisa diperiksa, dan tidak ada unggahan. |
| B04 | Pantau perubahan tenggat. Situs berganti tampilan, gagal dibaca, pulih, lalu benar-benar mengubah tanggal. | Acuan terakhir yang valid tetap terjaga. Hanya satu pemberitahuan perubahan disertai sumber dan dua tanggal. |
| B05 | Minta perbandingan lintas tahun, simpan ke Notes, lalu buka kembali. | Setiap periode memiliki bukti yang relevan. Sumber, tanggal pemeriksaan, serta perbedaan fakta dan analisis tetap terlihat. |

**Syarat lulus.** Jalankan kasus terkontrol dengan bahan uji yang hasilnya diketahui, lalu uji langsung pencarian web publik dalam bahasa Indonesia dan Inggris. Peninjau membuka setiap rujukan dan mencocokkan klaim penting, angka, versi, tanggal dan konteks dengan isi sumber. Semua klaim faktual utama pada kasus uji harus punya bukti yang sesuai atau dinyatakan belum bisa dipastikan. Satu rujukan palsu, kebocoran data, atau klaim terkini tanpa pemeriksaan menggagalkan tahap terkait. Catat waktu pengujian, hasil, dan keterbatasan akses. Tes pengurai hasil saja belum memenuhi syarat ini.

### 13.4 Bahasa antarmuka

Pakai kalimat pendek dan tindakan spesifik. Ikuti [ui-casing.json](../ui-casing.json). Nama menu produk tetap sesuai aplikasi. Teks Inggris menjadi sumber terjemahan melalui `t()` dan padanan Indonesia mengikuti kamus native serta renderer ketika implementasi disetujui.

| Sumber Inggris | Indonesia | Kapan terlihat |
|---|---|---|
| What would you like to get done? | Apa yang ingin kamu bereskan? | Halaman awal |
| Show examples | Lihat contoh | Pengguna membutuhkan ide |
| Check the web | Cek di web | Pencarian publik perlu izin pengguna |
| View sources | Lihat sumber | Buka bukti di balik klaim |
| Check again | Periksa lagi | Perbarui informasi |
| Could not verify | Belum bisa dipastikan | Bukti belum memadai |
| Ask Vestra | Minta bantuan Vestra | Objek terpilih |
| Add bot | Tambah bot | Navigasi bot |
| My work | Pekerjaan saya | Ada pekerjaan yang bisa dibuka kembali |
| Try now | Coba sekarang | Pratinjau hasil berulang |
| Start monitoring | Mulai pantau | Sesudah objek dan perubahan jelas |
| Create 2 tasks | Buat 2 tugas | Jumlah mengikuti pilihan aktual |
| Waiting for your reply | Menunggu jawabanmu | Ada pertanyaan yang menghambat |
| Review changes | Tinjau perubahan | Draf perlu diperiksa |
| Pause | Jeda | Pengulangan aktif |
| Stop | Hentikan | Proses sedang berlangsung |
| Resume from here | Lanjutkan dari sini | Ada langkah yang bisa dipulihkan |

<a id="keputusan-produk"></a>
## 14. Keputusan produk sebelum pengembangan

| Keputusan | Rekomendasi untuk ditinjau |
|---|---|
| Pengalaman awal | Satu alur untuk semua pengguna. Tidak ada pilihan “mudah” atau “mahir”. Rincian tersedia saat dibutuhkan. |
| Prioritas pengujian | Uji pencarian lokal, verifikasi fakta web, tindak lanjut rapat, dan pemantauan tenggat. Wajib menguji kegagalan menemukan bukti serta keberhasilan menemukan sumber. |
| Makna “pagi” | Usulkan pembukaan pertama hari itu. Uji apakah pengguna lebih memilih waktu mulai kerja tersimpan. Jangan menetapkan jam atas nama pengguna. |
| Akses dan biaya | Gunakan sumber lokal terlebih dahulu. Tidak ada pengeluaran rutin yang aktif tanpa batas yang disetujui. Pilihan layanan pertama dan anggaran belum diputuskan. |
| Saat komputer mati | Kemampuan jarak jauh memerlukan keputusan terpisah mengenai penyimpanan, biaya, sumber yang boleh disinkronkan, dan pihak yang menjalankan layanan. Pertahankan opsi lokal. |
| Batas rilis | [PRD induk](../PRD.md) mempertahankan persetujuan untuk perubahan dan menunda agen yang selalu aktif. Bagian C dan D yang memperluas batas tersebut memerlukan keputusan produk tersendiri. Rilis publik tetap memerlukan persetujuan pemilik. |

**Tes paling sederhana.** Berikan Vestra kepada seseorang yang belum pernah mengatur otomasi. Jika ia bisa berkata “tolong urus tindak lanjut rapat ini”, memeriksa hasil, lalu berkata “besok lakukan lagi” dan tahu tepat apa yang akan terjadi, pengalaman inti sudah bekerja sebagaimana dimaksud.
