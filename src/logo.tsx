/** प with its headline marked, the way you'd mark a line in a judgment. */
export function Logo({ size = 28 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 64 64" role="img" aria-label="Prakaran">
      <rect x="9" y="10" width="46" height="9" rx="1.5" fill="var(--marker)" />
      <path
        d="M20 24v9.5A10.5 10.5 0 0 0 30.5 44H42M42 24v32"
        fill="none"
        stroke="currentColor"
        strokeWidth="8"
        strokeLinejoin="round"
      />
    </svg>
  );
}
