# Vestra Productivity

Vestra adalah workspace produktivitas desktop local-first untuk notes, project tracking, files, dan assistant.

## Desktop development

Prerequisites Windows:

- Node.js 18+
- Rust stable melalui `rustup`
- Visual Studio Build Tools dengan workload Desktop development with C++ dan Windows SDK
- WebView2 Runtime

Commands:

```powershell
npm install
npm run desktop:dev
npm run desktop:build
```

`npm run prepare:web` membuat renderer offline di `web/`. Tauri memakai renderer tersebut sebagai asset internal; pengguna tidak perlu membuka `index.html` atau URL.

## Local data

Backend Rust membuat SQLite bundled di folder app data Windows pada `workspace/.vestra/workspace.db` dan menyiapkan folder `Notes`, `Projects`, `Files`, serta `Exports`. SQLite tidak perlu di-install terpisah.

Di aplikasi desktop, kartu `Local storage` menampilkan status SQLite dan path database pada tooltip. Folder `Files`, `Projects`, `Notes`, atau `Exports` dapat dipilih saat import; `Open folder` membuka folder pilihan di Windows Explorer. `Export database snapshot` membuat snapshot database konsisten menggunakan SQLite Backup API, memeriksa `integrity_check`, dan menyimpannya ke `Exports`. `Export workspace copy` membuat folder workspace mandiri yang membawa snapshot SQLite, `manifest.json`, dan file managed yang terdaftar beserta ukuran serta SHA-256-nya. `Restore database to new workspace` memvalidasi snapshot database lalu membuat folder `Restored-<timestamp>` tanpa mengganti workspace aktif.

## Current scope

Desktop MVP sudah dibuild sebagai aplikasi Tauri, bukan aplikasi HTML/URL yang harus dibuka pengguna. Renderer `web/` dibundel ke executable; `index.html` di root hanya source internal.

Yang sudah tersedia: bootstrap/migrasi SQLite lokal, persistence notes/tasks/projects/file metadata/provider metadata, local workspace search lintas note/task/file/project, create/edit/delete note, task status dan sprint assignment, create project/sprint, task modal, import file ke folder workspace, text preview, open file dengan aplikasi desktop default, membuka folder workspace, export database snapshot tervalidasi, export workspace copy dengan managed files, dan restore snapshot database ke workspace baru tanpa menimpa workspace aktif. SQLite ikut terkompilasi melalui Rust sehingga pengguna tidak perlu memasang database terpisah.

Yang belum tersedia dan tidak diklaim sebagai selesai: streaming provider, OS credential vault untuk API key, parser/indexing isi file, native reader penuh, dan confirmation-first agent runtime. Live provider request non-streaming tersedia setelah provider dan API key dikonfigurasi; key hanya dipakai di memory sesi.

Build output:

- `src-tauri/target/release/vestra.exe`
- `src-tauri/target/release/bundle/nsis/Vestra_0.1.0_x64-setup.exe`
- `src-tauri/target/release/bundle/msi/Vestra_0.1.0_x64_en-US.msi`
