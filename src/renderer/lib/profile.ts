export const NAME_KEY = "vestra.profile.name";
export const ONBOARDED_KEY = "vestra.onboarded";

function read(key: string): string {
  try {
    return localStorage.getItem(key) ?? "";
  } catch {
    return "";
  }
}

function write(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Nilai tetap berlaku untuk sesi ini.
  }
}

export function getName(): string {
  return read(NAME_KEY).trim();
}

export function setName(name: string): void {
  write(NAME_KEY, name.trim().slice(0, 40));
  window.dispatchEvent(new Event("vestra:profile"));
}

export function isOnboarded(): boolean {
  return read(ONBOARDED_KEY) === "1";
}

export function finishOnboarding(): void {
  write(ONBOARDED_KEY, "1");
}
