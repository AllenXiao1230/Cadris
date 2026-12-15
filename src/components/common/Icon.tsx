export type IconName =
  | "folder"
  | "settings"
  | "refresh"
  | "grid"
  | "single"
  | "compare"
  | "square"
  | "flow"
  | "filter"
  | "star"
  | "circle"
  | "check"
  | "close"
  | "search"
  | "info"
  | "layers";

export function Icon({ name }: { name: IconName }) {
  const common = {
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.8,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
  };
  return (
    <svg className="icon" viewBox="0 0 24 24" aria-hidden="true" {...common}>
      {name === "search" && (
        <>
          <circle cx="10.5" cy="10.5" r="6.75" />
          <path d="m16 16 5 5" />
        </>
      )}
      {name === "info" && (
        <>
          <circle cx="12" cy="12" r="9" />
          <path d="M12 11v5m0-9v.3" />
        </>
      )}
      {name === "folder" && (
        <>
          <path d="M3.5 6.5h6l2 2h9v9.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z" />
          <path d="M12 12v5M9.5 14.5h5" />
        </>
      )}
      {name === "settings" && (
        <>
          <path d="M4 7h16M4 17h16" />
          <path d="M8 4v6M16 14v6" />
        </>
      )}
      {name === "refresh" && (
        <>
          <path d="M19 8a7.5 7.5 0 1 0 1 7" />
          <path d="M19 4v4h-4" />
        </>
      )}
      {name === "grid" && (
        <>
          <rect x="4" y="4" width="6" height="6" rx="1" />
          <rect x="14" y="4" width="6" height="6" rx="1" />
          <rect x="4" y="14" width="6" height="6" rx="1" />
          <rect x="14" y="14" width="6" height="6" rx="1" />
        </>
      )}
      {name === "single" && <rect x="4" y="4" width="16" height="16" rx="2" />}
      {name === "compare" && (
        <>
          <rect x="3.5" y="5" width="7.5" height="14" rx="1.5" />
          <rect x="13" y="5" width="7.5" height="14" rx="1.5" />
        </>
      )}
      {name === "square" && <rect x="5" y="5" width="14" height="14" rx="1.5" />}
      {name === "flow" && (
        <>
          <path d="M4 7h16M4 12h11M4 17h16" />
        </>
      )}
      {name === "filter" && (
        <>
          <path d="M4 6h16M7 12h10M10 18h4" />
        </>
      )}
      {name === "star" && (
        <path
          d="m12 3.5 2.55 5.17 5.7.83-4.13 4.02.98 5.68L12 16.52 6.9 19.2l.98-5.68L3.75 9.5l5.7-.83z"
          fill="currentColor"
          stroke="none"
        />
      )}
      {name === "circle" && <circle cx="12" cy="12" r="7.5" />}
      {name === "check" && <path d="m5 12.5 4.25 4.25L19 7" strokeWidth="2.4" />}
      {name === "close" && <path d="m7 7 10 10M17 7 7 17" strokeWidth="2.4" />}
      {name === "layers" && (
        <>
          <path d="m12 4 8 4.5-8 4.5-8-4.5Z" />
          <path d="m4 12.5 8 4.5 8-4.5" />
          <path d="m4 16.5 8 4.5 8-4.5" />
        </>
      )}
    </svg>
  );
}
