/** Logo Vestra: V dengan lengan kanan tipis yang naik seperti tanda centang. */
export function VestraMark({ className }: { className?: string }) {
  return (
    <span className={className}>
      <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
        <path d="M3.5 4.5H9.3L12.9 14.2L17.6 2.5H20.5L13.4 19.5H9.6Z" />
      </svg>
    </span>
  );
}
