export function BrandMark({ size = 24 }: { size?: number }) {
  return (
    <img
      alt=""
      aria-hidden="true"
      className="brand-mark"
      height={size}
      src="/brand.png"
      width={size}
    />
  );
}
