/** The Ferret mark. The shapes match `design/icon.svg`. */
export function Logo({ size = 28 }: { size?: number }) {
  return (
    <svg viewBox="-14 -12 128 128" width={size} height={size} aria-hidden>
      <rect x="-14" y="-12" width="128" height="128" rx="30" fill="var(--ink)" />
      <g fill="var(--bg)">
        <circle cx="25" cy="29" r="13" />
        <circle cx="75" cy="29" r="13" />
        <path d="M50 18C72 18 86 32 86 50C86 60 80 67 73 73L61 84.5C54.5 90.5 45.5 90.5 39 84.5L27 73C20 67 14 60 14 50C14 32 28 18 50 18Z" />
      </g>
      <path
        d="M22 47C22 40 28 36.5 35 38C40.5 39.2 45 42.5 50 42.5C55 42.5 59.5 39.2 65 38C72 36.5 78 40 78 47C78 56 71 63 63.5 63C57 63 54.5 57.5 50 57.5C45.5 57.5 43 63 36.5 63C29 63 22 56 22 47Z"
        fill="var(--ink)"
      />
      <g fill="var(--bg)">
        <circle cx="36.5" cy="50" r="4.6" />
        <circle cx="63.5" cy="50" r="4.6" />
      </g>
      <g fill="var(--logo)">
        <rect x="42.5" y="70" width="15" height="12" rx="5.5" />
      </g>
    </svg>
  );
}
