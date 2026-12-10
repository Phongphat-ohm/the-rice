interface AppLogoProps {
  size: number;
  className?: string;
  decorative?: boolean;
}

export function AppLogo({
  size,
  className = "",
  decorative = true,
}: AppLogoProps) {
  return (
    <img
      src="/logo.png"
      width={size}
      height={size}
      alt={decorative ? "" : "The Rice"}
      draggable={false}
      className={`shrink-0 select-none object-contain ${className}`.trim()}
    />
  );
}
