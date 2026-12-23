//! English source strings with Indonesian entries, mirroring `t()` in the React renderer.

use std::sync::atomic::{AtomicBool, Ordering};

static INDONESIAN: AtomicBool = AtomicBool::new(false);

/// The language from `VESTRA_LANG` or the system locale, used until Settings says otherwise.
pub fn system_is_indonesian() -> bool {
    ["VESTRA_LANG", "LC_ALL", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .is_some_and(|value| value.to_ascii_lowercase().starts_with("id"))
}

pub fn set_indonesian(on: bool) {
    INDONESIAN.store(on, Ordering::Relaxed);
}

pub fn is_indonesian() -> bool {
    INDONESIAN.load(Ordering::Relaxed)
}

pub fn t(source: &str) -> &str {
    if !is_indonesian() {
        return source;
    }
    match source {
        "Review meeting" => "Tinjau hasil rapat",
        "Meeting decisions" => "Keputusan rapat",
        "Decisions" => "Keputusan",
        "Rationale" => "Alasan",
        "Follow-ups" => "Tindak lanjut",
        "Edit title" => "Edit judul",
        "Link to" => "Tautkan ke",
        "Already linked" => "Sudah terhubung",
        "Open questions" => "Pertanyaan terbuka",
        "Next agenda" => "Agenda berikutnya",
        "Apply selection" => "Terapkan pilihan",
        "Use a Follow-ups heading or add unchecked items in Notes." => "Gunakan judul bagian Tindak lanjut atau tambahkan daftar centang di Notes.",
        "Add a Decisions heading in Notes." => "Tambahkan judul bagian Keputusan di Notes.",
        "Shared task in this selection" => "Judul sama, gunakan satu tugas",
        "A task needs a title" => "Isi judul tugas.",
        "Multiple tasks match. Change the title or deselect it." => "Beberapa tugas cocok. Ubah judul atau hapus centang.",
        "Tasks changed. Reopen the meeting review." => "Daftar tugas berubah. Buka ulang tinjauan rapat.",
        "The note changed. Reopen the meeting review." => "Catatan berubah. Buka ulang tinjauan rapat.",
        "Review open tasks" => "Tinjau tugas terbuka",
        "Save to Notes" => "Simpan ke Notes",
        "Restore this page from Trash first." => "Pulihkan halaman ini dari Trash terlebih dahulu.",
        "Select a section first." => "Pilih bagian terlebih dahulu.",
        "Current progress" => "Progres saat ini",
        "Blocked since" => "Terhambat sejak",
        "Weekly digest" => "Ringkasan mingguan",
        "Last week" => "Minggu lalu",
        "This week" => "Minggu ini",
        "View decisions" => "Lihat keputusan",
        "Prepare agenda" => "Siapkan agenda",
        "Open Board" => "Buka Board",
        "No changes in this period." => "Tidak ada perubahan pada periode ini.",
        "Showing the latest 100 changes." => "Menampilkan 100 perubahan terakhir.",
        "Skills and guides" => "Skill dan panduan",
        "Skills" => "Skill",
        "Task title" => "Judul tugas",
        "Attached to" => "Terlampir di",
        "Attachments" => "Lampiran",
        "File missing" => "File hilang",
        "Attached to task" => "Terlampir di task",
        "Wait for the file import to finish." => "Tunggu sampai impor file selesai.",
        "Archive changed. Try again." => "Isi arsip berubah. Coba lagi.",
        "Drop available local files only." => "Taruh file lokal yang tersedia.",
        "Import failed. Try again." => "Impor gagal. Coba lagi.",
        "Detach" => "Lepas",
        "Saving files…" => "Menyimpan file…",
        "Temporary archive" => "Arsip sementara",
        "Clears when you quit or switch workspaces." => "Arsip dikosongkan saat kamu keluar atau berganti workspace.",
        "Remove from archive" => "Keluarkan dari arsip",
        "Attach to task" => "Lampirkan ke task",
        "Search tasks…" => "Cari task…",
        "No matching tasks" => "Tidak ada task yang cocok",
        "The task changed. Choose it again." => "Task berubah. Pilih lagi.",
        "Confirm attachment" => "Konfirmasi lampiran",
        "Choose an available local file." => "Pilih file lokal yang tersedia.",
        "The file changed during import." => "File berubah saat diimpor.",
        "Project not found" => "Proyek tidak ditemukan",
        "Download failed. Try again." => "Unduhan gagal. Coba lagi.",
        "Could not reach GitHub. Check your connection." => "GitHub tidak dapat diakses. Periksa koneksi internet.",
        "Could not read the release. Try again later." => "Informasi rilis gagal dibaca. Coba lagi nanti.",
        "GitHub returned HTTP {code}. Try again later." => "GitHub mengembalikan kode HTTP {code}. Coba lagi nanti.",
        "Reset selection" => "Atur ulang pilihan",
        "Saved automatically" => "Tersimpan otomatis",
        "Open estimate:" => "Estimasi tugas terbuka:",
        "not done" => "Belum selesai",
        "Save view" => "Simpan tampilan",
        "Saved views" => "Tampilan tersimpan",
        "New task" => "Tugas baru",
        "Try: follow up vendor tomorrow priority high every week" => "Contoh: hubungi vendor besok prioritas tinggi setiap minggu",
        "Quick capture: type a task, note, or reminder, then Enter" => "Catat tugas, ide, atau pengingat, lalu tekan Enter",
        "Customize widgets" => "Atur widget",
        "Up next ·" => "Berikutnya ·",
        "Due today ·" => "Tenggat hari ini ·",
        "Overdue ·" => "Terlambat ·",
        "These are not due on the selected date. Drag one onto a date, or click it to make it due on" => "Seret tugas ke tanggal lain atau klik untuk menetapkan tenggat pada",
        "Today's reminders" => "Pengingat hari ini",
        "selected tasks" => "tugas",
        "Work schedule" => "Jadwal kerja",
        "Open Day to schedule work sessions or change a deadline." => "Buka Hari untuk menjadwalkan sesi kerja atau mengubah tenggat.",
        "task" => "tugas",
        "starts" => "mulai",
        "points · Overdue:" => "poin · Terlambat:",
        "points" => "poin",
        "ends" => "selesai",
        "Week" => "Minggu",
        "Upcoming" => "Mendatang",
        "The calendar shows local data: task due dates, sprint ranges, and reminders." => "Calendar memuat tenggat tugas, sprint, jadwal kerja, dan pengingat dari workspace ini.",
        "Tasks without a due date ·" => "Tugas tanpa tenggat ·",
        "Task title, then Enter" => "Judul tugas, lalu Enter",
        "Reschedule" => "Jadwal ulang",
        "Remind me to…" => "Ingatkan saya untuk…",
        "Previous week" => "Minggu sebelumnya",
        "Previous month" => "Bulan sebelumnya",
        "Nothing scheduled this month." => "Belum ada agenda bulan ini.",
        "Nothing scheduled on this date." => "Belum ada agenda pada tanggal ini.",
        "No reminders for today." => "Belum ada pengingat hari ini.",
        "Next month" => "Bulan berikutnya",
        "New task due on this date" => "Tugas baru dengan tenggat tanggal ini",
        "Move" => "Pindahkan",
        "Month" => "Bulan",
        "Delete reminder" => "Hapus pengingat",
        "Date" => "Tanggal",
        "Close the day" => "Tutup hari",
        "Add reminder" => "Tambah pengingat",
        "Add a task for today" => "Tambah tugas hari ini",
        "Time" => "Jam",
        "End" => "Selesai",
        "Schedule" => "Jadwalkan",
        "Available" => "Tersedia",
        "Check at startup. You choose when to install." => "Cek versi saat Vestra dibuka. Kamu pilih kapan memasangnya.",
        "Download and install" => "Unduh dan pasang",
        "Open GitHub releases" => "Buka rilis GitHub",
        "Last checked" => "Terakhir dicek",
        "Update available" => "Pembaruan tersedia",
        "GitHub is limiting requests. Try again later." => "GitHub membatasi permintaan. Coba lagi nanti.",
        "GitHub is limiting requests. Retrying at" => "GitHub membatasi permintaan. Vestra akan mencoba lagi pada",
        "Create" => "Buat",
        "Create tasks" => "Buat tugas",
        "No open checklist items." => "Semua butir sudah selesai.",
        "In trash" => "Di sampah",
        "Go to today" => "Hari ini",
        "Clear date" => "Hapus tanggal",
        "Pick a date" => "Pilih tanggal",
        "End date" => "Tanggal selesai",
        "Add due date" => "Tambah tenggat",
        "Select items to save as tasks on this device." => "Pilih butir untuk disimpan di Tasks pada perangkat ini.",
        "Saved in Tasks on this device." => "Tersimpan di Tasks pada perangkat ini.",
        "Create one task from the whole note" => "Buat satu tugas dari seluruh catatan",
        "Checklist tasks" => "Tugas dari checklist",
        "Tasks from checklist" => "Tugas dari checklist",
        "Checklist changed. Reopen the task list." => "Checklist berubah. Buka lagi daftar tugas.",
        "Save changes" => "Simpan perubahan",
        "Previous estimate" => "Estimasi sebelumnya",
        "Duration (minutes)" => "Durasi (menit)",
        "Scrum points" => "Poin Scrum",
        "Due time" => "Jam tenggat",
        "Enter numeric points and a duration in minutes or hours." => "Isi poin dengan angka dan durasi dalam menit atau jam.",
        "Duration" => "Durasi",
        "Points" => "Poin",
        "hours" => "jam",
        "hour" => "jam",
        "Continue working" => "Lanjutkan pekerjaan",
        "Daily note (optional)" => "Catatan hari ini (opsional)",
        "and save note" => "dan simpan catatan",
        "Keep due date" => "Pertahankan tenggat",
        "Move to tomorrow" => "Pindahkan ke besok",
        "remaining tasks" => "tugas tersisa",
        "min of focus" => "menit fokus",
        "Back to Today" => "Kembali ke Today",
        "Daily review" => "Ulasan harian",
        "Invalid local time" => "Waktu lokal tidak valid",
        "Remove session" => "Hapus sesi",
        "Task changed. Review it again." => "Tugas berubah. Tinjau kembali.",
        "Save session" => "Simpan sesi",
        "Scheduling a session keeps the original due date." => "Tenggat tugas tetap sama saat sesi dijadwalkan.",
        "Reminder off" => "Pengingat nonaktif",
        "Reminder · 5 minutes before" => "Ingatkan 5 menit sebelumnya",
        "This session ends after the deadline." => "Sesi ini berakhir setelah tenggat.",
        "Choose a free time in the future with the end after the start." => "Pilih waktu kosong mendatang. Jam selesai harus setelah jam mulai.",
        "Enter a valid date and time (HH:MM)." => "Masukkan tanggal dan jam yang valid (JJ:MM).",
        "Change due date" => "Ubah tenggat",
        "Work session" => "Waktu kerja",
        "Change time" => "Ubah jam",
        "Suggested work time" => "Usulan waktu kerja",
        "This time is no longer available." => "Waktu ini sudah terisi.",
        "Schedule focus" => "Jadwalkan Focus",
        "Day" => "Hari",
        "Next day" => "Hari berikutnya",
        "Previous day" => "Hari sebelumnya",
        "Weather city" => "Kota untuk cuaca",
        "Location unclear. Enter a city or add the region." => "Lokasi belum jelas. Masukkan kota atau tambahkan wilayahnya.",
        "e.g. Jakarta" => "Mis. Jakarta",
        "Overdue tasks in the pill" => "Tugas terlambat",
        "Highest priority when collapsed" => "Ditampilkan lebih dulu saat Notch tertutup",
        "Focus timer in the pill" => "Timer Focus",
        "Time left in the running session" => "Sisa waktu sesi yang sedang berjalan",
        "Today's agenda in the pill" => "Agenda hari ini",
        "Number of tasks due today" => "Jumlah tugas yang jatuh tempo hari ini",
        "Lyrics while music plays" => "Lirik saat musik diputar",
        "LRCLIB, only title and artist are sent" => "Hanya judul dan nama artis yang dikirim ke LRCLIB",
        "Notch style" => "Bentuk Notch",
        "Attached to the top edge, floating, or glass." => "Menempel di tepi atas, mengambang, atau transparan.",
        "Notch size" => "Ukuran Notch",
        "Scales the pill and the panel." => "Mengubah ukuran Notch dan panel.",
        "When the cursor comes near" => "Saat kursor mendekat",
        "How the Notch behaves over other apps." => "Pilih respons Notch di atas aplikasi lain.",
        "Default tab when idle" => "Tab bawaan saat idle",
        "A running timer opens Focus. Otherwise, playback opens Media." => "Saat timer berjalan, Notch membuka Focus. Jika hanya musik yang diputar, Notch membuka Media.",
        "opens first" => "dibuka pertama",
        "Step aside" => "Menyingkir",
        "Hide when idle" => "Sembunyikan saat idle",
        "Open on hover" => "Buka saat disentuh kursor",
        "Weather" => "Cuaca",
        "Notch theme" => "Tema Notch",
        "When idle" => "Saat idle",
        "Animal" => "Hewan",
        "Clock" => "Jam",
        "Hide idle text" => "Sembunyikan teks saat idle",
        "Show idle text" => "Tampilkan teks saat idle",
        "Hide lyrics when collapsed" => "Sembunyikan lirik saat Notch ringkas",
        "Show lyrics when collapsed" => "Tampilkan lirik saat Notch ringkas",
        "Choose what appears when the Notch is idle." => "Pilih tampilan Notch saat idle.",
        "Weather icons" => "Ikon cuaca",
        "Full color" => "Berwarna",
        "Grayscale" => "Abu-abu",
        "Black and white" => "Hitam putih",
        "Bullet list" => "Daftar poin",
        "Edit as text" => "Edit sebagai teks",
        "View blocks" => "Lihat blok",
        "Find exact text" => "Cari teks persis",
        "Find next" => "Cari berikutnya",
        "Replace with" => "Ganti dengan",
        "Replace all" => "Ganti semua",
        "Duplicate line" => "Duplikat baris",
        "Line" => "Baris",
        "Clock only" => "Jam saja",
        "Show the time with one animation or on its own." => "Tampilkan jam saja atau bersama satu animasi.",
        "Press Enter to save. Clear the city to turn weather off." => "Tekan Enter untuk menyimpan. Kosongkan kota untuk menonaktifkan cuaca.",
        "Notifications" => "Notifikasi",
        "Graphite" => "Grafit",
        "Steel blue" => "Biru baja",
        "Sage" => "Sage",
        "Mocha" => "Moka",
        "Plum" => "Plum",
        "Plain black" => "Hitam polos",
        "Orange cat" => "Kucing oren",
        "Rabbit" => "Kelinci",
        "Corgi" => "Corgi",
        "Panda" => "Panda",
        "Owl" => "Burung hantu",
        "Penguin" => "Penguin",
        "Capybara" => "Kapibara",
        "Whale" => "Paus",
        "Fox" => "Rubah",
        "Frog" => "Katak",
        "Duck" => "Bebek",
        "Axolotl" => "Axolotl",
        "Otter" => "Berang-berang",
        "Bat" => "Kelelawar",
        "Turtle" => "Kura-kura",
        "Bee" => "Lebah",
        "Octopus" => "Gurita",
        "Hamster" => "Hamster",
        "Chick" => "Anak ayam",
        "Crab" => "Kepiting",
        "Koala" => "Koala",
        "Seal" => "Anjing laut",
        "Hedgehog" => "Landak",
        "Jellyfish" => "Ubur-ubur",
        "Keep the Notch open on lyrics" => "Biarkan Notch tetap terbuka di lirik",
        "Let the Notch close" => "Biarkan Notch menutup",
        "Race car" => "Mobil balap",
        "Motorbike" => "Motor",
        "Dragon" => "Naga",
        "Rocket" => "Roket",
        "Football" => "Bola",
        "Heroes attack the clock every 30 seconds" => "Karakter menyerang jam tiap 30 detik",
        "Animals" => "Hewan",
        "Bolt" => "Bolt",
        "Ember" => "Ember",
        "Spike" => "Spike",
        "Frost" => "Frost",
        "Flick" => "Flick",
        "Wave" => "Wave",
        "Yesterday" => "Kemarin",
        "of" => "dari",
        "All caught up for today" => "Semua tugas hari ini selesai",
        "View tomorrow" => "Lihat besok",
        "All days" => "Semua hari",
        "Use HH:MM" => "Gunakan JJ:MM",
        "Optional time" => "Waktu opsional",
        "Focus and break duration" => "Durasi fokus dan istirahat",
        "Choose task" => "Pilih tugas",
        "Break" => "Istirahat",
        "Start break" => "Mulai istirahat",
        "Session" => "Sesi",
        "Quick questions" => "Pertanyaan cepat",
        "What tasks are due today?" => "Apa saja tugas hari ini?",
        "What time is it?" => "Sekarang jam berapa?",
        "How is the weather?" => "Bagaimana cuaca hari ini?",
        "Nothing playing" => "Tidak ada media yang diputar",
        "Start a song or video to see playback controls." => "Putar lagu atau video untuk melihat kontrol pemutaran.",
        "Skip to break" => "Lewati ke istirahat",
        "Skip break" => "Lewati istirahat",
        "Overdue" => "Terlambat",
        "Activity" => "Aktivitas",
        "Add a short description" => "Tambahkan deskripsi singkat",
        "Add a task, press Enter…" => "Tambah task, tekan Enter…",
        "Add task" => "Tambah task",
        "Add a task to" => "Tambah task ke",
        "All notes" => "Semua note",
        "All tasks" => "Semua task",
        "1 selected" => "1 dipilih",
        "Add shape" => "Tambah bentuk",
        "Add task card" => "Tambah kartu task",
        "Arrow" => "Panah",
        "Auto layout is not available for framed groups yet" => {
            "Auto layout belum tersedia untuk grup berbingkai"
        }
        "Auto layout" => "Rapikan otomatis",
        "Context" => "Konteks",
        "Canvas exported:" => "Canvas diekspor:",
        "Canvas layout tidied" => "Tata letak canvas dirapikan",
        "Canvas minimap" => "Minimap canvas",
        "Click two items to connect them" => "Klik dua item untuk menghubungkannya",
        "Color" => "Warna",
        "Delete selected item" => "Hapus item terpilih",
        "Diamond" => "Belah ketupat",
        "Ellipse" => "Elips",
        "Eraser: click or drag across items" => "Penghapus: klik atau seret melewati item",
        "Download PNG" => "Unduh PNG",
        "Download SVG" => "Unduh SVG",
        "The canvas export failed." => "Gagal mengekspor Canvas.",
        "Fit to screen" => "Paskan ke layar",
        "Freehand (pen)" => "Gambar bebas (pena)",
        "Place a shape on the canvas" => "Taruh bentuk di canvas",
        "Place a task on the canvas" => "Taruh task di canvas",
        "Rectangle" => "Persegi panjang",
        "Redo" => "Ulangi",
        "Resize" => "Ubah ukuran",
        "Select" => "Pilih",
        "Switch canvas" => "Ganti canvas",
        "Text: click the canvas and type" => "Teks: klik canvas lalu ketik",
        "Undo" => "Urungkan",
        "Zoom in" => "Perbesar",
        "Zoom out" => "Perkecil",
        "item" => "item",
        "items" => "item",
        "Add files" => "Tambah file",
        "Add folder" => "Tambah folder",
        "Copy location" => "Salin lokasi",
        "Delete" => "Hapus",
        "Delete from disk?" => "Hapus dari disk?",
        "Drop files here or click · goes to folder" => {
            "Taruh file di sini atau klik · masuk ke folder"
        }
        "Enter to save" => "Enter untuk menyimpan",
        "File name" => "Nama file",
        "Folder name, then Enter" => "Nama folder, lalu Enter",
        "Location copied" => "Lokasi disalin",
        "New folder" => "Folder baru",
        "Rename" => "Ganti nama",
        "Only files can be dropped here. Use Add folder for a folder." => {
            "Hanya file yang bisa ditaruh di sini. Pakai Tambah folder untuk folder."
        }
        "This folder is already inside the Vestra workspace" => {
            "Folder ini sudah ada di dalam workspace Vestra"
        }
        "A file needs a name" => "File butuh nama",
        "Save page as template" => "Simpan halaman sebagai template",
        "Choose a page…" => "Pilih halaman…",
        "Save template" => "Simpan template",
        "From note" => "Dari note",
        "Delete template" => "Hapus template",
        "Empty template." => "Template kosong.",
        "You have no templates of your own yet. Save a page as a template with the button at the top right." => {
            "Kamu belum punya template sendiri. Simpan halaman sebagai template lewat tombol di kanan atas."
        }
        "Archive project" => "Arsipkan project",
        "Archive?" => "Arsipkan?",
        "Back to projects" => "Kembali ke project",
        "Days left" => "Hari tersisa",
        "Days past target" => "Hari lewat target",
        "Milestones" => "Milestone",
        "Next up" => "Berikutnya",
        "No activity yet." => "Belum ada aktivitas.",
        "No dates yet. Give a task a start or due date to see it on the timeline." => {
            "Belum ada tanggal. Beri task tanggal mulai atau tenggat agar muncul di timeline."
        }
        "No due dates yet" => "Belum ada tenggat",
        "No files in this project." => "Belum ada file di project ini.",
        "No notes in this project." => "Belum ada note di project ini.",
        "No open tasks." => "Tidak ada task terbuka.",
        "No tasks here." => "Tidak ada task di sini.",
        "Notes in this project." => "Note di project ini.",
        "Nothing overdue" => "Tidak ada yang terlambat",
        "Open Files" => "Buka Files",
        "Open as board" => "Buka sebagai board",
        "Overview" => "Ringkasan",
        "Progress" => "Progres",
        "Project color" => "Warna project",
        "Target" => "Target",
        "Tasks with a due date in this project show up as milestones." => {
            "Task bertenggat di project ini muncul sebagai milestone."
        }
        "just now" => "baru saja",
        "m ago" => "menit lalu",
        "h ago" => "jam lalu",
        "d ago" => "hari lalu",
        "Inside" => "Di dalam",
        "Top level" => "Tingkat teratas",
        "Modified" => "Diubah",
        "+ add" => "+ tambah",
        "tasks without dates are not shown." => "task tanpa tanggal tidak ditampilkan.",
        "Group:" => "Grup:",
        "Task name" => "Nama task",
        "Sprint name" => "Nama sprint",
        "Pick valid dates first" => "Pilih tanggal yang benar dulu",
        "set dates" => "atur tanggal",
        "No dates yet. Click the sprint name on the left." => {
            "Belum punya tanggal: klik nama sprint di kiri."
        }
        "Nothing here yet. Use Add to put a task or sprint on the timeline." => {
            "Belum ada apa-apa. Pakai Tambah untuk menaruh task atau sprint di timeline."
        }
        "Add" => "Tambah",
        "Back" => "Kembali",
        "Forward" => "Maju",
        "off" => "mati",
        "Quarter" => "Kuartal",
        "Use" => "Pakai",
        "Reading usage…" => "Membaca pemakaian…",
        "Sign in to see usage." => "Login untuk melihat pemakaian.",
        "This provider did not report usage." => "Penyedia ini tidak melaporkan pemakaian.",
        "Used in Vestra" => "Dipakai di Vestra",
        "This month" => "Bulan ini",
        "No answers from an AI provider yet this month." => {
            "Belum ada jawaban dari penyedia AI bulan ini."
        }
        "{0} answers" => "{0} jawaban",
        "{0} tokens" => "{0} token",
        "Tokens not reported" => "Token tidak dilaporkan",
        "Counted from the answers Vestra received. Kept on this computer only." => {
            "Dihitung dari jawaban yang diterima Vestra. Hanya disimpan di komputer ini."
        }
        "Resets {0}" => "Reset {0}",
        "5-hour limit" => "Batas 5 jam",
        "Weekly limit" => "Batas mingguan",
        "Usage" => "Pemakaian",
        "Refresh" => "Muat ulang",
        "Assistant skills" => "Skill AI Assistant",
        "Install SKILL.md packs from GitHub. Vestra reads them as instructions only and never runs scripts from the repository." => {
            "Pasang paket SKILL.md dari GitHub. Vestra hanya membacanya sebagai instruksi dan tidak pernah menjalankan script dari repository."
        }
        "GitHub repository" => "Repository GitHub",
        "Example: owner/repo or a GitHub repository URL." => {
            "Contoh: owner/repo atau URL repository GitHub."
        }
        "{0} skills installed" => "{0} skill terpasang",
        "Install skills" => "Pasang skill",
        "Installing…" => "Memasang…",
        "Use a GitHub repository like owner/repo" => "Pakai repository GitHub seperti owner/repo",
        "No SKILL.md files were found in that repository" => {
            "Tidak ada file SKILL.md di repository itu"
        }
        "The skill files could not be read" => "File skill tidak bisa dibaca",
        "Checking sign-in…" => "Memeriksa login…",
        "Complete sign-in" => "Selesaikan sign-in",
        "Connect" => "Hubungkan",
        "Copy sign-in URL" => "Salin URL sign-in",
        "Downloading… {0}% of {1}" => "Mengunduh… {0}% dari {1}",
        "Finish signing in in your browser." => "Selesaikan login di browser.",
        "Finish signing in in your browser…" => "Selesaikan login di browser…",
        "Get Node.js" => "Ambil Node.js",
        "Google account" => "Akun Google",
        "If the browser cannot load localhost, copy the full address bar URL here." => {
            "Kalau browser tidak bisa membuka localhost, salin seluruh URL di address bar ke sini."
        }
        "Install" => "Pasang",
        "Installed. Sign in to use your subscription." => {
            "Terpasang. Login untuk memakai langganan."
        }
        "Installing… this can take several minutes." => "Memasang… bisa beberapa menit.",
        "Installs the official {0} agent (about {1})." => "Memasang agen resmi {0} (sekitar {1}).",
        "Needs Node.js on this computer first." => "Butuh Node.js di komputer ini dulu.",
        "Not available for this computer." => "Tidak tersedia untuk komputer ini.",
        "Not available for this computer. Use an API key." => {
            "Tidak tersedia untuk komputer ini. Pakai API key."
        }
        "Open sign-in page" => "Buka halaman sign-in",
        "Paste the failed localhost redirect" => "Tempel redirect localhost yang gagal",
        "Redirect delivered. Finishing sign-in." => "Redirect terkirim: menyelesaikan sign-in.",
        "Sign in" => "Login",
        "Sign-in URL copied" => "URL sign-in tersalin",
        "Signed in with your {0} account." => "Sudah login dengan akun {0}.",
        "Subscription" => "Langganan",
        "The sign-in listener rejected that redirect." => "Listener sign-in menolak redirect itu.",
        "Waiting for the sign-in page…" => "Menunggu halaman sign-in…",
        "{0} is already on this computer. Connect it to use it here (about {1})." => {
            "{0} sudah ada di komputer ini. Sambungkan untuk memakainya di sini (sekitar {1})."
        }
        " (optional)" => " (tidak wajib)",
        "AI provider" => "Penyedia AI",
        "API key" => "API key",
        "API key is empty" => "API key kosong",
        "API key removed" => "API key dihapus",
        "API key saved" => "API key tersimpan",
        "API keys require HTTPS or a loopback provider URL" => {
            "API key butuh HTTPS atau URL provider di komputer ini"
        }
        "Assistant no longer uses these providers" => "Assistant tidak lagi memakai provider ini",
        "Assistant now uses this provider" => "Assistant sekarang memakai provider ini",
        "For Ollama or a custom URL. This API key is stored in this computer's credential store." => {
            "Untuk Ollama atau URL sendiri. API key ini disimpan di penyimpanan kredensial komputer ini."
        }
        "Get a key" => "Ambil key",
        "Only used by Assistant. Each API key is stored in this computer's credential store." => {
            "Hanya dipakai Assistant. Tiap API key disimpan di penyimpanan kredensial komputer ini."
        }
        "Other provider" => "Penyedia lain",
        "Paste the key here" => "Tempel key di sini",
        "Pay per use. Stored in this computer's credential store." => {
            "Bayar per pemakaian. Disimpan di penyimpanan kredensial komputer ini."
        }
        "Provider URL is not valid" => "URL provider tidak valid",
        "Provider URL must use HTTP or HTTPS" => "URL provider harus memakai HTTP atau HTTPS",
        "Provider saved" => "Provider disimpan",
        "Remove key" => "Hapus key",
        "Save provider" => "Simpan provider",
        "Saved in this computer's credential store." => {
            "Tersimpan di penyimpanan kredensial komputer ini."
        }
        "Saved securely" => "Tersimpan aman",
        "Stop using these in Assistant" => "Berhenti memakai ini di Assistant",
        "Used by Assistant" => "Dipakai Assistant",
        "Automatic restore points run in the background. Portable exports include the database and workspace files." => {
            "Titik pemulihan otomatis berjalan di latar belakang. Ekspor portabel berisi database dan file workspace."
        }
        "Export" => "Ekspor",
        "Preview" => "Pratinjau",
        "Updates" => "Update",
        "days" => "hari",
        "snapshots" => "snapshot",
        "Advanced restore, import, and recovery" => "Restore, import, dan recovery lanjutan",
        "All data is stored locally in this folder." => "Semua data tersimpan lokal di folder ini.",
        "Attachments:" => "Lampiran:",
        "Automatic backups" => "Backup otomatis",
        "Back up & export" => "Backup & export",
        "Back up now" => "Backup sekarang",
        "Backup restored to" => "Backup dipulihkan ke",
        "CSV tasks" => "Task CSV",
        "Check automatically" => "Cek otomatis",
        "Check for updates automatically" => "Cek update otomatis",
        "Choose backup file" => "Pilih file backup",
        "Choose the Markdown files from the export zip." => "Pilih file Markdown dari zip export.",
        "Columns: title, description, priority." => "Kolom: title, description, priority.",
        "Complete machine-readable snapshot." => "Snapshot lengkap yang bisa dibaca mesin.",
        "Current tasks with project and sprint fields, as CSV." => {
            "Task saat ini dengan kolom project dan sprint, sebagai CSV."
        }
        "Data safety center" => "Pusat keamanan data",
        "Excel tasks" => "Task Excel",
        "Export center" => "Pusat export",
        "Import center" => "Pusat import",
        "Import notes or a Notion Markdown export." => "Import notes atau export Markdown Notion.",
        "Installed version" => "Versi terpasang",
        "Integrity check:" => "Cek integritas:",
        "Integrity:" => "Integritas:",
        "JSON workspace" => "Workspace JSON",
        "Large imports create a restore point automatically before merging." => {
            "Import besar otomatis membuat restore point sebelum digabung."
        }
        "Last backup" => "Backup terakhir",
        "Latest snapshot" => "Snapshot terbaru",
        "Latest version" => "Versi terbaru",
        "Looks for a new version when Vestra starts" => "Mencari versi baru saat Vestra dibuka",
        "Markdown files" => "File Markdown",
        "Markdown zip" => "Zip Markdown",
        "Missing attachments:" => "Lampiran hilang:",
        "No restore points yet." => "Belum ada titik pemulihan.",
        "Notes as Markdown files in folders." => "Notes sebagai file Markdown dalam folder.",
        "Notion export" => "Export Notion",
        "Open Exports" => "Buka Exports",
        "Open backup folder" => "Buka folder backup",
        "Open folder" => "Buka folder",
        "Opens the download page in your browser" => "Membuka halaman unduhan di browser",
        "Portable export coverage" => "Cakupan export portable",
        "Portable formats for backup and migration." => "Format portable untuk backup dan migrasi.",
        "Portable workspace exported:" => "Workspace portabel diekspor:",
        "Preview before restoring. Existing data is never overwritten silently." => {
            "Preview sebelum restore. Data yang ada tidak pernah ditimpa diam-diam."
        }
        "Recovery tools" => "Alat pemulihan",
        "Repair database" => "Perbaiki database",
        "Restore creates a separate workspace copy and never overwrites current data." => {
            "Restore membuat salinan workspace terpisah dan tidak pernah menimpa data saat ini."
        }
        "Restore into a separate safe folder." => "Restore ke folder terpisah yang aman.",
        "Restore point saved:" => "Titik pemulihan tersimpan:",
        "Restore points" => "Restore point",
        "Restore points kept" => "Restore point disimpan",
        "SQLite backup" => "Backup SQLite",
        "SQLite backup created:" => "Backup SQLite dibuat:",
        "SQLite schema" => "Skema SQLite",
        "Snapshot restored to" => "Snapshot dipulihkan ke",
        "Source:" => "Sumber:",
        "Tasks export created:" => "Ekspor task dibuat:",
        "The CSV file does not contain tasks" => "File CSV tidak berisi task",
        "The CSV file needs a title column" => "File CSV perlu kolom title",
        "Use only if the workspace fails to open." => "Gunakan hanya jika workspace gagal dibuka.",
        "Vestra backup" => "Backup Vestra",
        "Workspace copy" => "Salinan workspace",
        "Workspace copy created:" => "Salinan workspace dibuat:",
        "files could not be imported." => "file tidak bisa diimpor.",
        "pages imported." => "halaman diimpor.",
        "tasks imported." => "task diimpor.",
        "Control what the notch at the top center of the screen shows and does. Applies immediately." => {
            "Atur apa yang ditampilkan dan dilakukan notch di tengah atas layar. Langsung berlaku."
        }
        "Start with Windows" => "Jalan saat Windows menyala",
        "After sign-in Vestra runs in the background and only the Notch appears." => {
            "Setelah login, Vestra jalan di latar belakang dan hanya Notch yang muncul."
        }
        "Start Vestra when Windows starts" => "Jalankan Vestra saat Windows menyala",
        "Change location…" => "Ubah lokasi…",
        "Use default folder" => "Pakai folder bawaan",
        "Changing the location copies your notes, files, and database to the new folder. The old folder is kept as a backup." => {
            "Mengubah lokasi menyalin notes, file, dan database ke folder baru. Folder lama tetap disimpan sebagai cadangan."
        }
        "Now using the workspace already in" => "Sekarang memakai workspace yang sudah ada di",
        "Workspace copied to" => "Workspace disalin ke",
        "Stop the focus timer before changing the location" => {
            "Hentikan timer fokus sebelum mengubah lokasi"
        }
        "AI provider saved" => "Provider AI tersimpan",
        "yes" => "ya",
        "not yet" => "belum",
        "New versions come from GitHub Releases. Updating keeps your notes and workspace." => {
            "Versi baru diambil dari GitHub Releases. Update tidak mengubah notes dan workspace."
        }
        "Version" => "Versi",
        "is ready to install" => "siap dipasang",
        "Vestra keeps your notes and projects on this device." => {
            "Vestra menyimpan catatan dan proyekmu di perangkat ini."
        }
        "Vestra is up to date" => "Vestra sudah versi terbaru",
        "Not checked yet" => "Belum dicek",
        "Check for updates" => "Cek update",
        "Checking…" => "Mengecek…",
        "Install update" => "Pasang update",
        "Downloads the installer" => "Mengunduh installer",
        "closes Vestra, installs, and opens it again" => {
            "menutup Vestra, memasang, lalu membukanya lagi"
        }
        "Downloading…" => "Mengunduh…",
        "Update now" => "Update sekarang",
        "What's new in this version" => "Yang baru di versi ini",
        "No detailed notes are available for this release." => {
            "Belum ada catatan detail untuk rilis ini."
        }
        "The workspace is already in the default folder" => "Workspace sudah ada di folder bawaan",
        "The workspace is already in this folder" => "Workspace sudah ada di folder ini",
        "Choose a folder outside the current workspace" => {
            "Pilih folder di luar workspace sekarang"
        }
        "The folder already has files in it. Choose an empty folder" => {
            "Folder itu sudah berisi file. Pilih folder kosong"
        }
        "GitHub is limiting requests right now. Try again in an hour." => {
            "GitHub sedang membatasi permintaan. Coba lagi satu jam lagi."
        }
        "The download is incomplete. Try again." => "Unduhan tidak lengkap. Coba lagi.",
        "The release has no checksum, so it was not installed." => {
            "Rilis ini tidak punya checksum, jadi tidak dipasang."
        }
        "The download does not match the release checksum." => {
            "Unduhan tidak cocok dengan checksum rilis."
        }
        "Feels" => "Terasa",
        "H" => "T",
        "L" => "R",
        "Humidity" => "Lembap",
        "was not found. Try the nearest city, e.g. Jakarta." => {
            "tidak ditemukan. Coba kota terdekat, mis. Jakarta."
        }
        "Loading weather…" => "Memuat cuaca…",
        "Looking for lyrics…" => "Mencari lirik…",
        "No lyrics available for this song." => "Lirik tidak tersedia untuk lagu ini.",
        "Unknown artist" => "Artis tidak diketahui",
        "Untitled" => "Tanpa judul",
        "Picture" => "Gambar",
        "Side panel" => "Panel samping",
        "Hide side panel" => "Sembunyikan panel samping",
        "Run speed test" => "Jalankan speed test",
        "tap Run speed test" => "ketuk Jalankan speed test",
        "measuring download" => "mengukur download",
        "download throughput" => "kecepatan download",
        "check the connection" => "cek koneksi internet",
        "This picture is no longer in Files." => "Gambar ini sudah tidak ada di Files.",
        "on battery" => "memakai baterai",
        "charging" => "sedang cas",
        "active device" => "perangkat aktif",
        "Active device" => "Perangkat aktif",
        "Mostly clear" => "Cerah berawan",
        "Partly cloudy" => "Berawan sebagian",
        "Showers" => "Hujan lokal",
        "Thunderstorm" => "Badai petir",
        "Drizzle" => "Gerimis",
        "Fog" => "Kabut",
        "Cloudy" => "Berawan",
        "Snow" => "Salju",
        "Rain" => "Hujan",
        "Pause" => "Jeda",
        "Play" => "Putar",
        "Cancel" => "Batal",
        "Could not load the weather. Check the internet connection, then press Save again." => {
            "Cuaca gagal dimuat. Periksa koneksi internet, lalu tekan Simpan lagi."
        }
        "Meeting notes" => "Notulen rapat",
        "Agenda, decisions, and follow-ups." => "Agenda, keputusan, dan tindak lanjut.",
        "Daily journal" => "Jurnal harian",
        "Three priorities, notes, and reflection." => "Tiga prioritas, catatan, dan refleksi.",
        "Feature spec" => "Spesifikasi fitur",
        "Problem, goals, scope, and done criteria." => {
            "Masalah, tujuan, cakupan, dan kriteria selesai."
        }
        "Sprint retrospective" => "Retrospektif sprint",
        "What went well, what didn't, and actions." => {
            "Yang berjalan baik, yang tidak, dan tindakan."
        }
        "Research notes" => "Catatan riset",
        "Questions, sources, findings, and conclusions." => {
            "Pertanyaan, sumber, temuan, dan kesimpulan."
        }
        "Release checklist" => "Checklist rilis",
        "Steps before and after a release." => "Langkah sebelum dan sesudah rilis.",
        "Use template" => "Pakai template",
        "Start a note from a ready-made structure." => "Mulai note dari struktur siap pakai.",
        "Search notes and tasks" => "Cari note dan task",
        "Type to search titles, note text, and tags." => {
            "Ketik untuk mencari judul, isi note, dan tag."
        }
        "No results" => "Tidak ada hasil",
        "New" => "Baru",
        "Search" => "Search",
        "open task has no due date" => "task terbuka tanpa tenggat",
        "Good morning" => "Selamat pagi",
        "Good afternoon" => "Selamat siang",
        "Good evening" => "Selamat malam",
        "Start 25m focus" => "Mulai fokus 25m",
        "Quick capture: type a task, then Enter" => "Tangkap cepat: ketik task, lalu Enter",
        "{0}d" => "{0}h",
        "Possible time conflict" => "Kemungkinan jadwal bentrok",
        "Open Today" => "Buka Today",
        "Up next" => "Berikutnya",
        "open tasks have no due date" => "task terbuka tanpa tenggat",
        "Open Tasks" => "Buka Tasks",
        "Open Scrum" => "Buka Scrum",
        "done" => "selesai",
        "No sprint yet. Create one in Scrum to see its progress here." => {
            "Belum ada sprint. Buat di Scrum untuk melihat progresnya di sini."
        }
        "Answer copied" => "Jawaban disalin",
        "Archived chats" => "Chat diarsipkan",
        "Chat title" => "Judul chat",
        "Copy answer" => "Salin jawaban",
        "Create follow-up task" => "Buat task lanjutan",
        "Follow-up task created" => "Task lanjutan dibuat",
        "Move chat to folder" => "Pindahkan chat ke folder",
        "No folder" => "Tanpa folder",
        "Regenerate" => "Buat ulang",
        "Rename chat" => "Ganti nama chat",
        "Restore chat" => "Pulihkan chat",
        "Attach document" => "Lampirkan dokumen",
        "Attach files" => "Lampirkan file",
        "Show in folder" => "Tampilkan di folder",
        "Linked file not found" => "File tertaut tidak ditemukan",
        "Detach linked file?" => "Lepaskan file tertaut?",
        "Remove from note" => "Hapus dari catatan",
        "Attached" => "Terlampir",
        "Remove attachment" => "Hapus lampiran",
        "You can attach up to 4 files." => "Maksimal 4 file bisa dilampirkan.",
        "Please read the attached file." => "Tolong baca file terlampir.",
        "Only text documents can be attached here: Markdown, text, CSV, JSON, HTML, and XML." => {
            "Hanya dokumen teks yang bisa dilampirkan di sini: Markdown, teks, CSV, JSON, HTML, dan XML."
        }
        "AI model" => "Model AI",
        "Default model" => "Model default",
        "Local mode" => "Mode lokal",
        "Reasoning mode" => "Mode reasoning",
        "Reasoning off" => "Reasoning mati",
        "Reasoning low" => "Reasoning rendah",
        "Reasoning medium" => "Reasoning sedang",
        "Reasoning high" => "Reasoning tinggi",
        "I can tidy the active Canvas layout after your approval. Existing positions are checkpointed first, and nothing has been written yet." => {
            "Saya bisa merapikan tata letak Canvas aktif setelah Anda setuju. Posisi yang ada disimpan dulu, dan belum ada yang ditulis."
        }
        "Tidy active Canvas layout" => "Rapikan tata letak Canvas aktif",
        "I could not find an active task matching {0}." => {
            "Saya tidak menemukan task aktif yang cocok dengan {0}."
        }
        "I can split this task after your approval. Nothing has been written yet." => {
            "Saya bisa memecah task ini setelah Anda setuju. Belum ada yang ditulis."
        }
        "I need an active task name and a clear date or time to schedule it." => {
            "Saya butuh nama task aktif dan tanggal atau jam yang jelas untuk menjadwalkannya."
        }
        "I can schedule this task after your approval. Nothing has been written yet." => {
            "Saya bisa menjadwalkan task ini setelah Anda setuju. Belum ada yang ditulis."
        }
        "I can create this task after your approval. Nothing has been written yet." => {
            "Saya bisa membuat task ini setelah Anda setuju. Belum ada yang ditulis."
        }
        "Created by Assistant after approval." => "Dibuat oleh Assistant setelah disetujui.",
        "The schedule request is incomplete." => "Permintaan jadwal belum lengkap.",
        "No loose Canvas items need alignment." => {
            "Tidak ada item Canvas lepas yang perlu dirapikan."
        }
        "Workspace change applied" => "Perubahan workspace diterapkan",
        "Assistant action undone" => "Aksi Assistant dibatalkan",
        "Approval required" => "Perlu persetujuan",
        "Dismissed" => "Diabaikan",
        "Undone" => "Dibatalkan",
        "Applied" => "Diterapkan",
        "Create task" => "Buat task",
        "Split task" => "Pecah task",
        "Schedule task" => "Jadwalkan task",
        "Canvas tool" => "Alat Canvas",
        "read workspace" => "baca workspace",
        "create task" => "buat task",
        "create subtasks" => "buat subtask",
        "update schedule" => "ubah jadwal",
        "read canvas" => "baca canvas",
        "update canvas layout" => "ubah tata letak canvas",
        "Permissions" => "Izin",
        "Repeats {0}" => "Berulang {0}",
        "Accept" => "Terima",
        "Dismiss" => "Abaikan",
        "Undo restores the prior workspace state where possible." => {
            "Undo mengembalikan keadaan workspace sebelumnya sebisa mungkin."
        }
        "Table cell" => "Sel tabel",
        "Add row below" => "Tambah baris di bawah",
        "Delete row" => "Hapus baris",
        "Row" => "Baris",
        "Font for notes" => "Font untuk catatan",
        "Default font" => "Font bawaan",
        "AI plan" => "Rencana AI",
        "Task details" => "Detail task",
        "Does not repeat" => "Tidak berulang",
        "Daily" => "Harian",
        "Weekdays" => "Hari kerja",
        "Weekly" => "Mingguan",
        "Monthly" => "Bulanan",
        "No subtasks yet" => "Belum ada subtask",
        "Subtasks" => "Subtask",
        "Add subtask" => "Tambah subtask",
        "Move to" => "Pindah ke",
        "Move out of Done?" => "Pindahkan dari Selesai?",
        "Warning: this task is already marked done. Moving it will reopen the task and clear its completion date." => "Peringatan: task ini sudah ditandai selesai. Memindahkannya akan membuka ulang task dan menghapus tanggal selesainya.",
        "Keep done" => "Tetap selesai",
        "Limit" => "Batas",
        "Repeat" => "Ulangi",
        "Start date" => "Tanggal mulai",
        "Task with a date range" => "Task dengan rentang tanggal",
        "Move start date" => "Geser tanggal mulai",
        "Move end date" => "Geser tanggal selesai",
        "not set" => "belum ditentukan",
        "5 hours" => "5 jam",
        "Requirement" => "Requirement",
        "Custom fields" => "Custom field",
        "One per line: client: Acme" => "Satu per baris: client: Acme",
        "Comments" => "Komentar",
        "No comments yet. Write progress, blockers, or decisions here." => {
            "Belum ada komentar. Tulis progres, blocker, atau keputusan di sini."
        }
        "Write a progress comment…" => "Tulis komentar progres…",
        "Post" => "Kirim",
        "Saved when this closes" => "Tersimpan saat ditutup",
        "Subtask of" => "Subtask dari",
        "A title is required — the previous title is kept when saving" => {
            "Judul wajib diisi — judul sebelumnya dipakai saat menyimpan"
        }
        "Context, scenarios, recovery path…" => "Konteks, skenario, jalur pemulihan…",
        "Minimize" => "Kecilkan",
        "Maximize" => "Maksimalkan",
        "Close" => "Tutup",
        "Expand sidebar" => "Perluas sidebar",
        "Collapse sidebar" => "Ciutkan sidebar",
        "No saved views yet" => "Belum ada tampilan tersimpan",
        "Name this saved view" => "Beri nama tampilan ini",
        "Quick add" => "Quick add",
        "Everything created here goes straight into local SQLite." => {
            "Semua yang dibuat di sini langsung masuk ke SQLite lokal."
        }
        "What's on your mind?" => "Apa yang ada di pikiranmu?",
        "Body" => "Isi",
        "Context, a decision, or a short observation…" => {
            "Konteks, keputusan, atau observasi singkat…"
        }
        "Save task" => "Simpan tugas",
        "Save reminder" => "Simpan pengingat",
        "Open note" => "Buka catatan",
        "Open task" => "Buka tugas",
        "Project unavailable. Choose another project." => "Proyek tidak tersedia. Pilih proyek lain.",
        "Save note" => "Simpan note",
        "What needs to move forward?" => "Apa yang perlu maju?",
        "Definition of done, sources, or notes…" => "Definisi selesai, sumber, atau catatan…",
        "Destination folder" => "Folder tujuan",
        "Choose files (max 50 MB each)" => "Pilih file (maks 50 MB per file)",
        "The title can stay empty. Ctrl+Enter saves and opens the note in the editor." => {
            "Judul boleh kosong. Ctrl+Enter menyimpan dan membuka note di editor."
        }
        "New tasks start in Backlog." => "Task baru mulai di Backlog.",
        "Parsed" => "Terparse",
        "Saved to" => "Tersimpan di",
        "Understand the request and recent chat" => "Memahami permintaan dan chat terakhir",
        "Gather workspace evidence" => "Mengumpulkan bukti workspace",
        "Search the web" => "Mencari di web",
        "Design the diagram" => "Merancang diagram",
        "Design the UI/UX mockup" => "Desain mockup UI/UX",
        "Draft the document" => "Menyusun dokumen",
        "Write the answer" => "Menulis jawaban",
        "Understand the Canvas tool request" => "Pahami permintaan tool Canvas",
        "Prepare guarded layout changes" => "Siapkan perubahan layout terproteksi",
        "Wait for approval before writing data" => "Menunggu approval sebelum menulis data",
        "Understand the workspace change request" => "Memahami permintaan perubahan workspace",
        "Find the parent task" => "Temukan task induk",
        "Parse the schedule" => "Baca jadwal",
        "Parse task details" => "Mem-parse detail task",
        "Approval received" => "Approval diterima",
        "Create undo checkpoint" => "Membuat checkpoint undo",
        "Create subtasks in workspace" => "Buat subtask di workspace",
        "Update the task schedule" => "Perbarui jadwal task",
        "Update Canvas layout" => "Perbarui layout Canvas",
        "Create task in workspace" => "Membuat task di workspace",
        "Answer sources ·" => "Sumber jawaban ·",
        "Sources show up after an answer." => "Sumber muncul setelah ada jawaban.",
        "Web" => "Web",
        "Undo center" => "Pusat undo",
        "Applied AI workspace changes appear here." => {
            "Perubahan workspace oleh AI yang sudah diterapkan muncul di sini."
        }
        "Project memory" => "Memori project",
        "General memory" => "Memori umum",
        "Remember a project fact…" => "Ingat satu fakta project…",
        "Save memory" => "Simpan memori",
        "Remove memory" => "Hapus memori",
        "Memory saved" => "Memori tersimpan",
        "Documents larger than 12 MB are not supported." => "Dokumen di atas 12 MB tidak didukung.",
        "The DOCX document content was not found." => "Isi dokumen DOCX tidak ditemukan.",
        "The Excel workbook has no readable sheets." => {
            "Workbook Excel tidak punya sheet yang bisa dibaca."
        }
        "The Excel file could not be read: {0}" => "File Excel tidak bisa dibaca: {0}",
        "The Excel workbook could not be opened: {0}" => "Workbook Excel tidak bisa dibuka: {0}",
        "The updated Excel workbook could not be written: {0}" => {
            "Workbook Excel hasil edit tidak bisa ditulis: {0}"
        }
        "The provider did not return an Excel edit plan." => {
            "Provider tidak mengembalikan rencana edit Excel."
        }
        "The provider returned an invalid Excel edit plan." => {
            "Provider mengembalikan rencana edit Excel yang tidak valid."
        }
        "The Excel edit plan is too large." => "Rencana edit Excel terlalu besar.",
        "The provider did not propose any Excel change." => {
            "Provider tidak mengusulkan perubahan Excel apa pun."
        }
        "The Excel sheet name is not valid." => "Nama sheet Excel tidak valid.",
        "The Excel sheet was not found: {0}" => "Sheet Excel tidak ditemukan: {0}",
        "The Excel cell address is not valid." => "Alamat sel Excel tidak valid.",
        "I updated the workbook copy." => "Aku sudah memperbarui salinan workbook.",
        "Updated Excel copy" => "Salinan Excel hasil edit",
        "The original file was left unchanged." => "File asli tidak diubah.",
        "This PDF has no readable text." => "PDF ini tidak punya teks yang bisa dibaca.",
        "This PDF could not be read." => "PDF ini tidak bisa dibaca.",
        "Supported documents are PDF, DOCX, Excel (.xlsx), Markdown, text, CSV, JSON, HTML, and XML." => {
            "Dokumen yang didukung: PDF, DOCX, Excel (.xlsx), Markdown, teks, CSV, JSON, HTML, dan XML."
        }
        "The model did not return a diagram. Try again or pick another model." => {
            "Model tidak mengembalikan diagram. Coba lagi atau pilih model lain."
        }
        "Diagram" => "Diagram",
        "Images larger than 5 MB are not supported." => "Gambar di atas 5 MB tidak didukung.",
        "The image could not be read." => "Gambar tidak bisa dibaca.",
        "Attach image or document" => "Lampirkan gambar atau dokumen",
        "Answer sources" => "Sumber jawaban",
        "Web search failed" => "Pencarian web gagal",
        "Recently opened" => "Terakhir dibuka",
        "All" => "Semua",
        "Open Focus" => "Buka Focus",
        "session done" | "sessions done" => "sesi selesai",
        "Target 4 sessions" => "Target 4 sesi",
        "day in a row" | "days in a row" => "hari berturut-turut",
        "yesterday" => "kemarin",
        "Tick tasks for bulk actions" => "Centang tugas untuk melakukan tindakan sekaligus",
        "Agenda" => "Agenda",
        "Nothing coming up." => "Belum ada yang akan datang.",
        "Answers from local notes, tasks, and files. Sources are always shown." => {
            "Jawaban dari note, task, dan file lokal. Sumber selalu ditampilkan."
        }
        "tasks" => "tugas",
        "Work" => "Kerja",
        "Library" => "Pustaka",
        "Local" => "Lokal",
        "Local · saved" => "Lokal · tersimpan",
        "Search or run a command" => "Cari atau jalankan perintah",
        "Show notch" => "Tampilkan notch",
        "Hide notch" => "Sembunyikan notch",
        "Add to favorites" => "Tambah ke favorit",
        "Remove from favorites" => "Hapus dari favorit",
        "Add capture" => "Tambah capture",
        "Open the notch panel" => "Buka panel notch",
        "New page" => "Halaman baru",
        "Not saved" => "Belum tersimpan",
        "Due" => "Tenggat",
        "Owner" => "Pemilik",
        "Estimate" => "Estimasi",
        "New note" => "Note baru",
        "No notes yet" => "Belum ada note",
        "Edit" => "Edit",
        "Read" => "Baca",
        "Mode" => "Mode",
        "Saving…" => "Menyimpan…",
        "Saved" => "Tersimpan",
        "Heading 1" => "Judul 1",
        "Heading 2" => "Judul 2",
        "Heading 3" => "Judul 3",
        "To-do" => "To-do",
        "Bullet" => "Butir",
        "Numbered" => "Bernomor",
        "Quote" => "Kutipan",
        "Code" => "Kode",
        "Divider" => "Pemisah",
        "Table" => "Tabel",
        "Write in Markdown, or add a block above" => {
            "Tulis dalam Markdown, atau tambah blok di atas"
        }
        "Pick a note, or make a new one" => "Pilih note, atau buat yang baru",
        "No files yet" => "Belum ada file",
        "Missing" => "Hilang",
        "Open" => "Buka",
        "Trash" => "Sampah",
        "View" => "Tampilan",
        "Trash is empty" => "Sampah kosong",
        "Nothing archived" => "Belum ada arsip",
        "Confirm delete" => "Konfirmasi hapus",
        "Delete forever" => "Hapus permanen",
        "Note" => "Note",
        "Task" => "Task",
        "Restore" => "Pulihkan",
        "Due today" => "Jatuh tempo hari ini",
        "In progress" => "Sedang dikerjakan",
        "To do" => "Belum dikerjakan",
        "Review" => "Dalam review",
        "Blocked" => "Terhambat",
        "Done" => "Selesai",
        "Nothing due today" => "Tidak ada yang jatuh tempo hari ini",
        "No tasks yet" => "Belum ada task",
        "No project" => "Tanpa project",
        "No sprint" => "Tanpa sprint",
        "open" => "terbuka",
        "notes" => "catatan",
        "projects" => "project",
        "Reload" => "Muat ulang",
        "Add a task and press Enter" => "Tulis task lalu tekan Enter",
        "All projects" => "Semua project",
        "Title" => "Judul",
        "Description" => "Deskripsi",
        "Priority" => "Prioritas",
        "Status" => "Status",
        "Project" => "Project",
        "Due date" => "Jatuh tempo",
        "No due date" => "Tanpa jatuh tempo",
        "Tomorrow" => "Besok",
        "Next week" => "Minggu depan",
        "Clear" => "Hapus",
        "Save" => "Simpan",
        "Archive" => "Arsipkan",
        "Apply" => "Terapkan",
        "Change status" => "Ubah status",
        "Move sprint" => "Pindah sprint",
        "Preview bulk edit" => "Preview bulk edit",
        "Undo last bulk edit" => "Undo bulk edit terakhir",
        "Move to trash" => "Pindahkan ke sampah",
        "Edit task" => "Edit task",
        "Off" => "Nonaktif",
        "Low" => "Rendah",
        "Medium" => "Sedang",
        "High" => "Tinggi",
        "Urgent" => "Mendesak",
        "New sprint name" => "Nama sprint baru",
        "Add sprint" => "Tambah sprint",
        "No sprints yet" => "Belum ada sprint",
        "Backlog" => "Backlog",
        "Nothing here" => "Kosong",
        "New project name" => "Nama project baru",
        "Add project" => "Tambah project",
        "No projects yet" => "Belum ada project",
        "tasks done" => "task selesai",
        "Planned" => "Direncanakan",
        "Active" => "Aktif",
        "Paused" => "Dijeda",
        "Archived" => "Diarsipkan",
        "Previous" => "Sebelumnya",
        "Next" => "Berikutnya",
        "more" => "lagi",
        "Start" => "Mulai",
        "Stop and log" => "Berhenti dan catat",
        "No task" => "Tanpa task",
        "Focused today" => "Fokus hari ini",
        "Recent sessions" => "Sesi terakhir",
        "No sessions yet" => "Belum ada sesi",
        "Length" => "Durasi",
        "Language" => "Bahasa",
        "Language and theme of the main window." => "Bahasa dan tema jendela utama.",
        "Shown in the greeting on Home." => "Tampil di sapaan pada Home.",
        "Menu names stay in English." => "Nama menu tetap dalam bahasa Inggris.",
        "Applies to this window only. The Notch always stays dark." => "Hanya untuk jendela ini. Notch selalu gelap.",
        "Color theme" => "Tema warna",
        "Each theme has a dark and a light version." => "Tiap tema punya versi gelap dan terang.",
        "Welcome to Vestra" => "Selamat datang di Vestra",
        "Three quick choices. You can change them later in Settings." => {
            "Tiga pilihan singkat. Bisa diubah nanti di Settings."
        }
        "What should we call you?" => "Siapa nama panggilanmu?",
        "Your name" => "Nama kamu",
        "Start using Vestra" => "Mulai pakai Vestra",
        "Everything stays on this computer. No account needed." => {
            "Semua data tersimpan di komputer ini. Tidak perlu akun."
        }
        "Theme" => "Tema",
        "Dark" => "Gelap",
        "Light" => "Terang",
        "Workspace" => "Workspace",
        "Workspace folder" => "Folder workspace",
        "Change the folder in the Vestra desktop app. This window follows it." => {
            "Ganti folder lewat aplikasi desktop Vestra. Jendela ini mengikutinya."
        }
        "Automatic backup" => "Backup otomatis",
        "Keeps a daily copy of the workspace database" => {
            "Menyimpan salinan harian database workspace"
        }
        "About" => "Tentang",
        "Native window drawn by Rune, no webview" => "Jendela native digambar Rune, tanpa webview",
        "min" => "mnt",
        "Add sticky" => "Tambah sticky",
        "Add frame" => "Tambah frame",
        "Add text" => "Tambah teks",
        "Design preset" => "Preset desain",
        "Delete item" => "Hapus item",
        "Add canvas" => "Tambah canvas",
        "New canvas name" => "Nama canvas baru",
        "Save text" => "Simpan teks",
        "Text of the selected item" => "Teks item yang dipilih",
        "Canvas item" => "Item Canvas",
        "Write here…" => "Tulis di sini…",
        "Drag the board to pan, drag an item to move it" => {
            "Seret papan untuk menggeser, seret item untuk memindahkannya"
        }
        "Provider" => "Penyedia",
        "Ask something, or describe a screen to design" => {
            "Tanya sesuatu, atau jelaskan layar yang mau didesain"
        }
        "Ask" => "Tanya",
        "Design on Canvas" => "Desain di Canvas",
        "Waiting for the answer…" => "Menunggu jawaban…",
        "API key for this provider (kept in the system keychain)" => {
            "API key penyedia ini (disimpan di keychain sistem)"
        }
        "Save key" => "Simpan key",
        "No API key saved for this provider yet" => {
            "Belum ada API key tersimpan untuk penyedia ini"
        }
        "Design" => "Desain",
        "The answer was not a screen that can be drawn" => {
            "Jawabannya bukan layar yang bisa digambar"
        }
        "Nothing open" => "Tidak ada yang terbuka",
        "Capture a task" => "Catat task",
        "Add a task due date in Calendar." => "Tambahkan tenggat task di Calendar.",
        "Add a task due date or reminder in Calendar." => {
            "Tambah tanggal task atau pengingat di Calendar."
        }
        "Audio" => "Audio",
        "Battery" => "Baterai",
        "Change city" => "Ganti kota",
        "File" => "File",
        "Find a note, task, file, or project and open it in Vestra." => {
            "Cari note, task, file, atau project lalu buka di Vestra."
        }
        "Next 7 days" => "7 hari ke depan",
        "None" => "Tidak ada",
        "Notch settings" => "Atur notch",
        "Nothing is playing. Play a song in a Windows music app and its controls show up here." => {
            "Tidak ada media yang diputar. Putar lagu di aplikasi musik Windows dan kontrolnya tampil di sini."
        }
        "Open Calendar" => "Buka Calendar",
        "Open Vestra" => "Buka Vestra",
        "Open tasks" => "Task terbuka",
        "Power" => "Daya",
        "Quick actions" => "Cepat",
        "Recent pages" => "Halaman terbaru",
        "Remind me" => "Ingatkan",
        "Remind me to… (add 14:30 for a time)" => "Ingatkan saya… (tambah 14:30 untuk jam)",
        "Remind me… (add 14:30 for a time)" => "Ingatkan saya… (tambah 14:30 untuk jam)",
        "Reminder" => "Pengingat",
        "Reset" => "Reset",
        "Saved as a Backlog task in Tasks." => "Disimpan sebagai task Backlog di Tasks.",
        "Saved as a page in Notes." => "Disimpan sebagai halaman di Notes.",
        "Search workspace…" => "Cari workspace…",
        "Shown in the Reminders tab of this notch." => "Tampil di tab Reminders notch ini.",
        "Skip" => "Lewati",
        "Stats" => "Statistik",
        "Stop" => "Berhenti",
        "Type what to remember, then pick a time above." => {
            "Tulis yang perlu diingat, lalu pilih waktu di atas."
        }
        "When it is due, the notch turns red and shows it." => {
            "Saat waktunya tiba, notch jadi merah dan menampilkannya."
        }
        "Your city for weather, e.g. Jakarta" => "Kotamu untuk cuaca, mis. Jakarta",
        "active" => "aktif",
        "active power source" => "sumber daya aktif",
        "close" => "tutup",
        "device status" => "status perangkat",
        "in 1 hour" => "1 jam lagi",
        "in 10 min" => "10 mnt lagi",
        "local workspace" => "workspace lokal",
        "no media" => "tidak ada media",
        "no output" => "tidak ada output",
        "save without opening Vestra" => "simpan tanpa membuka Vestra",
        "session" => "sesi",
        "stays here" => "tetap di sini",
        "switch type" => "ganti tipe",
        "tap a day to filter" => "ketuk hari untuk memfilter",
        "tomorrow 09:00" => "besok 09:00",
        "unavailable" => "tidak tersedia",
        "Close notch" => "Tutup notch",
        "Detach task" => "Lepas task",
        "Done today" => "Selesai hari ini",
        "Free session" => "Sesi bebas",
        "Mark done" => "Tandai selesai",
        "Nothing due in the next 7 days." => "Tidak ada tenggat 7 hari ke depan.",
        "Nothing due on this day." => "Tidak ada tenggat di hari ini.",
        "Nothing found." => "Tidak ada hasil.",
        "Nothing overdue and nothing due today." => {
            "Tidak ada yang terlambat atau jatuh tempo hari ini."
        }
        "Pick a task from the Today tab." => "Pilih task dari tab Today.",
        "Ready to focus" => "Siap fokus",
        "Search tasks and pages" => "Cari task dan halaman",
        "Start focus" => "Mulai fokus",
        "Tasks and pages are searched." => "Task dan halaman ikut dicari.",
        "Tasks with a due date show up here." => "Task yang punya tenggat muncul di sini.",
        "Try another word." => "Coba kata lain.",
        "Type to search the workspace." => "Ketik untuk mencari di workspace.",
        "What needs to be done?" => "Apa yang perlu dikerjakan?",
        "Working on" => "Sedang dikerjakan",
        "Write the note. The first line becomes its title." => {
            "Tulis catatannya. Baris pertama jadi judul."
        }
        "d late" => " hr telat",
        "open task" => "task terbuka",
        "open tasks" => "task terbuka",
        "overdue" => "terlambat",
        "tasks today" | "task today" => "task hari ini",
        "Pause focus timer" => "Jeda timer fokus",
        "Just captured" => "Baru disimpan",
        "Start focus timer" => "Mulai timer fokus",
        "save" => "simpan",
        "to Notes" => "ke Notes",
        "to Tasks" => "ke Tasks",
        "today" => "hari ini",
        "Focus" => "Focus",
        "Plain paragraph" => "Paragraf biasa",
        "Large heading" => "Judul besar",
        "Medium heading" => "Judul sedang",
        "Small heading" => "Judul kecil",
        "List with checkboxes" => "Daftar dengan checkbox",
        "Bulleted list" => "Daftar berpoin",
        "List with numbers" => "Daftar bernomor",
        "Highlighted note" => "Catatan yang disorot",
        "Quotation" => "Kutipan",
        "Program code or a query" => "Kode program atau query",
        "Rows and columns" => "Baris dan kolom",
        "Dividing line" => "Garis pembatas",
        "Text" => "Teks",
        "Column" => "Kolom",
        "No block matches." => "Tidak ada blok yang cocok.",
        "No page with that name." => "Tidak ada halaman dengan nama itu.",
        "Move up" => "Naikkan",
        "Move down" => "Turunkan",
        "Duplicate" => "Duplikat",
        "Delete block" => "Hapus blok",
        "Drag to move" => "Seret untuk memindahkan",
        "Tags, separated by commas" => "Tag, dipisah koma",
        "Edit tags" => "Ubah tag",
        "Subpages" => "Subhalaman",
        "New subpage" => "Sub-halaman baru",
        "Version history" => "Riwayat versi",
        "Image not found:" => "Gambar tidak ditemukan:",
        "Copy image" => "Salin gambar",
        "Delete image" => "Hapus gambar",
        "No earlier versions yet." => "Belum ada versi sebelumnya.",
        "Quick add: type a note, press Enter" => "Quick add: ketik catatan, tekan Enter",
        "Favorite" => "Favorit",
        "Turn into task" => "Jadikan task",
        "Import" => "Impor",
        "Draw the request as a diagram" => "Gambar permintaan sebagai diagram",
        "Write the request as a document" => "Tulis permintaan sebagai dokumen",
        "Copy" => "Salin",
        "Copy translation" => "Salin terjemahan",
        "Translate" => "Terjemahkan",
        "Thinking…" => "Sedang berpikir…",
        "Translating…" => "Sedang menerjemahkan…",
        "The answer never arrived" => "Jawaban tidak pernah tiba",
        "Set a model in Assistant first." => "Atur model di Assistant dulu.",
        "Ask anything… 25*18 works offline" => "Tanya apa saja… 25*18 bisa offline",
        "Answers flow in here. Math is answered locally; anything else uses your Assistant model." => "Jawaban mengalir di sini. Matematika dijawab lokal; lainnya memakai model Assistant-mu.",
        "Type or paste text, Enter translates" => "Ketik atau tempel teks, Enter menerjemahkan",
        "Indonesian ↔ English, detected for you" => "Indonesia ↔ Inggris, terdeteksi otomatis",
        "The translation appears here." => "Terjemahan muncul di sini.",
        "Messages" => "Pesan",
                "Notifications need your yes" => "Notifikasi butuh izinmu",
        "Windows keeps the choice: allow Vestra in its notification settings and messages start flowing in." => "Windows yang menjaga pilihan ini: izinkan Vestra di pengaturan notifikasinya dan pesan mulai mengalir.",
        "Open Windows settings" => "Buka pengaturan Windows",
        "Only Windows can mirror notifications" => "Hanya Windows yang bisa memirror notifikasi",
        "This tab listens to Windows toasts; on this system there is nothing to hear." => "Tab ini mendengar toast Windows; di sistem ini tidak ada yang bisa didengar.",
        "Try Windows settings" => "Coba pengaturan Windows",
        "No notifications right now" => "Belum ada notifikasi",
        "New toasts from WhatsApp, Outlook, Discord and friends land here." => "Toast baru dari WhatsApp, Outlook, Discord dan kawan-kawan mendarat di sini.",
        "Ask or translate… math like 25*18 is instant" => "Tanya atau terjemahkan… matematika seperti 25*18 instan",
        "No active reminders — capture one as a Reminder." => "Tidak ada reminder aktif — capture satu sebagai Reminder.",
        "notifications" => "notifikasi",
        "quick answers" => "jawaban cepat",
                "Reminders" => "Pengingat",
        "Ask anything… tasks, time, math" => "Tanya apa saja… task, waktu, matematika",
        "Offline: time · tasks · weather · math" => "Offline: waktu · task · cuaca · matematika",
        "New chat" => "Chat baru",
        "Ask about your day, or type 25*18. Follow-ups stay in this chat." => "Tanya tentang harimu, atau ketik 25*18. Lanjutan tetap di chat ini.",
        "Enter sends · follow-ups remember this chat" => "Enter mengirim · lanjutan mengingat chat ini",
        "Question" => "Pertanyaan",
        "From" => "Dari",
        "To" => "Ke",
        "Auto" => "Otomatis",
        "Swap languages" => "Tukar bahasa",
        "Source" => "Sumber",
        "Translation" => "Terjemahan",
        "Free" => "Gratis",
        "Google free" => "Google gratis",
        "MyMemory free" => "MyMemory gratis",
        "AI fallback" => "cadangan AI",
        "Enter translates · Shift+Enter new line" => "Enter menerjemahkan · Shift+Enter baris baru",
        "Close language picker" => "Tutup pemilih bahasa",
        "Search language" => "Cari bahasa",
        "No languages found" => "Bahasa tidak ditemukan",
        "answers, follow-ups, workspace facts" => "jawaban, lanjutan, fakta workspace",
        "Volume" => "Volume",
        "Brightness" => "Kecerahan",
        "Muted" => "Senyap",
        "Task reminders in Notch" => "Pengingat tugas di Notch",
        "Show recurring counts for overdue tasks and tasks due today." => "Tampilkan jumlah tugas yang terlambat dan jatuh tempo hari ini secara berkala.",
        "Merge PDF" => "Gabung PDF",
        "Compress PDF" => "Kompres PDF",
        "PDF to Word" => "PDF ke Word",
        "Organize pages" => "Atur halaman",
        "Split PDF" => "Pisahkan PDF",
        "Images to PDF" => "Gambar ke PDF",
        "Combine files into one document." => "Gabungkan file jadi satu dokumen.",
        "Shrink a file and compare quality." => "Perkecil ukuran file dan bandingkan kualitas.",
        "Convert text into an editable .docx file." => "Ubah teks menjadi file .docx yang bisa diedit.",
        "Reorder, rotate or remove pages." => "Susun ulang, putar, atau hapus halaman.",
        "Extract pages into a new PDF." => "Simpan halaman pilihan sebagai PDF baru.",
        "Turn photos and scans into a PDF." => "Ubah foto dan hasil pindai menjadi PDF.",
        "Choose files" => "Pilih file",
        "Select PDF files" => "Pilih beberapa PDF",
        "Select images" => "Pilih gambar",
        "Select a PDF" => "Pilih PDF",
        "PDF, JPG or PNG" => "PDF, JPG, atau PNG",
        "JPG or PNG" => "JPG atau PNG",
        "Two or more PDFs" => "Dua PDF atau lebih",
        "One PDF" => "Satu PDF",
        "Drop files here" => "Taruh file di sini",
        "Choose from Files" => "Pilih dari Files",
        "Clear selection" => "Hapus pilihan",
        "No matching files here. Select a file from your computer." => "Belum ada file yang cocok. Pilih dari komputer.",
        "From computer" => "Dari komputer",
        "Reading files…" => "Membaca file…",
        "Converting pages to Word…" => "Mengubah halaman ke Word…",
        "Preparing your copy…" => "Membuat salinan…",
        "Saving a copy…" => "Menyimpan salinan…",
        "Cancel processing" => "Batalkan proses",
        "Result preview" => "Pratinjau hasil",
        "Original" => "Asli",
        "Result" => "Hasil",
        "Previous page" => "Halaman sebelumnya",
        "Next page" => "Halaman berikutnya",
        "Keep quality" => "Pertahankan kualitas",
        "Keep the original images." => "Gunakan gambar asli.",
        "Balanced" => "Seimbang",
        "Reduce photo size for reading on screen." => "Perkecil foto agar nyaman dibaca di layar.",
        "Smaller file" => "File lebih kecil",
        "Photo details may be less clear." => "Detail foto bisa berkurang.",
        "Editable text" => "Teks yang bisa diedit",
        "Includes text and page breaks. Images and table layouts are omitted." => "Memuat teks dan pemisah halaman. Gambar dan tata letak tabel tidak ikut.",
        "Pages without selectable text:" => "Halaman tanpa teks yang bisa dipilih:",
        "Read scans with local OCR" => "Baca hasil pindai dengan OCR lokal",
        "Uses installed languages. Unreadable pages stay blank." => "Pakai bahasa yang terpasang. Halaman yang tidak terbaca akan kosong.",
        "Move earlier" => "Majukan",
        "Move later" => "Mundurkan",
        "Remove file" => "Hapus dari daftar",
        "Page" => "Halaman",
        "Add more" => "Tambah lagi",
        "Change file" => "Ganti file",
        "From Files" => "Dari Files",
        "Compression level" => "Tingkat kompresi",
        "Word document" => "Dokumen Word",
        "File order" => "Urutan file",
        "Image order" => "Urutan gambar",
        "Page selection" => "Pilihan halaman",
        "Convert to Word" => "Ubah ke Word",
        "Create PDF" => "Buat PDF",
        "Extract pages" => "Pisahkan halaman",
        "Apply changes" => "Terapkan perubahan",
        "Add at least one more PDF." => "Tambahkan satu PDF lagi untuk digabung.",
        "One image per A4 page. Drag to reorder." => "Satu gambar per halaman A4. Seret untuk mengatur urutan.",
        "Drag files or use the arrows to change the order." => "Seret file atau pakai panah untuk mengubah urutan.",
        "Uncheck pages to omit them. Drag to reorder or click the angle to rotate." => "Hapus centang untuk melewati halaman. Seret untuk mengatur urutan atau klik sudut untuk memutar.",
        "Check the pages you want in the new PDF." => "Centang halaman yang ingin disimpan di PDF baru.",
        "Compare sizes before saving." => "Bandingkan ukuran sebelum menyimpan.",
        "Review the text before saving." => "Periksa teks sebelum menyimpan.",
        "Output" => "Hasil",
        "This folder may sync online" => "Folder ini mungkin tersinkron ke internet",
        "Choose a local folder to keep this copy on your computer." => "Pilih folder lokal agar salinan tetap di komputer ini.",
        "Choose another folder" => "Pilih folder lain",
        "Save here anyway" => "Tetap simpan di sini",
        "Compression result" => "Hasil kompresi",
        "The original is already smaller or the same size." => "Ukuran file asli sama atau lebih kecil.",
        "Keep the original or try another quality setting." => "Pakai file asli atau coba kualitas lain.",
        "smaller" => "lebih kecil",
        "Change quality" => "Ubah kualitas",
        "Text preview" => "Pratinjau teks",
        "No text recognized on pages:" => "Teks tidak terbaca di halaman:",
        "Ready to save" => "Siap disimpan",
        "Choose a new name and location. The original stays intact." => "Pilih nama dan lokasi baru. File asli tetap utuh.",
        "Save a copy" => "Simpan salinan",
        "Open result" => "Buka hasil",
        "Copy saved" => "Salinan tersimpan",
        "Add a copy to Files" => "Tambahkan salinan ke Files",
        "Use another tool" => "Pilih alat lain",
        "PDF tools" => "PDF tools",
        "Go back" => "Kembali",
        "Free · Works offline" => "Gratis · Berfungsi offline",
        "Could not open this file. Check its location and permissions." => "File tidak bisa dibuka. Periksa lokasi dan izin akses.",
        "This PDF is protected. Choose an unprotected copy." => "PDF ini terkunci. Pilih salinan tanpa proteksi.",
        "To preserve forms and signatures, choose a PDF without these features." => "Pilih PDF tanpa formulir interaktif atau tanda tangan digital.",
        "These PDFs have conflicting layers or internal links. Choose a different combination." => "Lapisan atau tautan internal antar-PDF ini bentrok. Pilih kombinasi file lain.",
        "This PDF is empty or unreadable. Choose another PDF." => "PDF kosong atau tidak terbaca. Pilih PDF lain.",
        "This image could not be read. Choose a JPG or PNG." => "Gambar tidak terbaca. Pilih JPG atau PNG.",
        "The source changed. Select it again before continuing." => "File asli berubah. Pilih ulang file untuk melanjutkan.",
        "Local OCR is unavailable. Check the installed OCR languages." => "OCR lokal belum tersedia. Periksa bahasa OCR yang terpasang.",
        "No readable text found. Try a clearer scan." => "Teks tidak terbaca. Coba hasil pindai yang lebih jelas.",
        "Could not create the copy. Check available disk space." => "Gagal membuat salinan. Periksa ruang penyimpanan.",
        "Processing stopped. Try another file." => "Proses berhenti. Coba file lain.",
        "Preview unavailable" => "Pratinjau tidak tersedia",
        "Choose PDFs or images separately." => "Pilih PDF dan gambar secara terpisah.",
        "Select one PDF for this tool." => "Pilih satu PDF untuk alat ini.",
        "Select JPG or PNG images." => "Pilih gambar JPG atau PNG.",
        "Select PDF files only." => "Pilih file PDF saja.",
        "That name is already in use. Save with a different name." => "Nama file sudah dipakai. Pilih nama lain.",
        "Could not save here. Choose a writable folder with enough space." => "Gagal menyimpan. Periksa izin tulis dan ruang penyimpanan folder tujuan.",
        "PDF and images" => "PDF dan gambar",
        "Preview in PDF tools" => "Pratinjau di PDF tools",
        "Loading preview…" => "Memuat pratinjau…",
        "Select all" => "Tandai semua",
        "1 day left" => "Sisa 1 hari",
        "1 task left" => "Sisa 1 tugas",
        "A time like 14:30 sets a reminder." => "Jam seperti 14:30 jadi pengingat.",
        "Amber" => "Kuning",
        "Green" => "Hijau",
        "Blue" => "Biru",
        "Pink" => "Merah muda",
        "Gray" => "Abu-abu",
        "Behavior" => "Perilaku",
        "Ended" => "Sudah berakhir",
        "Ends today" => "Berakhir hari ini",
        "Focus session" => "Sesi fokus",
        "Hide widget" => "Sembunyikan widget",
        "Jot something down and add a time to be reminded." => {
            "Tulis catatan, tambahkan jam kalau mau diingatkan."
        }
        "Keep widgets above other windows" => "Widget selalu di atas jendela lain",
        "Next note" => "Catatan berikutnya",
        "No active sprint" => "Belum ada sprint aktif",
        "Nothing planned" => "Belum ada rencana",
        "Off: widgets sit on the desktop like any window." => {
            "Mati: widget berada di desktop seperti jendela biasa."
        }
        "Plan a task on the Calendar and it shows here." => {
            "Jadwalkan tugas di Calendar, nanti muncul di sini."
        }
        "Remind today" => "Ingatkan hari ini",
        "Remind tomorrow" => "Ingatkan besok",
        "Small windows on your desktop. Switch on the ones you want, drag them where you like, and close one with its × button." => {
            "Jendela kecil di desktop. Nyalakan yang kamu mau, geser ke posisi yang kamu suka, dan tutup dengan tombol ×."
        }
        "Small" => "Kecil",
        "Start a sprint in Scrum and its progress shows here." => {
            "Mulai sprint di Scrum, progresnya muncul di sini."
        }
        "Tall" => "Tinggi",
        "Task for today, then Enter" => "Tugas hari ini, lalu Enter",
        "Type a task or note" => "Ketik tugas atau catatan",
        "Write a note" => "Tulis catatan",
        "days left" => "hari lagi",
        "done today" => "selesai hari ini",
        "more in Today" => "lagi di Today",
        "of 4" => "dari 4",
        "tasks left" => "tugas tersisa",
        "A sticky note with a reminder time" => "Catatan tempel dengan jam pengingat",
        "Tasks due today, tick them off here" => "Tugas hari ini, centang langsung di sini",
        "Type a task or note without opening Vestra" => {
            "Ketik tugas atau catatan tanpa membuka Vestra"
        }
        "The running focus session" => "Sesi fokus yang sedang berjalan",
        "What is planned for today" => "Rencana hari ini",
        "Progress of the active sprint" => "Progres sprint aktif",
        other => other,
    }
}
