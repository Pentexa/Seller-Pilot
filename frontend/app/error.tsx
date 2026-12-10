"use client";

export default function Error({
  reset,
}: {
  error: Error & { digest?: string };
  reset: () => void;
}) {
  return (
    <main>
      <h1>Bir şeyler ters gitti</h1>
      <p className="muted">
        Beklenmeyen bir hata oluştu. Aşağıdaki düğmeyle yeniden deneyebilirsin.
      </p>
      <button onClick={reset}>Yeniden dene</button>
    </main>
  );
}
