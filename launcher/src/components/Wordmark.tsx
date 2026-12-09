export function Wordmark({ size = 14 }: { size?: number }) {
  return (
    <span className="wordmark" style={{ fontSize: size }}>
      <i aria-hidden="true" />
      larp
    </span>
  );
}
