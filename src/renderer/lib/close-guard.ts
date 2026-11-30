// Menutup jendela utama hanya menyembunyikannya: Notch tetap jalan dan bisa
// memunculkannya lagi tanpa membuat webview baru. Halaman yang punya
// perubahan belum tersimpan mendaftarkan penjaga; `false` membatalkan tutup.
type Guard = () => Promise<boolean>;

let guard: Guard | null = null;

export function setCloseGuard(next: Guard | null): void {
  guard = next;
}

export async function mayClose(): Promise<boolean> {
  return guard ? guard() : true;
}
