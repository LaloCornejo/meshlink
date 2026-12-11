export function OrbitalMark({ size = 24 }: { size?: number }) {
  return (
    <svg
      aria-hidden="true"
      className="orbital-mark"
      height={size}
      viewBox="0 0 24 24"
      width={size}
    >
      <ellipse
        cx="12"
        cy="12"
        fill="none"
        rx="10.5"
        ry="7"
        stroke="var(--ion)"
        strokeOpacity="0.75"
        strokeWidth="1"
      />
      <ellipse
        cx="12"
        cy="12"
        fill="none"
        rx="5.6"
        ry="4.2"
        stroke="var(--text)"
        strokeOpacity="0.35"
        strokeWidth="0.8"
      />
      <circle cx="12" cy="12" fill="var(--ion)" r="1.5" />
      <circle cx="21.2" cy="12" fill="var(--ion)" fillOpacity="0.9" r="1" />
    </svg>
  );
}
